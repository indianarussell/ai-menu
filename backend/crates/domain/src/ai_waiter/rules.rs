//! The built-in waiter: no model, no network. Used when the model is slow,
//! down, switched off or over its limit.

use super::{Added, Context, MAX_SUGGESTIONS, Reply, added, safety, take_out};
use crate::{Dish, Mood};

const NOTES: [&str; 16] = [
    "less spicy",
    "extra spicy",
    "not spicy",
    "extra sambal",
    "sambal on side",
    "no belacan",
    "less sweet",
    "no sugar",
    "less ice",
    "no ice",
    "no onion",
    "extra lime",
    "no nuts",
    "extra crispy",
    "extra sauce",
    "no chilli",
];
const ORDER_WORDS: [&str; 13] = [
    "add",
    "order",
    "give me",
    "get me",
    "i want",
    "i'd like",
    "id like",
    "put",
    "bring",
    "i'll have",
    "take",
    "nak",
    "tambah",
];
const ACCEPT_WORDS: [&str; 10] =
    ["yes", "yeah", "sure", "ok", "okay", "add them", "add those", "add it", "sounds good", "ya"];
const REMOVE_WORDS: [&str; 7] =
    ["remove", "delete", "take off", "take out", "drop", "cancel", "buang"];

pub fn answer(message: &str, context: &Context<'_>) -> Reply {
    let text = message.trim().to_lowercase();
    let in_stock: Vec<&Dish> = context.menu.iter().filter(|d| d.details.is_available).collect();

    if has_any(&text, &REMOVE_WORDS) && !context.basket.is_empty() {
        let mut reply = Reply::default();
        for (dish, quantity) in find_dishes_with_quantity(&text, context.menu.iter()) {
            take_out(&mut reply.removed, context, dish, quantity);
        }
        if !reply.removed.is_empty() {
            reply.text = confirmation(&reply, context.table_label);
            return reply;
        }
    }

    let accepts = !context.recent.is_empty() && has_any(&text, &ACCEPT_WORDS);
    if has_any(&text, &ORDER_WORDS) || accepts {
        let mut reply = Reply { added: order_items(&text, &in_stock), ..Reply::default() };
        if reply.added.is_empty() && accepts {
            let recent = in_stock.iter().filter(|d| context.recent.contains(&d.id));
            reply.added = recent.take(MAX_SUGGESTIONS).map(|d| added(d, 1, "")).collect();
        }
        if !reply.added.is_empty() {
            reply.text = confirmation(&reply, context.table_label);
            if safety::is_safety_question(&text) {
                reply.text.push_str(" Please tell our staff about any allergy before you send it.");
            }
            return reply;
        }
    }

    if safety::is_safety_question(&text) {
        return safety::answer(&text, context);
    }

    let mood = context.weather.mood;
    let has = |words: &[&str]| has_any(&text, words);
    let (line, picks): (String, Vec<&Dish>) = if has(&[
        "popular",
        "best",
        "famous",
        "signature",
        "top",
    ]) {
        (
            "These are the dishes regulars order most. Tap + Add below, or ask me to add them."
                .into(),
            in_stock.iter().copied().filter(|d| d.details.is_best_seller).collect(),
        )
    } else if has(&["special", "specials", "chef", "today", "new"]) {
        (
            "Fresh from today's specials board. Tap + Add below to put one in your basket.".into(),
            in_stock.iter().copied().filter(|d| d.details.is_today_special).collect(),
        )
    } else if has(&["vegetarian", "veggie", "veg", "meatless", "sayur"]) {
        (
            "Here are our vegetarian dishes. Tap + Add below to order.".into(),
            tagged(&in_stock, "Vegetarian"),
        )
    } else if has(&["spicy", "pedas", "sambal"]) {
        ("Craving some heat? These are our spicy favourites.".into(), tagged(&in_stock, "Spicy"))
    } else if has(&[
        "weather",
        "outside",
        "rain",
        "rainy",
        "hot",
        "cold",
        "cool",
        "sunny",
        "evening",
        "recommend",
        "suggest",
    ]) {
        (
            format!(
                "For {} ({}°C), these hit the spot. Tap + Add below, or ask me to add them.",
                context.weather.condition, context.weather.temp_c
            ),
            for_mood(&in_stock, mood),
        )
    } else {
        (
            format!(
                "I can help Table {} with weather picks, specials or quick ordering. Try \"I want something spicy and a cold drink\".",
                context.table_label
            ),
            for_mood(&in_stock, mood),
        )
    };
    let picks = if picks.is_empty() { in_stock } else { picks };
    let suggested = picks.iter().take(MAX_SUGGESTIONS).map(|d| d.id).collect();
    Reply { text: line, suggested, ..Reply::default() }
}

/// Plain words for what was done. Also used when the model stays silent.
pub(super) fn confirmation(reply: &Reply, table: &str) -> String {
    let mut parts = Vec::new();
    if !reply.added.is_empty() {
        let list: Vec<String> = reply
            .added
            .iter()
            .map(|a| {
                let note = if a.note.is_empty() { String::new() } else { format!(" ({})", a.note) };
                format!("{}× {}{note}", a.quantity, a.name)
            })
            .collect();
        parts.push(format!("Added {} to your Table {table} basket.", list.join(", ")));
    }
    if !reply.removed.is_empty() {
        let list: Vec<String> =
            reply.removed.iter().map(|r| format!("{}× {}", r.quantity, r.name)).collect();
        parts.push(format!("Removed {} from your basket.", list.join(", ")));
    }
    if parts.is_empty() {
        parts.push(if reply.suggested.is_empty() {
            "Tell me what you're craving, your spice level or your budget, and I'll help you choose. For halal or allergy questions, please ask our staff.".into()
        } else {
            "Here are a few you might like.".into()
        });
    }
    parts.join(" ")
}

fn order_items(text: &str, in_stock: &[&Dish]) -> Vec<Added> {
    let mut found: Vec<(&Dish, u32, String)> = Vec::new();
    let clauses = clauses(text);
    for clause in &clauses {
        let note = note_in(clause);
        let words = words(clause);
        let quantity = |default: u32| first_number(&words).unwrap_or(default);

        let picks: Vec<(&Dish, u32)> = if contains_words(clause, "best seller") {
            let sellers = in_stock.iter().copied().filter(|d| d.details.is_best_seller);
            sellers.take(quantity(1).min(3) as usize).map(|d| (d, 1)).collect()
        } else {
            let named = find_dishes_with_quantity(clause, in_stock.iter().copied());
            if !named.is_empty() {
                named.into_iter().map(|(d, q)| (d, q.unwrap_or(1))).collect()
            } else if words.iter().any(|w| ["drink", "drinks", "tea", "minuman"].contains(w)) {
                let cold = words.iter().any(|w| ["cold", "iced", "ice", "sejuk"].contains(w));
                let mood = if cold { Mood::Hot } else { Mood::Rainy };
                drink_for(in_stock, mood).map(|d| (d, quantity(1))).into_iter().collect()
            } else if words.iter().any(|w| ["spicy", "pedas"].contains(w)) && note.is_empty() {
                tagged(in_stock, "Spicy").first().map(|d| (*d, 1)).into_iter().collect()
            } else {
                vec![]
            }
        };
        for (dish, quantity) in picks {
            match found.iter_mut().find(|(d, _, n)| d.id == dish.id && *n == note) {
                Some(entry) => entry.1 += quantity,
                None => found.push((dish, quantity, note.clone())),
            }
        }
    }
    found
        .into_iter()
        .map(|(dish, quantity, note)| added(dish, quantity.clamp(1, 20), &note))
        .collect()
}

fn drink_for<'a>(in_stock: &[&'a Dish], mood: Mood) -> Option<&'a Dish> {
    let drinks = in_stock.iter().copied().filter(|d| {
        ["iced-tea", "espresso", "hot-tea", "coffee"].contains(&d.details.icon.as_str())
            && d.details.moods.contains(&mood)
    });
    drinks.max_by_key(|d| (d.details.is_best_seller, d.details.moods.len() == 1))
}

fn tagged<'a>(dishes: &[&'a Dish], tag: &str) -> Vec<&'a Dish> {
    dishes.iter().copied().filter(|d| d.details.tags.iter().any(|t| t == tag)).collect()
}

/// Dishes that suit only this weather come first.
fn for_mood<'a>(dishes: &[&'a Dish], mood: Mood) -> Vec<&'a Dish> {
    let mut picks: Vec<&Dish> =
        dishes.iter().copied().filter(|d| d.details.moods.contains(&mood)).collect();
    picks.sort_by_key(|d| d.details.moods.len());
    picks
}

pub(super) fn find_dishes<'a>(text: &str, menu: &'a [Dish]) -> Vec<&'a Dish> {
    find_dishes_with_quantity(text, menu.iter()).into_iter().map(|(dish, _)| dish).collect()
}

/// The best match in each part of the message. The longest name or alias wins,
/// so "chicken melt" isn't read as any other chicken.
fn find_dishes_with_quantity<'a>(
    text: &str,
    menu: impl Iterator<Item = &'a Dish> + Clone,
) -> Vec<(&'a Dish, Option<u32>)> {
    let mut found: Vec<(&Dish, Option<u32>)> = Vec::new();
    for clause in clauses(text) {
        let best = menu
            .clone()
            .flat_map(|dish| {
                let names = std::iter::once(&dish.details.name).chain(&dish.details.aliases);
                names.map(move |name| (dish, name.to_lowercase()))
            })
            .filter(|(_, term)| contains_words(&clause, term))
            .max_by_key(|(_, term)| term.len());
        if let Some((dish, term)) = best {
            let before = clause.find(&term).map_or("", |at| &clause[..at]);
            let quantity = quantity_before(&words(before), &dish.details.name);
            if !found.iter().any(|(d, _)| d.id == dish.id) {
                found.push((dish, quantity));
            }
        }
    }
    found
}

/// The number just before a dish. In "2 iced teh tarik" the alias found is only
/// "teh tarik", so words from the dish's own name may stand in between, and so
/// may words like "cups of".
fn quantity_before(before: &[&str], dish_name: &str) -> Option<u32> {
    const BETWEEN: [&str; 14] = [
        "more", "of", "cup", "cups", "glass", "glasses", "plate", "plates", "bowl", "bowls",
        "lagi", "gelas", "pinggan", "mangkuk",
    ];
    let dish_name = dish_name.to_lowercase();
    let name = words(&dish_name);
    before
        .iter()
        .rev()
        .find(|word| !name.contains(word) && !BETWEEN.contains(word))
        .and_then(|word| number(word))
}

fn clauses(text: &str) -> Vec<String> {
    let mut text = text.to_lowercase();
    for joiner in [" and ", " plus ", " dan ", " & ", "，", "、", "和"] {
        text = text.replace(joiner, ",");
    }
    text.split(',').map(str::trim).filter(|c| !c.is_empty()).map(str::to_owned).collect()
}

fn note_in(clause: &str) -> String {
    NOTES.iter().find(|note| clause.contains(*note)).map_or_else(String::new, |note| {
        let (first, rest) = note.split_at(1);
        first.to_uppercase() + rest
    })
}

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect()
}

/// Whole words only, so "ok" doesn't match "smoked". Chinese has no spaces, so
/// there a plain search is right.
fn contains_words(text: &str, phrase: &str) -> bool {
    if !phrase.is_ascii() {
        return text.contains(phrase);
    }
    let (text, phrase) = (words(text), words(phrase));
    !phrase.is_empty()
        && text.windows(phrase.len()).any(|window| {
            let (last, head) = (phrase.len() - 1, &phrase[..phrase.len() - 1]);
            window[..last] == *head
                && (window[last] == phrase[last]
                    || window[last].strip_suffix('s') == Some(phrase[last]))
        })
}

fn has_any(text: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| contains_words(text, phrase))
}

fn first_number(words: &[&str]) -> Option<u32> {
    words.iter().find_map(|word| number(word))
}

fn number(word: &str) -> Option<u32> {
    const NAMES: [(&str, u32); 13] = [
        ("a", 1),
        ("an", 1),
        ("one", 1),
        ("two", 2),
        ("three", 3),
        ("four", 4),
        ("five", 5),
        ("six", 6),
        ("satu", 1),
        ("dua", 2),
        ("tiga", 3),
        ("empat", 4),
        ("lima", 5),
    ];
    let digits = word.strip_suffix('x').unwrap_or(word);
    digits
        .parse()
        .ok()
        .filter(|n| *n > 0)
        .or_else(|| NAMES.iter().find(|(name, _)| *name == word).map(|(_, n)| *n))
}
