//! Halal and allergy questions. A wrong answer can hurt someone, so these
//! never reach the model: the reply comes from what staff recorded, or says
//! that nothing is recorded.

use super::{Context, Reply, rules, words};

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
    let language = context.language;
    if about_halal {
        parts.push(if let [dish] = named.as_slice() {
            words::halal(dish, language)
        } else {
            let dishes = context.menu.iter();
            let count = dishes.filter(|d| d.details.halal.matches_halal_filter()).count();
            words::halal_in_general(count, language)
        });
    }
    if about_allergy {
        let mut facts: Vec<String> =
            named.iter().map(|dish| words::allergens(dish, language)).collect();
        facts.push(words::ask_about_allergy(language));
        parts.push(facts.join(" "));
    }
    Reply { text: parts.join("\n\n"), ..Reply::default() }
}
