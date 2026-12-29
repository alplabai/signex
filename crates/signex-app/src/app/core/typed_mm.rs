//! Numbers and board points typed as text, in mm: the one reading the
//! Properties fields and the commands share.

use signex_i18n_ids::{Translatable, ids};
use signex_types::format::mm_as_stored_nm;
use signex_types::pcb::Point;

/// A typed length in mm or angle in degrees: a number, optionally followed
/// by its unit.
pub(crate) fn parse_number(text: &str) -> Option<f64> {
    parse_typed_number(text).filter(|v| v.is_finite())
}

/// `text` read as [`parse_number`] reads it, a NaN or an infinity kept, so
/// a caller can refuse it as not finite rather than as not a number.
pub(crate) fn parse_typed_number(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    let bare = trimmed
        .strip_suffix("mm")
        .or_else(|| trimmed.strip_suffix('°'))
        .unwrap_or(trimmed)
        .trim();
    bare.parse::<f64>().ok()
}

/// A list of points `<x>,<y>;<x>,<y>;..` in mm, as typed (blank entries,
/// as after a closing `;`, skipped): the one reader of a point list the
/// operand handlers share (`corners`, `through`, `points`). `None` when one
/// entry is not two numbers, or there is none.
pub(crate) fn mm_points(raw: &str) -> Option<Vec<Point>> {
    let points: Vec<Point> = (raw.split(';'))
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| mm_pair(entry, ','))
        .collect::<Option<_>>()?;
    (!points.is_empty()).then_some(points)
}

/// Two numbers in mm typed with `between` between them: a point `<x>,<y>`,
/// a pad size `<x>x<y>`.
pub(crate) fn mm_pair(text: &str, between: char) -> Option<Point> {
    let (x, y) = text.split_once(between)?;
    Some(Point::new(parse_number(x)?, parse_number(y)?))
}

/// The `corners` operand, `<x>,<y>;<x>,<y>;..` in mm: a custom pad's outline
/// (#2242), an area's (#2470).
pub(crate) fn mm_corners(raw: &str) -> Result<Vec<Point>, String> {
    mm_points(raw).ok_or_else(|| format!("`corners` must be <x>,<y>;<x>,<y>;.. in mm, not `{raw}`"))
}

/// `p` (a board point) when the board file can store it (#2985); the
/// outline's corners are checked the same way (#4092).
pub(crate) fn storable_point(p: Point) -> Result<Point, Translatable> {
    let fits = mm_as_stored_nm(p.x).is_some() && mm_as_stored_nm(p.y).is_some();
    fits.then_some(p)
        .ok_or_else(|| Translatable::new(ids::PCB_ROUTE_ORDER_RANGE))
}
