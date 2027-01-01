//! Cashier shifts.

use async_trait::async_trait;
use domain::{
    BusinessDate, CashMove, Correction, Count, MoneySen, OutletId, RepoError, Shift, ShiftId,
    ShiftRepository, ShiftStatus, StaffId,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ConnectionTrait, QueryOrder, QuerySelect,
    entity::prelude::*, sea_query::ExprTrait,
};

use super::SeaRepositories;
use crate::{
    dialect::classify,
    entities::{
        cash_movement, from_ms,
        json::{self, ReportRow},
        parsed, shift, shift_correction, to_ms,
    },
};

/// One drawer for now. A second one needs only another name here.
const DRAWER: &str = "main";

fn shift_row(outlet: OutletId, s: &Shift) -> shift::ActiveModel {
    let is_closed = s.status == ShiftStatus::Closed;
    let count = s.count.as_ref();
    shift::ActiveModel {
        id: Set(s.id.0),
        outlet_id: Set(outlet.0),
        open_drawer_key: Set((!is_closed).then(|| format!("{}:{DRAWER}", outlet.0))),
        status: Set(s.status.as_str().into()),
        float_sen: Set(s.float.sen()),
        opened_by: Set(s.opened_by.0),
        opened_at: Set(to_ms(s.opened_at)),
        business_date: Set(s.business_date.date()),
        counted_sen: Set(count.map(|count| count.counted.sen())),
        counted_by: Set(count.map(|count| count.by.0)),
        counted_at: Set(count.map(|count| to_ms(count.at))),
        report: Set(count.map(|count| json::write(&ReportRow::from(&count.report)))),
        closed_at: Set(s.closed_at.map(to_ms)),
        version: Set(s.version),
    }
}

fn shift_from(row: shift::Model) -> Result<Shift, RepoError> {
    let count = match (row.counted_sen, row.counted_by, row.counted_at, &row.report) {
        (Some(sen), Some(by), Some(at), Some(report)) => {
            let report: ReportRow = json::read("shifts.report", report)?;
            Some(Count {
                counted: MoneySen::new(sen),
                at: from_ms(at)?,
                by: StaffId(by),
                report: report.try_into()?,
            })
        }
        _ => None,
    };
    Ok(Shift {
        id: ShiftId(row.id),
        status: parsed("shifts.status", &row.status)?,
        float: MoneySen::new(row.float_sen),
        opened_by: StaffId(row.opened_by),
        opened_at: from_ms(row.opened_at)?,
        business_date: BusinessDate::from_date(row.business_date),
        count,
        closed_at: row.closed_at.map(from_ms).transpose()?,
        version: row.version,
    })
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> ShiftRepository for SeaRepositories<C> {
    async fn current(&self, outlet: OutletId) -> Result<Option<Shift>, RepoError> {
        shift::Entity::find()
            .filter(shift::Column::OpenDrawerKey.eq(format!("{}:{DRAWER}", outlet.0)))
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(shift_from)
            .transpose()
    }

    async fn find(&self, outlet: OutletId, id: ShiftId) -> Result<Option<Shift>, RepoError> {
        shift::Entity::find_by_id(id.0)
            .filter(shift::Column::OutletId.eq(outlet.0))
            .one(&self.0)
            .await
            .map_err(classify)?
            .map(shift_from)
            .transpose()
    }

    async fn recent(&self, outlet: OutletId, limit: u64) -> Result<Vec<Shift>, RepoError> {
        shift::Entity::find()
            .filter(shift::Column::OutletId.eq(outlet.0))
            .order_by_desc(shift::Column::OpenedAt)
            .limit(limit)
            .all(&self.0)
            .await
            .map_err(classify)?
            .into_iter()
            .map(shift_from)
            .collect()
    }

    async fn insert(&self, outlet: OutletId, new: &Shift) -> Result<(), RepoError> {
        shift::Entity::insert(shift_row(outlet, new))
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn lock_open(&self, id: ShiftId) -> Result<bool, RepoError> {
        let version = shift::Column::Version;
        let result = shift::Entity::update_many()
            .col_expr(version, Expr::col(version).add(1))
            .filter(shift::Column::Id.eq(id.0))
            .filter(shift::Column::Status.eq(ShiftStatus::Open.as_str()))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(result.rows_affected == 1)
    }

    async fn save(&self, changed: &Shift) -> Result<(), RepoError> {
        let row = shift::Entity::find_by_id(changed.id.0).one(&self.0).await.map_err(classify)?;
        let outlet = OutletId(row.ok_or(RepoError::NotFound)?.outlet_id);
        let next = Shift { version: changed.version + 1, ..changed.clone() };
        let mut row = shift_row(outlet, &next);
        row.not_set(shift::Column::Id);
        let result = shift::Entity::update_many()
            .set(row)
            .filter(shift::Column::Id.eq(changed.id.0))
            .filter(shift::Column::Version.eq(changed.version))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        if result.rows_affected == 1 { Ok(()) } else { Err(RepoError::VersionConflict) }
    }

    async fn add_move(&self, shift: ShiftId, new: &CashMove) -> Result<(), RepoError> {
        let row = cash_movement::ActiveModel {
            id: Set(new.id),
            shift_id: Set(shift.0),
            kind: Set(new.kind.as_str().into()),
            amount_sen: Set(new.amount.sen()),
            reason: Set(new.reason.clone()),
            created_by: Set(new.by.0),
            created_at: Set(to_ms(new.at)),
        };
        cash_movement::Entity::insert(row)
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn moves(&self, shift: ShiftId) -> Result<Vec<CashMove>, RepoError> {
        let rows = cash_movement::Entity::find()
            .filter(cash_movement::Column::ShiftId.eq(shift.0))
            .order_by_asc(cash_movement::Column::CreatedAt)
            .all(&self.0)
            .await
            .map_err(classify)?;
        let read = |row: cash_movement::Model| {
            Ok(CashMove {
                id: row.id,
                kind: parsed("cash_movements.kind", &row.kind)?,
                amount: MoneySen::new(row.amount_sen),
                reason: row.reason,
                by: StaffId(row.created_by),
                at: from_ms(row.created_at)?,
            })
        };
        rows.into_iter().map(read).collect()
    }

    async fn add_correction(&self, shift: ShiftId, new: &Correction) -> Result<(), RepoError> {
        let row = shift_correction::ActiveModel {
            id: Set(new.id),
            shift_id: Set(shift.0),
            counted_sen: Set(new.counted.sen()),
            reason: Set(new.reason.clone()),
            created_by: Set(new.by.0),
            approved_by: Set(new.approved_by.map(|staff| staff.0)),
            created_at: Set(to_ms(new.at)),
        };
        shift_correction::Entity::insert(row)
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn corrections(&self, shift: ShiftId) -> Result<Vec<Correction>, RepoError> {
        let rows = shift_correction::Entity::find()
            .filter(shift_correction::Column::ShiftId.eq(shift.0))
            .order_by_asc(shift_correction::Column::CreatedAt)
            .all(&self.0)
            .await
            .map_err(classify)?;
        let read = |row: shift_correction::Model| {
            Ok(Correction {
                id: row.id,
                counted: MoneySen::new(row.counted_sen),
                reason: row.reason,
                by: StaffId(row.created_by),
                approved_by: row.approved_by.map(StaffId),
                at: from_ms(row.created_at)?,
            })
        };
        rows.into_iter().map(read).collect()
    }
}
