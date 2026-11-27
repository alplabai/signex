//! What a cutout's Depth field takes (#2595, Caner 2026-11-27): a pocket
//! depth in mm from the face it is cut from. A depth that needs no
//! parameter is checked when it is typed (finite, above zero and, on a
//! board, below its thickness); one that names a parameter is checked by
//! the bake. A refused entry is kept in the editor's `numeric_buffers`
//! under [`depth_buffer_key`] and the cutout is left as it was.

use signex_sketch::attr::{PocketDepthError, check_pocket_depth};
use signex_sketch::expr::eval::{EvalContext, eval};
use signex_sketch::expr::parse::parse;
use signex_sketch::id::SketchEntityId;

/// Why a typed depth was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepthRefusal {
    NotANumber,
    NotPositive,
    /// At or past the board's thickness: it would cut through.
    TooDeep,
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
    match literal_mm(text) {
        Some(mm) => match check_pocket_depth(mm, thickness) {
            Ok(_) => DepthEntry::Expr(text.to_string()),
            Err(PocketDepthError::NotFinite) => DepthEntry::Refused(DepthRefusal::NotANumber),
            Err(PocketDepthError::NotPositive) => DepthEntry::Refused(DepthRefusal::NotPositive),
            Err(PocketDepthError::NotLessThanThickness { .. }) => {
                DepthEntry::Refused(DepthRefusal::TooDeep)
            }
        },
        // An expression that names a parameter, checked by the bake.
        None if parse(text.trim_start_matches('=').trim()).is_ok() => {
            DepthEntry::Expr(text.to_string())
        }
        None => DepthEntry::Refused(DepthRefusal::NotANumber),
    }
}

/// The value in mm of a length that names no parameter (`0.6`, `0.6mm`,
/// `= 0.6mm`); a plain number reads as mm.
pub fn literal_mm(expr: &str) -> Option<f64> {
    let body = expr.trim().trim_start_matches('=').trim();
    let quantity = parse(body)
        .ok()
        .and_then(|ast| eval(&ast, &EvalContext::default()).ok())?;
    quantity
        .as_mm()
        .ok()
        .or_else(|| quantity.as_count().ok())
        .filter(|mm| mm.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(read_depth("  ", Some(1.6)), DepthEntry::Clear);
    }

    #[test]
    fn an_out_of_range_depth_is_a_field_error() {
        let refused = |text, thickness| match read_depth(text, thickness) {
            DepthEntry::Refused(why) => Some(why),
            _ => None,
        };
        assert_eq!(refused("(", None), Some(DepthRefusal::NotANumber));
        assert_eq!(refused("0", None), Some(DepthRefusal::NotPositive));
        assert_eq!(refused("-0.2mm", None), Some(DepthRefusal::NotPositive));
        assert_eq!(refused("1.6", Some(1.6)), Some(DepthRefusal::TooDeep));
        assert_eq!(refused("2mm", Some(1.6)), Some(DepthRefusal::TooDeep));
        assert_eq!(refused("2mm", None), None, "a footprint has no board");
    }
}
