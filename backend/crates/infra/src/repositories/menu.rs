use std::collections::HashMap;

use async_trait::async_trait;
use chrono::Utc;
use domain::{
    Category, CategoryId, Dish, DishDraft, DishId, MenuRepository, MoneySen, Mood, OutletId,
    RepoError,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ConnectionTrait, QueryOrder, entity::prelude::*,
    sea_query::ExprTrait,
};

use super::SeaRepositories;
use crate::{
    dialect::classify,
    entities::{item_label, menu_category, menu_item, outlet, parsed, to_ms},
};

const TAG: &str = "tag";
const ALIAS: &str = "alias";
const CHIP: &str = "chip";
const ALLERGEN: &str = "allergen";
const MOOD: &str = "mood";

fn row(outlet: OutletId, dish: &Dish) -> menu_item::ActiveModel {
    let d = &dish.details;
    menu_item::ActiveModel {
        id: Set(dish.id.0),
        outlet_id: Set(outlet.0),
        category_id: Set(d.category.0),
        legacy_id: Set(dish.legacy_id.clone()),
        name: Set(d.name.clone()),
        description: Set(d.description.clone()),
        price_sen: Set(d.price.sen()),
        prep_minutes: Set(d.prep_minutes),
        remarks: Set(d.remarks.clone()),
        halal_status: Set(d.halal.as_str().into()),
        allergens_recorded: Set(d.allergens.is_some()),
        tax_class: Set(d.tax_class.as_str().into()),
        photo_url: Set(d.photo_url.clone()),
        icon: Set(d.icon.clone()),
        tint_from: Set(d.tint.0.clone()),
        tint_to: Set(d.tint.1.clone()),
        is_best_seller: Set(d.is_best_seller),
        is_today_special: Set(d.is_today_special),
        is_available: Set(d.is_available),
        position: Set(dish.position),
        archived_at: Set(None),
        version: Set(dish.version),
    }
}

fn labels(dish: &Dish) -> Vec<item_label::ActiveModel> {
    let d = &dish.details;
    let moods: Vec<String> = d.moods.iter().map(|m| m.as_str().to_owned()).collect();
    let none = Vec::new();
    [
        (TAG, &d.tags),
        (ALIAS, &d.aliases),
        (CHIP, &d.note_chips),
        (ALLERGEN, d.allergens.as_ref().unwrap_or(&none)),
        (MOOD, &moods),
    ]
    .into_iter()
    .flat_map(|(kind, values)| {
        (0_i32..).zip(values).map(move |(position, value)| item_label::ActiveModel {
            item_id: Set(dish.id.0),
            kind: Set(kind.into()),
            position: Set(position),
            value: Set(value.clone()),
        })
    })
    .collect()
}

fn dish(row: menu_item::Model, labels: Vec<item_label::Model>) -> Result<Dish, RepoError> {
    let mut lists: HashMap<String, Vec<String>> = HashMap::new();
    for label in labels {
        lists.entry(label.kind).or_default().push(label.value);
    }
    let mut take = |kind: &str| lists.remove(kind).unwrap_or_default();
    let moods: Vec<Mood> =
        take(MOOD).iter().map(|raw| parsed("item_labels.value", raw)).collect::<Result<_, _>>()?;
    let allergens = take(ALLERGEN);
    Ok(Dish {
        id: DishId(row.id),
        legacy_id: row.legacy_id,
        details: DishDraft {
            category: CategoryId(row.category_id),
            name: row.name,
            description: row.description,
            price: MoneySen::new(row.price_sen),
            prep_minutes: row.prep_minutes,
            tags: take(TAG),
            aliases: take(ALIAS),
            note_chips: take(CHIP),
            remarks: row.remarks,
            allergens: row.allergens_recorded.then_some(allergens),
            halal: parsed("menu_items.halal_status", &row.halal_status)?,
            tax_class: parsed("menu_items.tax_class", &row.tax_class)?,
            moods,
            photo_url: row.photo_url,
            icon: row.icon,
            tint: (row.tint_from, row.tint_to),
            is_best_seller: row.is_best_seller,
            is_today_special: row.is_today_special,
            is_available: row.is_available,
        },
        position: row.position,
        version: row.version,
    })
}

impl<C: ConnectionTrait + Send + Sync> SeaRepositories<C> {
    async fn with_labels(&self, rows: Vec<menu_item::Model>) -> Result<Vec<Dish>, RepoError> {
        if rows.is_empty() {
            return Ok(vec![]);
        }
        let found = item_label::Entity::find()
            .filter(item_label::Column::ItemId.is_in(rows.iter().map(|r| r.id)))
            .order_by_asc(item_label::Column::Position)
            .all(&self.0)
            .await
            .map_err(classify)?;
        let mut by_item: HashMap<Uuid, Vec<item_label::Model>> = HashMap::new();
        for label in found {
            by_item.entry(label.item_id).or_default().push(label);
        }
        rows.into_iter()
            .map(|row| {
                let labels = by_item.remove(&row.id).unwrap_or_default();
                dish(row, labels)
            })
            .collect()
    }

    async fn insert_labels(&self, dish: &Dish) -> Result<(), RepoError> {
        let rows = labels(dish);
        if !rows.is_empty() {
            item_label::Entity::insert_many(rows)
                .exec_without_returning(&self.0)
                .await
                .map_err(classify)?;
        }
        Ok(())
    }
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> MenuRepository for SeaRepositories<C> {
    async fn categories(&self, outlet: OutletId) -> Result<Vec<Category>, RepoError> {
        let rows = menu_category::Entity::find()
            .filter(menu_category::Column::OutletId.eq(outlet.0))
            .order_by_asc(menu_category::Column::Position)
            .all(&self.0)
            .await
            .map_err(classify)?;
        Ok(rows
            .into_iter()
            .map(|r| Category { id: CategoryId(r.id), name: r.name, position: r.position })
            .collect())
    }

    async fn insert_category(
        &self,
        outlet: OutletId,
        category: &Category,
    ) -> Result<(), RepoError> {
        let row = menu_category::ActiveModel {
            id: Set(category.id.0),
            outlet_id: Set(outlet.0),
            name: Set(category.name.clone()),
            position: Set(category.position),
        };
        menu_category::Entity::insert(row)
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn rename_category(
        &self,
        outlet: OutletId,
        id: CategoryId,
        name: &str,
    ) -> Result<(), RepoError> {
        let result = menu_category::Entity::update_many()
            .col_expr(menu_category::Column::Name, Expr::value(name))
            .filter(menu_category::Column::Id.eq(id.0))
            .filter(menu_category::Column::OutletId.eq(outlet.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::NotFound) }
    }

    async fn dishes(&self, outlet: OutletId) -> Result<Vec<Dish>, RepoError> {
        let rows = menu_item::Entity::find()
            .filter(menu_item::Column::OutletId.eq(outlet.0))
            .filter(menu_item::Column::ArchivedAt.is_null())
            .order_by_asc(menu_item::Column::Position)
            .all(&self.0)
            .await
            .map_err(classify)?;
        self.with_labels(rows).await
    }

    async fn find_dish(&self, outlet: OutletId, id: DishId) -> Result<Option<Dish>, RepoError> {
        let row = menu_item::Entity::find_by_id(id.0)
            .filter(menu_item::Column::OutletId.eq(outlet.0))
            .filter(menu_item::Column::ArchivedAt.is_null())
            .one(&self.0)
            .await
            .map_err(classify)?;
        Ok(self.with_labels(row.into_iter().collect()).await?.pop())
    }

    async fn dishes_by_id(&self, outlet: OutletId, ids: &[DishId]) -> Result<Vec<Dish>, RepoError> {
        let rows = menu_item::Entity::find()
            .filter(menu_item::Column::Id.is_in(ids.iter().map(|id| id.0)))
            .filter(menu_item::Column::OutletId.eq(outlet.0))
            .filter(menu_item::Column::ArchivedAt.is_null())
            .all(&self.0)
            .await
            .map_err(classify)?;
        self.with_labels(rows).await
    }

    async fn insert_dish(&self, outlet: OutletId, dish: &Dish) -> Result<(), RepoError> {
        menu_item::Entity::insert(row(outlet, dish))
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        self.insert_labels(dish).await
    }

    async fn save_dish(&self, changed: &Dish) -> Result<Dish, RepoError> {
        let next = Dish { version: changed.version + 1, ..changed.clone() };
        let mut row = row(OutletId(Uuid::nil()), &next);
        for fixed in [
            menu_item::Column::Id,
            menu_item::Column::OutletId,
            menu_item::Column::LegacyId,
            menu_item::Column::ArchivedAt,
        ] {
            row.not_set(fixed);
        }
        let result = menu_item::Entity::update_many()
            .set(row)
            .filter(menu_item::Column::Id.eq(changed.id.0))
            .filter(menu_item::Column::Version.eq(changed.version))
            .filter(menu_item::Column::ArchivedAt.is_null())
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected != 1 {
            return Err(RepoError::VersionConflict);
        }
        item_label::Entity::delete_many()
            .filter(item_label::Column::ItemId.eq(changed.id.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        self.insert_labels(&next).await?;
        Ok(next)
    }

    async fn set_available(
        &self,
        outlet: OutletId,
        id: DishId,
        available: bool,
    ) -> Result<(), RepoError> {
        // The version stays the same on purpose: someone editing the price at
        // the same moment must not be told that their edit is out of date.
        let result = menu_item::Entity::update_many()
            .col_expr(menu_item::Column::IsAvailable, Expr::value(available))
            .filter(menu_item::Column::Id.eq(id.0))
            .filter(menu_item::Column::OutletId.eq(outlet.0))
            .filter(menu_item::Column::ArchivedAt.is_null())
            .exec(&self.0)
            .await
            .map_err(classify)?;
        // MySQL counts matched rows here, as the others do.
        if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::NotFound) }
    }

    async fn archive_dish(&self, outlet: OutletId, id: DishId) -> Result<(), RepoError> {
        let result = menu_item::Entity::update_many()
            .col_expr(menu_item::Column::ArchivedAt, Expr::value(to_ms(Utc::now())))
            .filter(menu_item::Column::Id.eq(id.0))
            .filter(menu_item::Column::OutletId.eq(outlet.0))
            .filter(menu_item::Column::ArchivedAt.is_null())
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::NotFound) }
    }

    async fn bump_version(&self, id: OutletId) -> Result<i64, RepoError> {
        outlet::Entity::update_many()
            .col_expr(outlet::Column::MenuVersion, Expr::col(outlet::Column::MenuVersion).add(1))
            .filter(outlet::Column::Id.eq(id.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        let row = outlet::Entity::find_by_id(id.0).one(&self.0).await.map_err(classify)?;
        row.map(|r| r.menu_version).ok_or(RepoError::NotFound)
    }
}
