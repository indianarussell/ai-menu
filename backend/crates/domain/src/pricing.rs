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
    fn of(self, amount: MoneySen) -> Result<MoneySen, DomainError> {
        let share = (i128::from(amount.sen()) * i128::from(self.0) * 2 + 10_000).div_euclid(20_000);
        i64::try_from(share).map(MoneySen::new).map_err(|_| DomainError::AmountOverflow)
    }
}

/// The rates in force on one business date.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PricingPolicy {
    /// Empty when the outlet has no SST number, so no tax line can appear.
    pub tax: Vec<(TaxClass, BasisPoints)>,
    pub service_charge: Option<BasisPoints>,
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
        sum(self.tax.iter().map(|line| line.amount))
    }
}

fn sum(amounts: impl Iterator<Item = MoneySen>) -> Result<MoneySen, DomainError> {
    amounts.into_iter().try_fold(MoneySen::ZERO, MoneySen::checked_add)
}

impl PricingPolicy {
    /// FR-BILL-01: tax once per class on the net amount, never on the service
    /// charge. Discounts join in B5.
    pub fn total(
        &self,
        lines: impl IntoIterator<Item = (MoneySen, TaxClass)>,
    ) -> Result<Totals, DomainError> {
        let lines: Vec<_> = lines.into_iter().collect();
        let net = sum(lines.iter().map(|(amount, _)| *amount))?;
        let service_charge = self.service_charge.map_or(Ok(MoneySen::ZERO), |rate| rate.of(net))?;
        let mut tax = Vec::new();
        for &(class, rate) in &self.tax {
            let base = sum(lines.iter().filter(|(_, c)| *c == class).map(|(a, _)| *a))?;
            if base != MoneySen::ZERO && rate.get() > 0 {
                tax.push(TaxLine { class, rate, amount: rate.of(base)? });
            }
        }
        let total = sum([net, service_charge].into_iter().chain(tax.iter().map(|t| t.amount)))?;
        Ok(Totals { net, service_charge, tax, total })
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
    }
}
