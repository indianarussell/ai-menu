//! Turns old dishes and orders into new ones, in one transaction.

use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    fmt,
    sync::Arc,
};

use application::{FileStorage, Transaction, UnitOfWork};
use base64::{Engine, engine::general_purpose::STANDARD};
use domain::{
    Category, CategoryId, Dish, DishDraft, DishId, LineId, MoneySen, Mood, OrderLine, OrderRound,
    OrderSource, Outlet, PayMethod, Payment, PaymentId, RoundId, RoundStatus, TaxClass, Translated,
    menu::mentions_price,
};
use infra::{
    Config, Database,
    config::StorageSettings,
    storage::{LocalStorage, S3Storage},
};
use uuid::Uuid;

use crate::legacy;

/// The sample photos ship with the app in the new format under these names.
const SAMPLE_PHOTOS: [&str; 6] = [
    "nasi-lemak",
    "sarawak-laksa",
    "smoked-duck-pasta",
    "buttermilk-chicken",
    "mushroom-risotto",
    "sourdough-melt",
];

#[derive(Default)]
pub struct Report {
    dishes: usize,
    orders_paid: usize,
    orders_open: usize,
    orders_cancelled: usize,
    old_total: i64,
    new_total: i64,
    line_difference: Vec<String>,
    notes: Vec<String>,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Dishes imported: {}", self.dishes)?;
        writeln!(f, "  Halal status and allergens are \"not recorded\". Staff must set them.")?;
        let orders = self.orders_paid + self.orders_open + self.orders_cancelled;
        if orders > 0 {
            writeln!(f, "Orders imported as closed history: {orders}")?;
            writeln!(
                f,
                "  Completed, with payment method \"{}\": {}",
                PayMethod::LegacyUnknown.as_str(),
                self.orders_paid
            )?;
            writeln!(
                f,
                "  Still open in the old system, closed without a payment: {}",
                self.orders_open
            )?;
            writeln!(f, "  Cancelled: {}", self.orders_cancelled)?;
            writeln!(f, "Money check, completed orders")?;
            writeln!(f, "  Old system: {}", MoneySen::new(self.old_total))?;
            writeln!(f, "  Saved here: {}", MoneySen::new(self.new_total))?;
            let same = self.old_total == self.new_total;
            writeln!(
                f,
                "  {}",
                if same { "They match to the sen." } else { "THEY DO NOT MATCH." }
            )?;
        }
        for (title, list) in [
            ("Orders whose lines don't add up to their old subtotal", &self.line_difference),
            ("Please check", &self.notes),
        ] {
            if !list.is_empty() {
                writeln!(f, "{title}:")?;
                for note in list {
                    writeln!(f, "  - {note}")?;
                }
            }
        }
        Ok(())
    }
}

/// `round(rm * 100)`, as the old system stored ringgit with decimals.
#[allow(clippy::cast_possible_truncation)]
fn sen(ringgit: f64) -> Result<MoneySen, String> {
    if ringgit.is_finite() && ringgit.abs() < 1e12 {
        Ok(MoneySen::new((ringgit * 100.0).round() as i64))
    } else {
        Err(format!("{ringgit} is not an amount"))
    }
}

pub async fn run(
    config: &Config,
    db: &Database,
    dishes: Vec<legacy::Dish>,
    orders: Vec<legacy::Order>,
    dry_run: bool,
) -> Result<Report, Box<dyn Error>> {
    let session = db.session().await?;
    let outlet = session
        .outlets()
        .find_by_code(&config.outlet_code)
        .await?
        .ok_or("run outlet-init first")?;
    if !session.menu().dishes(outlet.id).await?.is_empty() {
        return Err("this outlet already has a menu, so nothing was imported".into());
    }
    drop(session);

    let storage = if dry_run { None } else { storage(config)? };
    let mut report = Report::default();
    let tx = db.begin().await?;
    let ids =
        import_dishes(&*tx, &outlet, dishes, storage.as_deref(), dry_run, &mut report).await?;
    import_orders(&*tx, &outlet, orders, ids, &mut report).await?;
    tx.menu().bump_version(outlet.id).await?;
    report.new_total =
        tx.bills().total_for_method(outlet.id, PayMethod::LegacyUnknown).await?.sen();
    if report.old_total != report.new_total {
        return Err(format!("the totals differ, so nothing was saved\n{report}").into());
    }
    if !dry_run {
        tx.commit().await?;
    }
    Ok(report)
}

fn storage(config: &Config) -> Result<Option<Arc<dyn FileStorage>>, String> {
    Ok(match &config.storage {
        StorageSettings::Off => None,
        StorageSettings::Folder(path) => Some(Arc::new(LocalStorage::new(path))),
        StorageSettings::S3(s3) => {
            Some(Arc::new(S3Storage::new(infra::http::client()?, s3.clone())))
        }
    })
}

async fn import_dishes(
    tx: &dyn Transaction,
    outlet: &Outlet,
    dishes: Vec<legacy::Dish>,
    storage: Option<&dyn FileStorage>,
    dry_run: bool,
    report: &mut Report,
) -> Result<HashMap<String, DishId>, Box<dyn Error>> {
    // The order the menu page has always used, then any others as they come.
    let mut names: Vec<String> = ["Mains", "Sides", "Drinks", "Desserts"].map(String::from).into();
    for dish in &dishes {
        if !names.contains(&dish.category) {
            names.push(dish.category.clone());
        }
    }
    let mut categories = BTreeMap::new();
    for (position, name) in (0_i32..).zip(names) {
        let category = Category {
            id: CategoryId::generate(),
            name: clip(&name, 60),
            name_in: Translated::default(),
            position,
        };
        tx.menu().insert_category(outlet.id, &category).await?;
        categories.insert(name, category.id);
    }

    let mut ids = HashMap::new();
    for (position, old) in (0_i64..).zip(dishes) {
        let photo_url = photo(&old, storage, dry_run, report).await?;
        let label = format!("{} ({})", old.name, old.id);
        let (paid, chips): (Vec<_>, Vec<_>) =
            old.quick_notes.iter().cloned().partition(|chip| mentions_price(chip));
        if !paid.is_empty() || mentions_price(&old.add_on_remarks) {
            report.notes.push(format!(
                "{label}: paid extras were only text and were never charged. Set them up as options in the Menu Manager."
            ));
        }
        let remarks = std::iter::once(old.add_on_remarks.clone())
            .chain(paid)
            .filter(|text| !text.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        for (what, text, max) in [
            ("name", &old.name, 120),
            ("description", &old.description, 1_000),
            ("remarks", &remarks, 200),
        ] {
            if text.chars().count() > max {
                report.notes.push(format!("{label}: the {what} was cut to {max} characters."));
            }
        }
        let clip_all = |list: &[String], count: usize, max: usize| {
            list.iter().take(count).map(|text| clip(text, max)).collect::<Vec<_>>()
        };
        let draft = DishDraft {
            description: clip(&old.description, 1_000),
            prep_minutes: minutes(old.prep_time),
            tags: old
                .tags
                .iter()
                .filter(|t| *t != "Best Seller")
                .take(10)
                .map(|t| clip(t, 40))
                .collect(),
            aliases: clip_all(&old.aliases, 20, 60),
            note_chips: clip_all(&chips, 12, 40),
            remarks: clip(&remarks, 200),
            moods: old.weather_affinity.iter().filter_map(|m| m.parse::<Mood>().ok()).collect(),
            photo_url,
            icon: clip(old.icon_name.as_deref().unwrap_or("fries"), 24),
            tint: tint(old.fallback_tint.as_deref()),
            is_best_seller: old.is_best_seller || old.tags.iter().any(|t| t == "Best Seller"),
            is_today_special: old.is_today_special,
            is_available: old.available != Some(false),
            ..DishDraft::new(categories[&old.category], &clip(&old.name, 120), sen(old.price)?)
        };
        let dish = Dish::create(DishId::generate(), Some(clip(&old.id, 120)), position, draft)
            .map_err(|e| format!("{label}: {e}"))?;
        tx.menu().insert_dish(outlet.id, &dish).await?;
        ids.insert(old.id, dish.id);
        report.dishes += 1;
    }
    Ok(ids)
}

async fn photo(
    dish: &legacy::Dish,
    storage: Option<&dyn FileStorage>,
    dry_run: bool,
    report: &mut Report,
) -> Result<Option<String>, Box<dyn Error>> {
    let Some(image) = dish.image.as_deref().filter(|image| !image.is_empty()) else {
        return Ok(None);
    };
    let sample = image.strip_prefix("/images/").and_then(|name| name.strip_suffix(".jpg"));
    if let Some(name) = sample.filter(|name| SAMPLE_PHOTOS.contains(name)) {
        return Ok(Some(format!("/images/{name}-640.webp")));
    }
    if image.starts_with("https://") && image.len() <= 500 {
        return Ok(Some(image.to_owned()));
    }
    // Photos uploaded in the old menu manager are base64 text in the row.
    let encoded = image
        .strip_prefix("data:image/")
        .and_then(|rest| rest.split_once(";base64,"))
        .and_then(|(kind, data)| Some((kind.to_owned(), STANDARD.decode(data).ok()?)));
    match (encoded, storage) {
        (Some(_), _) if dry_run => Ok(None),
        (Some((kind, bytes)), Some(storage)) => {
            let ending = if kind == "jpeg" { "jpg" } else { "png" };
            let name = format!("{}.{ending}", Uuid::now_v7().simple());
            Ok(Some(storage.put(&name, &format!("image/{kind}"), bytes).await?))
        }
        _ => {
            report
                .notes
                .push(format!("{} ({}): the photo could not be moved.", dish.name, dish.id));
            Ok(None)
        }
    }
}

async fn import_orders(
    tx: &dyn Transaction,
    outlet: &Outlet,
    orders: Vec<legacy::Order>,
    mut dishes: HashMap<String, DishId>,
    report: &mut Report,
) -> Result<(), Box<dyn Error>> {
    for old in orders {
        let business_date = outlet.business_date(old.created_at);
        let mut lines = Vec::with_capacity(old.items.len());
        for line in &old.items {
            lines.push(OrderLine {
                id: LineId::generate(),
                // A dish deleted long ago still gets one ID of its own.
                dish: *dishes.entry(line.menu_item_id.clone()).or_insert_with(DishId::generate),
                name: clip(&line.name, 120),
                unit_price: sen(line.unit_price)?,
                choices: vec![],
                quantity: line.quantity,
                note: clip(&line.note, 200),
                tax_class: TaxClass::Fnb,
                swapped_from: line.swapped_from.as_deref().map(|name| clip(name, 120)),
                guest: None,
            });
        }
        if lines.is_empty() {
            report.notes.push(format!("{} has no dishes and was left out.", old.order_id));
            continue;
        }
        let total = sen(old.total)?;
        let subtotal =
            lines.iter().try_fold(MoneySen::ZERO, |sum, line| sum.checked_add(line.total()?))?;
        // The old system always added 6% to the subtotal.
        let expected = subtotal.sen() + (subtotal.sen() * 6 + 50) / 100;
        if (expected - total.sen()).abs() > 1 {
            report.line_difference.push(format!("{}: {total}", old.order_id));
        }

        let round = OrderRound {
            id: RoundId::generate(),
            number: old.order_number,
            business_date,
            table_label: old.table_number.to_string(),
            session: None,
            guest_hash: None,
            source: OrderSource::Imported,
            status: if old.status == "cancelled" {
                RoundStatus::Cancelled
            } else {
                RoundStatus::Completed
            },
            lines,
            counter_note: clip(old.counter_note.as_deref().unwrap_or_default(), 200),
            last_edit: None,
            void_reason: (old.status == "cancelled").then(|| "Cancelled in the old system".into()),
            is_rush: false,
            estimate_minutes: None,
            is_takeaway: false,
            bill: None,
            voided: None,
            created_at: old.created_at,
            updated_at: old.updated_at,
            version: 1,
        };
        tx.rounds().insert(outlet.id, &round).await?;
        match old.status.as_str() {
            "cancelled" => report.orders_cancelled += 1,
            "completed" => {
                let payment = Payment {
                    id: PaymentId::generate(),
                    bill: None,
                    round: Some(round.id),
                    part: 0,
                    method: PayMethod::LegacyUnknown,
                    amount: total,
                    rounding: MoneySen::ZERO,
                    tendered: None,
                    reference: String::new(),
                    shift: None,
                    taken_by: None,
                    void: None,
                    business_date,
                    created_at: old.updated_at,
                };
                tx.bills().add_payment(outlet.id, &payment).await?;
                report.orders_paid += 1;
                report.old_total += total.sen();
            }
            _ => report.orders_open += 1,
        }
    }
    Ok(())
}

fn clip(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

#[allow(clippy::cast_possible_truncation)]
fn minutes(raw: Option<f64>) -> i32 {
    raw.unwrap_or(10.0).clamp(1.0, 240.0).round() as i32
}

/// Reads `from-[#F6E1C8] to-[#E9B996]`.
fn tint(raw: Option<&str>) -> (String, String) {
    let mut colours = raw
        .unwrap_or_default()
        .split('#')
        .skip(1)
        .filter_map(|part| part.get(..6))
        .map(|hex| format!("#{hex}"));
    match (colours.next(), colours.next()) {
        (Some(from), Some(to)) => (from, to),
        _ => ("#F6E1C8".into(), "#E9B996".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ringgit_becomes_whole_sen() {
        for (ringgit, expected) in [(18.9, 1890), (0.07, 7), (1.15, 115), (20.03, 2003), (0.0, 0)] {
            assert_eq!(sen(ringgit).unwrap().sen(), expected);
        }
        assert!(sen(f64::NAN).is_err());
    }

    #[test]
    fn colours_come_out_of_the_old_class_names() {
        assert_eq!(
            tint(Some("from-[#FAE8C3] to-[#ECC478]")),
            ("#FAE8C3".to_owned(), "#ECC478".to_owned())
        );
        assert_eq!(tint(Some("broken")).0, "#F6E1C8");
    }
}
