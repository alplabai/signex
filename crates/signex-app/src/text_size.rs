//! Text size (#4084): the base size, in px, every threaded view's text,
//! spacing and chrome lengths are derived from ([`TextScale`]). Unlike the
//! interface scale (#1228) it does not zoom the window: it picks the type
//! scale the views lay out with.
//!
//! The committed value is `UiState::text_size_px`; the live scale views
//! draw with is `UiState::text_scale`, which follows the Preferences draft
//! while the dialog is open and the committed value otherwise.

use crate::styles::TextScale;

/// Smallest text size, in px.
pub const TEXT_SIZE_MIN_PX: u8 = 10;
/// Largest text size, in px.
pub const TEXT_SIZE_MAX_PX: u8 = 16;
/// Distance between the choices in Preferences, in px.
pub const TEXT_SIZE_STEP_PX: u8 = 1;
/// The size every view had before the preference existed.
pub const TEXT_SIZE_DEFAULT_PX: u8 = 12;

/// How a stored `text_size` value was read.
#[derive(Debug, Clone, PartialEq)]
pub struct TextSizeRead {
    /// The size to use: always within 10..=16.
    pub px: u8,
    /// Why the stored value was not used as written; `None` when it was.
    /// Meant for the Messages panel.
    pub problem: Option<String>,
}

/// Read the `text_size` value of `prefs.json`. A missing key is the default
/// and not a problem. A number outside 10..=16 is clamped (and rounded to
/// whole px); anything else (text, null, NaN) falls back to 12. Both are
/// reported.
pub fn parse_text_size(stored: Option<&serde_json::Value>) -> TextSizeRead {
    let Some(value) = stored else {
        return TextSizeRead {
            px: TEXT_SIZE_DEFAULT_PX,
            problem: None,
        };
    };
    let (min, max) = (f64::from(TEXT_SIZE_MIN_PX), f64::from(TEXT_SIZE_MAX_PX));
    match value.as_f64().filter(|v| v.is_finite()) {
        Some(v) if (min..=max).contains(&v) && v.fract() == 0.0 => TextSizeRead {
            px: v as u8,
            problem: None,
        },
        Some(v) => {
            let px = v.round().clamp(min, max) as u8;
            TextSizeRead {
                px,
                problem: Some(format!(
                    "text_size {v} in prefs.json is not a whole number in {min}..={max}; using {px}"
                )),
            }
        }
        None => TextSizeRead {
            px: TEXT_SIZE_DEFAULT_PX,
            problem: Some(format!(
                "text_size {value} in prefs.json is not a number; using {TEXT_SIZE_DEFAULT_PX}"
            )),
        },
    }
}

/// `px` clamped to the allowed range; a draft is never stored raw.
pub fn clamp_px(px: u8) -> u8 {
    px.clamp(TEXT_SIZE_MIN_PX, TEXT_SIZE_MAX_PX)
}

/// The scale views draw with at text size `px` (clamped).
pub fn scale_for_px(px: u8) -> TextScale {
    TextScale::from_base(f32::from(clamp_px(px)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_missing_value_is_the_default_without_a_report() {
        let read = parse_text_size(None);
        assert_eq!((read.px, read.problem), (12, None));
    }

    #[test]
    fn an_in_range_value_is_kept() {
        for px in 10..=16_u8 {
            let read = parse_text_size(Some(&json!(px)));
            assert_eq!((read.px, read.problem), (px, None));
        }
    }

    #[test]
    fn an_out_of_range_or_fractional_value_is_clamped_and_reported() {
        let low = parse_text_size(Some(&json!(4)));
        let high = parse_text_size(Some(&json!(40)));
        let half = parse_text_size(Some(&json!(13.4)));
        assert_eq!((low.px, high.px, half.px), (10, 16, 13));
        assert!(low.problem.is_some() && high.problem.is_some() && half.problem.is_some());
    }

    #[test]
    fn a_malformed_value_falls_back_to_twelve_and_is_reported() {
        for bad in [json!("big"), json!(null), json!([14]), json!({"px": 14})] {
            let read = parse_text_size(Some(&bad));
            assert_eq!(read.px, 12, "{bad}");
            assert!(read.problem.is_some(), "{bad}");
        }
    }

    #[test]
    fn a_draft_is_clamped_and_the_default_scale_is_the_old_one() {
        assert_eq!((clamp_px(0), clamp_px(13), clamp_px(99)), (10, 13, 16));
        assert_eq!(scale_for_px(TEXT_SIZE_DEFAULT_PX), TextScale::DEFAULT);
        assert_eq!(scale_for_px(99), TextScale::from_base(16.0));
    }
}

#[cfg(test)]
mod prefs_file_tests {
    use crate::fonts::{read_text_size_pref_at, write_text_size_pref_at};

    fn prefs_in(dir: &tempfile::TempDir) -> std::path::PathBuf {
        dir.path().join("prefs.json")
    }

    #[test]
    fn the_size_round_trips_through_prefs_json() {
        let dir = tempfile::Builder::new()
            .prefix("snx-4084-rt")
            .tempdir()
            .unwrap();
        let path = prefs_in(&dir);
        for px in 10..=16_u8 {
            write_text_size_pref_at(&path, px);
            assert_eq!(read_text_size_pref_at(&path), px);
        }
    }

    #[test]
    fn a_missing_file_is_the_default_and_silent() {
        let dir = tempfile::Builder::new()
            .prefix("snx-4084-none")
            .tempdir()
            .unwrap();
        let path = prefs_in(&dir);
        // The read is a direct call, on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        assert_eq!(read_text_size_pref_at(&path), 12);
        assert_eq!(caught.count("snx-4084-none"), 0);
    }

    #[test]
    fn an_out_of_range_value_clamps_and_reaches_the_messages_panel() {
        let dir = tempfile::Builder::new()
            .prefix("snx-4084-hi")
            .tempdir()
            .unwrap();
        let path = prefs_in(&dir);
        std::fs::write(&path, br#"{"text_size": 30}"#).unwrap();
        // The read is a direct call, on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        assert_eq!(read_text_size_pref_at(&path), 16);
        assert_eq!(caught.count("snx-4084-hi"), 1);
    }

    #[test]
    fn a_malformed_value_falls_back_to_twelve_and_reaches_the_messages_panel() {
        let dir = tempfile::Builder::new()
            .prefix("snx-4084-bad")
            .tempdir()
            .unwrap();
        let path = prefs_in(&dir);
        std::fs::write(&path, br#"{"text_size": "huge"}"#).unwrap();
        // The read is a direct call, on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        assert_eq!(read_text_size_pref_at(&path), 12);
        assert_eq!(caught.count("snx-4084-bad"), 1);
    }

    #[test]
    fn the_size_is_written_as_a_whole_number() {
        let dir = tempfile::Builder::new()
            .prefix("snx-4084-int")
            .tempdir()
            .unwrap();
        let path = prefs_in(&dir);
        write_text_size_pref_at(&path, 14);
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(json["text_size"].to_string(), "14");
    }
}
