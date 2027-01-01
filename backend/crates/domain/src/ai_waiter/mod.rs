//! What the AI Waiter may do. The model only proposes; everything here is
//! checked against the live menu before a diner sees it.

mod prompt;
mod rules;
mod safety;
mod words;

use crate::{Dish, DishId, Language, MoneySen, Mood};

pub use prompt::build as build_prompt;
pub use rules::answer as answer_by_rules;
pub use safety::is_safety_question;

pub const MAX_MESSAGE: usize = 500;
const MAX_QUANTITY: u32 = 20;
const MAX_SUGGESTIONS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    pub condition: String,
    pub mood: Mood,
    pub temp_c: i32,
    pub humidity: i32,
    pub location_label: String,
    /// False when the weather service didn't answer and this is a guess.
    pub is_live: bool,
}

/// One line of the diner's basket, as their phone sent it.
#[derive(Clone, Debug)]
pub struct BasketItem {
    pub line_id: String,
    pub dish: DishId,
    pub quantity: u32,
    pub note: String,
}

pub struct Context<'a> {
    /// What the diner reads the menu in.
    pub language: Language,
    pub outlet_name: &'a str,
    pub table_label: &'a str,
    pub local_time: &'a str,
    pub weather: &'a Weather,
    /// The whole live menu as diners see it, sold-out dishes included.
    pub menu: &'a [Dish],
    pub basket: &'a [BasketItem],
    /// Dishes this phone was shown in the last few minutes, newest first.
    pub recent: &'a [DishId],
}

/// A tool call as the model wrote it. Dish codes are the `D1`, `D2` codes from
/// the prompt, so a made-up dish can't match anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Proposal {
    Add { code: String, quantity: i64, note: String },
    Remove { code: String, quantity: Option<i64> },
    Suggest { codes: Vec<String> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    pub dish: DishId,
    pub name: String,
    pub unit_price: MoneySen,
    pub quantity: u32,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed {
    pub line_id: String,
    pub name: String,
    pub unit_price: MoneySen,
    pub quantity: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub text: String,
    pub added: Vec<Added>,
    pub removed: Vec<Removed>,
    pub suggested: Vec<DishId>,
    /// Asked for, but the diner has to choose a size or an option first. Shown
    /// as cards, never put in the basket.
    pub to_choose: Vec<DishId>,
}

impl Reply {
    fn add(&mut self, dish: &Dish, quantity: u32, note: &str, context: &Context<'_>) {
        if !dish.needs_a_choice(context.menu) {
            self.added.push(added(dish, quantity, note, context));
        } else if !self.to_choose.contains(&dish.id) {
            self.to_choose.push(dish.id);
        }
    }

    /// Dishes that need a choice come first among the cards.
    fn finish(&mut self, context: &Context<'_>) {
        let picked = std::mem::take(&mut self.suggested);
        self.suggested.clone_from(&self.to_choose);
        let others = picked.into_iter().filter(|dish| !self.to_choose.contains(dish));
        self.suggested.extend(others);
        self.suggested.retain(|id| context.menu.iter().any(|dish| dish.id == *id));
        self.suggested.truncate(MAX_SUGGESTIONS);
    }

    fn ask_to_choose(&self, context: &Context<'_>) -> Option<String> {
        let dishes = context.menu.iter().filter(|dish| self.to_choose.contains(&dish.id));
        let names: Vec<&str> = dishes.map(|dish| words::name(dish, context.language)).collect();
        (!names.is_empty()).then(|| words::choose_first(&names.join(", "), context.language))
    }
}

/// Turns the model's answer into one we stand behind. Unknown, sold-out and
/// impossible proposals are dropped, and prices come from the menu.
pub fn accept_proposals(text: &str, proposals: &[Proposal], context: &Context<'_>) -> Reply {
    let by_code = |code: &str| {
        let index: usize = code.trim().strip_prefix('D')?.parse().ok()?;
        context.menu.get(index.checked_sub(1)?)
    };
    let mut reply = Reply::default();
    for proposal in proposals {
        match proposal {
            Proposal::Add { code, quantity, note } => {
                if let Some(dish) = by_code(code).filter(|d| d.details.is_available)
                    && let Ok(quantity) = u32::try_from(*quantity)
                    && (1..=MAX_QUANTITY).contains(&quantity)
                {
                    reply.add(dish, quantity, note, context);
                }
            }
            Proposal::Remove { code, quantity } => {
                if let Some(dish) = by_code(code) {
                    let limit = quantity.and_then(|q| u32::try_from(q).ok()).filter(|q| *q > 0);
                    take_out(&mut reply.removed, context, dish, limit);
                }
            }
            Proposal::Suggest { codes } => {
                for dish in codes.iter().filter_map(|c| by_code(c)) {
                    if dish.details.is_available && !reply.suggested.contains(&dish.id) {
                        reply.suggested.push(dish.id);
                    }
                }
            }
        }
    }
    if !reply.added.is_empty() {
        reply.suggested.clear();
    }
    reply.finish(context);

    let mut text: String = text.trim().chars().take(600).collect();
    // The model is told not to talk about halal or allergies. If it does
    // anyway, its words are thrown away, whatever they say.
    reply.text = if text.is_empty() || safety::mentions_safety(&text) {
        rules::confirmation(&reply, context)
    } else {
        // The model may say it added something that still needs a choice.
        if let Some(ask) = reply.ask_to_choose(context) {
            text.push_str("\n\n");
            text.push_str(&ask);
        }
        text
    };
    reply
}

fn added(dish: &Dish, quantity: u32, note: &str, context: &Context<'_>) -> Added {
    Added {
        dish: dish.id,
        name: words::name(dish, context.language).to_owned(),
        unit_price: dish.details.price,
        quantity,
        note: note.trim().chars().take(100).collect(),
    }
}

/// Removes up to `limit` of a dish, or all of it, newest basket line first.
fn take_out(removed: &mut Vec<Removed>, context: &Context<'_>, dish: &Dish, limit: Option<u32>) {
    let mut left = limit.unwrap_or(u32::MAX);
    for line in context.basket.iter().rev().filter(|line| line.dish == dish.id) {
        if left == 0 || removed.iter().any(|r| r.line_id == line.line_id) {
            continue;
        }
        let quantity = line.quantity.min(left);
        left -= quantity;
        removed.push(Removed {
            line_id: line.line_id.clone(),
            name: words::name(dish, context.language).to_owned(),
            unit_price: dish.details.price,
            quantity,
        });
    }
}

#[cfg(test)]
mod tests;
