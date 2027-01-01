use std::collections::HashMap;

use async_trait::async_trait;
use domain::{
    BusinessDate, DishId, GuestId, LineId, MoneySen, OrderLine, OrderRound, OutletId, Payment,
    PaymentRepository, RepoError, RoundEdit, RoundId, RoundRepository, RoundStatus, SessionId,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, Condition, ConnectionTrait, QueryOrder, Select,
    entity::prelude::*, sea_query::ExprTrait,
};

use super::SeaRepositories;
use crate::{
    dialect::classify,
    entities::{
        corrupt, from_ms,
        json::{self, LineChoiceRow},
        order_line_item, order_round, parsed, payment, to_ms,
    },
};

fn row(outlet: OutletId, round: &OrderRound) -> order_round::ActiveModel {
    order_round::ActiveModel {
        id: Set(round.id.0),
        outlet_id: Set(outlet.0),
        order_number: Set(round.number),
        business_date: Set(round.business_date.date()),
        table_session_id: Set(round.session.map(|s| s.0)),
        table_label: Set(round.table_label.clone()),
        guest_hash: Set(round.guest_hash.clone()),
        source: Set(round.source.as_str().into()),
        status: Set(round.status.as_str().into()),
        counter_note: Set(round.counter_note.clone()),
        void_reason: Set(round.void_reason.clone()),
        last_edit_summary: Set(round.last_edit.as_ref().map(|e| e.summary.clone())),
        last_edit_at: Set(round.last_edit.as_ref().map(|e| to_ms(e.at))),
        is_rush: Set(round.is_rush),
        estimate_minutes: Set(round.estimate_minutes),
        created_at: Set(to_ms(round.created_at)),
        updated_at: Set(to_ms(round.updated_at)),
        version: Set(round.version),
    }
}

fn line_rows(round: &OrderRound) -> Vec<order_line_item::ActiveModel> {
    (0_i32..)
        .zip(&round.lines)
        .map(|(position, line)| order_line_item::ActiveModel {
            id: Set(line.id.0),
            round_id: Set(round.id.0),
            position: Set(position),
            menu_item_id: Set(line.dish.0),
            name: Set(line.name.clone()),
            unit_price_sen: Set(line.unit_price.sen()),
            quantity: Set(i32::try_from(line.quantity).unwrap_or(i32::MAX)),
            note: Set(line.note.clone()),
            tax_class: Set(line.tax_class.as_str().into()),
            swapped_from: Set(line.swapped_from.clone()),
            guest_id: Set(line.guest.map(|g| g.0)),
            choices: Set((!line.choices.is_empty()).then(|| {
                json::write(&line.choices.iter().map(LineChoiceRow::from).collect::<Vec<_>>())
            })),
        })
        .collect()
}

fn line(row: order_line_item::Model) -> Result<OrderLine, RepoError> {
    let choices: Vec<LineChoiceRow> =
        json::read_or_default("order_line_items.choices", row.choices.as_deref())?;
    Ok(OrderLine {
        id: LineId(row.id),
        dish: DishId(row.menu_item_id),
        name: row.name,
        unit_price: MoneySen::new(row.unit_price_sen),
        choices: choices.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()?,
        quantity: u32::try_from(row.quantity)
            .map_err(|_| corrupt("order_line_items.quantity", row.quantity))?,
        note: row.note,
        tax_class: parsed("order_line_items.tax_class", &row.tax_class)?,
        swapped_from: row.swapped_from,
        guest: row.guest_id.map(GuestId),
    })
}

fn round(row: order_round::Model, lines: Vec<OrderLine>) -> Result<OrderRound, RepoError> {
    let last_edit = match (row.last_edit_at, row.last_edit_summary) {
        (Some(at), Some(summary)) => Some(RoundEdit { at: from_ms(at)?, summary }),
        _ => None,
    };
    Ok(OrderRound {
        id: RoundId(row.id),
        number: row.order_number,
        business_date: BusinessDate::from_date(row.business_date),
        session: row.table_session_id.map(SessionId),
        table_label: row.table_label,
        guest_hash: row.guest_hash,
        source: parsed("order_rounds.source", &row.source)?,
        status: parsed("order_rounds.status", &row.status)?,
        lines,
        counter_note: row.counter_note,
        last_edit,
        void_reason: row.void_reason,
        is_rush: row.is_rush,
        estimate_minutes: row.estimate_minutes,
        created_at: from_ms(row.created_at)?,
        updated_at: from_ms(row.updated_at)?,
        version: row.version,
    })
}

impl<C: ConnectionTrait + Send + Sync> SeaRepositories<C> {
    async fn load_rounds(
        &self,
        query: Select<order_round::Entity>,
    ) -> Result<Vec<OrderRound>, RepoError> {
        let rows = query
            .order_by_desc(order_round::Column::CreatedAt)
            .order_by_desc(order_round::Column::Id)
            .all(&self.0)
            .await
            .map_err(classify)?;
        if rows.is_empty() {
            return Ok(vec![]);
        }
        let found = order_line_item::Entity::find()
            .filter(order_line_item::Column::RoundId.is_in(rows.iter().map(|r| r.id)))
            .order_by_asc(order_line_item::Column::Position)
            .all(&self.0)
            .await
            .map_err(classify)?;
        let mut lines: HashMap<Uuid, Vec<OrderLine>> = HashMap::new();
        for row in found {
            lines.entry(row.round_id).or_default().push(line(row)?);
        }
        rows.into_iter()
            .map(|row| {
                let lines = lines.remove(&row.id).unwrap_or_default();
                round(row, lines)
            })
            .collect()
    }

    async fn relabel(&self, which: Expr, to: SessionId, label: &str) -> Result<(), RepoError> {
        order_round::Entity::update_many()
            .col_expr(order_round::Column::TableSessionId, Expr::value(to.0))
            .col_expr(order_round::Column::TableLabel, Expr::value(label))
            .col_expr(order_round::Column::Version, Expr::col(order_round::Column::Version).add(1))
            .filter(which)
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn insert_lines(&self, round: &OrderRound) -> Result<(), RepoError> {
        order_line_item::Entity::insert_many(line_rows(round))
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> RoundRepository for SeaRepositories<C> {
    async fn insert(&self, outlet: OutletId, round: &OrderRound) -> Result<(), RepoError> {
        order_round::Entity::insert(row(outlet, round))
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        self.insert_lines(round).await
    }

    async fn find(&self, outlet: OutletId, id: RoundId) -> Result<Option<OrderRound>, RepoError> {
        let query = order_round::Entity::find_by_id(id.0)
            .filter(order_round::Column::OutletId.eq(outlet.0));
        Ok(self.load_rounds(query).await?.pop())
    }

    async fn by_ids(
        &self,
        outlet: OutletId,
        ids: &[RoundId],
    ) -> Result<Vec<OrderRound>, RepoError> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let query = order_round::Entity::find()
            .filter(order_round::Column::OutletId.eq(outlet.0))
            .filter(order_round::Column::Id.is_in(ids.iter().map(|id| id.0)));
        self.load_rounds(query).await
    }

    async fn save(&self, changed: &OrderRound) -> Result<OrderRound, RepoError> {
        let next = OrderRound { version: changed.version + 1, ..changed.clone() };
        let mut row = row(OutletId(Uuid::nil()), &next);
        row.not_set(order_round::Column::Id);
        row.not_set(order_round::Column::OutletId);
        let result = order_round::Entity::update_many()
            .set(row)
            .filter(order_round::Column::Id.eq(changed.id.0))
            .filter(order_round::Column::Version.eq(changed.version))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected != 1 {
            return Err(RepoError::VersionConflict);
        }
        order_line_item::Entity::delete_many()
            .filter(order_line_item::Column::RoundId.eq(changed.id.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        self.insert_lines(&next).await?;
        Ok(next)
    }

    async fn board(
        &self,
        outlet: OutletId,
        on: BusinessDate,
    ) -> Result<Vec<OrderRound>, RepoError> {
        let open = RoundStatus::ALL.iter().filter(|s| s.is_open()).map(|s| s.as_str());
        let query =
            order_round::Entity::find().filter(order_round::Column::OutletId.eq(outlet.0)).filter(
                Condition::any()
                    .add(order_round::Column::BusinessDate.eq(on.date()))
                    .add(order_round::Column::Status.is_in(open)),
            );
        self.load_rounds(query).await
    }

    async fn by_sessions(&self, sessions: &[SessionId]) -> Result<Vec<OrderRound>, RepoError> {
        if sessions.is_empty() {
            return Ok(vec![]);
        }
        let ids = sessions.iter().map(|session| session.0);
        let query =
            order_round::Entity::find().filter(order_round::Column::TableSessionId.is_in(ids));
        self.load_rounds(query).await
    }

    async fn lock(&self, outlet: OutletId, id: RoundId) -> Result<bool, RepoError> {
        let version = order_round::Column::Version;
        let result = order_round::Entity::update_many()
            .col_expr(version, Expr::col(version).add(1))
            .filter(order_round::Column::Id.eq(id.0))
            .filter(order_round::Column::OutletId.eq(outlet.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(result.rows_affected == 1)
    }

    async fn hand_over(
        &self,
        from: SessionId,
        to: SessionId,
        label: &str,
    ) -> Result<(), RepoError> {
        self.relabel(order_round::Column::TableSessionId.eq(from.0), to, label).await
    }

    async fn give_to(&self, id: RoundId, to: SessionId, label: &str) -> Result<(), RepoError> {
        self.relabel(order_round::Column::Id.eq(id.0), to, label).await
    }
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> PaymentRepository for SeaRepositories<C> {
    async fn insert(&self, outlet: OutletId, new: &Payment) -> Result<(), RepoError> {
        let row = payment::ActiveModel {
            id: Set(new.id.0),
            outlet_id: Set(outlet.0),
            round_id: Set(new.round.map(|r| r.0)),
            method: Set(new.method.clone()),
            amount_sen: Set(new.amount.sen()),
            business_date: Set(new.business_date.date()),
            created_at: Set(to_ms(new.created_at)),
        };
        payment::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn any_for(&self, rounds: &[RoundId]) -> Result<bool, RepoError> {
        if rounds.is_empty() {
            return Ok(false);
        }
        let found = payment::Entity::find()
            .filter(payment::Column::RoundId.is_in(rounds.iter().map(|round| round.0)))
            .one(&self.0)
            .await
            .map_err(classify)?;
        Ok(found.is_some())
    }

    async fn total_for_method(
        &self,
        outlet: OutletId,
        method: &str,
    ) -> Result<MoneySen, RepoError> {
        // Added up here, because SUM returns a different type on each database.
        let rows = payment::Entity::find()
            .filter(payment::Column::OutletId.eq(outlet.0))
            .filter(payment::Column::Method.eq(method))
            .all(&self.0)
            .await
            .map_err(classify)?;
        rows.iter()
            .try_fold(MoneySen::ZERO, |sum, row| sum.checked_add(MoneySen::new(row.amount_sen)))
            .map_err(|e| RepoError::Other(e.to_string()))
    }
}
