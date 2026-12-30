use std::fmt;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Tz;

use crate::DomainError;

/// The hour (0 to 11, local time) at which one trading day ends and the next
/// begins. A cafe that closes at 1 am uses 3 or 4, so late orders stay on the
/// day the shift started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayEndHour(u8);

impl DayEndHour {
    pub fn new(hour: u8) -> Result<Self, DomainError> {
        if hour < 12 { Ok(Self(hour)) } else { Err(DomainError::Invalid { field: "day_end_hour" }) }
    }

    pub const fn get(self) -> u8 {
        self.0
    }
}

/// The trading day an order, payment or shift belongs to. Reports group by
/// this stored value, so they never need a database date function.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BusinessDate(NaiveDate);

impl BusinessDate {
    pub fn at(moment: DateTime<Utc>, zone: Tz, day_end: DayEndHour) -> Self {
        let local = moment.with_timezone(&zone).naive_local();
        Self((local - Duration::hours(i64::from(day_end.0))).date())
    }

    pub const fn from_date(date: NaiveDate) -> Self {
        Self(date)
    }

    pub const fn date(self) -> NaiveDate {
        self.0
    }
}

impl fmt::Display for BusinessDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.format("%Y-%m-%d"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use chrono_tz::Asia::Kuala_Lumpur;

    fn kl(day: u32, hour: u32, min: u32) -> DateTime<Utc> {
        Kuala_Lumpur.with_ymd_and_hms(2026, 12, day, hour, min, 0).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn midnight_day_end_follows_the_calendar() {
        let end = DayEndHour::new(0).unwrap();
        assert_eq!(BusinessDate::at(kl(30, 23, 59), Kuala_Lumpur, end).to_string(), "2026-12-30");
        assert_eq!(BusinessDate::at(kl(31, 0, 0), Kuala_Lumpur, end).to_string(), "2026-12-31");
    }

    #[test]
    fn late_orders_stay_on_the_day_that_started_them() {
        let end = DayEndHour::new(4).unwrap();
        assert_eq!(BusinessDate::at(kl(31, 3, 59), Kuala_Lumpur, end).to_string(), "2026-12-30");
        assert_eq!(BusinessDate::at(kl(31, 4, 0), Kuala_Lumpur, end).to_string(), "2026-12-31");
    }

    #[test]
    fn early_morning_in_malaysia_is_still_yesterday_in_utc() {
        let end = DayEndHour::new(0).unwrap();
        let moment = kl(30, 7, 0);
        assert_eq!(moment.date_naive().to_string(), "2026-12-29");
        assert_eq!(BusinessDate::at(moment, Kuala_Lumpur, end).to_string(), "2026-12-30");
    }

    #[test]
    fn afternoon_day_end_is_refused() {
        assert!(DayEndHour::new(12).is_err());
    }
}
