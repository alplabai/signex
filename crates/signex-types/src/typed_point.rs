//! One point typed as text (#2182): the canonical `x,y` and the forms
//! `(x,y)`, `[x,y]` and `[x y]`, with spaces allowed around the separator
//! and inside the brackets. Points are stored and written as `x,y`; the
//! other forms are input only. `;` is kept for a list of points, so one
//! point refuses it.

use crate::measure::is_comma_decimal;

/// Why [`split_typed_point`] refused a piece of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PointRefused {
    /// An opening bracket without its own closing one, or a bracket inside
    /// the point: `(1,2`, `(1,2]`, `1,2)`, `((1,2))`.
    #[error("the brackets do not match")]
    UnmatchedBrackets,
    /// One coordinate or none: `(1,)`, `[,2]`, `[1]`, `()`.
    #[error("a coordinate is missing")]
    MissingCoordinate,
    /// More than two coordinates: `1,2,3`, `[1 2 3]`.
    #[error("a point has two coordinates")]
    ExtraCoordinate,
    /// Two forms in one: a space and a comma (`[1, 2 3]`), or a space
    /// inside parentheses (`(1 2)`), which only `[x y]` takes.
    #[error("the forms are mixed")]
    MixedForm,
    /// `;`, which separates the points of a list.
    #[error("`;` separates a list of points")]
    PointList,
    /// `[1,5 2,5]`: a space-separated pair typed with decimal commas.
    #[error("Use '.' as the decimal separator.")]
    CommaDecimal,
}

/// Which brackets a typed point has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Brackets {
    None,
    Round,
    Square,
}

/// The x and y texts of one typed point, trimmed and not yet read as
/// numbers, so each caller keeps its own number and range rule. The
/// accepted forms are `x,y`, `(x,y)`, `[x,y]` and `[x y]`.
pub fn split_typed_point(text: &str) -> Result<(&str, &str), PointRefused> {
    let text = text.trim();
    if text.contains(';') {
        return Err(PointRefused::PointList);
    }
    let (inner, brackets) = unbracket(text)?;
    let inner = inner.trim();
    if brackets == Brackets::Square && is_spaced_comma_pair(inner) {
        return Err(PointRefused::CommaDecimal);
    }
    match inner.split_once(',') {
        Some((x, y)) => comma_pair(x.trim(), y.trim()),
        None => spaced_pair(inner, brackets),
    }
}

/// Whether `text` opens with a bracket: a point in one of the bracket
/// forms, unless it fails as a point and names a bracketed sheet or
/// designator before a `.` (the operand parser's `bracketed_pin_ref`).
pub fn is_bracketed_point(text: &str) -> bool {
    text.trim_start().starts_with(['(', '['])
}

/// `text` without its outer brackets, and which they were.
fn unbracket(text: &str) -> Result<(&str, Brackets), PointRefused> {
    let is_bracket = |c: char| matches!(c, '(' | ')' | '[' | ']');
    let (inner, brackets) =
        if let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
            (inner, Brackets::Round)
        } else if let Some(inner) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            (inner, Brackets::Square)
        } else {
            (text, Brackets::None)
        };
    if inner.contains(is_bracket) {
        return Err(PointRefused::UnmatchedBrackets);
    }
    Ok((inner, brackets))
}

/// `x,y` once split at its first comma.
fn comma_pair<'a>(x: &'a str, y: &'a str) -> Result<(&'a str, &'a str), PointRefused> {
    if x.is_empty() || y.is_empty() {
        return Err(PointRefused::MissingCoordinate);
    }
    if y.contains(',') {
        return Err(PointRefused::ExtraCoordinate);
    }
    if x.contains(char::is_whitespace) || y.contains(char::is_whitespace) {
        return Err(PointRefused::MixedForm);
    }
    Ok((x, y))
}

/// A point with no comma: `[x y]` only.
fn spaced_pair(inner: &str, brackets: Brackets) -> Result<(&str, &str), PointRefused> {
    let mut parts = inner.split_whitespace();
    match (parts.next(), parts.next(), parts.next()) {
        (Some(x), Some(y), None) if brackets == Brackets::Square => Ok((x, y)),
        (Some(_), Some(_), None) => Err(PointRefused::MixedForm),
        (Some(_), Some(_), Some(_)) => Err(PointRefused::ExtraCoordinate),
        _ => Err(PointRefused::MissingCoordinate),
    }
}

/// `1,5 2,5`: two space-separated numbers, one typed with a decimal comma.
/// `1, 2` is not one: its comma is the separator.
fn is_spaced_comma_pair(inner: &str) -> bool {
    let parts: Vec<&str> = inner.split_whitespace().collect();
    let is_separator = |part: &&str| part.starts_with(',') || part.ends_with(',');
    parts.len() == 2 && !parts.iter().any(is_separator) && parts.iter().any(|p| is_comma_decimal(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2182: every accepted form gives the same two coordinates, spaces
    /// around the separator and inside the brackets allowed.
    #[test]
    fn every_accepted_form_gives_the_two_coordinates() {
        for typed in [
            "5.08,10.16",
            " 5.08 , 10.16 ",
            "(5.08,10.16)",
            "( 5.08 , 10.16 )",
            "[5.08,10.16]",
            "[ 5.08, 10.16 ]",
            "[5.08 10.16]",
            "[  5.08   10.16  ]",
            "[5.08\t10.16]",
        ] {
            assert_eq!(split_typed_point(typed), Ok(("5.08", "10.16")), "{typed:?}");
        }
        assert_eq!(split_typed_point("[-1 -2]"), Ok(("-1", "-2")));
    }

    /// Mismatched brackets, a missing or extra coordinate and a mixed
    /// form are each refused with their reason.
    #[test]
    fn a_malformed_point_is_refused_with_its_reason() {
        use PointRefused as R;
        for (typed, why) in [
            ("(1,2", R::UnmatchedBrackets),
            ("1,2)", R::UnmatchedBrackets),
            ("(1,2]", R::UnmatchedBrackets),
            ("[1,2)", R::UnmatchedBrackets),
            ("((1,2))", R::UnmatchedBrackets),
            ("[1 2", R::UnmatchedBrackets),
            ("(1,)", R::MissingCoordinate),
            ("[,2]", R::MissingCoordinate),
            ("[1]", R::MissingCoordinate),
            ("()", R::MissingCoordinate),
            ("[ ]", R::MissingCoordinate),
            ("1,", R::MissingCoordinate),
            ("1,2,3", R::ExtraCoordinate),
            ("[1 2 3]", R::ExtraCoordinate),
            ("(1 2 3)", R::ExtraCoordinate),
            ("[1, 2 3]", R::MixedForm),
            ("1 2,3", R::MixedForm),
            ("(1 2)", R::MixedForm),
            ("0,0; 10.16,0", R::PointList),
            ("[0 0; 10.16 0]", R::PointList),
            ("1,2;", R::PointList),
        ] {
            assert_eq!(split_typed_point(typed), Err(why), "{typed:?}");
        }
    }

    /// `[1,5 2,5]` reads as two numbers typed with decimal commas, refused
    /// with the decimal reason; `[1, 2]` is the comma form.
    #[test]
    fn a_spaced_pair_with_decimal_commas_is_refused_with_the_decimal_reason() {
        for typed in ["[1,5 2,5]", "[1,5 2]", "[ 1 2,5 ]"] {
            assert_eq!(
                split_typed_point(typed),
                Err(PointRefused::CommaDecimal),
                "{typed:?}"
            );
        }
        assert_eq!(
            PointRefused::CommaDecimal.to_string(),
            crate::measure::COMMA_DECIMAL_REASON
        );
        assert_eq!(split_typed_point("[1, 2]"), Ok(("1", "2")));
        assert_eq!(split_typed_point("[1 ,2]"), Ok(("1", "2")));
    }

    #[test]
    fn only_an_opening_bracket_marks_a_bracketed_point() {
        assert!(is_bracketed_point("[1 2]"));
        assert!(is_bracketed_point(" (1,2)"));
        assert!(!is_bracketed_point("R1.2"));
        assert!(!is_bracketed_point("1.5"));
    }
}
