//! What was sold and how it was paid, from settled bills. Orders that nobody
//! paid for are not sales.

use std::collections::BTreeMap;

use crate::{
    Bill, BusinessDate, DomainError, MoneySen, PayMethod, Payment, Refund, Tally, TaxLine,
};

/// Settled bills, added up.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sales {
    pub bills: u32,
    pub gross: MoneySen,
    pub discount: MoneySen,
    pub net: MoneySen,
    pub service_charge: MoneySen,
    /// One per class and rate, because a rate can change.
    pub tax: Vec<TaxLine>,
    pub total: MoneySen,
    pub rounding: MoneySen,
}

impl Sales {
    pub fn of<'a>(bills: impl IntoIterator<Item = &'a Bill>) -> Result<Self, DomainError> {
        let mut sales = Self::default();
        for bill in bills {
            sales.bills += 1;
            sales.gross = sales.gross.checked_add(bill.gross)?;
            sales.discount = sales.discount.checked_add(bill.discount)?;
            sales.net = sales.net.checked_add(bill.totals.net)?;
            sales.service_charge = sales.service_charge.checked_add(bill.totals.service_charge)?;
            sales.total = sales.total.checked_add(bill.totals.total)?;
            sales.rounding = sales.rounding.checked_add(bill.rounding)?;
            for line in &bill.totals.tax {
                let same = |t: &&mut TaxLine| t.class == line.class && t.rate == line.rate;
                match sales.tax.iter_mut().find(same) {
                    Some(tax) => tax.amount = tax.amount.checked_add(line.amount)?,
                    None => sales.tax.push(*line),
                }
            }
        }
        Ok(sales)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MethodSum {
    pub method: PayMethod,
    pub count: u32,
    pub taken: MoneySen,
    pub refunded: MoneySen,
}

/// Every method a cashier can choose, also those nobody used.
pub(crate) fn by_method(
    payments: &[Payment],
    refunds: &[Refund],
) -> Result<Vec<MethodSum>, DomainError> {
    let sum = |method| {
        let taken = payments.iter().filter(|p| p.method == method && p.void.is_none());
        let back = refunds.iter().filter(|refund| refund.method == method);
        let tally = Tally::of(taken.map(|payment| payment.amount))?;
        let refunded = MoneySen::sum(back.map(|refund| refund.amount))?;
        Ok(MethodSum { method, count: tally.count, taken: tally.amount, refunded })
    };
    PayMethod::CURRENT.into_iter().map(sum).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DaySales {
    pub day: BusinessDate,
    pub sales: Sales,
}

/// A dish or a category.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemSales {
    pub name: String,
    pub quantity: u32,
    /// After discounts, without tax and service charge.
    pub net: MoneySen,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SalesReport {
    pub sales: Sales,
    pub days: Vec<DaySales>,
    /// Best first.
    pub categories: Vec<ItemSales>,
    pub dishes: Vec<ItemSales>,
    pub methods: Vec<MethodSum>,
    pub refunds: Tally,
}

impl SalesReport {
    pub fn of(
        bills: &[Bill],
        payments: &[Payment],
        refunds: &[Refund],
    ) -> Result<Self, DomainError> {
        let mut by_day: BTreeMap<BusinessDate, Vec<&Bill>> = BTreeMap::new();
        let mut categories = BTreeMap::new();
        let mut dishes = BTreeMap::new();
        for bill in bills {
            if let Some(settled) = bill.settled {
                by_day.entry(settled.on).or_default().push(bill);
            }
            for line in &bill.lines {
                for (names, name) in [(&mut categories, &line.category), (&mut dishes, &line.name)]
                {
                    let sum: &mut (u32, MoneySen) = names.entry(name.clone()).or_default();
                    *sum = (sum.0 + line.quantity, sum.1.checked_add(line.net)?);
                }
            }
        }
        let days =
            by_day.into_iter().map(|(day, bills)| Ok(DaySales { day, sales: Sales::of(bills)? }));
        let after_sale = refunds.iter().filter(|refund| !refund.is_undo);
        Ok(Self {
            sales: Sales::of(bills)?,
            days: days.collect::<Result<_, DomainError>>()?,
            categories: best_first(categories),
            dishes: best_first(dishes),
            methods: by_method(payments, refunds)?,
            refunds: Tally::of(after_sale.map(|refund| refund.amount))?,
        })
    }
}

fn best_first(sums: BTreeMap<String, (u32, MoneySen)>) -> Vec<ItemSales> {
    let item = |(name, (quantity, net))| ItemSales { name, quantity, net };
    let mut items: Vec<ItemSales> = sums.into_iter().map(item).collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.net));
    items
}
