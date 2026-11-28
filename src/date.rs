//! A tiny calendar date type: just enough for "is this set tournament-legal yet?".
//! (Avoids pulling in a date/time crate for a few day-count calculations.)

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

/// A calendar date (proleptic Gregorian), stored as days since 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(i64);

impl Date {
    /// Today's date in UTC.
    pub fn today() -> Self {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        Date(secs.div_euclid(86_400))
    }

    pub fn from_ymd(year: i64, month: u32, day: u32) -> Self {
        // Days-from-civil algorithm (Howard Hinnant).
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = month as i64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Date(era * 146_097 + doe - 719_468)
    }

    /// Parses `YYYY-MM-DD`.
    pub fn parse(s: &str) -> Option<Self> {
        let mut parts = s.trim().splitn(3, '-');
        let year = parts.next()?.parse().ok()?;
        let month: u32 = parts.next()?.parse().ok()?;
        let day: u32 = parts.next()?.parse().ok()?;
        ((1..=12).contains(&month) && (1..=31).contains(&day)).then(|| Self::from_ymd(year, month, day))
    }

    pub fn to_ymd(self) -> (i64, u32, u32) {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = yoe + era * 400 + i64::from(month <= 2);
        (year, month, day)
    }

    pub fn add_days(self, days: i64) -> Self {
        Date(self.0 + days)
    }

    /// 0 = Monday ... 6 = Sunday. (1970-01-01 was a Thursday.)
    pub fn weekday(self) -> u32 {
        (self.0 + 3).rem_euclid(7) as u32
    }

    /// The second Friday strictly after this date: when a newly released
    /// expansion becomes tournament-legal (Tournament Handbook 4.1.2).
    pub fn second_friday_after(self) -> Self {
        const FRIDAY: i64 = 4;
        let mut until_friday = (FRIDAY - self.weekday() as i64).rem_euclid(7);
        if until_friday == 0 {
            until_friday = 7;
        }
        self.add_days(until_friday + 7)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d) = self.to_ymd();
        write!(f, "{:04}-{:02}-{:02}", y, m, d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_dates() {
        for s in ["1970-01-01", "2000-02-29", "2026-04-10", "2026-11-28", "2100-12-31"] {
            assert_eq!(Date::parse(s).unwrap().to_string(), s);
        }
        assert_eq!(Date::parse("2026-13-01"), None);
        assert_eq!(Date::parse("nope"), None);
    }

    #[test]
    fn weekdays() {
        assert_eq!(Date::parse("1970-01-01").unwrap().weekday(), 3); // Thursday
        assert_eq!(Date::parse("2026-04-10").unwrap().weekday(), 4); // Friday (rotation day)
        assert_eq!(Date::parse("2026-11-28").unwrap().weekday(), 5); // Saturday
    }

    #[test]
    fn second_friday_after_release() {
        // Released on a Friday: the next Friday doesn't count as "after" twice.
        assert_eq!(Date::parse("2026-11-06").unwrap().second_friday_after().to_string(), "2026-11-20");
        // Released on a Wednesday.
        assert_eq!(Date::parse("2026-03-25").unwrap().second_friday_after().to_string(), "2026-04-03");
    }
}
