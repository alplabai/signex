//! Numeric text-field parsing for the editors. The domain rule lives in
//! [`signex_types::numeric`]; this adds the part the app owns, telling
//! the user (Messages panel) when a value was refused.

use std::ops::RangeInclusive;

use signex_i18n::{I18n, Localized, ids, t};
use signex_types::measure::is_comma_decimal;
use signex_types::numeric::{FiniteParseError, parse_finite_f64};

/// The words that refuse typed number `text`: the decimal-comma refusal
/// (#2182, "Use '.' as the decimal separator.") when it is a number typed
/// with a comma ([`is_comma_decimal`]), else `otherwise`.
pub(crate) fn refusal_words(i18n: &I18n, text: &str, otherwise: Localized) -> Localized {
    if is_comma_decimal(text) {
        t!(i18n, ids::COMMAND_OPERAND_NUMBER_COMMA_DECIMAL)
    } else {
        otherwise
    }
}

/// [`refusal_words`] as en-US text, for a refusal that leaves the screen
/// (an agent reply, a headless result).
pub(crate) fn refusal_text(text: &str, otherwise: String) -> String {
    if is_comma_decimal(text) {
        signex_types::measure::COMMA_DECIMAL_REASON.to_string()
    } else {
        otherwise
    }
}

/// Parse a typed numeric field. `None` means "leave the stored value
/// alone": the text is mid-edit (`1.`, `-`) or not a finite number.
///
/// Text that is *not a number at all* stays quiet because the user is
/// usually still typing it. `nan` / `inf` / an overflow is a complete,
/// deliberate-looking input that would corrupt geometry, so it is
/// reported at `warn!` (the default log filter drops `debug!`).
pub(crate) fn parse_field_f64(text: &str) -> Option<f64> {
    match parse_field_number(text) {
        FieldNumber::Number(v) => Some(v),
        FieldNumber::NotANumber | FieldNumber::Refused => None,
    }
}

/// A typed line width: empty is 0, the default width; a number must be zero
/// or more. `None` is refused (#2767).
pub(crate) fn typed_line_width(text: &str) -> Option<f64> {
    if text.trim().is_empty() {
        return Some(0.0);
    }
    parse_finite_f64(text).ok().filter(|width| *width >= 0.0)
}

/// Whether a box shows `text` as invalid (#2767): `reads` says it holds a
/// value the box can store; empty and a lone `-` are the start of one.
pub(crate) fn text_refused(text: &str, reads: bool) -> bool {
    !matches!(text.trim(), "" | "-") && !reads
}

/// A typed number inside `range`. `None` is refused, never pulled to a bound
/// (#2767). Silent, so a view can ask it too.
pub(crate) fn typed_in_range(text: &str, range: RangeInclusive<f64>) -> Option<f64> {
    parse_finite_f64(text)
        .ok()
        .filter(|value| range.contains(value))
}

/// What a typed field's text is, for callers that treat "not a number"
/// (fall back to text) differently from "refused" (keep the old value).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FieldNumber {
    /// A finite number.
    Number(f64),
    /// Not a number at all; the refusal is silent (the user may be mid-edit).
    NotANumber,
    /// `nan` / `inf` / an overflow. Already reported to the Messages panel.
    Refused,
}

/// Classify a typed numeric field, reporting a refusal at `warn!`.
pub(crate) fn parse_field_number(text: &str) -> FieldNumber {
    parse_named_field_number("Numeric field edit", text)
}

/// [`parse_field_number`] for a dialog box the refusal line should name
/// (`"Move Selection X"`), so the user can tell which box to fix.
pub(crate) fn parse_named_field_number(field: &str, text: &str) -> FieldNumber {
    match parse_finite_f64(text) {
        Ok(v) => FieldNumber::Number(v),
        Err(FiniteParseError::NotANumber(_)) => FieldNumber::NotANumber,
        Err(err @ FiniteParseError::NonFinite(_)) => {
            crate::diagnostics::log_warning(format!("{field} refused: {err}"));
            FieldNumber::Refused
        }
    }
}

/// Parse a grid step field (Grid Properties Step, the fast grids): it must
/// be a finite number above zero. The error is the user-facing reason for
/// the refusal.
pub(crate) fn validated_grid_step(text: &str) -> Result<f64, String> {
    match parse_finite_f64(text) {
        Ok(step) => positive_grid_step(step),
        Err(err) => Err(err.to_string()),
    }
}

/// A grid step that is already a number: finite and above zero, or the
/// reason it is refused.
pub(crate) fn positive_grid_step(step: f64) -> Result<f64, String> {
    if !step.is_finite() {
        Err(format!("{step} is not a finite number"))
    } else if step > 0.0 {
        Ok(step)
    } else {
        Err(format!("{step} is not above zero"))
    }
}

/// The finest grid step the footprint editor takes, in mm: enough to follow
/// a datasheet's dimensions.
const FOOTPRINT_GRID_MIN_MM: f64 = 0.01;

/// `step` as a footprint grid step in mm, or the reason it is refused. The
/// step the grid already holds (`held`) passes, so a file saved with a finer
/// one keeps it while its other settings change.
pub(crate) fn footprint_grid_step(step: f64, held: Option<f64>) -> Result<f64, String> {
    let step = positive_grid_step(step)?;
    if step >= FOOTPRINT_GRID_MIN_MM || held == Some(step) {
        Ok(step)
    } else {
        Err(format!(
            "{step} mm is finer than the {FOOTPRINT_GRID_MIN_MM} mm minimum"
        ))
    }
}

/// [`positive_grid_step`] for a grid held as `f32` mm (the schematic snap
/// grid): also refused when it does not survive the narrowing (overflows to
/// infinity or underflows to zero).
pub(crate) fn positive_grid_step_f32(step: f64) -> Result<f32, String> {
    let mm = positive_grid_step(step)? as f32;
    if mm.is_finite() && mm > 0.0 {
        Ok(mm)
    } else {
        Err(format!("{step} is out of range for a grid"))
    }
}

#[cfg(test)]
mod grid_step_tests {
    use super::*;

    #[test]
    fn a_grid_step_must_be_finite_and_above_zero() {
        assert_eq!(validated_grid_step(" 1.27 "), Ok(1.27));
        assert!(validated_grid_step("0").is_err());
        assert!(validated_grid_step("-2.54").is_err());
        assert!(validated_grid_step("nan").is_err());
        assert!(validated_grid_step("inf").is_err());
        assert!(validated_grid_step("1.27mm").is_err());
    }

    #[test]
    fn a_number_outside_the_range_is_refused_not_pulled_in() {
        assert_eq!(typed_in_range(" 10 ", 10.0..=20.0), Some(10.0));
        assert_eq!(typed_in_range("20", 10.0..=20.0), Some(20.0));
        for bad in ["9.99", "20.01", "abc", "nan", "inf", ""] {
            assert_eq!(typed_in_range(bad, 10.0..=20.0), None, "{bad:?}");
        }
    }

    #[test]
    fn empty_and_a_lone_minus_are_not_shown_as_invalid() {
        for start in ["", "  ", "-", " - "] {
            assert!(!text_refused(start, false), "{start:?}");
        }
        assert!(text_refused("abc", false));
        assert!(!text_refused("1.5", true));
    }

    #[test]
    fn an_f32_grid_step_refuses_what_the_narrowing_breaks() {
        assert_eq!(positive_grid_step_f32(2.54), Ok(2.54_f32));
        assert!(positive_grid_step_f32(1e300).is_err());
        assert!(positive_grid_step_f32(1e-300).is_err());
        assert!(positive_grid_step_f32(f64::NAN).is_err());
    }
}

#[cfg(test)]
#[path = "numeric_field_comma_tests.rs"]
mod comma_tests;
