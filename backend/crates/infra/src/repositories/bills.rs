//! Bills, and the payments and refunds on them.

use async_trait::async_trait;
use domain::{
    Bill, BillId, BillLine, BillRepository, BillStatus, BusinessDate, MoneySen, OutletId, Part,
    PayMethod, Payment, PaymentId, Refund, RefundId, RepoError, RoundId, SessionId, Settled,
    ShiftId, StaffId, TaxLine, Totals, payment::Void,
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ConnectionTrait, QueryOrder, QuerySelect, Select,
    entity::prelude::*, sea_query::ExprTrait,
};

use super::SeaRepositories;
use crate::{
    dialect::classify,
    entities::{
        bill, corrupt, from_ms,
        json::{self, BillLineRow, DiscountRow, PartRow, PricingRow, TaxRow},
        order_round, outlet, parsed, payment, refund, to_ms,
    },
};

fn list<T, R: for<'a> From<&'a T> + serde::Serialize>(items: &[T]) -> String {
    json::write(&items.iter().map(R::from).collect::<Vec<R>>())
}

fn bill_row(outlet: OutletId, b: &Bill) -> bill::ActiveModel {
    bill::ActiveModel {
        id: Set(b.id.0),
        outlet_id: Set(outlet.0),
        table_session_id: Set(b.session.0),
        bill_number: Set(b.number),
        label: Set(b.label.clone()),
        is_takeaway: Set(b.is_takeaway),
        status: Set(b.status.as_str().into()),
        pricing: Set(json::write(&PricingRow::from(&b.policy))),
        lines: Set(list::<BillLine, BillLineRow>(&b.lines)),
        discount: Set(b.off.as_ref().map(|off| json::write(&DiscountRow::from(off)))),
        gross_sen: Set(b.gross.sen()),
        discount_sen: Set(b.discount.sen()),
        net_sen: Set(b.totals.net.sen()),
        service_charge_sen: Set(b.totals.service_charge.sen()),
        taxes: Set(list::<TaxLine, TaxRow>(&b.totals.tax)),
        total_sen: Set(b.totals.total.sen()),
        split_kind: Set(b.split.as_str().into()),
        parts: Set(list::<Part, PartRow>(&b.parts)),
        rounding_sen: Set(b.rounding.sen()),
        business_date: Set(b.business_date.date()),
        issued_by: Set(b.issued_by.map(|staff| staff.0)),
        issued_at: Set(to_ms(b.issued_at)),
        settled_at: Set(b.settled.map(|settled| to_ms(settled.at))),
        settled_on: Set(b.settled.map(|settled| settled.on.date())),
        settled_shift_id: Set(b.settled.map(|settled| settled.shift.0)),
        version: Set(b.version),
    }
}

fn bill_from(row: bill::Model) -> Result<Bill, RepoError> {
    let lines: Vec<BillLineRow> = json::read("bills.lines", &row.lines)?;
    let taxes: Vec<TaxRow> = json::read("bills.taxes", &row.taxes)?;
    let parts: Vec<PartRow> = json::read("bills.parts", &row.parts)?;
    let pricing: PricingRow = json::read("bills.pricing", &row.pricing)?;
    let off: Option<DiscountRow> =
        json::read_or_default("bills.discount", row.discount.as_deref())?;
    let settled = match (row.settled_at, row.settled_on, row.settled_shift_id) {
        (Some(at), Some(on), Some(shift)) => Some(Settled {
            at: from_ms(at)?,
            on: BusinessDate::from_date(on),
            shift: ShiftId(shift),
        }),
        _ => None,
    };
    Ok(Bill {
        id: BillId(row.id),
        session: SessionId(row.table_session_id),
        number: row.bill_number,
        label: row.label,
        is_takeaway: row.is_takeaway,
        status: parsed("bills.status", &row.status)?,
        policy: pricing.try_into()?,
        lines: lines.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()?,
        off: off.map(TryInto::try_into).transpose()?,
        gross: MoneySen::new(row.gross_sen),
        discount: MoneySen::new(row.discount_sen),
        totals: Totals {
            net: MoneySen::new(row.net_sen),
            service_charge: MoneySen::new(row.service_charge_sen),
            tax: taxes.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()?,
            total: MoneySen::new(row.total_sen),
        },
        split: parsed("bills.split_kind", &row.split_kind)?,
        parts: parts.into_iter().map(Into::into).collect(),
        rounding: MoneySen::new(row.rounding_sen),
        business_date: BusinessDate::from_date(row.business_date),
        issued_by: row.issued_by.map(StaffId),
        issued_at: from_ms(row.issued_at)?,
        settled,
        version: row.version,
    })
}

fn payment_from(row: payment::Model) -> Result<Payment, RepoError> {
    let void = match (row.voided_at, row.voided_by) {
        (Some(at), Some(by)) => Some(Void {
            at: from_ms(at)?,
            by: StaffId(by),
            reason: row.void_reason.unwrap_or_default(),
        }),
        _ => None,
    };
    Ok(Payment {
        id: PaymentId(row.id),
        bill: row.bill_id.map(BillId),
        round: row.round_id.map(RoundId),
        part: u32::try_from(row.part).map_err(|_| corrupt("payments.part", row.part))?,
        method: parsed("payments.method", &row.method)?,
        amount: MoneySen::new(row.amount_sen),
        rounding: MoneySen::new(row.rounding_sen),
        tendered: row.tendered_sen.map(MoneySen::new),
        reference: row.reference,
        shift: row.shift_id.map(ShiftId),
        taken_by: row.taken_by.map(StaffId),
        void,
        business_date: BusinessDate::from_date(row.business_date),
        created_at: from_ms(row.created_at)?,
    })
}

fn refund_from(row: refund::Model) -> Result<Refund, RepoError> {
    Ok(Refund {
        id: RefundId(row.id),
        bill: BillId(row.bill_id),
        payment: PaymentId(row.payment_id),
        method: parsed("refunds.method", &row.method)?,
        amount: MoneySen::new(row.amount_sen),
        is_undo: row.is_undo,
        rounding: MoneySen::new(row.rounding_sen),
        reason: row.reason,
        shift: ShiftId(row.shift_id),
        given_by: StaffId(row.given_by),
        approved_by: row.approved_by.map(StaffId),
        business_date: BusinessDate::from_date(row.business_date),
        created_at: from_ms(row.created_at)?,
    })
}

impl<C: ConnectionTrait + Send + Sync> SeaRepositories<C> {
    async fn load_bills(&self, query: Select<bill::Entity>) -> Result<Vec<Bill>, RepoError> {
        let rows = query.order_by_asc(bill::Column::BillNumber).all(&self.0).await;
        rows.map_err(classify)?.into_iter().map(bill_from).collect()
    }

    async fn load_payments(
        &self,
        query: Select<payment::Entity>,
    ) -> Result<Vec<Payment>, RepoError> {
        let query =
            query.order_by_asc(payment::Column::CreatedAt).order_by_asc(payment::Column::Id);
        query.all(&self.0).await.map_err(classify)?.into_iter().map(payment_from).collect()
    }

    async fn load_refunds(&self, query: Select<refund::Entity>) -> Result<Vec<Refund>, RepoError> {
        let query = query.order_by_asc(refund::Column::CreatedAt).order_by_asc(refund::Column::Id);
        query.all(&self.0).await.map_err(classify)?.into_iter().map(refund_from).collect()
    }
}

#[async_trait]
impl<C: ConnectionTrait + Send + Sync> BillRepository for SeaRepositories<C> {
    /// Updates first and reads afterwards, like the order number.
    async fn next_number(&self, outlet: OutletId) -> Result<i64, RepoError> {
        let last = outlet::Column::LastBillNumber;
        outlet::Entity::update_many()
            .col_expr(last, Expr::col(last).add(1))
            .filter(outlet::Column::Id.eq(outlet.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        let row = outlet::Entity::find_by_id(outlet.0).one(&self.0).await.map_err(classify)?;
        row.map(|row| row.last_bill_number).ok_or(RepoError::NotFound)
    }

    async fn insert(&self, outlet: OutletId, new: &Bill) -> Result<(), RepoError> {
        bill::Entity::insert(bill_row(outlet, new))
            .exec_without_returning(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn find(&self, outlet: OutletId, id: BillId) -> Result<Option<Bill>, RepoError> {
        let query = bill::Entity::find_by_id(id.0).filter(bill::Column::OutletId.eq(outlet.0));
        Ok(self.load_bills(query).await?.pop())
    }

    async fn lock(&self, outlet: OutletId, id: BillId, seen: i32) -> Result<bool, RepoError> {
        let version = bill::Column::Version;
        let result = bill::Entity::update_many()
            .col_expr(version, Expr::col(version).add(1))
            .filter(bill::Column::Id.eq(id.0))
            .filter(bill::Column::OutletId.eq(outlet.0))
            .filter(version.eq(seen))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(result.rows_affected == 1)
    }

    async fn save(&self, changed: &Bill) -> Result<(), RepoError> {
        let mut row = bill_row(OutletId(Uuid::nil()), changed);
        for fixed in [bill::Column::Id, bill::Column::OutletId, bill::Column::Version] {
            row.not_set(fixed);
        }
        bill::Entity::update_many()
            .set(row)
            .filter(bill::Column::Id.eq(changed.id.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn unpaid(&self, outlet: OutletId) -> Result<Vec<Bill>, RepoError> {
        let query = bill::Entity::find()
            .filter(bill::Column::OutletId.eq(outlet.0))
            .filter(bill::Column::Status.eq(BillStatus::Issued.as_str()));
        self.load_bills(query).await
    }

    async fn of_session(&self, session: SessionId) -> Result<Vec<Bill>, RepoError> {
        let of_session = bill::Column::TableSessionId.eq(session.0);
        self.load_bills(bill::Entity::find().filter(of_session)).await
    }

    async fn by_ids(&self, ids: &[BillId]) -> Result<Vec<Bill>, RepoError> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let wanted = bill::Column::Id.is_in(ids.iter().map(|id| id.0));
        self.load_bills(bill::Entity::find().filter(wanted)).await
    }

    async fn settled(
        &self,
        outlet: OutletId,
        from: BusinessDate,
        to: BusinessDate,
    ) -> Result<Vec<Bill>, RepoError> {
        let query = bill::Entity::find()
            .filter(bill::Column::OutletId.eq(outlet.0))
            .filter(bill::Column::SettledOn.between(from.date(), to.date()));
        let mut bills = self.load_bills(query).await?;
        bills.sort_by_key(|bill| std::cmp::Reverse(bill.settled.map(|settled| settled.at)));
        Ok(bills)
    }

    async fn settled_in(&self, shift: ShiftId) -> Result<Vec<Bill>, RepoError> {
        let in_shift = bill::Column::SettledShiftId.eq(shift.0);
        self.load_bills(bill::Entity::find().filter(in_shift)).await
    }

    async fn net_sales(&self, outlet: OutletId, on: BusinessDate) -> Result<MoneySen, RepoError> {
        // Added up here, because SUM returns a different type on each database.
        let nets: Vec<i64> = bill::Entity::find()
            .select_only()
            .column(bill::Column::NetSen)
            .filter(bill::Column::OutletId.eq(outlet.0))
            .filter(bill::Column::SettledOn.eq(on.date()))
            .into_tuple()
            .all(&self.0)
            .await
            .map_err(classify)?;
        MoneySen::sum(nets.into_iter().map(MoneySen::new))
            .map_err(|error| RepoError::Other(error.to_string()))
    }

    async fn add_payment(&self, outlet: OutletId, new: &Payment) -> Result<(), RepoError> {
        let row = payment::ActiveModel {
            id: Set(new.id.0),
            outlet_id: Set(outlet.0),
            round_id: Set(new.round.map(|round| round.0)),
            method: Set(new.method.as_str().into()),
            amount_sen: Set(new.amount.sen()),
            business_date: Set(new.business_date.date()),
            created_at: Set(to_ms(new.created_at)),
            bill_id: Set(new.bill.map(|bill| bill.0)),
            shift_id: Set(new.shift.map(|shift| shift.0)),
            part: Set(i32::try_from(new.part).unwrap_or(i32::MAX)),
            rounding_sen: Set(new.rounding.sen()),
            tendered_sen: Set(new.tendered.map(MoneySen::sen)),
            reference: Set(new.reference.clone()),
            taken_by: Set(new.taken_by.map(|staff| staff.0)),
            voided_at: Set(new.void.as_ref().map(|void| to_ms(void.at))),
            voided_by: Set(new.void.as_ref().map(|void| void.by.0)),
            void_reason: Set(new.void.as_ref().map(|void| void.reason.clone())),
        };
        payment::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn void_payment(&self, id: PaymentId, void: &Void) -> Result<(), RepoError> {
        payment::Entity::update_many()
            .col_expr(payment::Column::VoidedAt, Expr::value(to_ms(void.at)))
            .col_expr(payment::Column::VoidedBy, Expr::value(void.by.0))
            .col_expr(payment::Column::VoidReason, Expr::value(void.reason.as_str()))
            .filter(payment::Column::Id.eq(id.0))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }

    async fn payment(&self, outlet: OutletId, id: PaymentId) -> Result<Option<Payment>, RepoError> {
        let query =
            payment::Entity::find_by_id(id.0).filter(payment::Column::OutletId.eq(outlet.0));
        Ok(self.load_payments(query).await?.pop())
    }

    async fn payments_of(&self, bills: &[BillId]) -> Result<Vec<Payment>, RepoError> {
        if bills.is_empty() {
            return Ok(vec![]);
        }
        let on_bills = payment::Column::BillId.is_in(bills.iter().map(|bill| bill.0));
        self.load_payments(payment::Entity::find().filter(on_bills)).await
    }

    async fn payments_in(&self, shift: ShiftId) -> Result<Vec<Payment>, RepoError> {
        let in_shift = payment::Column::ShiftId.eq(shift.0);
        self.load_payments(payment::Entity::find().filter(in_shift)).await
    }

    async fn payments_on(
        &self,
        outlet: OutletId,
        from: BusinessDate,
        to: BusinessDate,
    ) -> Result<Vec<Payment>, RepoError> {
        let query = payment::Entity::find()
            .filter(payment::Column::OutletId.eq(outlet.0))
            .filter(payment::Column::BusinessDate.between(from.date(), to.date()))
            // Imported orders have none, and are not sales of this system.
            .filter(payment::Column::BillId.is_not_null());
        self.load_payments(query).await
    }

    async fn add_refund(&self, outlet: OutletId, new: &Refund) -> Result<(), RepoError> {
        let row = refund::ActiveModel {
            id: Set(new.id.0),
            outlet_id: Set(outlet.0),
            bill_id: Set(new.bill.0),
            payment_id: Set(new.payment.0),
            shift_id: Set(new.shift.0),
            method: Set(new.method.as_str().into()),
            amount_sen: Set(new.amount.sen()),
            rounding_sen: Set(new.rounding.sen()),
            is_undo: Set(new.is_undo),
            reason: Set(new.reason.clone()),
            given_by: Set(new.given_by.0),
            approved_by: Set(new.approved_by.map(|staff| staff.0)),
            business_date: Set(new.business_date.date()),
            created_at: Set(to_ms(new.created_at)),
        };
        refund::Entity::insert(row).exec_without_returning(&self.0).await.map_err(classify)?;
        Ok(())
    }

    async fn refunds_of(&self, bills: &[BillId]) -> Result<Vec<Refund>, RepoError> {
        if bills.is_empty() {
            return Ok(vec![]);
        }
        let on_bills = refund::Column::BillId.is_in(bills.iter().map(|bill| bill.0));
        self.load_refunds(refund::Entity::find().filter(on_bills)).await
    }

    async fn refunds_in(&self, shift: ShiftId) -> Result<Vec<Refund>, RepoError> {
        self.load_refunds(refund::Entity::find().filter(refund::Column::ShiftId.eq(shift.0))).await
    }

    async fn refunds_on(
        &self,
        outlet: OutletId,
        from: BusinessDate,
        to: BusinessDate,
    ) -> Result<Vec<Refund>, RepoError> {
        let query = refund::Entity::find()
            .filter(refund::Column::OutletId.eq(outlet.0))
            .filter(refund::Column::BusinessDate.between(from.date(), to.date()));
        self.load_refunds(query).await
    }

    async fn total_for_method(
        &self,
        outlet: OutletId,
        method: PayMethod,
    ) -> Result<MoneySen, RepoError> {
        let query = payment::Entity::find()
            .filter(payment::Column::OutletId.eq(outlet.0))
            .filter(payment::Column::Method.eq(method.as_str()));
        let payments = self.load_payments(query).await?;
        MoneySen::sum(payments.into_iter().map(|payment| payment.amount))
            .map_err(|error| RepoError::Other(error.to_string()))
    }

    async fn set_bill(&self, rounds: &[RoundId], bill: Option<BillId>) -> Result<(), RepoError> {
        let version = order_round::Column::Version;
        order_round::Entity::update_many()
            .col_expr(order_round::Column::BillId, Expr::value(bill.map(|bill| bill.0)))
            .col_expr(version, Expr::col(version).add(1))
            .filter(order_round::Column::Id.is_in(rounds.iter().map(|round| round.0)))
            .exec(&self.0)
            .await
            .map_err(classify)?;
        Ok(())
    }
}
