use crate::{DomainError, MoneySen, TaxClass};

/// Hundredths of a percent: 6% is 600.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct BasisPoints(u32);

impl BasisPoints {
    pub fn new(raw: u32) -> Result<Self, DomainError> {
        if raw <= 10_000 { Ok(Self(raw)) } else { Err(DomainError::Invalid { field: "rate" }) }
    }

    pub const fn get(self) -> u32 {
        self.0
    }

    /// The share of an amount, rounded half up to the sen.
    pub(crate) fn of(self, amount: MoneySen) -> Result<MoneySen, DomainError> {
        let share = (i128::from(amount.sen()) * i128::from(self.0) * 2 + 10_000).div_euclid(20_000);
        i64::try_from(share).map(MoneySen::new).map_err(|_| DomainError::AmountOverflow)
    }

    /// The tax inside a price that contains it: price × rate ÷ (100 + rate).
    fn within(self, amount: MoneySen) -> Result<MoneySen, DomainError> {
        let whole = 10_000 + i128::from(self.0);
        let twice = i128::from(amount.sen()) * i128::from(self.0) * 2 + whole;
        let tax = twice.div_euclid(whole * 2);
        i64::try_from(tax).map(MoneySen::new).map_err(|_| DomainError::AmountOverflow)
    }
}

/// The rates in force on one business date.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PricingPolicy {
    /// Empty when the outlet has no SST number, so no tax line can appear.
    pub tax: Vec<(TaxClass, BasisPoints)>,
    pub service_charge: Option<BasisPoints>,
    /// The prices on the menu already contain the tax.
    pub prices_include_tax: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaxLine {
    pub class: TaxClass,
    pub rate: BasisPoints,
    pub amount: MoneySen,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Totals {
    pub net: MoneySen,
    pub service_charge: MoneySen,
    pub tax: Vec<TaxLine>,
    pub total: MoneySen,
}

impl Totals {
    pub fn tax_total(&self) -> Result<MoneySen, DomainError> {
        MoneySen::sum(self.tax.iter().map(|line| line.amount))
    }
}

/// One line before tax: what it costs, and what was taken off it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub gross: MoneySen,
    pub discount: MoneySen,
    pub class: TaxClass,
}

/// A line after every discount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PricedItem {
    /// Its own discount and its share of the bill's.
    pub discount: MoneySen,
    /// Without tax.
    pub net: MoneySen,
}

/// A whole bill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Priced {
    pub items: Vec<PricedItem>,
    pub gross: MoneySen,
    pub discount: MoneySen,
    pub totals: Totals,
}

impl PricingPolicy {
    /// Without discounts, which only a bill can have.
    pub fn total(
        &self,
        lines: impl IntoIterator<Item = (MoneySen, TaxClass)>,
    ) -> Result<Totals, DomainError> {
        let item = |(gross, class)| Item { gross, discount: MoneySen::ZERO, class };
        let items: Vec<Item> = lines.into_iter().map(item).collect();
        Ok(self.price(&items, MoneySen::ZERO)?.totals)
    }

    /// FR-BILL-01, step by step. Tax is worked out once per class, on the net
    /// amount and never on the service charge.
    pub fn price(&self, items: &[Item], bill_discount: MoneySen) -> Result<Priced, DomainError> {
        let mut left = Vec::with_capacity(items.len());
        for item in items {
            left.push(item.gross.checked_sub(item.discount)?);
        }
        if bill_discount > MoneySen::sum(left.iter().copied())? {
            return Err(DomainError::Invalid { field: "discount" });
        }
        let weights: Vec<i128> = left.iter().map(|amount| i128::from(amount.sen())).collect();
        let shares = bill_discount.share(&weights)?;
        let mut priced = Vec::with_capacity(items.len());
        for ((item, left), share) in items.iter().zip(left).zip(shares) {
            let discount = item.discount.checked_add(share)?;
            priced.push(PricedItem { discount, net: left.checked_sub(share)? });
        }

        let mut tax = Vec::new();
        for &(class, rate) in &self.tax {
            let of_class: Vec<usize> =
                (0..items.len()).filter(|i| items[*i].class == class).collect();
            let base = MoneySen::sum(of_class.iter().map(|i| priced[*i].net))?;
            if base == MoneySen::ZERO || rate.get() == 0 {
                continue;
            }
            let amount = if self.prices_include_tax { rate.within(base)? } else { rate.of(base)? };
            if self.prices_include_tax {
                // The tax comes out of the lines it was hidden in.
                let weights: Vec<i128> =
                    of_class.iter().map(|i| i128::from(priced[*i].net.sen())).collect();
                let nets = base.checked_sub(amount)?.share(&weights)?;
                for (index, net) in of_class.into_iter().zip(nets) {
                    priced[index].net = net;
                }
            }
            tax.push(TaxLine { class, rate, amount });
        }

        let net = MoneySen::sum(priced.iter().map(|item| item.net))?;
        let service_charge = self.service_charge.map_or(Ok(MoneySen::ZERO), |rate| rate.of(net))?;
        let amounts = [net, service_charge].into_iter().chain(tax.iter().map(|t| t.amount));
        let total = MoneySen::sum(amounts)?;
        Ok(Priced {
            gross: MoneySen::sum(items.iter().map(|item| item.gross))?,
            discount: MoneySen::sum(priced.iter().map(|item| item.discount))?,
            items: priced,
            totals: Totals { net, service_charge, tax, total },
        })
    }

    /// How much of the total one line brings with it, for splitting a bill.
    /// Beer carries its own tax, so the person who drank it pays that.
    pub(crate) fn weight(&self, net: MoneySen, class: TaxClass) -> i128 {
        let tax = self.tax.iter().find(|(c, _)| *c == class).map_or(0, |(_, rate)| rate.get());
        let service = self.service_charge.map_or(0, BasisPoints::get);
        i128::from(net.sen()) * i128::from(10_000 + service + tax)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn policy(registered: bool) -> PricingPolicy {
        let rate = |raw| BasisPoints::new(raw).unwrap();
        PricingPolicy {
            tax: if registered {
                vec![(TaxClass::Fnb, rate(600)), (TaxClass::AlcoholTobacco, rate(800))]
            } else {
                vec![]
            },
            service_charge: Some(rate(1000)),
            prices_include_tax: false,
        }
    }

    const BILL: [(MoneySen, TaxClass); 3] = [
        (MoneySen::new(3780), TaxClass::Fnb),
        (MoneySen::new(1650), TaxClass::Fnb),
        (MoneySen::new(1780), TaxClass::Fnb),
    ];

    /// Net, service charge, taxes, total.
    fn figures(
        policy: &PricingPolicy,
        lines: &[(MoneySen, TaxClass)],
    ) -> (i64, i64, Vec<i64>, i64) {
        let t = policy.total(lines.iter().copied()).unwrap();
        (
            t.net.sen(),
            t.service_charge.sen(),
            t.tax.iter().map(|x| x.amount.sen()).collect(),
            t.total.sen(),
        )
    }

    #[test]
    fn worked_example_1_basic_bill() {
        assert_eq!(figures(&policy(true), &BILL), (7210, 721, vec![433], 8364));
    }

    #[test]
    fn worked_example_2_manager_discount() {
        let items = BILL.map(|(gross, class)| Item { gross, discount: MoneySen::ZERO, class });
        let p = policy(true).price(&items, MoneySen::new(721)).unwrap();
        let shares: Vec<i64> = p.items.iter().map(|item| item.discount.sen()).collect();
        assert_eq!(shares, [378, 165, 178]);
        let t = &p.totals;
        assert_eq!((t.net.sen(), t.service_charge.sen(), t.tax[0].amount.sen()), (6489, 649, 389));
        assert_eq!(t.total.sen(), 7527);
        assert!(policy(true).price(&items, MoneySen::new(7211)).is_err(), "more than the bill");
    }

    #[test]
    fn worked_example_5_prices_include_tax() {
        let policy = PricingPolicy { prices_include_tax: true, ..policy(true) };
        let lines = [(MoneySen::new(1890), TaxClass::Fnb)];
        assert_eq!(figures(&policy, &lines), (1783, 178, vec![107], 2068));
    }

    #[test]
    fn worked_example_4_two_tax_classes() {
        let lines =
            [(MoneySen::new(2500), TaxClass::AlcoholTobacco), (MoneySen::new(1650), TaxClass::Fnb)];
        assert_eq!(figures(&policy(true), &lines), (4150, 415, vec![99, 200], 4864));
    }

    #[test]
    fn worked_example_6_no_sst_number() {
        assert_eq!(figures(&policy(false), &BILL), (7210, 721, vec![], 7931));
    }

    #[test]
    fn items_outside_service_tax_get_no_tax_line() {
        let lines = [(MoneySen::new(1000), TaxClass::None)];
        assert_eq!(figures(&policy(true), &lines), (1000, 100, vec![], 1100));
    }

    proptest! {
        #[test]
        fn parts_always_add_up(prices in prop::collection::vec(0_i64..1_000_000, 0..20)) {
            let t = policy(true).total(prices.iter().map(|p| (MoneySen::new(*p), TaxClass::Fnb))).unwrap();
            let parts = t.net.sen() + t.service_charge.sen() + t.tax_total().unwrap().sen();
            prop_assert_eq!(t.total.sen(), parts);
            prop_assert!(t.total >= t.net);
        }

        #[test]
        fn discounts_and_hidden_tax_add_up(
            prices in prop::collection::vec((1_i64..1_000_000, 0_u8..3), 1..20),
            percent in 0_i64..=100,
            includes_tax: bool,
        ) {
            let class = |c| [TaxClass::Fnb, TaxClass::AlcoholTobacco, TaxClass::None][usize::from(c)];
            let item = |&(p, c): &(i64, u8)| Item { gross: MoneySen::new(p), discount: MoneySen::ZERO, class: class(c) };
            let items: Vec<Item> = prices.iter().map(item).collect();
            let gross: i64 = prices.iter().map(|(p, _)| p).sum();
            let policy = PricingPolicy { prices_include_tax: includes_tax, ..policy(true) };
            let p = policy.price(&items, MoneySen::new(gross * percent / 100)).unwrap();
            let net: i64 = p.items.iter().map(|i| i.net.sen()).sum();
            prop_assert_eq!(net, p.totals.net.sen());
            let hidden = if includes_tax { p.totals.tax_total().unwrap().sen() } else { 0 };
            prop_assert_eq!(p.gross.sen() - p.discount.sen(), net + hidden);
        }
    }
}
