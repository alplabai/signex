//! The wall clock for a headless run, with the one override reproducible
//! builds use.

use std::ffi::OsStr;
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

/// The warning for a `SOURCE_DATE_EPOCH` that is set but not whole seconds,
/// in which case [`unix_seconds`] reads the system clock instead and the run
/// would not repeat. `None` when it is unset or good. The caller prints it.
pub fn epoch_warning() -> Option<String> {
    epoch_problem(std::env::var_os(SOURCE_DATE_EPOCH).as_deref())
}

/// [`epoch_warning`] for the value read.
fn epoch_problem(value: Option<&OsStr>) -> Option<String> {
    let value = value?;
    if value.to_str().and_then(parse_epoch).is_some() {
        return None;
    }
    Some(format!(
        "signex-batch: warning: {SOURCE_DATE_EPOCH} is `{}`, not whole seconds since 1970; \
         using the system clock",
        value.to_string_lossy()
    ))
}

/// A `SOURCE_DATE_EPOCH` value: whole seconds, surrounding blanks allowed.
fn parse_epoch(text: &str) -> Option<i64> {
    text.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::{epoch_problem, parse_epoch};

    #[test]
    fn an_unset_or_good_epoch_raises_no_warning() {
        assert_eq!(epoch_problem(None), None);
        assert_eq!(epoch_problem(Some(OsStr::new("1767225600"))), None);
        assert_eq!(epoch_problem(Some(OsStr::new(" 0\n"))), None);
    }

    #[test]
    fn a_malformed_epoch_is_warned_about_by_name_and_value() {
        for bad in ["", "now", "1.5", "2026-01-01"] {
            let text = epoch_problem(Some(OsStr::new(bad))).expect(bad);
            assert!(text.contains("SOURCE_DATE_EPOCH"), "{text}");
            assert!(text.contains(&format!("`{bad}`")), "{text}");
            assert!(text.contains("system clock"), "{text}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_epoch_that_is_not_unicode_is_warned_about() {
        use std::os::unix::ffi::OsStrExt;
        assert!(epoch_problem(Some(OsStr::from_bytes(b"12\xFF"))).is_some());
    }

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
