//! What a cutout's Depth field takes (#2595): a pocket
//! depth in mm from the face it is cut from. A depth that needs no
//! parameter is checked when it is typed (it evaluates, is finite, above
//! zero and, on a board, below its thickness; `1/0` does not evaluate, so
//! it is refused); one that names a parameter is checked by the bake. On a
//! board whose thickness is not above zero no depth is taken (#3320). A
//! refused entry is kept in the editor's `numeric_buffers` under
//! [`depth_buffer_key`] and the cutout is left as it was.

use signex_sketch::attr::{PocketDepthError, check_pocket_board, check_pocket_depth};
use signex_sketch::expr::parse::parse;
use signex_sketch::id::SketchEntityId;

use super::length_literal::literal_mm;

/// Why a typed depth was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepthRefusal {
    NotANumber,
    NotPositive,
    /// At or past the board's thickness: it would cut through.
    TooDeep,
    /// The board's thickness is not above zero: no depth fits (#3320).
    NoBoardThickness,
}

/// What the Depth field does with the text typed into it.
#[derive(Debug, Clone, PartialEq)]
pub enum DepthEntry {
    /// An empty field: the pocket has no depth.
    Clear,
    /// The expression to store as `depth_expr`.
    Expr(String),
    Refused(DepthRefusal),
}

/// The `numeric_buffers` key of the Depth field of cutout `id`.
pub fn depth_buffer_key(id: SketchEntityId) -> String {
    format!("cutout_depth.{}", id.0)
}

/// Read `text` as a pocket depth on a board `thickness` mm thick (`None`
/// in a footprint, which has no board).
pub fn read_depth(text: &str, thickness: Option<f64>) -> DepthEntry {
    let text = text.trim();
    if text.is_empty() {
        return DepthEntry::Clear;
    }
    let refusal = |e: PocketDepthError| match e {
        PocketDepthError::NotFinite => DepthRefusal::NotANumber,
        PocketDepthError::NotPositive => DepthRefusal::NotPositive,
        PocketDepthError::NotLessThanThickness { .. } => DepthRefusal::TooDeep,
        PocketDepthError::NoBoardThickness { .. } => DepthRefusal::NoBoardThickness,
    };
    if let Err(e) = check_pocket_board(thickness) {
        return DepthEntry::Refused(refusal(e));
    }
    let Ok(ast) = parse(text.trim_start_matches('=').trim()) else {
        return DepthEntry::Refused(DepthRefusal::NotANumber);
    };
    // An expression that names a parameter, checked by the bake.
    if !signex_expr::references(&ast).is_empty() {
        return DepthEntry::Expr(text.to_string());
    }
    // One that names none must evaluate here: `1/0` does not (#3320).
    match literal_mm(text).map(|mm| check_pocket_depth(mm, thickness)) {
        Some(Ok(_)) => DepthEntry::Expr(text.to_string()),
        Some(Err(e)) => DepthEntry::Refused(refusal(e)),
        None => DepthEntry::Refused(DepthRefusal::NotANumber),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(text: &str, thickness: Option<f64>) -> Option<DepthRefusal> {
        match read_depth(text, thickness) {
            DepthEntry::Refused(why) => Some(why),
            _ => None,
        }
    }

    #[test]
    fn a_plain_or_unit_depth_is_taken() {
        assert_eq!(read_depth("0.6", None), DepthEntry::Expr("0.6".into()));
        assert_eq!(
            read_depth(" 0.6mm ", Some(1.6)),
            DepthEntry::Expr("0.6mm".into())
        );
        assert_eq!(
            read_depth("= depth", Some(1.6)),
            DepthEntry::Expr("= depth".into())
        );
        assert_eq!(
            read_depth("= depth / 2", None),
            DepthEntry::Expr("= depth / 2".into())
        );
        assert_eq!(read_depth("  ", Some(1.6)), DepthEntry::Clear);
    }

    #[test]
    fn an_out_of_range_depth_is_a_field_error() {
        assert_eq!(refused("(", None), Some(DepthRefusal::NotANumber));
        assert_eq!(refused("0", None), Some(DepthRefusal::NotPositive));
        assert_eq!(refused("-0.2mm", None), Some(DepthRefusal::NotPositive));
        assert_eq!(refused("1.6", Some(1.6)), Some(DepthRefusal::TooDeep));
        assert_eq!(refused("2mm", Some(1.6)), Some(DepthRefusal::TooDeep));
        assert_eq!(refused("2mm", None), None, "a footprint has no board");
    }

    /// #3320: a parameter-free depth that does not evaluate (`1/0`) is
    /// refused when typed, not taken for the bake to fail on.
    #[test]
    fn a_parameter_free_depth_that_does_not_evaluate_is_refused() {
        for text in ["1/0", "=1mm/0", "0 % 0", "5deg"] {
            assert_eq!(
                refused(text, None),
                Some(DepthRefusal::NotANumber),
                "{text}"
            );
            assert_eq!(
                refused(text, Some(1.6)),
                Some(DepthRefusal::NotANumber),
                "{text}"
            );
        }
    }

    /// #3320: on a board whose thickness is not above zero, no depth is
    /// taken, a parameter expression included; clearing the field still is.
    #[test]
    fn a_depth_on_a_board_with_no_thickness_is_refused() {
        for thickness in [0.0, -1.6, f64::NAN, f64::INFINITY] {
            for text in ["0.6", "0.6mm", "= depth"] {
                assert_eq!(
                    refused(text, Some(thickness)),
                    Some(DepthRefusal::NoBoardThickness),
                    "{text} on {thickness}"
                );
            }
            assert_eq!(read_depth("", Some(thickness)), DepthEntry::Clear);
        }
    }
}
