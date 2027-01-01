use std::collections::HashMap;

use async_trait::async_trait;
use chrono::Utc;
use domain::{
    BusinessDate, Category, CategoryId, Dish, DishDraft, DishId, GroupId, MenuRepository, MoneySen,
    Mood, OptionGroup, OutletId, RepoError, StationId, Translated,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ConnectionTrait, QueryOrder, entity::prelude::*,
    sea_query::ExprTrait,
};

use super::SeaRepositories;
use crate::{
    dialect::classify,
    entities::{
        corrupt, daily_portion, item_label,
        json::{self, DishExtras, GroupBody, Names},
        menu_category, menu_item, option_group, outlet, parsed, to_ms,
    },
};

const TAG: &str = "tag";
const ALIAS: &str = "alias";
const CHIP: &str = "chip";
const ALLERGEN: &str = "allergen";
const MOOD: &str = "mood";

fn row(outlet: OutletId, dish: &Dish) -> menu_item::ActiveModel {
    let d = &dish.details;
    let extras = DishExtras {
        name_in: (&d.name_in).into(),
        description_in: (&d.description_in).into(),
        sizes: d.sizes.iter().map(Into::into).collect(),
        groups: d.groups.iter().map(|group| group.0).collect(),
        combo: d.combo.iter().map(Into::into).collect(),
    };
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
        station_id: Set(d.station.map(|station| station.0)),
        extras: Set(Some(json::write(&extras))),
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

fn group(row: option_group::Model) -> Result<OptionGroup, RepoError> {
    let body: GroupBody = json::read("option_groups.choices", &row.choices)?;
    let count = |column, value: i32| u32::try_from(value).map_err(|_| corrupt(column, value));
    Ok(OptionGroup {
        id: GroupId(row.id),
        name: row.name,
        name_in: body.name_in.into(),
        min: count("option_groups.min_choices", row.min_choices)?,
        max: count("option_groups.max_choices", row.max_choices)?,
        choices: body.choices.into_iter().map(Into::into).collect(),
        version: row.version,
    })
}

fn group_row(outlet: OutletId, group: &OptionGroup) -> option_group::ActiveModel {
    let body = GroupBody {
        name_in: (&group.name_in).into(),
        choices: group.choices.iter().map(Into::into).collect(),
    };
    let count = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
    option_group::ActiveModel {
        id: Set(group.id.0),
        outlet_id: Set(outlet.0),
        name: Set(group.name.clone()),
        min_choices: Set(count(group.min)),
        max_choices: Set(count(group.max)),
        choices: Set(json::write(&body)),
        archived_at: Set(None),
        version: Set(group.version),
    }
}

/// `groups` may hold more than this dish uses.
fn dish(
    row: menu_item::Model,
    extras: DishExtras,
    labels: Vec<item_label::Model>,
    groups: &[OptionGroup],
) -> Result<Dish, RepoError> {
    // A group that was removed is simply not there any more.
    let groups: Vec<OptionGroup> = json::group_ids(extras.groups)
        .into_iter()
        .filter_map(|id| groups.iter().find(|group| group.id == id).cloned())
        .collect();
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
            name_in: extras.name_in.into(),
            description: row.description,
            description_in: extras.description_in.into(),
            price: MoneySen::new(row.price_sen),
            sizes: extras.sizes.into_iter().map(Into::into).collect(),
            groups: groups.iter().map(|group| group.id).collect(),
            combo: extras.combo.into_iter().map(Into::into).collect(),
            station: row.station_id.map(StationId),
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
        groups,
        portions_left: None,
        position: row.position,
        version: row.version,
    })
}

fn stored(count: u32) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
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
        let outlet = rows.first().map(|row| OutletId(row.outlet_id));
        let rows: Vec<(menu_item::Model, DishExtras)> = rows
            .into_iter()
            .map(|row| {
                let extras = json::read_or_default("menu_items.extras", row.extras.as_deref())?;
                Ok((row, extras))
            })
            .collect::<Result<_, RepoError>>()?;
        // Most dishes have no options, and then there is nothing to look up.
        let groups = match outlet {
            Some(outlet) if rows.iter().any(|(_, extras)| !extras.groups.is_empty()) => {
                self.groups(outlet).await?
            }
            _ => vec![],
        };
        rows.into_iter()
            .map(|(row, extras)| {
                let labels = by_item.remove(&row.id).unwrap_or_default();
                dish(row, extras, labels, &groups)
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
        rows.into_iter()
            .map(|r| {
                let names: Names =
                    json::read_or_default("menu_categories.name_in", r.name_in.as_deref())?;
                Ok(Category {
                    id: CategoryId(r.id),
                    name: r.name,
                    name_in: names.into(),
                    position: r.position,
                })
            })
            .collect()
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
            name_in: Set(Some(json::write(&Names::from(&category.name_in)))),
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
        name_in: &Translated,
    ) -> Result<(), RepoError> {
        let result = menu_category::Entity::update_many()
            .col_expr(menu_category::Column::Name, Expr::value(name))
            .col_expr(
                menu_category::Column::NameIn,
                Expr::value(json::write(&Names::from(name_in))),
            )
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

    async fn leave_station(&self, outlet: OutletId, station: StationId) -> Result<(), RepoError> {
        menu_item::Entity::update_many()
            .col_expr(menu_item::Column::StationId, Expr::value(Option::<Uuid>::None))
            .filter(menu_item::Column::OutletId.eq(outlet.0))
            .filter(menu_item::Column::StationId.eq(station.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn groups(&self, outlet: OutletId) -> Result<Vec<OptionGroup>, RepoError> {
        option_group::Entity::find()
            .filter(option_group::Column::OutletId.eq(outlet.0))
            .filter(option_group::Column::ArchivedAt.is_null())
            .order_by_asc(option_group::Column::Name)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(group)
            .collect()
    }

    async fn insert_group(&self, outlet: OutletId, group: &OptionGroup) -> Result<(), RepoError> {
        option_group::Entity::insert(group_row(outlet, group))
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn save_group(&self, changed: &OptionGroup) -> Result<(), RepoError> {
        let next = OptionGroup { version: changed.version + 1, ..changed.clone() };
        let mut row = group_row(OutletId(Uuid::nil()), &next);
        for fixed in [
            option_group::Column::Id,
            option_group::Column::OutletId,
            option_group::Column::ArchivedAt,
        ] {
            row.not_set(fixed);
        }
        let result = option_group::Entity::update_many()
            .set(row)
            .filter(option_group::Column::Id.eq(changed.id.0))
            .filter(option_group::Column::Version.eq(changed.version))
            .filter(option_group::Column::ArchivedAt.is_null())
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::VersionConflict) }
    }

    async fn archive_group(&self, outlet: OutletId, id: GroupId) -> Result<(), RepoError> {
        let result = option_group::Entity::update_many()
            .col_expr(option_group::Column::ArchivedAt, Expr::value(to_ms(Utc::now())))
            .filter(option_group::Column::Id.eq(id.0))
            .filter(option_group::Column::OutletId.eq(outlet.0))
            .filter(option_group::Column::ArchivedAt.is_null())
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::NotFound) }
    }

    async fn portions(
        &self,
        outlet: OutletId,
        on: BusinessDate,
    ) -> Result<Vec<(DishId, u32)>, RepoError> {
        let rows = daily_portion::Entity::find()
            .filter(daily_portion::Column::OutletId.eq(outlet.0))
            .filter(daily_portion::Column::BusinessDate.eq(on.date()))
            .all(&self.0)
            .await
            .map_err(classify)?;
        rows.into_iter()
            .map(|row| {
                let left = u32::try_from(row.portions_left)
                    .map_err(|_| corrupt("daily_portions.portions_left", row.portions_left))?;
                Ok((DishId(row.menu_item_id), left))
            })
            .collect()
    }

    async fn set_portions(
        &self,
        outlet: OutletId,
        dish: DishId,
        on: BusinessDate,
        left: Option<u32>,
    ) -> Result<(), RepoError> {
        let changed = match left {
            None => 0,
            // Changed in place when it is there, so an order that waits for
            // this row still finds it.
            Some(left) => {
                daily_portion::Entity::update_many()
                    .col_expr(daily_portion::Column::PortionsLeft, Expr::value(stored(left)))
                    .filter(daily_portion::Column::MenuItemId.eq(dish.0))
                    .filter(daily_portion::Column::BusinessDate.eq(on.date()))
                    .exec(&self.0)
                    .await
                    .map_err(classify)?
                    .rows_affected
            }
        };
        if changed > 0 {
            return Ok(());
        }
        let Some(left) = left else {
            daily_portion::Entity::delete_by_id((dish.0, on.date()))
                .exec(&self.0)
                .await
                .map_err(classify)?;
            return Ok(());
        };
        let row = daily_portion::ActiveModel {
            menu_item_id: Set(dish.0),
            business_date: Set(on.date()),
            outlet_id: Set(outlet.0),
            portions_left: Set(stored(left)),
        };
        daily_portion::Entity::insert(row)
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn take_portions(
        &self,
        dish: DishId,
        on: BusinessDate,
        quantity: u32,
    ) -> Result<bool, RepoError> {
        let column = daily_portion::Column::PortionsLeft;
        let result = daily_portion::Entity::update_many()
            .col_expr(column, Expr::col(column).sub(stored(quantity)))
            .filter(daily_portion::Column::MenuItemId.eq(dish.0))
            .filter(daily_portion::Column::BusinessDate.eq(on.date()))
            .filter(column.gte(stored(quantity)))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(result.rows_affected == 1)
    }

    async fn return_portions(
        &self,
        dish: DishId,
        on: BusinessDate,
        quantity: u32,
    ) -> Result<(), RepoError> {
        let column = daily_portion::Column::PortionsLeft;
        daily_portion::Entity::update_many()
            .col_expr(column, Expr::col(column).add(stored(quantity)))
            .filter(daily_portion::Column::MenuItemId.eq(dish.0))
            .filter(daily_portion::Column::BusinessDate.eq(on.date()))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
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
