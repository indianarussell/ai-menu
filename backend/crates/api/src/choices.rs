//! Sizes, options and combos in the API, shared by the menu, the basket and
//! orders.

use domain::{Choice, ChoiceId, DishId, LineChoice, MoneySen, Selection, Translated};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::menu::api_enum;

api_enum!(LanguageCode from domain::Language { En, Ms, Zh });
api_enum!(ChoiceKind from domain::ChoiceKind { Size, Option, Part });

/// Empty means nobody has written it. Show the English then.
#[derive(Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct Names {
    #[serde(default)]
    pub ms: String,
    #[serde(default)]
    pub zh: String,
}

impl From<Translated> for Names {
    fn from(t: Translated) -> Self {
        Self { ms: t.ms, zh: t.zh }
    }
}

impl From<Names> for Translated {
    fn from(names: Names) -> Self {
        Self { ms: names.ms, zh: names.zh }
    }
}

/// A size at its full price, or an option at what it adds.
#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChoiceBody {
    /// The editor makes one up for a new choice.
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub name_in: Names,
    pub price_sen: i64,
    pub is_available: bool,
}

impl From<Choice> for ChoiceBody {
    fn from(c: Choice) -> Self {
        Self {
            id: c.id.0,
            name: c.name,
            name_in: c.name_in.into(),
            price_sen: c.price.sen(),
            is_available: c.is_available,
        }
    }
}

impl From<ChoiceBody> for Choice {
    fn from(body: ChoiceBody) -> Self {
        Self {
            id: ChoiceId(body.id),
            name: body.name,
            name_in: body.name_in.into(),
            price: MoneySen::new(body.price_sen),
            is_available: body.is_available,
        }
    }
}

/// What was picked for one dish. Leave it out when there is nothing to choose.
#[derive(Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Wanted {
    pub size_id: Option<Uuid>,
    pub option_ids: Vec<Uuid>,
    /// One dish for each part of a combo, in the combo's order.
    pub part_ids: Vec<Uuid>,
}

impl From<Selection> for Wanted {
    fn from(s: Selection) -> Self {
        Self {
            size_id: s.size.map(|id| id.0),
            option_ids: s.options.into_iter().map(|id| id.0).collect(),
            part_ids: s.parts.into_iter().map(|id| id.0).collect(),
        }
    }
}

impl From<Wanted> for Selection {
    fn from(wanted: Wanted) -> Self {
        Self {
            size: wanted.size_id.map(ChoiceId),
            options: wanted.option_ids.into_iter().map(ChoiceId).collect(),
            parts: wanted.part_ids.into_iter().map(DishId).collect(),
        }
    }
}

/// A choice on a basket or order line, named as it was when it was made.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LineChoiceBody {
    pub kind: ChoiceKind,
    /// The size, the option, or the dish that is part of a combo.
    pub id: Uuid,
    pub name: String,
    /// What it added. Already in the line's price.
    pub price_sen: i64,
}

impl From<LineChoice> for LineChoiceBody {
    fn from(c: LineChoice) -> Self {
        Self { kind: c.kind.into(), id: c.id, name: c.name, price_sen: c.price.sen() }
    }
}
