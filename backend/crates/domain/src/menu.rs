use async_trait::async_trait;

use crate::{
    CategoryId, DishId, DomainError, MoneySen, OutletId, RepoError,
    text::{limited, required, unique_list},
};

/// Written once per enum so the stored text and the JSON text never drift.
macro_rules! text_enum {
    ($(#[$doc:meta])* $name:ident, $field:literal { $($(#[$note:meta])* $variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($(#[$note])* $variant),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
        }

        impl std::str::FromStr for $name {
            type Err = $crate::DomainError;

            fn from_str(raw: &str) -> Result<Self, $crate::DomainError> {
                match raw { $($text => Ok(Self::$variant),)+ _ => Err($crate::DomainError::Invalid { field: $field }) }
            }
        }
    };
}
pub(crate) use text_enum;

text_enum!(
    /// Set by staff, never guessed from the dish's name or description.
    HalalStatus, "halal_status" {
        Certified => "certified",
        MuslimFriendly => "muslim_friendly",
        NonHalal => "non_halal",
        Unspecified => "unspecified",
    }
);

impl HalalStatus {
    /// Whether a diner filtering for halal food should see the dish.
    pub const fn matches_halal_filter(self) -> bool {
        matches!(self, Self::Certified | Self::MuslimFriendly)
    }
}

text_enum!(TaxClass, "tax_class" {
    Fnb => "fnb",
    AlcoholTobacco => "alcohol_tobacco",
    None => "none",
});

text_enum!(
    /// The weather a dish suits. Drives the AI Waiter's weather picks.
    Mood, "mood" { Hot => "hot", Rainy => "rainy", Evening => "evening" }
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    pub id: CategoryId,
    pub name: String,
    pub position: i32,
}

/// What staff type in the editor. `Dish::apply` checks it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DishDraft {
    pub category: CategoryId,
    pub name: String,
    pub description: String,
    pub price: MoneySen,
    pub prep_minutes: i32,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    /// Free preferences only, such as "Less spicy". Nothing here has a price.
    pub note_chips: Vec<String>,
    pub remarks: String,
    /// `None` means nobody has recorded them, which is not the same as none.
    pub allergens: Option<Vec<String>>,
    pub halal: HalalStatus,
    pub tax_class: TaxClass,
    /// Empty means it suits any weather.
    pub moods: Vec<Mood>,
    pub photo_url: Option<String>,
    pub icon: String,
    /// Two colours behind the photo or icon, as `#RRGGBB`.
    pub tint: (String, String),
    pub is_best_seller: bool,
    pub is_today_special: bool,
    pub is_available: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dish {
    pub id: DishId,
    /// The ID in the old system, kept so imports can be repeated and traced.
    pub legacy_id: Option<String>,
    pub details: DishDraft,
    pub position: i64,
    pub version: i32,
}

impl Dish {
    pub fn create(
        id: DishId,
        legacy_id: Option<String>,
        position: i64,
        draft: DishDraft,
    ) -> Result<Self, DomainError> {
        Ok(Self { id, legacy_id, details: draft.checked()?, position, version: 1 })
    }

    /// The same dish with new details, at the version it was read at.
    pub fn with(&self, draft: DishDraft) -> Result<Self, DomainError> {
        Ok(Self { details: draft.checked()?, ..self.clone() })
    }
}

impl DishDraft {
    pub const MAX_PRICE: MoneySen = MoneySen::new(10_000_000);

    fn checked(self) -> Result<Self, DomainError> {
        if self.price < MoneySen::ZERO || self.price > Self::MAX_PRICE {
            return Err(DomainError::Invalid { field: "price" });
        }
        if !(1..=240).contains(&self.prep_minutes) {
            return Err(DomainError::Invalid { field: "prep_minutes" });
        }
        let photo_url = match self.photo_url.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(url) if url.starts_with("https://") || url.starts_with('/') => {
                Some(limited("photo_url", url, 500)?)
            }
            // Also stops photos being pasted into the row as data URLs.
            Some(_) => return Err(DomainError::Invalid { field: "photo_url" }),
        };
        if self.note_chips.iter().any(|chip| mentions_price(chip)) {
            return Err(DomainError::Invalid { field: "note_chips" });
        }
        let mut moods = self.moods;
        moods.dedup();
        Ok(Self {
            name: required("name", &self.name, 120)?,
            description: limited("description", &self.description, 1_000)?,
            tags: unique_list("tags", &self.tags, 10, 40)?,
            aliases: unique_list("aliases", &self.aliases, 20, 60)?,
            note_chips: unique_list("note_chips", &self.note_chips, 12, 40)?,
            remarks: limited("remarks", &self.remarks, 200)?,
            allergens: self
                .allergens
                .map(|list| unique_list("allergens", &list, 20, 40))
                .transpose()?,
            icon: limited("icon", &self.icon, 24)?,
            tint: (colour(&self.tint.0)?, colour(&self.tint.1)?),
            photo_url,
            moods,
            ..self
        })
    }
}

/// Spots paid extras typed as free text, such as "Add egg +RM 2.00". A chip
/// never changes the bill, so it must not promise a price.
pub fn mentions_price(text: &str) -> bool {
    let text = text.to_lowercase();
    text.match_indices("rm").any(|(at, _)| {
        let starts_word = !text[..at].ends_with(|c: char| c.is_alphanumeric());
        starts_word && text[at + 2..].trim_start().starts_with(|c: char| c.is_ascii_digit())
    })
}

fn colour(raw: &str) -> Result<String, DomainError> {
    let valid = raw.len() == 7
        && raw.starts_with('#')
        && raw.bytes().skip(1).all(|b| b.is_ascii_hexdigit());
    if valid { Ok(raw.to_owned()) } else { Err(DomainError::Invalid { field: "tint" }) }
}

#[async_trait]
pub trait MenuRepository: Send + Sync {
    async fn categories(&self, outlet: OutletId) -> Result<Vec<Category>, RepoError>;
    async fn insert_category(&self, outlet: OutletId, category: &Category)
    -> Result<(), RepoError>;
    async fn rename_category(
        &self,
        outlet: OutletId,
        id: CategoryId,
        name: &str,
    ) -> Result<(), RepoError>;
    /// Every dish that isn't archived, in menu order.
    async fn dishes(&self, outlet: OutletId) -> Result<Vec<Dish>, RepoError>;
    async fn find_dish(&self, outlet: OutletId, id: DishId) -> Result<Option<Dish>, RepoError>;
    /// The ones that still exist and aren't archived, in no particular order.
    async fn dishes_by_id(&self, outlet: OutletId, ids: &[DishId]) -> Result<Vec<Dish>, RepoError>;
    async fn insert_dish(&self, outlet: OutletId, dish: &Dish) -> Result<(), RepoError>;
    /// Version-checked, like every save.
    async fn save_dish(&self, dish: &Dish) -> Result<Dish, RepoError>;
    /// Changes nothing but the sold-out switch, so it can't undo an edit.
    async fn set_available(
        &self,
        outlet: OutletId,
        id: DishId,
        available: bool,
    ) -> Result<(), RepoError>;
    async fn archive_dish(&self, outlet: OutletId, id: DishId) -> Result<(), RepoError>;
    /// Marks every cached copy of the menu as old.
    async fn bump_version(&self, outlet: OutletId) -> Result<i64, RepoError>;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn draft(name: &str, price: i64) -> DishDraft {
        DishDraft {
            category: CategoryId::generate(),
            name: name.into(),
            description: String::new(),
            price: MoneySen::new(price),
            prep_minutes: 10,
            tags: vec![],
            aliases: vec![],
            note_chips: vec![],
            remarks: String::new(),
            allergens: None,
            halal: HalalStatus::Unspecified,
            tax_class: TaxClass::Fnb,
            moods: vec![],
            photo_url: None,
            icon: "fries".into(),
            tint: ("#F6E1C8".into(), "#E9B996".into()),
            is_best_seller: false,
            is_today_special: false,
            is_available: true,
        }
    }

    pub(crate) fn dish(name: &str, price: i64) -> Dish {
        Dish::create(DishId::generate(), None, 0, draft(name, price)).unwrap()
    }

    #[test]
    fn unrecorded_halal_never_matches() {
        let matching: Vec<_> =
            HalalStatus::ALL.iter().filter(|s| s.matches_halal_filter()).collect();
        assert_eq!(matching, [&HalalStatus::Certified, &HalalStatus::MuslimFriendly]);
    }

    #[test]
    fn a_photo_can_not_be_stored_inside_the_row() {
        let mut bad = draft("Laksa", 1650);
        bad.photo_url = Some("data:image/jpeg;base64,AAAA".into());
        assert_eq!(
            Dish::create(DishId::generate(), None, 0, bad),
            Err(DomainError::Invalid { field: "photo_url" })
        );
    }

    #[test]
    fn prices_hidden_in_text_are_spotted() {
        for text in ["Add fried egg +RM 2.00", "rm2 extra", "(RM5)"] {
            assert!(mentions_price(text), "{text}");
        }
        for text in ["Warm 2 minutes", "Less spicy", "Farm 5 eggs", "RM"] {
            assert!(!mentions_price(text), "{text}");
        }
    }

    #[test]
    fn bad_details_are_refused() {
        for (change, field) in [
            ((|d| d.name = "  ".into()) as fn(&mut DishDraft), "name"),
            (|d| d.price = MoneySen::new(-1), "price"),
            (|d| d.prep_minutes = 0, "prep_minutes"),
            (|d| d.note_chips = vec!["Add egg +RM 2.00".into()], "note_chips"),
            (|d| d.tint.0 = "red".into(), "tint"),
        ] {
            let mut bad = draft("Laksa", 1650);
            change(&mut bad);
            let error = dish("Laksa", 1650).with(bad).unwrap_err();
            assert!(error.to_string().contains(field), "{error}");
        }
    }
}
