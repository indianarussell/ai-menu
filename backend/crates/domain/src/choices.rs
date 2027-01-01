//! Sizes, paid extras and combos: what a diner may choose, and what it costs.

use uuid::Uuid;

use crate::{
    ChoiceId, Dish, DishId, DomainError, GroupId, MoneySen, OutletSettings,
    menu::{DishDraft, text_enum},
    text::{limited, required},
};

text_enum!(Language, "language" { En => "en", Ms => "ms", Zh => "zh" });

/// The Malay and Chinese wording. Empty means nobody has written it, and the
/// English shows instead.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Translated {
    pub ms: String,
    pub zh: String,
}

impl Translated {
    pub fn checked(&self, field: &'static str, max: usize) -> Result<Self, DomainError> {
        Ok(Self { ms: limited(field, &self.ms, max)?, zh: limited(field, &self.zh, max)? })
    }

    pub fn or<'a>(&'a self, language: Language, english: &'a str) -> &'a str {
        let found = match language {
            Language::En => "",
            Language::Ms => &self.ms,
            Language::Zh => &self.zh,
        };
        if found.is_empty() { english } else { found }
    }
}

/// One size of a dish, at its full price, or one thing in an option group, at
/// what it adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: ChoiceId,
    pub name: String,
    pub name_in: Translated,
    pub price: MoneySen,
    pub is_available: bool,
}

fn checked_choices(
    field: &'static str,
    choices: Vec<Choice>,
    max: usize,
) -> Result<Vec<Choice>, DomainError> {
    if choices.len() > max {
        return Err(DomainError::TooMany { field, max });
    }
    let mut names = std::collections::HashSet::new();
    let mut ids = std::collections::HashSet::new();
    choices
        .into_iter()
        .map(|choice| {
            let name = required(field, &choice.name, 80)?;
            let is_new = names.insert(name.to_lowercase()) && ids.insert(choice.id);
            if !is_new || choice.price < MoneySen::ZERO || choice.price > DishDraft::MAX_PRICE {
                return Err(DomainError::Invalid { field });
            }
            Ok(Choice { name_in: choice.name_in.checked(field, 80)?, name, ..choice })
        })
        .collect()
}

pub(crate) fn checked_sizes(sizes: Vec<Choice>) -> Result<Vec<Choice>, DomainError> {
    checked_choices("sizes", sizes, 10)
}

/// "Choose your egg" or "Extras". Many dishes can use the same group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionGroup {
    pub id: GroupId,
    pub name: String,
    pub name_in: Translated,
    /// Above 0, the diner has to choose before adding the dish.
    pub min: u32,
    pub max: u32,
    pub choices: Vec<Choice>,
    pub version: i32,
}

impl OptionGroup {
    pub fn checked(self) -> Result<Self, DomainError> {
        let choices = checked_choices("choices", self.choices, 30)?;
        let count = u32::try_from(choices.len()).unwrap_or(u32::MAX);
        if self.max == 0 || self.min > self.max || self.max > count {
            return Err(DomainError::Invalid { field: "how_many" });
        }
        Ok(Self {
            name: required("name", &self.name, 80)?,
            name_in: self.name_in.checked("name", 80)?,
            choices,
            ..self
        })
    }

    fn can_be_met(&self) -> bool {
        let in_stock = self.choices.iter().filter(|choice| choice.is_available).count();
        in_stock >= self.min as usize
    }
}

/// One part of a combo, such as "Drink". With one dish there is nothing to
/// choose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComboSlot {
    pub name: String,
    pub name_in: Translated,
    pub dishes: Vec<DishId>,
}

impl ComboSlot {
    pub const MAX: usize = 6;

    pub(crate) fn checked(self) -> Result<Self, DomainError> {
        let mut dishes = self.dishes;
        let mut seen = std::collections::HashSet::new();
        dishes.retain(|dish| seen.insert(*dish));
        if dishes.is_empty() || dishes.len() > 20 {
            return Err(DomainError::Invalid { field: "combo" });
        }
        Ok(Self {
            name: required("combo", &self.name, 60)?,
            name_in: self.name_in.checked("combo", 60)?,
            dishes,
        })
    }
}

/// What a diner picked, as IDs only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub size: Option<ChoiceId>,
    pub options: Vec<ChoiceId>,
    /// One dish for each part of a combo, in the combo's order.
    pub parts: Vec<DishId>,
}

text_enum!(ChoiceKind, "choice" {
    Size => "size",
    Option => "option",
    Part => "part",
});

/// A choice copied onto an order, so later menu changes never reach it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineChoice {
    pub kind: ChoiceKind,
    /// The size, the option, or the dish that is part of a combo.
    pub id: Uuid,
    pub name: String,
    /// What it added to the price. Zero for a size, whose price is the dish's.
    pub price: MoneySen,
}

impl Selection {
    /// What the kitchen makes: the parts of a combo, or else the dish itself.
    pub fn made_of(&self, dish: DishId) -> Vec<DishId> {
        if self.parts.is_empty() { vec![dish] } else { self.parts.clone() }
    }

    /// What was chosen for an ordered line, to order it again.
    pub fn of(choices: &[LineChoice]) -> Self {
        let ids = |kind| choices.iter().filter(move |c| c.kind == kind).map(|c| c.id);
        Self {
            size: ids(ChoiceKind::Size).next().map(ChoiceId),
            options: ids(ChoiceKind::Option).map(ChoiceId).collect(),
            parts: ids(ChoiceKind::Part).map(DishId).collect(),
        }
    }
}

/// Why a dish can't be ordered like this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    SoldOut,
    /// Fewer portions are left than were asked for.
    NotEnough,
    /// Something has to be chosen, or a choice has left the menu.
    ChooseAgain,
}

impl Refusal {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SoldOut => "sold_out",
            Self::NotEnough => "not_enough",
            Self::ChooseAgain => "choose_again",
        }
    }
}

/// The price of one, and what was chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub unit_price: MoneySen,
    pub choices: Vec<LineChoice>,
}

fn find(menu: &[Dish], id: DishId) -> Option<&Dish> {
    menu.iter().find(|dish| dish.id == id)
}

impl Dish {
    /// Checks a selection against the menu and prices it. `menu` must hold the
    /// dishes a combo is made of.
    pub fn choose(&self, wanted: &Selection, menu: &[Self]) -> Result<Chosen, Refusal> {
        let d = &self.details;
        if !d.is_available {
            return Err(Refusal::SoldOut);
        }
        let mut choices = Vec::new();
        let mut unit_price = d.price;
        match (wanted.size, d.sizes.is_empty()) {
            (None, true) => {}
            (Some(id), false) => {
                let size = d.sizes.iter().find(|s| s.id == id).ok_or(Refusal::ChooseAgain)?;
                if !size.is_available {
                    return Err(Refusal::SoldOut);
                }
                unit_price = size.price;
                choices.push(line_choice(ChoiceKind::Size, size, MoneySen::ZERO));
            }
            _ => return Err(Refusal::ChooseAgain),
        }

        let mut known = 0;
        for group in &self.groups {
            let picked: Vec<&Choice> =
                group.choices.iter().filter(|c| wanted.options.contains(&c.id)).collect();
            if picked.iter().any(|choice| !choice.is_available) {
                return Err(Refusal::SoldOut);
            }
            let count = u32::try_from(picked.len()).unwrap_or(u32::MAX);
            if !(group.min..=group.max).contains(&count) {
                return Err(Refusal::ChooseAgain);
            }
            known += picked.len();
            for choice in picked {
                unit_price =
                    unit_price.checked_add(choice.price).map_err(|_| Refusal::ChooseAgain)?;
                choices.push(line_choice(ChoiceKind::Option, choice, choice.price));
            }
        }
        // Also catches the same option sent twice.
        if known != wanted.options.len() || wanted.parts.len() != d.combo.len() {
            return Err(Refusal::ChooseAgain);
        }

        for (slot, id) in d.combo.iter().zip(&wanted.parts) {
            if !slot.dishes.contains(id) {
                return Err(Refusal::ChooseAgain);
            }
            let part = find(menu, *id).ok_or(Refusal::SoldOut)?;
            if !part.details.is_available {
                return Err(Refusal::SoldOut);
            }
            choices.push(LineChoice {
                kind: ChoiceKind::Part,
                id: id.0,
                name: part.details.name.clone(),
                price: MoneySen::ZERO,
            });
        }
        Ok(Chosen { unit_price, choices })
    }

    /// Whether at least one way to order it is left.
    pub fn can_be_ordered(&self, menu: &[Self]) -> bool {
        let d = &self.details;
        d.is_available
            && self.portions_left != Some(0)
            && (d.sizes.is_empty() || d.sizes.iter().any(|size| size.is_available))
            && self.groups.iter().all(OptionGroup::can_be_met)
            && d.combo.iter().all(|slot| slot.in_stock(menu).next().is_some())
    }

    /// Whether the diner has to choose something, so one tap isn't enough.
    pub fn needs_a_choice(&self, menu: &[Self]) -> bool {
        !self.details.sizes.is_empty()
            || self.groups.iter().any(|group| group.min > 0)
            || self.details.combo.iter().any(|slot| slot.in_stock(menu).nth(1).is_some())
    }

    /// The selection when there is nothing to choose.
    pub fn plain(&self, menu: &[Self]) -> Selection {
        let parts = self.details.combo.iter();
        Selection {
            parts: parts.filter_map(|slot| slot.in_stock(menu).next().map(|d| d.id)).collect(),
            ..Selection::default()
        }
    }

    /// A combo is served from dishes that need no choice of their own, because
    /// nobody would ask the diner for it.
    pub fn check_combo(&self, menu: &[Self]) -> Result<(), DomainError> {
        for id in self.details.combo.iter().flat_map(|slot| &slot.dishes) {
            let Some(part) = find(menu, *id) else { continue };
            if part.id == self.id || !part.details.combo.is_empty() || part.needs_a_choice(menu) {
                return Err(DomainError::Invalid { field: "combo" });
            }
        }
        Ok(())
    }
}

impl ComboSlot {
    fn in_stock<'a>(&'a self, menu: &'a [Dish]) -> impl Iterator<Item = &'a Dish> {
        let dishes = self.dishes.iter().filter_map(|id| find(menu, *id));
        dishes.filter(|dish| dish.details.is_available && dish.portions_left != Some(0))
    }
}

fn line_choice(kind: ChoiceKind, choice: &Choice, price: MoneySen) -> LineChoice {
    LineChoice { kind, id: choice.id.0, name: choice.name.clone(), price }
}

/// The menu as diners see it: a dish that can't be ordered is sold out, and
/// one with sizes shows its lowest price in stock.
pub fn as_shown(mut menu: Vec<Dish>) -> Vec<Dish> {
    let sold_out: Vec<DishId> =
        menu.iter().filter(|dish| !dish.can_be_ordered(&menu)).map(|dish| dish.id).collect();
    for dish in &mut menu {
        let d = &mut dish.details;
        let prices = d.sizes.iter().filter(|size| size.is_available).map(|size| size.price);
        d.price = prices.min().unwrap_or(d.price);
        d.is_available = !sold_out.contains(&dish.id);
    }
    menu
}

impl OutletSettings {
    /// A dish's name on kitchen tickets.
    pub fn kitchen_name<'a>(&self, dish: &'a Dish) -> &'a str {
        dish.details.name_in.or(self.kitchen_language, &dish.details.name)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::menu::tests::dish;

    pub(crate) fn choice(name: &str, price: i64) -> Choice {
        Choice {
            id: ChoiceId::generate(),
            name: name.into(),
            name_in: Translated::default(),
            price: MoneySen::new(price),
            is_available: true,
        }
    }

    pub(crate) fn group(name: &str, min: u32, max: u32, choices: Vec<Choice>) -> OptionGroup {
        OptionGroup {
            id: GroupId::generate(),
            name: name.into(),
            name_in: Translated::default(),
            min,
            max,
            choices,
            version: 1,
        }
    }

    fn slot(name: &str, dishes: &[&Dish]) -> ComboSlot {
        ComboSlot {
            name: name.into(),
            name_in: Translated::default(),
            dishes: dishes.iter().map(|dish| dish.id).collect(),
        }
    }

    #[test]
    fn modifier_price_reaches_total() {
        let mut kopi = dish("Kopi", 500);
        kopi.details.sizes = vec![choice("Small", 500), choice("Large", 700)];
        let egg = group("Egg", 1, 1, vec![choice("Soft", 0), choice("Hard", 0)]);
        let extras = group("Extras", 0, 2, vec![choice("Toast", 200), choice("Kaya", 150)]);
        let large = kopi.details.sizes[1].id;
        let (soft, toast, kaya) = (egg.choices[0].id, extras.choices[0].id, extras.choices[1].id);
        kopi.groups = vec![egg, extras];

        let wanted =
            Selection { size: Some(large), options: vec![kaya, soft, toast], parts: vec![] };
        let chosen = kopi.choose(&wanted, &[]).unwrap();
        assert_eq!(chosen.unit_price, MoneySen::new(700 + 200 + 150));
        let names: Vec<&str> = chosen.choices.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Large", "Soft", "Toast", "Kaya"], "in the menu's order");
        assert_eq!(kopi.choose(&Selection::of(&chosen.choices), &[]).unwrap(), chosen);
    }

    #[test]
    fn a_choice_that_is_missing_twice_or_unknown_is_refused() {
        let mut kopi = dish("Kopi", 500);
        kopi.details.sizes = vec![choice("Small", 500)];
        let small = Some(kopi.details.sizes[0].id);
        kopi.groups = vec![group("Egg", 1, 1, vec![choice("Soft", 0), choice("Hard", 0)])];
        let (soft, hard) = (kopi.groups[0].choices[0].id, kopi.groups[0].choices[1].id);
        let pick = |size, options: &[ChoiceId]| {
            let wanted = Selection { size, options: options.to_vec(), parts: vec![] };
            kopi.choose(&wanted, &[]).map(|_| ())
        };
        assert_eq!(pick(small, &[soft]), Ok(()));
        for (size, options) in [
            (None, vec![soft]),
            (small, vec![]),
            (small, vec![soft, hard]),
            (small, vec![soft, soft]),
            (small, vec![soft, ChoiceId::generate()]),
            (Some(ChoiceId::generate()), vec![soft]),
        ] {
            assert_eq!(pick(size, &options), Err(Refusal::ChooseAgain), "{size:?} {options:?}");
        }
        assert!(kopi.needs_a_choice(&[]));
        assert!(!dish("Laksa", 1650).needs_a_choice(&[]));
    }

    #[test]
    fn a_combo_has_one_price_and_a_part_for_each_slot() {
        let (nasi, tea, coffee) = (dish("Nasi", 1890), dish("Tea", 890), dish("Coffee", 950));
        let mut set = dish("Lunch Set", 2200);
        set.details.combo = vec![slot("Main", &[&nasi]), slot("Drink", &[&tea, &coffee])];
        let mut menu = vec![nasi, tea, coffee];
        let wanted = Selection { parts: vec![menu[0].id, menu[2].id], ..Selection::default() };
        let chosen = set.choose(&wanted, &menu).unwrap();
        assert_eq!(chosen.unit_price, MoneySen::new(2200));
        assert_eq!(chosen.choices.len(), 2);
        assert!(set.needs_a_choice(&menu), "two drinks to choose from");
        assert_eq!(set.choose(&Selection::default(), &menu), Err(Refusal::ChooseAgain));

        // With one drink left there is nothing to choose. With none it is sold out.
        menu[1].details.is_available = false;
        assert!(!set.needs_a_choice(&menu));
        assert_eq!(set.plain(&menu), wanted);
        menu[2].portions_left = Some(0);
        assert!(!set.can_be_ordered(&menu));
    }

    #[test]
    fn a_combo_is_not_made_of_dishes_that_need_a_choice() {
        let mut kopi = dish("Kopi", 500);
        let mut set = dish("Set", 900);
        set.details.combo = vec![slot("Drink", &[&kopi])];
        assert_eq!(set.check_combo(&[kopi.clone()]), Ok(()));
        kopi.details.sizes = vec![choice("Small", 500)];
        assert!(set.check_combo(&[kopi]).is_err());
        set.details.combo = vec![slot("Itself", &[&set.clone()])];
        assert!(set.check_combo(&[set.clone()]).is_err());
    }

    #[test]
    fn diners_see_the_lowest_price_in_stock() {
        let mut kopi = dish("Kopi", 100);
        kopi.details.sizes = vec![choice("Small", 500), choice("Large", 700)];
        kopi.details.sizes[0].is_available = false;
        let mut cake = dish("Cake", 900);
        cake.portions_left = Some(0);
        let shown = as_shown(vec![kopi.clone(), cake]);
        assert_eq!(shown[0].details.price, MoneySen::new(700));
        assert!(shown[0].details.is_available && !shown[1].details.is_available);
        kopi.details.sizes[1].is_available = false;
        assert!(!as_shown(vec![kopi])[0].details.is_available, "no size left");
    }

    #[test]
    fn a_group_must_be_possible_to_answer() {
        let two = || vec![choice("Soft", 0), choice("Hard", 0)];
        assert!(group("Egg", 0, 2, two()).checked().is_ok());
        for (min, max) in [(0, 0), (2, 1), (1, 3)] {
            assert!(group("Egg", min, max, two()).checked().is_err(), "{min} to {max}");
        }
        assert!(group("Egg", 0, 1, vec![choice("Soft", 0), choice("soft", 0)]).checked().is_err());
        assert!(group("Egg", 0, 1, vec![choice("Soft", -100)]).checked().is_err());
    }
}
