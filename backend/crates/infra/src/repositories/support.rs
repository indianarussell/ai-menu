//! Settings, retry keys and AI suggestions.

use application::{RetryKeyRepository, RetryRecord, SuggestionRepository, SuggestionStage};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{BusinessDate, DishId, OutletId, RepoError, SettingRow, SettingsRepository};
use sea_orm::{ActiveValue::Set, ConnectionTrait, QueryOrder, entity::prelude::*};

use super::SeaRepositories;
use crate::{
    dialect::classify,
    entities::{ai_suggestion, idempotency_key, outlet_setting, to_ms},
};

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> SettingsRepository for SeaRepositories<C> {
    async fn all(&self, outlet: OutletId) -> Result<Vec<SettingRow>, RepoError> {
        let rows = outlet_setting::Entity::find()
            .filter(outlet_setting::Column::OutletId.eq(outlet.0))
            .all(&self.0)
            .await
            .map_err(classify)?;
        Ok(rows
            .into_iter()
            .map(|r| SettingRow {
                key: r.setting_key,
                value: r.value,
                effective_from: BusinessDate::from_date(r.effective_from),
            })
            .collect())
    }

    async fn put(&self, outlet: OutletId, rows: &[SettingRow]) -> Result<(), RepoError> {
        let Some(date) = rows.first().map(|r| r.effective_from) else { return Ok(()) };
        // Delete and insert, because "insert or update" is spelled differently
        // on each database.
        outlet_setting::Entity::delete_many()
            .filter(outlet_setting::Column::OutletId.eq(outlet.0))
            .filter(outlet_setting::Column::EffectiveFrom.eq(date.date()))
            .filter(outlet_setting::Column::SettingKey.is_in(rows.iter().map(|r| r.key.as_str())))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        let rows = rows.iter().map(|r| outlet_setting::ActiveModel {
            outlet_id: Set(outlet.0),
            setting_key: Set(r.key.clone()),
            effective_from: Set(r.effective_from.date()),
            value: Set(r.value.clone()),
        });
        outlet_setting::Entity::insert_many(rows)
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> RetryKeyRepository for SeaRepositories<C> {
    async fn claim(
        &self,
        scope: &str,
        key: &str,
        record: &RetryRecord,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError> {
        let row = idempotency_key::ActiveModel {
            scope: Set(scope.into()),
            request_key: Set(key.into()),
            body_hash: Set(record.body_hash.clone()),
            result_id: Set(record.result_id),
            created_at: Set(to_ms(at)),
        };
        idempotency_key::Entity::insert(row)
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn find(&self, scope: &str, key: &str) -> Result<Option<RetryRecord>, RepoError> {
        let row = idempotency_key::Entity::find_by_id((scope.to_owned(), key.to_owned()))
            .one(&self.0)
            .await
            .map_err(classify)?;
        Ok(row.map(|r| RetryRecord { body_hash: r.body_hash, result_id: r.result_id }))
    }
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> SuggestionRepository for SeaRepositories<C> {
    async fn record(
        &self,
        outlet: OutletId,
        guest_hash: &str,
        dishes: &[DishId],
        stage: SuggestionStage,
        on: BusinessDate,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError> {
        if dishes.is_empty() {
            return Ok(());
        }
        let rows = dishes.iter().map(|dish| ai_suggestion::ActiveModel {
            id: Set(Uuid::now_v7()),
            outlet_id: Set(outlet.0),
            guest_hash: Set(guest_hash.into()),
            menu_item_id: Set(dish.0),
            stage: Set(stage.as_str().into()),
            business_date: Set(on.date()),
            created_at: Set(to_ms(at)),
        });
        ai_suggestion::Entity::insert_many(rows)
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn dishes_since(
        &self,
        guest_hash: &str,
        stage: SuggestionStage,
        on: BusinessDate,
        since: DateTime<Utc>,
    ) -> Result<Vec<DishId>, RepoError> {
        let rows = ai_suggestion::Entity::find()
            .filter(ai_suggestion::Column::GuestHash.eq(guest_hash))
            .filter(ai_suggestion::Column::BusinessDate.eq(on.date()))
            .filter(ai_suggestion::Column::Stage.eq(stage.as_str()))
            .filter(ai_suggestion::Column::CreatedAt.gte(to_ms(since)))
            .order_by_desc(ai_suggestion::Column::CreatedAt)
            .order_by_asc(ai_suggestion::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)?;
        let mut dishes = Vec::new();
        for row in rows {
            if !dishes.contains(&DishId(row.menu_item_id)) {
                dishes.push(DishId(row.menu_item_id));
            }
        }
        Ok(dishes)
    }
}
