//! Cashier shifts: the float, cash in and out, the blind count, the Z-report.

use domain::{
    ApprovalAction, AuditAction, AuditEntry, BillId, CashKind, CashMove, Channel, Correction,
    DomainError, DomainEvent, EventEnvelope, GrantId, MoneySen, Payment, Permission, Refund,
    RepoError, Shift, ShiftFacts, ShiftId, ShiftStatus, Tally,
};

use crate::{
    Actor, App, AppError, Here, Transaction, app::event, audit::Changes, retry, staff::approved,
};

#[derive(Debug)]
pub struct ShiftView {
    pub shift: Shift,
    pub moves: Vec<CashMove>,
    pub corrections: Vec<Correction>,
    /// Payments so far. Never their sum: that would tell the cashier what the
    /// drawer should hold before they have counted it.
    pub payments: usize,
}

fn shift_changed(shift: &Shift, here: &Here) -> EventEnvelope {
    event(Channel::Counter, DomainEvent::ShiftChanged, shift.id.0, shift.version, here.now)
}

async fn view(tx: &dyn Transaction, shift: Shift) -> Result<ShiftView, AppError> {
    let moves = tx.shifts().moves(shift.id).await?;
    let corrections = tx.shifts().corrections(shift.id).await?;
    let payments = tx.bills().payments_in(shift.id).await?;
    let payments = payments.iter().filter(|payment| payment.void.is_none()).count();
    Ok(ShiftView { shift, moves, corrections, payments })
}

impl App {
    pub async fn current_shift(
        &self,
        here: &Here,
        actor: &Actor,
    ) -> Result<Option<ShiftView>, AppError> {
        actor.must(Permission::ManageShift)?;
        let session = self.uow.session().await?;
        match session.shifts().current(here.outlet.id).await? {
            Some(shift) => Ok(Some(view(session.as_ref(), shift).await?)),
            None => Ok(None),
        }
    }

    pub async fn recent_shifts(&self, here: &Here, actor: &Actor) -> Result<Vec<Shift>, AppError> {
        actor.must(Permission::ManageShift)?;
        let session = self.uow.session().await?;
        Ok(session.shifts().recent(here.outlet.id, 30).await?)
    }

    pub async fn shift(
        &self,
        here: &Here,
        actor: &Actor,
        id: ShiftId,
    ) -> Result<ShiftView, AppError> {
        actor.must(Permission::ManageShift)?;
        let session = self.uow.session().await?;
        let shift = session.shifts().find(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?;
        view(session.as_ref(), shift).await
    }

    pub async fn open_shift(
        &self,
        here: &Here,
        actor: &Actor,
        float: MoneySen,
    ) -> Result<ShiftView, AppError> {
        actor.must(Permission::ManageShift)?;
        let shift = Shift::open(float, actor.staff.id, here.date, here.now)?;
        let tx = self.uow.begin().await?;
        match tx.shifts().insert(here.outlet.id, &shift).await {
            Err(RepoError::Duplicate) => {
                return Err(DomainError::Invalid { field: "shift_open" }.into());
            }
            done => done?,
        }
        let changes = Changes::none().with("float_sen", float.sen());
        let entry = here.entry(Some(actor), AuditAction::ShiftOpened, "", changes);
        tx.audit().append(here.outlet.id, &entry).await?;
        self.commit(tx, vec![shift_changed(&shift, here)], here.now).await?;
        self.wake_printing().await;
        Ok(ShiftView { shift, moves: vec![], corrections: vec![], payments: 0 })
    }

    /// Locks an open shift and reads it. No money can move meanwhile.
    async fn hold_shift(
        &self,
        here: &Here,
        id: ShiftId,
    ) -> Result<(Box<dyn Transaction>, Shift), AppError> {
        let tx = self.uow.begin().await?;
        let is_open = tx.shifts().lock_open(id).await?;
        let shift = tx.shifts().find(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?;
        if is_open {
            Ok((tx, shift))
        } else {
            Err(DomainError::Invalid { field: "shift_counted" }.into())
        }
    }

    pub async fn move_cash(
        &self,
        here: &Here,
        actor: &Actor,
        id: ShiftId,
        kind: CashKind,
        amount: MoneySen,
        reason: &str,
    ) -> Result<ShiftView, AppError> {
        actor.must(Permission::ManageShift)?;
        let new = CashMove::new(kind, amount, reason, actor.staff.id, here.now)?;
        retry::on_busy(|| async {
            let (tx, shift) = self.hold_shift(here, id).await?;
            tx.shifts().add_move(id, &new).await?;
            let signed = if kind == CashKind::In { amount.sen() } else { -amount.sen() };
            let changes = Changes::none().with("amount_sen", signed).with("reason", &new.reason);
            let entry = here.entry(Some(actor), AuditAction::CashMoved, "", changes);
            tx.audit().append(here.outlet.id, &entry).await?;
            let view = view(tx.as_ref(), shift).await?;
            self.commit(tx, vec![shift_changed(&view.shift, here)], here.now).await?;
            Ok(view)
        })
        .await
    }

    /// The cashier counts first. Only then does the system say what it
    /// expected, and nothing in this shift can change any more.
    pub async fn count_shift(
        &self,
        here: &Here,
        actor: &Actor,
        id: ShiftId,
        counted: MoneySen,
    ) -> Result<ShiftView, AppError> {
        actor.must(Permission::ManageShift)?;
        retry::on_busy(|| async {
            let (tx, mut shift) = self.hold_shift(here, id).await?;
            let bills = tx.bills().settled_in(id).await?;
            let ids: Vec<BillId> = bills.iter().map(|bill| bill.id).collect();
            let payments = tx.bills().payments_in(id).await?;
            let refunds = tx.bills().refunds_in(id).await?;
            let mut earlier_payments = tx.bills().payments_of(&ids).await?;
            earlier_payments.retain(|payment: &Payment| payment.shift != Some(id));
            let mut earlier_refunds = tx.bills().refunds_of(&ids).await?;
            // Refunds of a later shift don't belong here either, but there are
            // none yet: this is the newest shift.
            earlier_refunds.retain(|refund: &Refund| refund.shift != id);
            let voided = tx.rounds().voided_between(here.outlet.id, shift.opened_at, here.now);
            let facts = ShiftFacts {
                bills: &bills,
                payments: &payments,
                refunds: &refunds,
                earlier_payments: &earlier_payments,
                earlier_refunds: &earlier_refunds,
                moves: &tx.shifts().moves(id).await?,
                voided_orders: Tally::of(voided.await?)?,
            };
            shift.submit_count(counted, actor.staff.id, &facts, here.now)?;
            tx.shifts().save(&shift).await?;
            let count = shift.count.as_ref().ok_or(RepoError::NotFound)?;
            let expected = count.report.expected_cash;
            let changes = Changes::none()
                .with("counted_sen", counted.sen())
                .with("expected_sen", expected.sen())
                .with("difference_sen", counted.checked_sub(expected)?.sen());
            let entry = here.entry(Some(actor), AuditAction::ShiftCounted, "", changes);
            tx.audit().append(here.outlet.id, &entry).await?;
            let shift = Shift { version: shift.version + 1, ..shift };
            let view = view(tx.as_ref(), shift).await?;
            self.commit(tx, vec![shift_changed(&view.shift, here)], here.now).await?;
            Ok(view)
        })
        .await
    }

    pub async fn close_shift(
        &self,
        here: &Here,
        actor: &Actor,
        id: ShiftId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageShift)?;
        let tx = self.uow.begin().await?;
        let found = tx.shifts().find(here.outlet.id, id).await?;
        let mut shift = found.ok_or(RepoError::NotFound)?;
        if shift.status == ShiftStatus::Closed {
            // Two people tapped it.
            return Ok(());
        }
        shift.close(here.now)?;
        tx.shifts().save(&shift).await?;
        let entry = here.entry(Some(actor), AuditAction::ShiftClosed, "", Changes::none());
        tx.audit().append(here.outlet.id, &entry).await?;
        Ok(self.commit(tx, vec![shift_changed(&shift, here)], here.now).await?)
    }

    /// Someone miscounted. The first count stays in the report beside it.
    pub async fn correct_count(
        &self,
        here: &Here,
        actor: &Actor,
        id: ShiftId,
        counted: MoneySen,
        reason: &str,
        grant: Option<GrantId>,
    ) -> Result<ShiftView, AppError> {
        let tx = self.uow.begin().await?;
        let found = tx.shifts().find(here.outlet.id, id).await?;
        let shift = found.ok_or(RepoError::NotFound)?;
        // Checks the values before it uses up the manager's approval.
        let new = shift.correct(counted, reason, actor.staff.id, None, here.now)?;
        let (needs, action) = (Permission::CorrectCashCount, ApprovalAction::CorrectCount);
        let what = (action, id.0, counted);
        let approver = approved(tx.as_ref(), here, actor, needs, grant, what).await?;
        let new = Correction { approved_by: approver, ..new };
        tx.shifts().add_correction(id, &new).await?;
        let changes =
            Changes::none().with("counted_sen", counted.sen()).with("reason", &new.reason);
        let entry = here.entry(Some(actor), AuditAction::CountCorrected, "", changes);
        tx.audit().append(here.outlet.id, &AuditEntry { approver, ..entry }).await?;
        let view = view(tx.as_ref(), shift).await?;
        self.commit(tx, vec![shift_changed(&view.shift, here)], here.now).await?;
        Ok(view)
    }
}
