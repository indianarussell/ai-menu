//! What is stored as JSON inside a row: things that are only read and written
//! together with that row, and never searched. Names are short and fixed. A
//! field added later needs `#[serde(default)]`, so older rows still load.

use domain::{
    Choice, ChoiceId, ComboSlot, DishId, GroupId, LineChoice, LineId, MoneySen, RepoError,
    Selection, TicketLine, Translated,
};
use sea_orm::entity::prelude::Uuid;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use super::{corrupt, parsed};

pub(crate) fn write(value: &impl Serialize) -> String {
    // These types hold only strings, numbers, lists and IDs, so this can't fail.
    serde_json::to_string(value).unwrap_or_default()
}

pub(crate) fn read<T: DeserializeOwned>(column: &str, raw: &str) -> Result<T, RepoError> {
    // The value itself may be long, and the error names the place in it.
    serde_json::from_str(raw).map_err(|error| corrupt(column, error))
}

pub(crate) fn read_or_default<T: DeserializeOwned + Default>(
    column: &str,
    raw: Option<&str>,
) -> Result<T, RepoError> {
    raw.map_or_else(|| Ok(T::default()), |raw| read(column, raw))
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Names {
    ms: String,
    zh: String,
}

impl From<&Translated> for Names {
    fn from(t: &Translated) -> Self {
        Self { ms: t.ms.clone(), zh: t.zh.clone() }
    }
}

impl From<Names> for Translated {
    fn from(names: Names) -> Self {
        Self { ms: names.ms, zh: names.zh }
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct ChoiceRow {
    id: Uuid,
    name: String,
    name_in: Names,
    price_sen: i64,
    is_available: bool,
}

impl From<&Choice> for ChoiceRow {
    fn from(c: &Choice) -> Self {
        Self {
            id: c.id.0,
            name: c.name.clone(),
            name_in: (&c.name_in).into(),
            price_sen: c.price.sen(),
            is_available: c.is_available,
        }
    }
}

impl From<ChoiceRow> for Choice {
    fn from(row: ChoiceRow) -> Self {
        Self {
            id: ChoiceId(row.id),
            name: row.name,
            name_in: row.name_in.into(),
            price: MoneySen::new(row.price_sen),
            is_available: row.is_available,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct SlotRow {
    name: String,
    name_in: Names,
    dishes: Vec<Uuid>,
}

impl From<&ComboSlot> for SlotRow {
    fn from(slot: &ComboSlot) -> Self {
        Self {
            name: slot.name.clone(),
            name_in: (&slot.name_in).into(),
            dishes: slot.dishes.iter().map(|dish| dish.0).collect(),
        }
    }
}

impl From<SlotRow> for ComboSlot {
    fn from(row: SlotRow) -> Self {
        Self {
            name: row.name,
            name_in: row.name_in.into(),
            dishes: row.dishes.into_iter().map(DishId).collect(),
        }
    }
}

/// `menu_items.extras`
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct DishExtras {
    pub name_in: Names,
    pub description_in: Names,
    pub sizes: Vec<ChoiceRow>,
    pub groups: Vec<Uuid>,
    pub combo: Vec<SlotRow>,
}

/// `option_groups.choices`
#[derive(Serialize, Deserialize)]
pub(crate) struct GroupBody {
    pub name_in: Names,
    pub choices: Vec<ChoiceRow>,
}

/// `basket_lines.wanted`
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct WantedRow {
    size: Option<Uuid>,
    options: Vec<Uuid>,
    parts: Vec<Uuid>,
}

impl From<&Selection> for WantedRow {
    fn from(s: &Selection) -> Self {
        Self {
            size: s.size.map(|id| id.0),
            options: s.options.iter().map(|id| id.0).collect(),
            parts: s.parts.iter().map(|id| id.0).collect(),
        }
    }
}

impl From<WantedRow> for Selection {
    fn from(row: WantedRow) -> Self {
        Self {
            size: row.size.map(ChoiceId),
            options: row.options.into_iter().map(ChoiceId).collect(),
            parts: row.parts.into_iter().map(DishId).collect(),
        }
    }
}

/// One entry of `order_line_items.choices`
#[derive(Serialize, Deserialize)]
pub(crate) struct LineChoiceRow {
    kind: String,
    id: Uuid,
    name: String,
    price_sen: i64,
}

impl From<&LineChoice> for LineChoiceRow {
    fn from(c: &LineChoice) -> Self {
        let kind = c.kind.as_str().to_owned();
        Self { kind, id: c.id, name: c.name.clone(), price_sen: c.price.sen() }
    }
}

impl TryFrom<LineChoiceRow> for LineChoice {
    type Error = RepoError;

    fn try_from(row: LineChoiceRow) -> Result<Self, RepoError> {
        Ok(Self {
            kind: parsed("order_line_items.choices", &row.kind)?,
            id: row.id,
            name: row.name,
            price: MoneySen::new(row.price_sen),
        })
    }
}

/// One entry of `kitchen_tickets.lines`
#[derive(Serialize, Deserialize)]
pub(crate) struct TicketLineRow {
    line: Uuid,
    part: u32,
    dish: Uuid,
    name: String,
    details: Vec<String>,
    note: String,
    quantity: u32,
    is_changed: bool,
    is_struck: bool,
}

impl From<&TicketLine> for TicketLineRow {
    fn from(l: &TicketLine) -> Self {
        Self {
            line: l.line.0,
            part: l.part,
            dish: l.dish.0,
            name: l.name.clone(),
            details: l.details.clone(),
            note: l.note.clone(),
            quantity: l.quantity,
            is_changed: l.is_changed,
            is_struck: l.is_struck,
        }
    }
}

impl From<TicketLineRow> for TicketLine {
    fn from(row: TicketLineRow) -> Self {
        Self {
            line: LineId(row.line),
            part: row.part,
            dish: DishId(row.dish),
            name: row.name,
            details: row.details,
            note: row.note,
            quantity: row.quantity,
            is_changed: row.is_changed,
            is_struck: row.is_struck,
        }
    }
}

/// `option_groups` keeps its own ID and limits in columns.
pub(crate) fn group_ids(ids: Vec<Uuid>) -> Vec<GroupId> {
    ids.into_iter().map(GroupId).collect()
}
