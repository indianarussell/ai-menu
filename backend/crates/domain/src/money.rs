use std::fmt;

use crate::DomainError;

/// Malaysian ringgit in whole sen. There is no floating point anywhere in the
/// money path, and arithmetic reports overflow instead of wrapping.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MoneySen(i64);

impl MoneySen {
    pub const ZERO: Self = Self(0);

    pub const fn new(sen: i64) -> Self {
        Self(sen)
    }

    pub const fn sen(self) -> i64 {
        self.0
    }

    pub fn checked_add(self, other: Self) -> Result<Self, DomainError> {
        self.0.checked_add(other.0).map(Self).ok_or(DomainError::AmountOverflow)
    }

    pub fn checked_sub(self, other: Self) -> Result<Self, DomainError> {
        self.0.checked_sub(other.0).map(Self).ok_or(DomainError::AmountOverflow)
    }

    /// To the nearest coin there is: 1, 2, 6 and 7 go down, 3, 4, 8 and 9 up.
    /// Only for the amount due, never for a line or a tax.
    pub const fn to_five_sen(self) -> Self {
        Self((self.0 + 2).div_euclid(5) * 5)
    }

    /// Divides an amount so that the parts always add up to it. Left-over sen
    /// go to the largest remainders, and to the first part when they are equal.
    pub fn share(self, weights: &[i128]) -> Result<Vec<Self>, DomainError> {
        let overflow = DomainError::AmountOverflow;
        let all = weights
            .iter()
            .try_fold(0_i128, |sum, weight| sum.checked_add(*weight))
            .ok_or(overflow)?;
        if weights.is_empty() {
            return Ok(vec![]);
        }
        let mut parts = Vec::with_capacity(weights.len());
        for (index, weight) in weights.iter().enumerate() {
            // Without any weight, everything belongs to the first part.
            let (weight, all) = if all == 0 { (i128::from(index == 0), 1) } else { (*weight, all) };
            let exact = i128::from(self.0).checked_mul(weight);
            let exact = exact.ok_or(DomainError::AmountOverflow)?;
            let whole = i64::try_from(exact.div_euclid(all));
            let whole = whole.map_err(|_| DomainError::AmountOverflow)?;
            parts.push((index, whole, exact.rem_euclid(all)));
        }
        let given: i64 = parts.iter().map(|(_, whole, _)| whole).sum();
        let left = usize::try_from(self.0 - given).unwrap_or(0);
        // A stable sort: equal remainders stay in order.
        parts.sort_by_key(|(_, _, rest)| std::cmp::Reverse(*rest));
        for part in parts.iter_mut().take(left) {
            part.1 += 1;
        }
        parts.sort_by_key(|(index, ..)| *index);
        Ok(parts.into_iter().map(|(_, sen, _)| Self(sen)).collect())
    }

    pub fn sum(amounts: impl IntoIterator<Item = Self>) -> Result<Self, DomainError> {
        amounts.into_iter().try_fold(Self::ZERO, Self::checked_add)
    }

    pub fn times(self, quantity: u32) -> Result<Self, DomainError> {
        self.0.checked_mul(i64::from(quantity)).map(Self).ok_or(DomainError::AmountOverflow)
    }
}

impl fmt::Display for MoneySen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        write!(f, "{sign}RM {}.{:02}", abs / 100, abs % 100)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn prints_ringgit_and_sen() {
        assert_eq!(MoneySen::new(1890).to_string(), "RM 18.90");
        assert_eq!(MoneySen::new(5).to_string(), "RM 0.05");
        assert_eq!(MoneySen::new(-2).to_string(), "-RM 0.02");
        assert_eq!(MoneySen::new(i64::MIN).to_string(), "-RM 92233720368547758.08");
    }

    #[test]
    fn overflow_is_an_error() {
        let max = MoneySen::new(i64::MAX);
        assert_eq!(max.checked_add(MoneySen::new(1)), Err(DomainError::AmountOverflow));
        assert_eq!(max.times(2), Err(DomainError::AmountOverflow));
    }

    #[test]
    fn cash_is_rounded_to_five_sen() {
        let rounded: Vec<i64> =
            (100..=110).map(|sen| MoneySen::new(sen).to_five_sen().sen()).collect();
        assert_eq!(rounded, [100, 100, 100, 105, 105, 105, 105, 105, 110, 110, 110]);
    }

    proptest! {
        #[test]
        fn parts_add_up(total in 0_i64..10_000_000, weights in prop::collection::vec(0_i128..1_000_000, 1..20)) {
            let parts = MoneySen::new(total).share(&weights).unwrap();
            prop_assert_eq!(MoneySen::sum(parts.iter().copied()).unwrap().sen(), total);
            prop_assert!(parts.iter().all(|part| part.sen() >= 0));
        }

        #[test]
        fn quantity_equals_repeated_addition(price in 0_i64..1_000_000, qty in 0_u32..50) {
            let mut sum = MoneySen::ZERO;
            for _ in 0..qty {
                sum = sum.checked_add(MoneySen::new(price)).unwrap();
            }
            prop_assert_eq!(MoneySen::new(price).times(qty).unwrap(), sum);
        }
    }
}
