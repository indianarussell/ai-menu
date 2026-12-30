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

    proptest! {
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
