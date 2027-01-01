//! Stations and kitchen tickets.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{
    KitchenRepository, OutletId, RepoError, RoundId, Station, StationId, Ticket, TicketId,
    TicketLine, TicketStatus,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, Condition, ConnectionTrait, QueryOrder, entity::prelude::*,
};

use super::SeaRepositories;
use crate::{
    dialect::classify,
    entities::{
        from_ms,
        json::{self, TicketLineRow},
        kitchen_ticket, parsed, station, to_ms,
    },
};

fn ticket(row: kitchen_ticket::Model) -> Result<Ticket, RepoError> {
    let lines: Vec<TicketLineRow> = json::read("kitchen_tickets.lines", &row.lines)?;
    Ok(Ticket {
        id: TicketId(row.id),
        round: RoundId(row.round_id),
        station: row.station_id.map(StationId),
        status: parsed("kitchen_tickets.status", &row.status)?,
        lines: lines.into_iter().map(TicketLine::from).collect(),
        prep_minutes: row.prep_minutes,
        created_at: from_ms(row.created_at)?,
        started_at: row.started_at.map(from_ms).transpose()?,
        ready_at: row.ready_at.map(from_ms).transpose()?,
        dismissed_at: row.dismissed_at.map(from_ms).transpose()?,
        version: row.version,
    })
}

fn row(outlet: OutletId, t: &Ticket) -> kitchen_ticket::ActiveModel {
    let lines: Vec<TicketLineRow> = t.lines.iter().map(TicketLineRow::from).collect();
    kitchen_ticket::ActiveModel {
        id: Set(t.id.0),
        outlet_id: Set(outlet.0),
        round_id: Set(t.round.0),
        station_id: Set(t.station.map(|s| s.0)),
        status: Set(t.status.as_str().into()),
        lines: Set(json::write(&lines)),
        prep_minutes: Set(t.prep_minutes),
        created_at: Set(to_ms(t.created_at)),
        started_at: Set(t.started_at.map(to_ms)),
        ready_at: Set(t.ready_at.map(to_ms)),
        dismissed_at: Set(t.dismissed_at.map(to_ms)),
        version: Set(t.version + 1),
    }
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> KitchenRepository for SeaRepositories<C> {
    async fn stations(&self, outlet: OutletId) -> Result<Vec<Station>, RepoError> {
        let rows = station::Entity::find()
            .filter(station::Column::OutletId.eq(outlet.0))
            .filter(station::Column::ArchivedAt.is_null())
            .order_by_asc(station::Column::Name)
            .all(&self.0)
            .await
            .map_err(classify)?;
        rows.into_iter()
            .map(|row| {
                Ok(Station {
                    id: StationId(row.id),
                    name: row.name,
                    archived_at: row.archived_at.map(from_ms).transpose()?,
                    version: row.version,
                })
            })
            .collect()
    }

    async fn insert_station(&self, outlet: OutletId, new: &Station) -> Result<(), RepoError> {
        let row = station::ActiveModel {
            id: Set(new.id.0),
            outlet_id: Set(outlet.0),
            name: Set(new.name.clone()),
            archived_at: Set(new.archived_at.map(to_ms)),
            version: Set(new.version),
        };
        station::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn save_station(&self, changed: &Station) -> Result<(), RepoError> {
        let result = station::Entity::update_many()
            .col_expr(station::Column::Name, Expr::value(changed.name.as_str()))
            .col_expr(station::Column::ArchivedAt, Expr::value(changed.archived_at.map(to_ms)))
            .col_expr(station::Column::Version, Expr::value(changed.version + 1))
            .filter(station::Column::Id.eq(changed.id.0))
            .filter(station::Column::Version.eq(changed.version))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::VersionConflict) }
    }

    async fn open_tickets(
        &self,
        outlet: OutletId,
        since: DateTime<Utc>,
    ) -> Result<Vec<Ticket>, RepoError> {
        let status = kitchen_ticket::Column::Status;
        let to_cook = [TicketStatus::Waiting, TicketStatus::Cooking].map(TicketStatus::as_str);
        let to_see = Condition::all()
            .add(status.eq(TicketStatus::Cancelled.as_str()))
            .add(kitchen_ticket::Column::DismissedAt.is_null());
        kitchen_ticket::Entity::find()
            .filter(kitchen_ticket::Column::OutletId.eq(outlet.0))
            .filter(Condition::any().add(status.is_in(to_cook)).add(to_see))
            .filter(kitchen_ticket::Column::CreatedAt.gte(to_ms(since)))
            .order_by_asc(kitchen_ticket::Column::CreatedAt)
            .order_by_asc(kitchen_ticket::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(ticket)
            .collect()
    }

    async fn ticket(&self, outlet: OutletId, id: TicketId) -> Result<Option<Ticket>, RepoError> {
        kitchen_ticket::Entity::find_by_id(id.0)
            .filter(kitchen_ticket::Column::OutletId.eq(outlet.0))
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(ticket)
            .transpose()
    }

    async fn tickets_of(&self, rounds: &[RoundId]) -> Result<Vec<Ticket>, RepoError> {
        if rounds.is_empty() {
            return Ok(vec![]);
        }
        kitchen_ticket::Entity::find()
            .filter(kitchen_ticket::Column::RoundId.is_in(rounds.iter().map(|round| round.0)))
            .order_by_asc(kitchen_ticket::Column::CreatedAt)
            .order_by_asc(kitchen_ticket::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(ticket)
            .collect()
    }

    async fn put_tickets(&self, outlet: OutletId, tickets: &[Ticket]) -> Result<(), RepoError> {
        let (new, old): (Vec<_>, Vec<_>) = tickets.iter().partition(|t| t.version == 0);
        for changed in old {
            let mut row = row(outlet, changed);
            row.not_set(kitchen_ticket::Column::Id);
            row.not_set(kitchen_ticket::Column::OutletId);
            let result = kitchen_ticket::Entity::update_many()
                .set(row)
                .filter(kitchen_ticket::Column::Id.eq(changed.id.0))
                .filter(kitchen_ticket::Column::Version.eq(changed.version))
                .exec(&self.0)
                .await
                .map_err(classify)?;
            if result.rows_affected != 1 {
                return Err(RepoError::VersionConflict);
            }
        }
        if !new.is_empty() {
            kitchen_ticket::Entity::insert_many(new.into_iter().map(|t| row(outlet, t)))
                .exec_without_returning(&self.0)
                .await
                .map_err(classify)?;
        }
        Ok(())
    }
}
