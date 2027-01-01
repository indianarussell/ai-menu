//! What is stored as JSON inside a row: things that are only read and written
//! together with that row, and never searched. Names are short and fixed. A
//! field added later needs `#[serde(default)]`, so older rows still load.

use domain::{
    BasisPoints, BillLine, Choice, ChoiceId, ComboSlot, Discount, DishId, GroupId, GuestId,
    LineChoice, LineId, LinePick, MethodSum, MoneySen, Off, Part, PricingPolicy, RepoError, Sales,
    Selection, Tally, TaxLine, TicketLine, Translated, ZReport,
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

fn rate(raw: u32) -> Result<BasisPoints, RepoError> {
    BasisPoints::new(raw).map_err(|_| corrupt("rate", raw))
}

/// One entry of `bills.taxes`
#[derive(Serialize, Deserialize)]
pub(crate) struct TaxRow {
    class: String,
    rate_bp: u32,
    sen: i64,
}

impl From<&TaxLine> for TaxRow {
    fn from(tax: &TaxLine) -> Self {
        let (rate_bp, sen) = (tax.rate.get(), tax.amount.sen());
        Self { class: tax.class.as_str().into(), rate_bp, sen }
    }
}

impl TryFrom<TaxRow> for TaxLine {
    type Error = RepoError;

    fn try_from(row: TaxRow) -> Result<Self, RepoError> {
        let class = parsed("bills.taxes", &row.class)?;
        Ok(Self { class, rate: rate(row.rate_bp)?, amount: MoneySen::new(row.sen) })
    }
}

/// `bills.pricing`: the rates of the day it was made.
#[derive(Serialize, Deserialize)]
pub(crate) struct PricingRow {
    tax: Vec<(String, u32)>,
    service_charge_bp: Option<u32>,
    includes_tax: bool,
}

impl From<&PricingPolicy> for PricingRow {
    fn from(policy: &PricingPolicy) -> Self {
        let tax = policy.tax.iter().map(|(class, rate)| (class.as_str().into(), rate.get()));
        Self {
            tax: tax.collect(),
            service_charge_bp: policy.service_charge.map(BasisPoints::get),
            includes_tax: policy.prices_include_tax,
        }
    }
}

impl TryFrom<PricingRow> for PricingPolicy {
    type Error = RepoError;

    fn try_from(row: PricingRow) -> Result<Self, RepoError> {
        let tax = row
            .tax
            .into_iter()
            .map(|(class, raw)| Ok((parsed("bills.pricing", &class)?, rate(raw)?)));
        Ok(Self {
            tax: tax.collect::<Result<_, RepoError>>()?,
            service_charge: row.service_charge_bp.map(rate).transpose()?,
            prices_include_tax: row.includes_tax,
        })
    }
}

/// `bills.discount`, and one inside a bill line.
#[derive(Serialize, Deserialize)]
pub(crate) struct DiscountRow {
    /// One of the two.
    percent_bp: Option<u32>,
    sen: Option<i64>,
    reason: String,
}

impl From<&Discount> for DiscountRow {
    fn from(discount: &Discount) -> Self {
        let (percent_bp, sen) = match discount.off {
            Off::Percent(rate) => (Some(rate.get()), None),
            Off::Amount(amount) => (None, Some(amount.sen())),
        };
        Self { percent_bp, sen, reason: discount.reason.clone() }
    }
}

impl TryFrom<DiscountRow> for Discount {
    type Error = RepoError;

    fn try_from(row: DiscountRow) -> Result<Self, RepoError> {
        let off = match (row.percent_bp, row.sen) {
            (Some(raw), _) => Off::Percent(rate(raw)?),
            (None, sen) => Off::Amount(MoneySen::new(sen.unwrap_or_default())),
        };
        Ok(Self { off, reason: row.reason })
    }
}

/// One entry of `bills.lines`
#[derive(Serialize, Deserialize)]
pub(crate) struct BillLineRow {
    id: Uuid,
    order: i64,
    dish: Uuid,
    name: String,
    category: String,
    choices: Vec<LineChoiceRow>,
    quantity: u32,
    unit_sen: i64,
    tax_class: String,
    guest: Option<Uuid>,
    off: Option<DiscountRow>,
    discount_sen: i64,
    net_sen: i64,
}

impl From<&BillLine> for BillLineRow {
    fn from(l: &BillLine) -> Self {
        Self {
            id: l.id.0,
            order: l.order_number,
            dish: l.dish.0,
            name: l.name.clone(),
            category: l.category.clone(),
            choices: l.choices.iter().map(Into::into).collect(),
            quantity: l.quantity,
            unit_sen: l.unit_price.sen(),
            tax_class: l.tax_class.as_str().into(),
            guest: l.guest.map(|guest| guest.0),
            off: l.off.as_ref().map(Into::into),
            discount_sen: l.discount.sen(),
            net_sen: l.net.sen(),
        }
    }
}

impl TryFrom<BillLineRow> for BillLine {
    type Error = RepoError;

    fn try_from(row: BillLineRow) -> Result<Self, RepoError> {
        Ok(Self {
            id: LineId(row.id),
            order_number: row.order,
            dish: DishId(row.dish),
            name: row.name,
            category: row.category,
            choices: row.choices.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()?,
            quantity: row.quantity,
            unit_price: MoneySen::new(row.unit_sen),
            tax_class: parsed("bills.lines", &row.tax_class)?,
            guest: row.guest.map(GuestId),
            off: row.off.map(TryInto::try_into).transpose()?,
            discount: MoneySen::new(row.discount_sen),
            net: MoneySen::new(row.net_sen),
        })
    }
}

/// One entry of `bills.parts`
#[derive(Serialize, Deserialize)]
pub(crate) struct PartRow {
    name: String,
    guest_number: Option<i32>,
    picks: Vec<(Uuid, u32)>,
    sen: i64,
}

impl From<&Part> for PartRow {
    fn from(part: &Part) -> Self {
        Self {
            name: part.name.clone(),
            guest_number: part.guest_number,
            picks: part.picks.iter().map(|pick| (pick.line.0, pick.quantity)).collect(),
            sen: part.amount.sen(),
        }
    }
}

impl From<PartRow> for Part {
    fn from(row: PartRow) -> Self {
        let pick = |(line, quantity)| LinePick { line: LineId(line), quantity };
        Self {
            name: row.name,
            guest_number: row.guest_number,
            picks: row.picks.into_iter().map(pick).collect(),
            amount: MoneySen::new(row.sen),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct MethodRow {
    method: String,
    count: u32,
    taken_sen: i64,
    refunded_sen: i64,
}

/// `shifts.report`
#[derive(Serialize, Deserialize)]
pub(crate) struct ReportRow {
    bills: u32,
    gross_sen: i64,
    discount_sen: i64,
    net_sen: i64,
    service_charge_sen: i64,
    taxes: Vec<TaxRow>,
    total_sen: i64,
    rounding_sen: i64,
    methods: Vec<MethodRow>,
    /// Counts and amounts.
    refunds: (u32, i64),
    voided_payments: (u32, i64),
    voided_orders: (u32, i64),
    held_sen: i64,
    held_before_sen: i64,
    float_sen: i64,
    cash_in_sen: i64,
    cash_out_sen: i64,
    expected_cash_sen: i64,
}

impl From<&ZReport> for ReportRow {
    fn from(z: &ZReport) -> Self {
        let tally = |t: Tally| (t.count, t.amount.sen());
        let method = |m: &MethodSum| MethodRow {
            method: m.method.as_str().into(),
            count: m.count,
            taken_sen: m.taken.sen(),
            refunded_sen: m.refunded.sen(),
        };
        Self {
            bills: z.sales.bills,
            gross_sen: z.sales.gross.sen(),
            discount_sen: z.sales.discount.sen(),
            net_sen: z.sales.net.sen(),
            service_charge_sen: z.sales.service_charge.sen(),
            taxes: z.sales.tax.iter().map(Into::into).collect(),
            total_sen: z.sales.total.sen(),
            rounding_sen: z.sales.rounding.sen(),
            methods: z.methods.iter().map(method).collect(),
            refunds: tally(z.refunds),
            voided_payments: tally(z.voided_payments),
            voided_orders: tally(z.voided_orders),
            held_sen: z.held.sen(),
            held_before_sen: z.held_before.sen(),
            float_sen: z.float.sen(),
            cash_in_sen: z.cash_in.sen(),
            cash_out_sen: z.cash_out.sen(),
            expected_cash_sen: z.expected_cash.sen(),
        }
    }
}

impl TryFrom<ReportRow> for ZReport {
    type Error = RepoError;

    fn try_from(row: ReportRow) -> Result<Self, RepoError> {
        let tally = |(count, sen)| Tally { count, amount: MoneySen::new(sen) };
        let method = |m: MethodRow| {
            Ok(MethodSum {
                method: parsed("shifts.report", &m.method)?,
                count: m.count,
                taken: MoneySen::new(m.taken_sen),
                refunded: MoneySen::new(m.refunded_sen),
            })
        };
        Ok(Self {
            sales: Sales {
                bills: row.bills,
                gross: MoneySen::new(row.gross_sen),
                discount: MoneySen::new(row.discount_sen),
                net: MoneySen::new(row.net_sen),
                service_charge: MoneySen::new(row.service_charge_sen),
                tax: row.taxes.into_iter().map(TryInto::try_into).collect::<Result<_, _>>()?,
                total: MoneySen::new(row.total_sen),
                rounding: MoneySen::new(row.rounding_sen),
            },
            methods: row.methods.into_iter().map(method).collect::<Result<_, RepoError>>()?,
            refunds: tally(row.refunds),
            voided_payments: tally(row.voided_payments),
            voided_orders: tally(row.voided_orders),
            held: MoneySen::new(row.held_sen),
            held_before: MoneySen::new(row.held_before_sen),
            float: MoneySen::new(row.float_sen),
            cash_in: MoneySen::new(row.cash_in_sen),
            cash_out: MoneySen::new(row.cash_out_sen),
            expected_cash: MoneySen::new(row.expected_cash_sen),
        })
    }
}
