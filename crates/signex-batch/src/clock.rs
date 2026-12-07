//! The date and time an export prints, from the port's clock.
//!
//! The GUI formats its local clock as `YYYY-MM-DD` and `HH:MM`
//! (`DocumentTimes::facts`). A headless run has no time zone to ask, so it
//! prints UTC; a CI job pins the value with `SOURCE_DATE_EPOCH`.

use signex_output::DocumentFacts;

/// The facts for `unix_seconds` (seconds since 1970-01-01 00:00:00 UTC).
/// `${ModifiedDate}` stays empty: the port reads no file times.
pub(crate) fn document_facts(unix_seconds: i64) -> DocumentFacts {
    let days = unix_seconds.div_euclid(86_400);
    let of_day = unix_seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    DocumentFacts {
        current_date: format!("{year:04}-{month:02}-{day:02}"),
        current_time: format!("{:02}:{:02}", of_day / 3600, of_day % 3600 / 60),
        ..DocumentFacts::default()
    }
}

/// The proleptic Gregorian date `days` after 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::document_facts;

    #[test]
    fn the_epoch_is_midnight_on_the_first_of_january_1970() {
        let facts = document_facts(0);
        assert_eq!(facts.current_date, "1970-01-01");
        assert_eq!(facts.current_time, "00:00");
    }

    #[test]
    fn a_new_year_and_a_leap_day_are_dated_right() {
        assert_eq!(document_facts(1_767_225_600).current_date, "2026-01-01");
        let leap = document_facts(1_709_210_096);
        assert_eq!(leap.current_date, "2024-02-29");
        assert_eq!(leap.current_time, "12:34");
    }

    #[test]
    fn the_last_second_of_a_day_stays_on_that_day() {
        let facts = document_facts(1_767_225_599);
        assert_eq!(facts.current_date, "2025-12-31");
        assert_eq!(facts.current_time, "23:59");
    }

    #[test]
    fn no_file_time_is_claimed() {
        assert!(document_facts(1_767_225_600).modified_dates.is_empty());
    }
}
