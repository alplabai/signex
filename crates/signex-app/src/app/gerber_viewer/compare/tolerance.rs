//! The tolerance field of the compare bar (mockup row 193d): typed in the
//! viewer's unit, applied as nm.

use crate::app::gerber_viewer::LengthUnit;

/// The most a tolerance may be: 5 mm. Past it everything would match.
pub const MAX_TOLERANCE_NM: i64 = 5_000_000;

const NM_PER_MM: f64 = 1.0e6;
const NM_PER_MIL: f64 = 25_400.0;

/// The catalog words of `unit`'s name.
pub fn unit_id(unit: LengthUnit) -> signex_i18n::MessageId {
    match unit {
        LengthUnit::Mm => signex_i18n::ids::GERBER_VIEWER_UNIT_MM,
        LengthUnit::Mil => signex_i18n::ids::GERBER_VIEWER_UNIT_MIL,
    }
}

/// `text` as a length in `unit`, in nm; `None` for text that is not a
/// finite number from 0 to the cap. `.` is the only decimal separator: a
/// comma is refused (#2182).
pub fn parse(text: &str, unit: LengthUnit) -> Option<i64> {
    let value = signex_types::measure::parse_engineering_number(text).ok()?;
    if value < 0.0 {
        return None;
    }
    let per_unit = match unit {
        LengthUnit::Mm => NM_PER_MM,
        LengthUnit::Mil => NM_PER_MIL,
    };
    let nm = (value * per_unit).round();
    (nm <= MAX_TOLERANCE_NM as f64).then_some(nm as i64)
}
