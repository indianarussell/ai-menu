//! Sales of a range of days, from settled bills.

use domain::{BusinessDate, DomainError, Permission, SalesReport};

use crate::{Actor, App, AppError, Here};

/// A quarter and a bit. More would load too many bills at once.
const MOST_DAYS: i64 = 100;

impl App {
    pub async fn sales_report(
        &self,
        here: &Here,
        actor: &Actor,
        from: BusinessDate,
        to: BusinessDate,
    ) -> Result<SalesReport, AppError> {
        actor.must(Permission::ManageOutlet)?;
        let days = (to.date() - from.date()).num_days();
        if !(0..MOST_DAYS).contains(&days) {
            return Err(DomainError::Invalid { field: "range" }.into());
        }
        let session = self.uow.session().await?;
        let outlet = here.outlet.id;
        let bills = session.bills().settled(outlet, from, to).await?;
        let payments = session.bills().payments_on(outlet, from, to).await?;
        let refunds = session.bills().refunds_on(outlet, from, to).await?;
        Ok(SalesReport::of(&bills, &payments, &refunds)?)
    }
}
