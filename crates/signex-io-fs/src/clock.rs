//! The wall clock for a headless run, with the one override reproducible
//! builds use.

use std::time::{SystemTime, UNIX_EPOCH};

/// The environment variable that pins the clock (reproducible builds): whole
/// seconds since 1970-01-01 00:00:00 UTC.
pub const SOURCE_DATE_EPOCH: &str = "SOURCE_DATE_EPOCH";

/// Seconds since the Unix epoch: `SOURCE_DATE_EPOCH` when it holds a whole
/// number, else the system clock. A clock set before 1970 reads 0.
pub fn unix_seconds() -> i64 {
    let pinned = std::env::var(SOURCE_DATE_EPOCH)
        .ok()
        .and_then(|text| parse_epoch(&text));
    pinned.unwrap_or_else(|| match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX),
        Err(_) => 0,
    })
}

/// A `SOURCE_DATE_EPOCH` value: whole seconds, surrounding blanks allowed.
fn parse_epoch(text: &str) -> Option<i64> {
    text.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::parse_epoch;

    #[test]
    fn an_epoch_is_whole_seconds() {
        assert_eq!(parse_epoch("1767225600"), Some(1_767_225_600));
        assert_eq!(parse_epoch(" 0\n"), Some(0));
    }

    #[test]
    fn text_that_is_not_a_whole_number_is_no_epoch() {
        for bad in ["", "now", "1.5", "2026-01-01"] {
            assert_eq!(parse_epoch(bad), None, "{bad:?}");
        }
    }
}
