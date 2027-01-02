mod bills;
mod kitchen;
mod menu;
mod orders;
mod printing;
mod shifts;
mod staff;
mod support;
mod tables;

use application::{Repositories, RetryKeyRepository, SuggestionRepository, Transaction};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{
    ApprovalRepository, AuditLog, BillRepository, BusinessDate, DailyCounterRepository,
    DeviceRepository, EventEnvelope, KitchenRepository, MenuRepository, OutboxRepository, Outlet,
    OutletCode, OutletId, OutletRepository, PrintRepository, RepoError, RoundRepository, Service,
    SettingsRepository, ShiftRepository, StaffRepository, TableRepository, VisitRepository,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ConnectionTrait, DatabaseConnection, DatabaseTransaction,
    QueryOrder, QuerySelect, entity::prelude::*, sea_query::ExprTrait,
};

use crate::{
    dialect::classify,
    entities::{daily_counter, outbox, outlet, to_ms},
    sql_count,
};

/// Every repository over one connection or transaction. Generic, so reads can
/// use the pool directly and commands can use a transaction.
pub(crate) struct SeaRepositories<C>(pub(crate) C);

impl<C: ConnectionTrait + Send + Sync> Repositories for SeaRepositories<C> {
    fn outlets(&self) -> &dyn OutletRepository {
        self
    }
    fn daily_counters(&self) -> &dyn DailyCounterRepository {
        self
    }
    fn outbox(&self) -> &dyn OutboxRepository {
        self
    }
    fn settings(&self) -> &dyn SettingsRepository {
        self
    }
    fn menu(&self) -> &dyn MenuRepository {
        self
    }
    fn rounds(&self) -> &dyn RoundRepository {
        self
    }
    fn bills(&self) -> &dyn BillRepository {
        self
    }
    fn shifts(&self) -> &dyn ShiftRepository {
        self
    }
    fn retry_keys(&self) -> &dyn RetryKeyRepository {
        self
    }
    fn suggestions(&self) -> &dyn SuggestionRepository {
        self
    }
    fn staff(&self) -> &dyn StaffRepository {
        self
    }
    fn devices(&self) -> &dyn DeviceRepository {
        self
    }
    fn approvals(&self) -> &dyn ApprovalRepository {
        self
    }
    fn audit(&self) -> &dyn AuditLog {
        self
    }
    fn tables(&self) -> &dyn TableRepository {
        self
    }
    fn visits(&self) -> &dyn VisitRepository {
        self
    }
    fn kitchen(&self) -> &dyn KitchenRepository {
        self
    }
    fn printing(&self) -> &dyn PrintRepository {
        self
    }
}

#[async_trait]
impl Transaction for SeaRepositories<DatabaseTransaction> {
    async fn commit(self: Box<Self>) -> Result<(), RepoError> {
        sql_count::add(1);
        self.0.commit().await.map_err(classify)
    }
}

/// Without a transaction every statement saves itself, so there is nothing
/// left to commit.
#[async_trait]
impl Transaction for SeaRepositories<DatabaseConnection> {
    async fn commit(self: Box<Self>) -> Result<(), RepoError> {
        Ok(())
    }
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> OutletRepository for SeaRepositories<C> {
    async fn find_by_code(&self, code: &OutletCode) -> Result<Option<Outlet>, RepoError> {
        outlet::Entity::find()
            .filter(outlet::Column::Code.eq(code.as_str()))
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(Outlet::try_from)
            .transpose()
    }

    async fn insert(&self, new: &Outlet) -> Result<(), RepoError> {
        outlet::Entity::insert(outlet::ActiveModel::from(new))
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn update(&self, changed: &Outlet) -> Result<Outlet, RepoError> {
        let seen = changed.version;
        let next = Outlet { version: seen + 1, ..changed.clone() };
        let mut row = outlet::ActiveModel::from(&next);
        // The menu and the service mode change on their own, without a version.
        for own in [
            outlet::Column::Id,
            outlet::Column::MenuVersion,
            outlet::Column::ServiceMode,
            outlet::Column::ExtraMinutes,
            outlet::Column::ServiceUntil,
        ] {
            row.not_set(own);
        }
        let result = outlet::Entity::update_many()
            .set(row)
            .filter(outlet::Column::Id.eq(changed.id.0))
            .filter(outlet::Column::Version.eq(seen))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 1 { Ok(next) } else { Err(RepoError::VersionConflict) }
    }

    async fn set_service(&self, id: OutletId, service: Service) -> Result<(), RepoError> {
        outlet::Entity::update_many()
            .col_expr(outlet::Column::ServiceMode, Expr::value(service.mode.as_str()))
            .col_expr(outlet::Column::ExtraMinutes, Expr::value(service.extra_minutes))
            .col_expr(outlet::Column::ServiceUntil, Expr::value(service.until.map(to_ms)))
            .filter(outlet::Column::Id.eq(id.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> DailyCounterRepository for SeaRepositories<C> {
    /// One `UPDATE ... SET last_value = last_value + 1`, then a read in the
    /// same transaction. The update holds the row until commit, so parallel
    /// orders queue for a moment instead of failing. A version check would
    /// let only one of them through on each try.
    async fn next(&self, outlet: OutletId, date: BusinessDate) -> Result<i64, RepoError> {
        let result = daily_counter::Entity::update_many()
            .col_expr(
                daily_counter::Column::LastValue,
                Expr::col(daily_counter::Column::LastValue).add(1),
            )
            .filter(daily_counter::Column::OutletId.eq(outlet.0))
            .filter(daily_counter::Column::BusinessDate.eq(date.date()))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 0 {
            return Err(RepoError::NotFound);
        }
        daily_counter::Entity::find_by_id((outlet.0, date.date()))
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(|row| row.last_value)
            .ok_or(RepoError::NotFound)
    }
}

/// Creates a trading day's counter at zero, or does nothing if it is there.
pub(crate) async fn create_counter(
    db: &impl ConnectionTrait,
    outlet: OutletId,
    date: BusinessDate,
) -> Result<(), RepoError> {
    let found = daily_counter::Entity::find_by_id((outlet.0, date.date()))
        .one(db)
        .await
        .map_err(classify)?;
    if found.is_some() {
        return Ok(());
    }
    let row = daily_counter::ActiveModel {
        outlet_id: Set(outlet.0),
        business_date: Set(date.date()),
        last_value: Set(0),
    };
    daily_counter::Entity::insert(row).exec_without_returning(db).await.map_err(classify)?;
    Ok(())
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> OutboxRepository for SeaRepositories<C> {
    async fn append(&self, event: &EventEnvelope) -> Result<(), RepoError> {
        outbox::Entity::insert(outbox::ActiveModel::from(event))
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn mark_published(&self, ids: &[Uuid], at: DateTime<Utc>) -> Result<(), RepoError> {
        outbox::Entity::update_many()
            .col_expr(outbox::Column::PublishedAt, Expr::value(to_ms(at)))
            .filter(outbox::Column::Id.is_in(ids.iter().copied()))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn unpublished_before(
        &self,
        cutoff: DateTime<Utc>,
        limit: u64,
    ) -> Result<Vec<EventEnvelope>, RepoError> {
        outbox::Entity::find()
            .filter(outbox::Column::PublishedAt.is_null())
            .filter(outbox::Column::OccurredAt.lt(to_ms(cutoff)))
            .order_by_asc(outbox::Column::OccurredAt)
            .limit(limit)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(EventEnvelope::try_from)
            .collect()
    }
}
