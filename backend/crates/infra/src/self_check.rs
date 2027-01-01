//! Parallel transactions against a real database. Used by the contract tests
//! and by `posctl check-db`, which is how a new database or pooler is judged.

use std::{collections::BTreeSet, time::Instant};

use application::{UnitOfWork, retry};
use chrono::{TimeZone, Utc};
use domain::{
    BusinessDate, Channel, DayEndHour, DomainEvent, EventEnvelope, MoneySen, Outlet, OutletCode,
    OutletId, OutletName, RepoError,
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use uuid::Uuid;

use crate::{
    Database,
    dialect::classify,
    entities::{daily_counter, outbox, outlet},
};

#[derive(Debug)]
pub struct Report {
    pub tasks: usize,
    pub failed: Vec<String>,
    /// True when the order numbers were exactly 1 to `tasks`, none repeated.
    pub numbers_complete: bool,
    pub elapsed_ms: u128,
}

impl Report {
    pub fn passed(&self) -> bool {
        self.failed.is_empty() && self.numbers_complete
    }
}

/// Runs `tasks` order-like transactions at once: take a number, write an
/// event, commit. Removes its own rows afterwards.
pub async fn parallel_transactions(db: &Database, tasks: usize) -> Result<Report, RepoError> {
    let marker = Uuid::now_v7();
    let now = Utc::now();
    let outlet = Outlet {
        id: OutletId(marker),
        code: OutletCode::new(&format!("check-{}", &marker.simple().to_string()[16..]))
            .map_err(|e| RepoError::Other(e.to_string()))?,
        name: OutletName::new("Database check").map_err(|e| RepoError::Other(e.to_string()))?,
        timezone: chrono_tz::Asia::Kuala_Lumpur,
        day_end: DayEndHour::new(0).map_err(|e| RepoError::Other(e.to_string()))?,
        service: domain::Service::NORMAL,
        menu_version: 0,
        created_at: Utc.timestamp_millis_opt(now.timestamp_millis()).single().unwrap_or(now),
        version: 1,
    };
    let date = outlet.business_date(now);
    let session = db.session().await?;
    session.outlets().insert(&outlet).await?;
    session.commit().await?;

    let started = Instant::now();
    let mut running = tokio::task::JoinSet::new();
    for _ in 0..tasks {
        let (db, id) = (db.clone(), outlet.id);
        running.spawn(async move { one_order(&db, id, date, marker).await });
    }
    let mut numbers = BTreeSet::new();
    let mut failed = Vec::new();
    while let Some(done) = running.join_next().await {
        match done {
            Ok(Ok(number)) => {
                numbers.insert(number);
            }
            Ok(Err(error)) => failed.push(error.to_string()),
            Err(error) => failed.push(error.to_string()),
        }
    }
    let elapsed_ms = started.elapsed().as_millis();
    clean_up(db, outlet.id, marker).await?;

    let wanted = i64::try_from(tasks).unwrap_or(i64::MAX);
    Ok(Report { tasks, failed, numbers_complete: numbers == (1..=wanted).collect(), elapsed_ms })
}

async fn one_order(
    db: &Database,
    outlet: OutletId,
    date: BusinessDate,
    marker: Uuid,
) -> Result<i64, RepoError> {
    retry::on_busy(|| async {
        db.prepare_daily_counter(outlet, date).await?;
        let tx = db.begin().await?;
        let number = tx.daily_counters().next(outlet, date).await?;
        tx.outbox()
            .append(&EventEnvelope {
                id: Uuid::now_v7(),
                channel: Channel::Probe,
                event: DomainEvent::ProbeSent,
                entity_id: marker,
                entity_version: 1,
                occurred_at: Utc::now(),
            })
            .await?;
        tx.commit().await?;
        Ok(number)
    })
    .await
}

async fn clean_up(db: &Database, outlet: OutletId, marker: Uuid) -> Result<(), RepoError> {
    let tx = db.dialect.begin(&db.connection).await.map_err(classify)?;
    outbox::Entity::delete_many()
        .filter(outbox::Column::EntityId.eq(marker))
        .exec(&tx)
        .await
        .map_err(classify)?;
    daily_counter::Entity::delete_many()
        .filter(daily_counter::Column::OutletId.eq(outlet.0))
        .exec(&tx)
        .await
        .map_err(classify)?;
    outlet::Entity::delete_many()
        .filter(outlet::Column::Id.eq(outlet.0))
        .exec(&tx)
        .await
        .map_err(classify)?;
    tx.commit().await.map_err(classify)
}

/// Kept next to the check so the largest amount we promise to store is
/// stated once: about RM 90 trillion.
pub const LARGEST_TESTED_AMOUNT: MoneySen = MoneySen::new(9_007_199_254_740_993);
