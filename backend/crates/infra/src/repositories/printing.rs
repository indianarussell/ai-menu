//! Print programs, printers, routes and print jobs.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{
    AgentId, JobId, JobStatus, OutletId, PrintAgent, PrintJob, PrintRepository, Printer, PrinterId,
    Purpose, RepoError, RoundId, Routes, SlipKind, StationId, TicketId,
};
use sea_orm::{
    ActiveValue::Set, Condition, ConnectionTrait, QueryOrder, QuerySelect, entity::prelude::*,
    sea_query::ExprTrait,
};

use super::SeaRepositories;
use crate::{
    dialect::classify,
    entities::{from_ms, parsed, print_agent, print_job, print_route, printer, to_ms},
};

fn agent(row: print_agent::Model) -> Result<PrintAgent, RepoError> {
    Ok(PrintAgent {
        id: AgentId(row.id),
        name: row.name,
        token_hash: row.token_hash,
        program: row.program,
        ticket_format: row.ticket_format,
        last_seen_at: from_ms(row.last_seen_at)?,
        revoked_at: row.revoked_at.map(from_ms).transpose()?,
        created_at: from_ms(row.created_at)?,
    })
}

fn job(row: print_job::Model) -> Result<PrintJob, RepoError> {
    Ok(PrintJob {
        id: JobId(row.id),
        printer: PrinterId(row.printer_id),
        kind: parsed("print_jobs.kind", &row.kind)?,
        round: RoundId(row.round_id),
        ticket: TicketId(row.ticket_id),
        station: row.station_id.map(StationId),
        label: row.label,
        body: row.body,
        is_copy: row.is_copy,
        is_duplicate: row.is_duplicate,
        is_backup: row.is_backup,
        status: parsed("print_jobs.status", &row.status)?,
        trouble: row.trouble.as_deref().map(|t| parsed("print_jobs.trouble", t)).transpose()?,
        claimed_until: row.claimed_until.map(from_ms).transpose()?,
        handled_at: row.handled_at.map(from_ms).transpose()?,
        created_at: from_ms(row.created_at)?,
        version: row.version,
    })
}

fn row(outlet: OutletId, j: &PrintJob) -> print_job::ActiveModel {
    print_job::ActiveModel {
        id: Set(j.id.0),
        outlet_id: Set(outlet.0),
        printer_id: Set(j.printer.0),
        kind: Set(j.kind.as_str().into()),
        round_id: Set(j.round.0),
        ticket_id: Set(j.ticket.0),
        station_id: Set(j.station.map(|s| s.0)),
        label: Set(j.label.clone()),
        body: Set(j.body.clone()),
        is_copy: Set(j.is_copy),
        is_duplicate: Set(j.is_duplicate),
        is_backup: Set(j.is_backup),
        status: Set(j.status.as_str().into()),
        trouble: Set(j.trouble.map(|t| t.as_str().into())),
        claimed_until: Set(j.claimed_until.map(to_ms)),
        handled_at: Set(j.handled_at.map(to_ms)),
        created_at: Set(to_ms(j.created_at)),
        version: Set(j.version),
    }
}

/// Queued, or held by a program that gave up without a word.
fn is_waiting(now: DateTime<Utc>) -> Condition {
    let status = print_job::Column::Status;
    let gave_up = Condition::all()
        .add(status.eq(JobStatus::Claimed.as_str()))
        .add(print_job::Column::ClaimedUntil.lt(to_ms(now)));
    Condition::any().add(status.eq(JobStatus::Queued.as_str())).add(gave_up)
}

fn next_version() -> Expr {
    Expr::col(print_job::Column::Version).add(1)
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> PrintRepository for SeaRepositories<C> {
    async fn agents(&self, outlet: OutletId) -> Result<Vec<PrintAgent>, RepoError> {
        print_agent::Entity::find()
            .filter(print_agent::Column::OutletId.eq(outlet.0))
            .filter(print_agent::Column::RevokedAt.is_null())
            .order_by_asc(print_agent::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(agent)
            .collect()
    }

    async fn agent_by_token(
        &self,
        outlet: OutletId,
        token_hash: &str,
    ) -> Result<Option<PrintAgent>, RepoError> {
        print_agent::Entity::find()
            .filter(print_agent::Column::TokenHash.eq(token_hash))
            .filter(print_agent::Column::OutletId.eq(outlet.0))
            .filter(print_agent::Column::RevokedAt.is_null())
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(agent)
            .transpose()
    }

    async fn insert_agent(&self, outlet: OutletId, new: &PrintAgent) -> Result<(), RepoError> {
        let row = print_agent::ActiveModel {
            id: Set(new.id.0),
            outlet_id: Set(outlet.0),
            name: Set(new.name.clone()),
            token_hash: Set(new.token_hash.clone()),
            program: Set(new.program.clone()),
            ticket_format: Set(new.ticket_format),
            last_seen_at: Set(to_ms(new.last_seen_at)),
            revoked_at: Set(new.revoked_at.map(to_ms)),
            created_at: Set(to_ms(new.created_at)),
        };
        print_agent::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn save_report(
        &self,
        agent: AgentId,
        program: &str,
        ticket_format: i32,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError> {
        let row = print_agent::ActiveModel {
            program: Set(program.into()),
            ticket_format: Set(ticket_format),
            last_seen_at: Set(to_ms(at)),
            ..Default::default()
        };
        print_agent::Entity::update_many()
            .set(row)
            .filter(print_agent::Column::Id.eq(agent.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn revoke_agent(
        &self,
        outlet: OutletId,
        id: AgentId,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError> {
        let row =
            print_agent::ActiveModel { revoked_at: Set(Some(to_ms(at))), ..Default::default() };
        let result = print_agent::Entity::update_many()
            .set(row)
            .filter(print_agent::Column::Id.eq(id.0))
            .filter(print_agent::Column::OutletId.eq(outlet.0))
            .filter(print_agent::Column::RevokedAt.is_null())
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected != 1 {
            return Err(RepoError::NotFound);
        }
        for printer in self.printers(outlet).await?.iter().filter(|p| p.agent == id) {
            self.remove_printer(printer.id, at).await?;
        }
        Ok(())
    }

    async fn printers(&self, outlet: OutletId) -> Result<Vec<Printer>, RepoError> {
        let rows = printer::Entity::find()
            .filter(printer::Column::OutletId.eq(outlet.0))
            .filter(printer::Column::RemovedAt.is_null())
            .order_by_asc(printer::Column::Name)
            .order_by_asc(printer::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)?;
        rows.into_iter()
            .map(|row| {
                Ok(Printer {
                    id: PrinterId(row.id),
                    agent: AgentId(row.print_agent_id),
                    name: row.name,
                    paper_dots: row.paper_dots,
                    status: parsed("printers.status", &row.status)?,
                    removed_at: row.removed_at.map(from_ms).transpose()?,
                })
            })
            .collect()
    }

    async fn insert_printer(&self, outlet: OutletId, new: &Printer) -> Result<(), RepoError> {
        let row = printer::ActiveModel {
            id: Set(new.id.0),
            outlet_id: Set(outlet.0),
            print_agent_id: Set(new.agent.0),
            name: Set(new.name.clone()),
            paper_dots: Set(new.paper_dots),
            status: Set(new.status.as_str().into()),
            removed_at: Set(new.removed_at.map(to_ms)),
        };
        printer::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn save_printer(&self, changed: &Printer) -> Result<(), RepoError> {
        let row = printer::ActiveModel {
            name: Set(changed.name.clone()),
            paper_dots: Set(changed.paper_dots),
            status: Set(changed.status.as_str().into()),
            ..Default::default()
        };
        printer::Entity::update_many()
            .set(row)
            .filter(printer::Column::Id.eq(changed.id.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn remove_printer(&self, id: PrinterId, at: DateTime<Utc>) -> Result<(), RepoError> {
        let row = printer::ActiveModel { removed_at: Set(Some(to_ms(at))), ..Default::default() };
        let result = printer::Entity::update_many()
            .set(row)
            .filter(printer::Column::Id.eq(id.0))
            .filter(printer::Column::RemovedAt.is_null())
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected != 1 {
            return Err(RepoError::NotFound);
        }
        print_route::Entity::delete_many()
            .filter(print_route::Column::PrinterId.eq(id.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        let waiting = [JobStatus::Queued, JobStatus::Claimed].map(JobStatus::as_str);
        print_job::Entity::update_many()
            .col_expr(print_job::Column::Status, Expr::value(JobStatus::Failed.as_str()))
            .col_expr(print_job::Column::Version, next_version())
            .filter(print_job::Column::PrinterId.eq(id.0))
            .filter(print_job::Column::Status.is_in(waiting))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn routes(&self, outlet: OutletId) -> Result<Routes, RepoError> {
        let rows = print_route::Entity::find()
            .filter(print_route::Column::OutletId.eq(outlet.0))
            .all(&self.0)
            .await
            .map_err(classify)?;
        let routes: Result<Vec<_>, RepoError> = rows
            .into_iter()
            .map(|row| {
                Ok((parsed("print_routes.purpose", &row.purpose)?, PrinterId(row.printer_id)))
            })
            .collect();
        Ok(Routes(routes?))
    }

    async fn set_route(
        &self,
        outlet: OutletId,
        purpose: Purpose,
        printer: Option<PrinterId>,
    ) -> Result<(), RepoError> {
        print_route::Entity::delete_many()
            .filter(print_route::Column::OutletId.eq(outlet.0))
            .filter(print_route::Column::Purpose.eq(purpose.to_string()))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if let Some(printer) = printer {
            let row = print_route::ActiveModel {
                outlet_id: Set(outlet.0),
                purpose: Set(purpose.to_string()),
                printer_id: Set(printer.0),
            };
            print_route::Entity::insert(row)
                .exec_without_returning(&self.0)
                .await
                .map_err(classify)?;
        }
        Ok(())
    }

    async fn insert_jobs(&self, outlet: OutletId, new: &[PrintJob]) -> Result<(), RepoError> {
        if new.is_empty() {
            return Ok(());
        }
        print_job::Entity::insert_many(new.iter().map(|job| row(outlet, job)))
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn job(&self, outlet: OutletId, id: JobId) -> Result<Option<PrintJob>, RepoError> {
        print_job::Entity::find_by_id(id.0)
            .filter(print_job::Column::OutletId.eq(outlet.0))
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(job)
            .transpose()
    }

    async fn waiting_jobs(
        &self,
        printers: &[PrinterId],
        since: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<Vec<PrintJob>, RepoError> {
        print_job::Entity::find()
            .filter(print_job::Column::PrinterId.is_in(printers.iter().map(|p| p.0)))
            .filter(print_job::Column::CreatedAt.gte(to_ms(since)))
            .filter(is_waiting(now))
            .order_by_asc(print_job::Column::CreatedAt)
            .order_by_asc(print_job::Column::Id)
            .limit(50)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(job)
            .collect()
    }

    async fn unhandled_jobs(
        &self,
        outlet: OutletId,
        since: DateTime<Utc>,
    ) -> Result<Vec<PrintJob>, RepoError> {
        let open = [
            JobStatus::Queued,
            JobStatus::Claimed,
            JobStatus::Failed,
            JobStatus::NeedsCheck,
            JobStatus::Expired,
        ];
        print_job::Entity::find()
            .filter(print_job::Column::OutletId.eq(outlet.0))
            .filter(print_job::Column::Status.is_in(open.map(JobStatus::as_str)))
            .filter(print_job::Column::CreatedAt.gte(to_ms(since)))
            .filter(print_job::Column::HandledAt.is_null())
            .order_by_asc(print_job::Column::CreatedAt)
            .order_by_asc(print_job::Column::Id)
            .limit(200)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(job)
            .collect()
    }

    async fn claim_job(
        &self,
        id: JobId,
        seen: i32,
        now: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<(), RepoError> {
        let result = print_job::Entity::update_many()
            .col_expr(print_job::Column::Status, Expr::value(JobStatus::Claimed.as_str()))
            .col_expr(print_job::Column::ClaimedUntil, Expr::value(to_ms(until)))
            .col_expr(print_job::Column::Version, Expr::value(seen + 1))
            .filter(print_job::Column::Id.eq(id.0))
            .filter(print_job::Column::Version.eq(seen))
            .filter(is_waiting(now))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::VersionConflict) }
    }

    async fn save_job(&self, changed: &PrintJob) -> Result<(), RepoError> {
        let row = print_job::ActiveModel {
            status: Set(changed.status.as_str().into()),
            trouble: Set(changed.trouble.map(|t| t.as_str().into())),
            claimed_until: Set(changed.claimed_until.map(to_ms)),
            handled_at: Set(changed.handled_at.map(to_ms)),
            version: Set(changed.version + 1),
            ..Default::default()
        };
        let result = print_job::Entity::update_many()
            .set(row)
            .filter(print_job::Column::Id.eq(changed.id.0))
            .filter(print_job::Column::Version.eq(changed.version))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::VersionConflict) }
    }

    async fn cancel_unprinted(
        &self,
        ticket: TicketId,
        at: DateTime<Utc>,
    ) -> Result<bool, RepoError> {
        let not_on_paper =
            [JobStatus::Queued, JobStatus::Failed, JobStatus::Expired].map(JobStatus::as_str);
        let result = print_job::Entity::update_many()
            .col_expr(print_job::Column::Status, Expr::value(JobStatus::Cancelled.as_str()))
            .col_expr(print_job::Column::HandledAt, Expr::value(to_ms(at)))
            .col_expr(print_job::Column::Version, next_version())
            .filter(print_job::Column::TicketId.eq(ticket.0))
            .filter(print_job::Column::Kind.eq(SlipKind::Order.as_str()))
            .filter(print_job::Column::Status.is_in(not_on_paper))
            .filter(print_job::Column::HandledAt.is_null())
            .filter(print_job::Column::IsCopy.eq(false))
            .filter(print_job::Column::IsDuplicate.eq(false))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(result.rows_affected > 0)
    }

    async fn expire_jobs(
        &self,
        printers: &[PrinterId],
        before: DateTime<Utc>,
    ) -> Result<u64, RepoError> {
        let result = print_job::Entity::update_many()
            .col_expr(print_job::Column::Status, Expr::value(JobStatus::Expired.as_str()))
            .col_expr(print_job::Column::Version, next_version())
            .filter(print_job::Column::PrinterId.is_in(printers.iter().map(|p| p.0)))
            .filter(print_job::Column::Status.eq(JobStatus::Queued.as_str()))
            .filter(print_job::Column::CreatedAt.lt(to_ms(before)))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(result.rows_affected)
    }
}
