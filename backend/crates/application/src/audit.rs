use domain::{AuditAction, AuditEntry, BusinessDate, DishDraft};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{Actor, App, AppError, Here};

/// The values a change touched, as text. Values that stayed the same are left out.
#[derive(Debug, Default)]
pub(crate) struct Changes {
    before: Map<String, Value>,
    after: Map<String, Value>,
}

impl Changes {
    pub fn none() -> Self {
        Self::default()
    }

    /// Something that has no earlier value, such as a reason.
    pub fn with(mut self, field: &str, value: impl ToString) -> Self {
        self.after.insert(field.into(), value.to_string().into());
        self
    }

    pub fn changed(mut self, field: &str, before: impl ToString, after: impl ToString) -> Self {
        let (before, after) = (before.to_string(), after.to_string());
        if before != after {
            self.before.insert(field.into(), before.into());
            self.after.insert(field.into(), after.into());
        }
        self
    }

    pub fn between(before: Vec<(String, String)>, after: Vec<(String, String)>) -> Self {
        let mut changes = Self::none();
        for ((field, old), (_, new)) in before.into_iter().zip(after) {
            changes = changes.changed(&field, old, new);
        }
        changes
    }
}

fn json(values: Map<String, Value>) -> Option<String> {
    (!values.is_empty()).then(|| Value::Object(values).to_string())
}

impl Here {
    pub(crate) fn entry(
        &self,
        actor: Option<&Actor>,
        action: AuditAction,
        target: impl Into<String>,
        changes: Changes,
    ) -> AuditEntry {
        AuditEntry {
            id: Uuid::now_v7(),
            actor: actor.map(|a| a.staff.id),
            approver: None,
            device: actor.map(|a| a.device.id),
            action,
            target: target.into(),
            before: json(changes.before),
            after: json(changes.after),
            business_date: self.date,
            at: self.now,
        }
    }
}

/// What the log keeps about a dish, in a fixed order.
pub(crate) fn dish_values(dish: &DishDraft) -> Vec<(String, String)> {
    let allergens = dish.allergens.as_ref().map(|list| list.join(", "));
    let values = [
        ("name", dish.name.clone()),
        ("price_sen", dish.price.sen().to_string()),
        ("description", dish.description.clone()),
        ("halal_status", dish.halal.as_str().into()),
        // "Not recorded" and "none" are different answers.
        ("allergens", allergens.unwrap_or_else(|| "?".into())),
        ("tax_class", dish.tax_class.as_str().into()),
        ("remarks", dish.remarks.clone()),
        ("note_chips", dish.note_chips.join(", ")),
        ("tags", dish.tags.join(", ")),
        ("prep_minutes", dish.prep_minutes.to_string()),
        ("photo_url", dish.photo_url.clone().unwrap_or_default()),
        ("best_seller", dish.is_best_seller.to_string()),
        ("today_special", dish.is_today_special.to_string()),
        ("available", dish.is_available.to_string()),
    ];
    values.map(|(field, value)| (field.to_owned(), value)).into()
}

impl App {
    pub const AUDIT_PAGE: u64 = 100;

    /// One day of the log, newest first.
    pub async fn audit_page(
        &self,
        here: &Here,
        actor: &Actor,
        on: BusinessDate,
        before: Option<Uuid>,
    ) -> Result<Vec<AuditEntry>, AppError> {
        actor.must(domain::Permission::ManageOutlet)?;
        let session = self.uow.session().await?;
        Ok(session.audit().page(here.outlet.id, on, before, Self::AUDIT_PAGE).await?)
    }
}
