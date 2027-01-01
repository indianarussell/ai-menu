use domain::{AuditAction, AuditEntry, BusinessDate, Choice, Dish, DishDraft};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{Actor, App, AppError, Here, menu::Book};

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

/// "Small RM 5.00, Large RM 7.00", with what is sold out in brackets.
pub(crate) fn choice_values(choices: &[Choice]) -> String {
    let words = choices.iter().map(|choice| {
        let text = format!("{} {}", choice.name, choice.price);
        if choice.is_available { text } else { format!("({text})") }
    });
    words.collect::<Vec<_>>().join(", ")
}

/// What the log keeps about a dish, in a fixed order. `book` knows the names
/// behind the IDs.
pub(crate) fn dish_values(dish: &DishDraft, book: &Book) -> Vec<(String, String)> {
    let combo = dish.combo.iter().map(|slot| {
        let find = |id| book.dishes.iter().find(|dish: &&Dish| dish.id == id);
        let dishes = slot.dishes.iter().filter_map(|id| find(*id));
        let names: Vec<&str> = dishes.map(|dish| dish.details.name.as_str()).collect();
        format!("{}: {}", slot.name, names.join(" / "))
    });
    let combo: Vec<String> = combo.collect();
    let groups = dish.groups.iter().filter_map(|id| book.groups.iter().find(|g| g.id == *id));
    let groups: Vec<&str> = groups.map(|group| group.name.as_str()).collect();
    let station = dish.station.and_then(|id| book.stations.iter().find(|s| s.id == id));
    let allergens = dish.allergens.as_ref().map(|list| list.join(", "));
    let values = [
        ("name", dish.name.clone()),
        ("price_sen", dish.price.sen().to_string()),
        ("sizes", choice_values(&dish.sizes)),
        ("options", groups.join(", ")),
        ("combo", combo.join("; ")),
        ("station", station.map(|station| station.name.clone()).unwrap_or_default()),
        ("name_ms", dish.name_in.ms.clone()),
        ("name_zh", dish.name_in.zh.clone()),
        ("description_ms", dish.description_in.ms.clone()),
        ("description_zh", dish.description_in.zh.clone()),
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
