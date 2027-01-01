//! Zones, tables, visits with their phones and basket, and service requests.

use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{
    BasketLine, BusinessDate, DiningTable, DishId, Guest, GuestId, OutletId, RepoError, RequestId,
    RequestKind, ServiceRequest, SessionId, SessionStatus, StaffId, TableId, TableRepository,
    TableState, Visit, VisitRepository, Zone, ZoneId,
};
use sea_orm::{
    ActiveValue::Set, ConnectionTrait, QueryOrder, Select, entity::prelude::*, sea_query::ExprTrait,
};

use super::SeaRepositories;
use crate::{
    dialect::classify,
    entities::{
        basket_line, corrupt, dining_table, from_ms, guest,
        json::{self, WantedRow},
        parsed, service_request, session_table, table_session, to_ms, zone,
    },
};

/// Version-checked updates change one row or none.
fn one_row(result: &sea_orm::UpdateResult) -> Result<(), RepoError> {
    if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::VersionConflict) }
}

fn dining(row: dining_table::Model) -> Result<DiningTable, RepoError> {
    Ok(DiningTable {
        id: TableId(row.id),
        zone: ZoneId(row.zone_id),
        label: row.label,
        qr_key: row.qr_key,
        state: parsed("dining_tables.base_status", &row.base_status)?,
        archived_at: row.archived_at.map(from_ms).transpose()?,
        version: row.version,
    })
}

fn visitor(row: guest::Model) -> Guest {
    Guest {
        id: GuestId(row.id),
        session: SessionId(row.session_id),
        token_hash: row.token_hash,
        number: row.guest_number,
        nickname: row.nickname,
    }
}

fn wish(row: service_request::Model) -> Result<ServiceRequest, RepoError> {
    Ok(ServiceRequest {
        id: RequestId(row.id),
        session: SessionId(row.session_id),
        kind: parsed("service_requests.kind", &row.kind)?,
        asked_at: from_ms(row.asked_at)?,
        acknowledged_by: row.acknowledged_by.map(StaffId),
        acknowledged_at: row.acknowledged_at.map(from_ms).transpose()?,
    })
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> TableRepository for SeaRepositories<C> {
    async fn zones(&self, outlet: OutletId) -> Result<Vec<Zone>, RepoError> {
        let rows = zone::Entity::find()
            .filter(zone::Column::OutletId.eq(outlet.0))
            .filter(zone::Column::ArchivedAt.is_null())
            .order_by_asc(zone::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)?;
        rows.into_iter()
            .map(|row| {
                Ok(Zone {
                    id: ZoneId(row.id),
                    name: row.name,
                    archived_at: row.archived_at.map(from_ms).transpose()?,
                    version: row.version,
                })
            })
            .collect()
    }

    async fn insert_zone(&self, outlet: OutletId, new: &Zone) -> Result<(), RepoError> {
        let row = zone::ActiveModel {
            id: Set(new.id.0),
            outlet_id: Set(outlet.0),
            name: Set(new.name.clone()),
            archived_at: Set(new.archived_at.map(to_ms)),
            version: Set(new.version),
        };
        zone::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn save_zone(&self, changed: &Zone) -> Result<(), RepoError> {
        let result = zone::Entity::update_many()
            .col_expr(zone::Column::Name, Expr::value(changed.name.as_str()))
            .col_expr(zone::Column::ArchivedAt, Expr::value(changed.archived_at.map(to_ms)))
            .col_expr(zone::Column::Version, Expr::value(changed.version + 1))
            .filter(zone::Column::Id.eq(changed.id.0))
            .filter(zone::Column::Version.eq(changed.version))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        one_row(&result)
    }

    async fn tables(&self, outlet: OutletId) -> Result<Vec<DiningTable>, RepoError> {
        dining_table::Entity::find()
            .filter(dining_table::Column::OutletId.eq(outlet.0))
            .filter(dining_table::Column::ArchivedAt.is_null())
            .order_by_asc(dining_table::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(dining)
            .collect()
    }

    async fn table_by_key(
        &self,
        outlet: OutletId,
        qr_key: &str,
    ) -> Result<Option<DiningTable>, RepoError> {
        dining_table::Entity::find()
            .filter(dining_table::Column::QrKey.eq(qr_key))
            .filter(dining_table::Column::OutletId.eq(outlet.0))
            .filter(dining_table::Column::ArchivedAt.is_null())
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(dining)
            .transpose()
    }

    async fn insert_table(&self, outlet: OutletId, new: &DiningTable) -> Result<(), RepoError> {
        let row = dining_table::ActiveModel {
            id: Set(new.id.0),
            outlet_id: Set(outlet.0),
            zone_id: Set(new.zone.0),
            label: Set(new.label.clone()),
            qr_key: Set(new.qr_key.clone()),
            base_status: Set(new.state.as_str().into()),
            archived_at: Set(new.archived_at.map(to_ms)),
            version: Set(new.version),
        };
        dining_table::Entity::insert(row)
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn save_table(&self, changed: &DiningTable) -> Result<(), RepoError> {
        let row = dining_table::ActiveModel {
            zone_id: Set(changed.zone.0),
            label: Set(changed.label.clone()),
            qr_key: Set(changed.qr_key.clone()),
            archived_at: Set(changed.archived_at.map(to_ms)),
            version: Set(changed.version + 1),
            ..Default::default()
        };
        let result = dining_table::Entity::update_many()
            .set(row)
            .filter(dining_table::Column::Id.eq(changed.id.0))
            .filter(dining_table::Column::Version.eq(changed.version))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        one_row(&result)
    }

    async fn set_state(&self, tables: &[TableId], state: TableState) -> Result<(), RepoError> {
        if tables.is_empty() {
            return Ok(());
        }
        dining_table::Entity::update_many()
            .col_expr(dining_table::Column::BaseStatus, Expr::value(state.as_str()))
            .filter(dining_table::Column::Id.is_in(tables.iter().map(|table| table.0)))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }
}

const ACTIVE: [&str; 2] = [SessionStatus::Open.as_str(), SessionStatus::BillRequested.as_str()];

impl<C: ConnectionTrait + Send + Sync> SeaRepositories<C> {
    async fn load_visits(
        &self,
        query: Select<table_session::Entity>,
    ) -> Result<Vec<Visit>, RepoError> {
        let rows = query
            .order_by_asc(table_session::Column::OpenedAt)
            .order_by_asc(table_session::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)?;
        if rows.is_empty() {
            return Ok(vec![]);
        }
        let mut tables: HashMap<Uuid, Vec<TableId>> = HashMap::new();
        for row in self.open_tables(rows.iter().map(|row| row.id)).await? {
            tables.entry(row.session_id).or_default().push(TableId(row.table_id));
        }
        rows.into_iter()
            .map(|row| {
                Ok(Visit {
                    id: SessionId(row.id),
                    label: row.label,
                    status: parsed("table_sessions.status", &row.status)?,
                    tables: tables.remove(&row.id).unwrap_or_default(),
                    merged_into: row.merged_into_id.map(SessionId),
                    business_date: BusinessDate::from_date(row.business_date),
                    opened_at: from_ms(row.opened_at)?,
                    closed_at: row.closed_at.map(from_ms).transpose()?,
                    version: row.version,
                })
            })
            .collect()
    }

    async fn open_tables(
        &self,
        sessions: impl Iterator<Item = Uuid> + Send,
    ) -> Result<Vec<session_table::Model>, RepoError> {
        session_table::Entity::find()
            .filter(session_table::Column::SessionId.is_in(sessions))
            .filter(session_table::Column::OpenTableKey.is_not_null())
            .order_by_asc(session_table::Column::JoinedAt)
            .order_by_asc(session_table::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)
    }

    async fn take_tables(
        &self,
        session: SessionId,
        tables: impl Iterator<Item = TableId> + Send,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError> {
        for table in tables {
            let row = session_table::ActiveModel {
                id: Set(Uuid::now_v7()),
                session_id: Set(session.0),
                table_id: Set(table.0),
                open_table_key: Set(Some(table.0)),
                joined_at: Set(to_ms(at)),
                left_at: Set(None),
            };
            session_table::Entity::insert(row)
                .exec_without_returning(&self.0)
                .await
                .map_err(classify)?;
        }
        Ok(())
    }
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> VisitRepository for SeaRepositories<C> {
    async fn insert(&self, outlet: OutletId, visit: &Visit) -> Result<(), RepoError> {
        let row = table_session::ActiveModel {
            id: Set(visit.id.0),
            outlet_id: Set(outlet.0),
            label: Set(visit.label.clone()),
            status: Set(visit.status.as_str().into()),
            merged_into_id: Set(None),
            business_date: Set(visit.business_date.date()),
            opened_at: Set(to_ms(visit.opened_at)),
            closed_at: Set(None),
            version: Set(visit.version),
        };
        table_session::Entity::insert(row)
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        self.take_tables(visit.id, visit.tables.iter().copied(), visit.opened_at).await
    }

    async fn lock(&self, id: SessionId) -> Result<bool, RepoError> {
        // Changing the row holds it until the transaction ends.
        let result = table_session::Entity::update_many()
            .col_expr(
                table_session::Column::Version,
                Expr::col(table_session::Column::Version).add(1),
            )
            .filter(table_session::Column::Id.eq(id.0))
            .filter(table_session::Column::Status.is_in(ACTIVE))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(result.rows_affected == 1)
    }

    async fn find(&self, outlet: OutletId, id: SessionId) -> Result<Option<Visit>, RepoError> {
        let query = table_session::Entity::find_by_id(id.0)
            .filter(table_session::Column::OutletId.eq(outlet.0));
        Ok(self.load_visits(query).await?.pop())
    }

    async fn at_table(&self, table: TableId) -> Result<Option<SessionId>, RepoError> {
        let row = session_table::Entity::find()
            .filter(session_table::Column::OpenTableKey.eq(table.0))
            .one(&self.0)
            .await
            .map_err(classify)?;
        Ok(row.map(|row| SessionId(row.session_id)))
    }

    async fn active(&self, outlet: OutletId) -> Result<Vec<Visit>, RepoError> {
        let query = table_session::Entity::find()
            .filter(table_session::Column::OutletId.eq(outlet.0))
            .filter(table_session::Column::Status.is_in(ACTIVE));
        self.load_visits(query).await
    }

    async fn save(&self, visit: &Visit, now: DateTime<Utc>) -> Result<(), RepoError> {
        let row = table_session::ActiveModel {
            label: Set(visit.label.clone()),
            status: Set(visit.status.as_str().into()),
            merged_into_id: Set(visit.merged_into.map(|id| id.0)),
            closed_at: Set(visit.closed_at.map(to_ms)),
            ..Default::default()
        };
        table_session::Entity::update_many()
            .set(row)
            .filter(table_session::Column::Id.eq(visit.id.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;

        let held = self.open_tables(std::iter::once(visit.id.0)).await?;
        let (kept, left): (Vec<_>, Vec<_>) =
            held.into_iter().partition(|row| visit.tables.contains(&TableId(row.table_id)));
        if !left.is_empty() {
            session_table::Entity::update_many()
                .col_expr(session_table::Column::OpenTableKey, Expr::value(None::<Uuid>))
                .col_expr(session_table::Column::LeftAt, Expr::value(to_ms(now)))
                .filter(session_table::Column::Id.is_in(left.iter().map(|row| row.id)))
                .exec(&self.0)
                .await
                .map_err(classify)?;
        }
        let new = visit
            .tables
            .iter()
            .filter(|table| !kept.iter().any(|row| row.table_id == table.0))
            .copied()
            .collect::<Vec<_>>();
        self.take_tables(visit.id, new.into_iter(), now).await
    }

    async fn add_guest(&self, new: &Guest) -> Result<(), RepoError> {
        let row = guest::ActiveModel {
            id: Set(new.id.0),
            session_id: Set(new.session.0),
            token_hash: Set(new.token_hash.clone()),
            guest_number: Set(new.number),
            nickname: Set(new.nickname.clone()),
        };
        guest::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn guest_by_token(&self, token_hash: &str) -> Result<Option<Guest>, RepoError> {
        let row = guest::Entity::find()
            .filter(guest::Column::TokenHash.eq(token_hash))
            .one(&self.0)
            .await
            .map_err(classify)?;
        Ok(row.map(visitor))
    }

    async fn guests(&self, sessions: &[SessionId]) -> Result<Vec<Guest>, RepoError> {
        let rows = guest::Entity::find()
            .filter(guest::Column::SessionId.is_in(sessions.iter().map(|session| session.0)))
            .order_by_asc(guest::Column::GuestNumber)
            .all(&self.0)
            .await
            .map_err(classify)?;
        Ok(rows.into_iter().map(visitor).collect())
    }

    async fn save_guest(&self, changed: &Guest) -> Result<(), RepoError> {
        guest::Entity::update_many()
            .col_expr(guest::Column::SessionId, Expr::value(changed.session.0))
            .col_expr(guest::Column::GuestNumber, Expr::value(changed.number))
            .col_expr(guest::Column::Nickname, Expr::value(changed.nickname.as_str()))
            .filter(guest::Column::Id.eq(changed.id.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn basket(&self, session: SessionId) -> Result<Vec<BasketLine>, RepoError> {
        let rows = basket_line::Entity::find()
            .filter(basket_line::Column::SessionId.eq(session.0))
            .order_by_asc(basket_line::Column::AddedAt)
            .order_by_asc(basket_line::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)?;
        rows.into_iter()
            .map(|row| {
                Ok(BasketLine {
                    id: row.id,
                    guest: GuestId(row.guest_id),
                    dish: DishId(row.menu_item_id),
                    quantity: u32::try_from(row.quantity)
                        .map_err(|_| corrupt("basket_lines.quantity", row.quantity))?,
                    wanted: json::read_or_default::<WantedRow>(
                        "basket_lines.wanted",
                        row.wanted.as_deref(),
                    )?
                    .into(),
                    note: row.note,
                    from_ai: row.from_ai,
                    added_at: from_ms(row.added_at)?,
                })
            })
            .collect()
    }

    async fn add_line(&self, session: SessionId, line: &BasketLine) -> Result<(), RepoError> {
        let row = basket_line::ActiveModel {
            id: Set(line.id),
            session_id: Set(session.0),
            guest_id: Set(line.guest.0),
            menu_item_id: Set(line.dish.0),
            quantity: Set(i32::try_from(line.quantity).unwrap_or(i32::MAX)),
            note: Set(line.note.clone()),
            from_ai: Set(line.from_ai),
            added_at: Set(to_ms(line.added_at)),
            wanted: Set(Some(json::write(&WantedRow::from(&line.wanted)))),
        };
        basket_line::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn save_line(&self, line: &BasketLine) -> Result<(), RepoError> {
        let quantity = i32::try_from(line.quantity).unwrap_or(i32::MAX);
        basket_line::Entity::update_many()
            .col_expr(basket_line::Column::Quantity, Expr::value(quantity))
            .col_expr(basket_line::Column::Note, Expr::value(line.note.as_str()))
            .col_expr(
                basket_line::Column::Wanted,
                Expr::value(json::write(&WantedRow::from(&line.wanted))),
            )
            .col_expr(basket_line::Column::FromAi, Expr::value(line.from_ai))
            .filter(basket_line::Column::Id.eq(line.id))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn remove_lines(&self, ids: &[Uuid]) -> Result<(), RepoError> {
        if ids.is_empty() {
            return Ok(());
        }
        basket_line::Entity::delete_many()
            .filter(basket_line::Column::Id.is_in(ids.iter().copied()))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn latest_request(
        &self,
        session: SessionId,
        kind: RequestKind,
    ) -> Result<Option<ServiceRequest>, RepoError> {
        service_request::Entity::find()
            .filter(service_request::Column::SessionId.eq(session.0))
            .filter(service_request::Column::Kind.eq(kind.as_str()))
            .order_by_desc(service_request::Column::AskedAt)
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(wish)
            .transpose()
    }

    async fn add_request(&self, outlet: OutletId, new: &ServiceRequest) -> Result<(), RepoError> {
        let row = service_request::ActiveModel {
            id: Set(new.id.0),
            outlet_id: Set(outlet.0),
            session_id: Set(new.session.0),
            kind: Set(new.kind.as_str().into()),
            asked_at: Set(to_ms(new.asked_at)),
            acknowledged_by: Set(new.acknowledged_by.map(|id| id.0)),
            acknowledged_at: Set(new.acknowledged_at.map(to_ms)),
        };
        service_request::Entity::insert(row)
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn ring_again(&self, request: &ServiceRequest) -> Result<(), RepoError> {
        service_request::Entity::update_many()
            .col_expr(service_request::Column::AskedAt, Expr::value(to_ms(request.asked_at)))
            .filter(service_request::Column::Id.eq(request.id.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn waiting_requests(&self, outlet: OutletId) -> Result<Vec<ServiceRequest>, RepoError> {
        service_request::Entity::find()
            .filter(service_request::Column::OutletId.eq(outlet.0))
            .filter(service_request::Column::AcknowledgedAt.is_null())
            .order_by_asc(service_request::Column::AskedAt)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(wish)
            .collect()
    }

    async fn requests_since(
        &self,
        session: SessionId,
        since: DateTime<Utc>,
    ) -> Result<Vec<ServiceRequest>, RepoError> {
        service_request::Entity::find()
            .filter(service_request::Column::SessionId.eq(session.0))
            .filter(service_request::Column::AskedAt.gte(to_ms(since)))
            .order_by_asc(service_request::Column::AskedAt)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(wish)
            .collect()
    }

    async fn acknowledge(
        &self,
        outlet: OutletId,
        id: RequestId,
        by: StaffId,
        at: DateTime<Utc>,
    ) -> Result<SessionId, RepoError> {
        let result = service_request::Entity::update_many()
            .col_expr(service_request::Column::AcknowledgedBy, Expr::value(by.0))
            .col_expr(service_request::Column::AcknowledgedAt, Expr::value(to_ms(at)))
            .filter(service_request::Column::Id.eq(id.0))
            .filter(service_request::Column::OutletId.eq(outlet.0))
            .filter(service_request::Column::AcknowledgedAt.is_null())
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 0 {
            return Err(RepoError::NotFound);
        }
        service_request::Entity::find_by_id(id.0)
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(|row| SessionId(row.session_id))
            .ok_or(RepoError::NotFound)
    }

    async fn acknowledge_all(
        &self,
        session: SessionId,
        by: StaffId,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError> {
        service_request::Entity::update_many()
            .col_expr(service_request::Column::AcknowledgedBy, Expr::value(by.0))
            .col_expr(service_request::Column::AcknowledgedAt, Expr::value(to_ms(at)))
            .filter(service_request::Column::SessionId.eq(session.0))
            .filter(service_request::Column::AcknowledgedAt.is_null())
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn hand_over(&self, from: SessionId, to: SessionId) -> Result<(), RepoError> {
        basket_line::Entity::update_many()
            .col_expr(basket_line::Column::SessionId, Expr::value(to.0))
            .filter(basket_line::Column::SessionId.eq(from.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        service_request::Entity::update_many()
            .col_expr(service_request::Column::SessionId, Expr::value(to.0))
            .filter(service_request::Column::SessionId.eq(from.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }
}
