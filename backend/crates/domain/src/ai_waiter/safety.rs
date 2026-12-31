//! Halal and allergy questions. A wrong answer can hurt someone, so these
//! never reach the model: the reply comes from what staff recorded, or says
//! that nothing is recorded.

use super::{Context, Reply, rules};
use crate::HalalStatus;

const HALAL_WORDS: [&str; 12] = [
    "halal", "haram", "pork", "bacon", "lard", "alcohol", "muslim", "babi", "arak", "清真", "猪",
    "酒精",
];
const ALLERGY_WORDS: [&str; 22] = [
    "allerg",
    "alergi",
    "alahan",
    "intoleran",
    "celiac",
    "coeliac",
    "gluten",
    "peanut",
    "kacang",
    "lactose",
    "dairy",
    "shellfish",
    "epipen",
    "anaphyla",
    "safe for",
    "safe to eat",
    "selamat",
    "contain",
    "过敏",
    "花生",
    "麸质",
    "乳糖",
];

pub fn is_safety_question(message: &str) -> bool {
    mentions_safety(message)
}

pub(super) fn mentions_safety(text: &str) -> bool {
    let text = text.to_lowercase();
    HALAL_WORDS.iter().chain(&ALLERGY_WORDS).any(|word| text.contains(word))
}

pub(super) fn answer(message: &str, context: &Context<'_>) -> Reply {
    let lower = message.to_lowercase();
    let named = rules::find_dishes(&lower, context.menu);
    let about_halal = HALAL_WORDS.iter().any(|word| lower.contains(word));
    let about_allergy = !about_halal || ALLERGY_WORDS.iter().any(|word| lower.contains(word));

    let mut parts = Vec::new();
    if about_halal {
        parts.push(halal(&named, context));
    }
    if about_allergy {
        parts.push(allergy(&named));
    }
    Reply { text: parts.join("\n\n"), ..Reply::default() }
}

fn halal(named: &[&crate::Dish], context: &Context<'_>) -> String {
    if let [dish] = named {
        let name = &dish.details.name;
        return match dish.details.halal {
            HalalStatus::Certified => format!("{name} is recorded as halal certified."),
            HalalStatus::MuslimFriendly => format!(
                "{name} is recorded as Muslim-friendly, but not as halal certified. Please ask our staff if you'd like to know more."
            ),
            HalalStatus::NonHalal => format!("{name} is recorded as not halal."),
            HalalStatus::Unspecified => format!(
                "The halal status of {name} isn't recorded, so I can't tell you. Please ask our staff."
            ),
        };
    }
    let count = context.menu.iter().filter(|d| d.details.halal.matches_halal_filter()).count();
    if count == 0 {
        "Halal status isn't recorded for our dishes, so I can't tell you. Please ask our staff."
            .into()
    } else {
        format!(
            "{count} of our dishes have a recorded halal or Muslim-friendly status. Tap Halal/No Pork on the menu to see them, and please ask our staff about any other dish."
        )
    }
}

fn allergy(named: &[&crate::Dish]) -> String {
    const ASK: &str = "Please tell our staff about any allergy before you order. I can't promise that a dish is safe.";
    let facts: Vec<String> = named
        .iter()
        .map(|dish| {
            let name = &dish.details.name;
            match &dish.details.allergens {
                None => format!("Allergens for {name} aren't recorded."),
                Some(list) if list.is_empty() => {
                    format!("No allergens are listed for {name}, but the list may not be complete.")
                }
                Some(list) => format!("Allergens recorded for {name}: {}.", list.join(", ")),
            }
        })
        .collect();
    if facts.is_empty() { ASK.into() } else { format!("{} {ASK}", facts.join(" ")) }
}
