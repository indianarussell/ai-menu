use async_trait::async_trait;

use crate::{
    BasisPoints, BusinessDate, DomainError, OutletId, PayMethod, PricingPolicy, RepoError,
    TaxClass, choices::Language, text::limited,
};

/// Everything about the restaurant that used to be typed into the code.
/// Stored as dated rows, so old orders keep the rates of their own day.
#[derive(Clone, Debug, PartialEq)]
pub struct OutletSettings {
    pub address: String,
    pub opening_hours: String,
    pub receipt_note: String,
    pub location_label: String,
    pub latitude: f64,
    pub longitude: f64,
    /// Without it no service tax is charged and no tax line is shown.
    pub sst_number: String,
    pub food_tax: BasisPoints,
    pub alcohol_tax: BasisPoints,
    pub service_charge: BasisPoints,
    /// Off: only people at a table pay it.
    pub service_charge_on_takeaway: bool,
    pub prices_include_tax: bool,
    /// Whose last payment is rounded to 5 sen.
    pub rounded_methods: Vec<PayMethod>,
    pub kitchen_uses_screen: bool,
    /// Kitchen tickets are in one language, whatever the diner reads.
    pub kitchen_language: Language,
    /// Off: scanning a free table opens it. On: staff open it first.
    pub staff_open_tables: bool,
    /// A closed table waits for staff to say it is clean.
    pub cleaning_step: bool,
}

/// One stored value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingRow {
    pub key: String,
    pub value: String,
    pub effective_from: BusinessDate,
}

impl Default for OutletSettings {
    /// Starting values for a new outlet. The rates are only a starting point;
    /// the owner changes them in Settings.
    fn default() -> Self {
        Self {
            address: String::new(),
            opening_hours: String::new(),
            receipt_note: String::new(),
            location_label: "Kota Samarahan".into(),
            latitude: 1.4596,
            longitude: 110.4272,
            sst_number: String::new(),
            food_tax: BasisPoints::new(600).unwrap_or_default(),
            alcohol_tax: BasisPoints::new(800).unwrap_or_default(),
            service_charge: BasisPoints::default(),
            service_charge_on_takeaway: false,
            prices_include_tax: false,
            rounded_methods: vec![PayMethod::Cash],
            kitchen_uses_screen: false,
            kitchen_language: Language::En,
            staff_open_tables: false,
            cleaning_step: true,
        }
    }
}

impl OutletSettings {
    /// The values in force on a date. Later rows win; unknown keys, which a
    /// newer version may have written, are ignored.
    pub fn from_rows(rows: &[SettingRow], on: BusinessDate) -> Result<Self, DomainError> {
        let mut current: Vec<&SettingRow> =
            rows.iter().filter(|row| row.effective_from <= on).collect();
        current.sort_by_key(|row| row.effective_from);
        let mut settings = Self::default();
        for row in current {
            settings.set(&row.key, &row.value)?;
        }
        Ok(settings)
    }

    pub fn checked(self) -> Result<Self, DomainError> {
        if !(-90.0..=90.0).contains(&self.latitude) {
            return Err(DomainError::Invalid { field: "latitude" });
        }
        if !(-180.0..=180.0).contains(&self.longitude) {
            return Err(DomainError::Invalid { field: "longitude" });
        }
        Ok(Self {
            address: limited("address", &self.address, 300)?,
            opening_hours: limited("opening_hours", &self.opening_hours, 200)?,
            receipt_note: limited("receipt_note", &self.receipt_note, 300)?,
            location_label: limited("location_label", &self.location_label, 60)?,
            sst_number: limited("sst_number", &self.sst_number, 40)?,
            ..self
        })
    }

    pub fn to_rows(&self, effective_from: BusinessDate) -> Vec<SettingRow> {
        let row = |key: &str, value: String| SettingRow { key: key.into(), value, effective_from };
        vec![
            row("address", self.address.clone()),
            row("opening_hours", self.opening_hours.clone()),
            row("receipt_note", self.receipt_note.clone()),
            row("location_label", self.location_label.clone()),
            row("latitude", self.latitude.to_string()),
            row("longitude", self.longitude.to_string()),
            row("sst_number", self.sst_number.clone()),
            row("food_tax_bp", self.food_tax.get().to_string()),
            row("alcohol_tax_bp", self.alcohol_tax.get().to_string()),
            row("service_charge_bp", self.service_charge.get().to_string()),
            row("service_charge_on_takeaway", self.service_charge_on_takeaway.to_string()),
            row("prices_include_tax", self.prices_include_tax.to_string()),
            row(
                "rounded_methods",
                self.rounded_methods.iter().map(|m| m.as_str()).collect::<Vec<_>>().join(" "),
            ),
            row("kitchen_uses_screen", self.kitchen_uses_screen.to_string()),
            row("kitchen_language", self.kitchen_language.as_str().into()),
            row("staff_open_tables", self.staff_open_tables.to_string()),
            row("cleaning_step", self.cleaning_step.to_string()),
        ]
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), DomainError> {
        fn rate(value: &str) -> Result<BasisPoints, DomainError> {
            BasisPoints::new(parse("rate", value)?)
        }
        match key {
            "address" => value.clone_into(&mut self.address),
            "opening_hours" => value.clone_into(&mut self.opening_hours),
            "receipt_note" => value.clone_into(&mut self.receipt_note),
            "location_label" => value.clone_into(&mut self.location_label),
            "latitude" => self.latitude = parse("latitude", value)?,
            "longitude" => self.longitude = parse("longitude", value)?,
            "sst_number" => value.clone_into(&mut self.sst_number),
            "food_tax_bp" => self.food_tax = rate(value)?,
            "alcohol_tax_bp" => self.alcohol_tax = rate(value)?,
            "service_charge_bp" => self.service_charge = rate(value)?,
            "service_charge_on_takeaway" => {
                self.service_charge_on_takeaway = parse("service_charge_on_takeaway", value)?;
            }
            "prices_include_tax" => self.prices_include_tax = parse("prices_include_tax", value)?,
            "rounded_methods" => {
                self.rounded_methods =
                    value.split_whitespace().map(str::parse).collect::<Result<_, _>>()?;
            }
            "kitchen_uses_screen" => {
                self.kitchen_uses_screen = parse("kitchen_uses_screen", value)?;
            }
            "kitchen_language" => self.kitchen_language = value.parse()?,
            "staff_open_tables" => self.staff_open_tables = parse("staff_open_tables", value)?,
            "cleaning_step" => self.cleaning_step = parse("cleaning_step", value)?,
            _ => {}
        }
        Ok(())
    }

    pub fn pricing(&self, is_takeaway: bool) -> PricingPolicy {
        let has_service = !is_takeaway || self.service_charge_on_takeaway;
        PricingPolicy {
            tax: if self.sst_number.is_empty() {
                vec![]
            } else {
                vec![(TaxClass::Fnb, self.food_tax), (TaxClass::AlcoholTobacco, self.alcohol_tax)]
            },
            service_charge: Some(self.service_charge).filter(|rate| has_service && rate.get() > 0),
            prices_include_tax: self.prices_include_tax,
        }
    }
}

fn parse<T: std::str::FromStr>(field: &'static str, value: &str) -> Result<T, DomainError> {
    value.parse().map_err(|_| DomainError::Invalid { field })
}

#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn all(&self, outlet: OutletId) -> Result<Vec<SettingRow>, RepoError>;
    /// Replaces a value already saved for the same date.
    async fn put(&self, outlet: OutletId, rows: &[SettingRow]) -> Result<(), RepoError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn day(d: u32) -> BusinessDate {
        BusinessDate::from_date(NaiveDate::from_ymd_opt(2026, 12, d).unwrap())
    }

    #[test]
    fn each_day_uses_its_own_rate() {
        let before = OutletSettings { sst_number: "W10-1".into(), ..Default::default() };
        let after = OutletSettings { food_tax: BasisPoints::new(800).unwrap(), ..before.clone() };
        // Newest first, to prove the order of the rows doesn't matter.
        let rows = [after.to_rows(day(20)), before.to_rows(day(10))].concat();
        assert_eq!(OutletSettings::from_rows(&rows, day(19)).unwrap(), before);
        assert_eq!(OutletSettings::from_rows(&rows, day(20)).unwrap(), after);
        assert_eq!(OutletSettings::from_rows(&rows, day(9)).unwrap(), OutletSettings::default());
    }

    #[test]
    fn takeaway_pays_no_service_charge_unless_the_owner_says_so() {
        let rate = BasisPoints::new(1000).unwrap();
        let mut settings = OutletSettings { service_charge: rate, ..Default::default() };
        assert_eq!(settings.pricing(false).service_charge, Some(rate));
        assert_eq!(settings.pricing(true).service_charge, None);
        settings.service_charge_on_takeaway = true;
        assert_eq!(settings.pricing(true).service_charge, Some(rate));
    }

    #[test]
    fn no_sst_number_means_no_tax() {
        assert!(OutletSettings::default().pricing(false).tax.is_empty());
    }
}
