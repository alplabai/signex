//! Point-to-point measurement (#1256): the numbers the Measure tool shows,
//! and the one reading of a typed engineering number (#2182).

use crate::coord::Unit;
use crate::schematic::Point;

/// Why a typed engineering number is refused when it holds a comma, word
/// for word. Engineering values use `.` as the decimal separator in every
/// UI locale; `,` is never one (DECISIONS 2026-11-08, #2182). The app shows
/// it through its catalog line `command-operand-number-comma-decimal`.
pub const COMMA_DECIMAL_REASON: &str = "Use '.' as the decimal separator.";

/// Why [`parse_engineering_number`] refused a piece of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NumberRefused {
    /// A comma in one number: `1,27`, and `1,000` too, which is never read
    /// as 1 or as 1000.
    #[error("Use '.' as the decimal separator.")]
    CommaDecimal,
    /// Not a finite number.
    #[error("not a finite number")]
    NotANumber,
}

/// Is `text` a number typed with a comma: with any trailing unit or `%`
/// stripped, does it read as a finite number once `,` is replaced by `.`
/// (`1,27`, `1,000`, `0,25mm`, `2,5 %`)? Such text is refused with
/// [`COMMA_DECIMAL_REASON`], never guessed at. Other text with a comma
/// (`abc,d`, `1,2,3`, `,`) is no number either way and gets each field's
/// own refusal. The one rule for every field and operand (#2182); points
/// (`x,y`), lists and sketch expressions split on `,` before a number
/// reaches here.
pub fn is_comma_decimal(text: &str) -> bool {
    let number = text
        .trim()
        .trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace() || c == '%');
    number.contains(',')
        && number
            .replace(',', ".")
            .parse::<f64>()
            .is_ok_and(f64::is_finite)
}

/// One engineering number typed as text, surrounding spaces ignored: a
/// finite number with `.` as its decimal separator.
pub fn parse_engineering_number(text: &str) -> Result<f64, NumberRefused> {
    let text = text.trim();
    if is_comma_decimal(text) {
        return Err(NumberRefused::CommaDecimal);
    }
    text.parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or(NumberRefused::NotANumber)
}

/// Millimetres per inch: exactly 25.4 by definition (international yard and
/// pound agreement, 1959).
pub const MM_PER_INCH: f64 = 25.4;

/// Millimetres per mil (thou), 1/1000 inch. Written as the literal `0.0254`,
/// the value every existing site uses.
pub const MM_PER_MIL: f64 = 0.0254;

/// Micrometres per millimetre (SI prefix ratio).
pub const UM_PER_MM: f64 = 1000.0;

/// Millimetres per typographic point: 1/72 inch, the PDF user space unit
/// (ISO 32000-1) and the Typst `pt`. NOT the schematic text point, which is
/// 0.127 mm ([`crate::schematic::SCHEMATIC_PT_TO_MM`]).
pub const MM_PER_TYPOGRAPHIC_POINT: f64 = MM_PER_INCH / 72.0;

/// Typographic points per millimetre, computed as `72.0 / 25.4` like the
/// PDF and notebook exporters do; not the reciprocal of
/// [`MM_PER_TYPOGRAPHIC_POINT`], which may differ in the last bit.
pub const TYPOGRAPHIC_POINTS_PER_MM: f64 = 72.0 / MM_PER_INCH;

/// Millimetres per display unit.
pub fn mm_per(unit: Unit) -> f64 {
    match unit {
        Unit::Mm => 1.0,
        Unit::Mil => MM_PER_MIL,
        Unit::Inch => MM_PER_INCH,
        // Correctly rounded 1/1000 is the literal 0.001 (pinned in tests).
        Unit::Micrometer => 1.0 / UM_PER_MM,
    }
}

/// Decimals a length is shown with in `unit`.
fn decimals(unit: Unit) -> usize {
    match unit {
        Unit::Mm => 3,
        Unit::Mil => 2,
        Unit::Inch => 5,
        Unit::Micrometer => 1,
    }
}

/// A length in millimetres shown in `unit`, e.g. `2.540 mm` or `100.00 mil`.
pub fn format_length_mm(mm: f64, unit: Unit) -> String {
    format!("{:.*} {unit}", decimals(unit), mm / mm_per(unit))
}

/// The bare number of a length in `unit`, as an edit field shows it
/// (`2.540`, no unit suffix).
pub fn length_field_text(mm: f64, unit: Unit) -> String {
    format!("{:.*}", decimals(unit), mm / mm_per(unit))
}

/// The millimetres a length typed in `unit` stands for. `None` when `text`
/// is not a finite number; [`parse_length_field`] says why.
pub fn parse_length_field_mm(text: &str, unit: Unit) -> Option<f64> {
    parse_length_field(text, unit).ok()
}

/// [`parse_length_field_mm`] with the reason a refused text gets.
pub fn parse_length_field(text: &str, unit: Unit) -> Result<f64, NumberRefused> {
    let mm = parse_engineering_number(text)? * mm_per(unit);
    if mm.is_finite() {
        Ok(mm)
    } else {
        Err(NumberRefused::NotANumber)
    }
}

/// `mm` as a coordinate the file can store, `None` past the range of its
/// integer nanometres (about ±9.2e12 mm). A sheet holding such a value
/// could not be saved, so a typed coordinate is refused instead (#2640).
pub fn storable_coordinate_mm(mm: f64) -> Option<f64> {
    crate::format::mm_as_stored_nm(mm).map(|_| mm)
}

/// The offset between two points, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measurement {
    /// `b.x - a.x`.
    pub dx_mm: f64,
    /// `b.y - a.y`.
    pub dy_mm: f64,
}

impl Measurement {
    pub fn between(a: Point, b: Point) -> Self {
        Self {
            dx_mm: b.x - a.x,
            dy_mm: b.y - a.y,
        }
    }

    /// Straight-line distance, in millimetres.
    pub fn distance_mm(&self) -> f64 {
        self.dx_mm.hypot(self.dy_mm)
    }

    /// `dx 2.540 mm  dy 0.000 mm  dist 2.540 mm`, in `unit`.
    pub fn describe(&self, unit: Unit) -> String {
        format!(
            "dx {}  dy {}  dist {}",
            format_length_mm(self.dx_mm, unit),
            format_length_mm(self.dy_mm, unit),
            format_length_mm(self.distance_mm(), unit)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_3_4_5_triangle_measures_5_in_every_unit() {
        let m = Measurement::between(Point::new(1.0, 1.0), Point::new(4.0, 5.0));
        assert_eq!((m.dx_mm, m.dy_mm, m.distance_mm()), (3.0, 4.0, 5.0));
        assert_eq!(
            m.describe(Unit::Mm),
            "dx 3.000 mm  dy 4.000 mm  dist 5.000 mm"
        );
        assert_eq!(
            m.describe(Unit::Micrometer),
            "dx 3000.0 um  dy 4000.0 um  dist 5000.0 um"
        );
    }

    #[test]
    fn a_length_field_round_trips_through_its_unit() {
        assert_eq!(length_field_text(2.54, Unit::Mil), "100.00");
        let mil = parse_length_field_mm(" 100 ", Unit::Mil).unwrap();
        assert!((mil - 2.54).abs() < 1e-12);
        assert_eq!(parse_length_field_mm("1", Unit::Inch), Some(25.4));
        for bad in ["", "abc", "inf", "NaN", "1e999"] {
            assert_eq!(parse_length_field_mm(bad, Unit::Mm), None, "{bad:?}");
        }
    }

    /// #2182: a comma in an engineering number is refused with one reason,
    /// `1,000` too; the same number with `.` reads.
    #[test]
    fn a_comma_decimal_is_refused_with_the_reason() {
        for typed in ["1,27", " 1,27 ", "1,000", ",5", "1,"] {
            assert_eq!(
                parse_engineering_number(typed),
                Err(NumberRefused::CommaDecimal),
                "{typed:?}"
            );
            assert_eq!(
                parse_length_field(typed, Unit::Mm),
                Err(NumberRefused::CommaDecimal)
            );
            assert_eq!(parse_length_field_mm(typed, Unit::Mm), None);
        }
        assert_eq!(parse_engineering_number(" 1.27 "), Ok(1.27));
        assert_eq!(parse_length_field("1.27", Unit::Mm), Ok(1.27));
        assert_eq!(parse_engineering_number("1000"), Ok(1000.0));
        assert_eq!(
            NumberRefused::CommaDecimal.to_string(),
            COMMA_DECIMAL_REASON
        );
        assert_eq!(COMMA_DECIMAL_REASON, "Use '.' as the decimal separator.");
        assert_eq!(
            parse_engineering_number("abc"),
            Err(NumberRefused::NotANumber)
        );
    }

    /// #2182 review: the one comma-number rule. A number typed with a
    /// comma, a trailing unit or `%` allowed, is one; other text with a
    /// comma is not, and is no number either way.
    #[test]
    fn only_a_number_typed_with_a_comma_is_a_comma_number() {
        for typed in ["1,27", "1,000", "0,25mm", "2,5 %", " -1,5 ", "4,7k"] {
            assert!(is_comma_decimal(typed), "{typed:?}");
        }
        for typed in ["abc,d", "1,2,3", ",", "1.27", "abc", ""] {
            assert!(!is_comma_decimal(typed), "{typed:?}");
        }
        for typed in ["abc,d", "1,2,3", ","] {
            assert_eq!(
                parse_engineering_number(typed),
                Err(NumberRefused::NotANumber),
                "{typed:?}"
            );
        }
    }

    /// #2640: a coordinate the nm columns cannot hold is refused; one they
    /// can is kept as typed.
    #[test]
    fn a_coordinate_past_the_files_range_is_refused() {
        assert_eq!(storable_coordinate_mm(200.0), Some(200.0));
        assert_eq!(storable_coordinate_mm(-1.0e9), Some(-1.0e9));
        assert_eq!(storable_coordinate_mm(1.0e13), None);
        assert_eq!(storable_coordinate_mm(-1.0e13), None);
        assert_eq!(storable_coordinate_mm(f64::NAN), None);
    }

    #[test]
    fn mil_and_inch_convert_from_mm() {
        let m = Measurement::between(Point::new(0.0, 0.0), Point::new(2.54, 0.0));
        assert_eq!(
            m.describe(Unit::Mil),
            "dx 100.00 mil  dy 0.00 mil  dist 100.00 mil"
        );
        assert_eq!(
            m.describe(Unit::Inch),
            "dx 0.10000 in  dy 0.00000 in  dist 0.10000 in"
        );
    }

    /// #4001 A1: each named factor is the exact f64 the existing sites use.
    #[test]
    fn length_factors_are_bit_identical_to_the_literals_in_use() {
        assert_eq!(MM_PER_INCH.to_bits(), 25.4_f64.to_bits());
        assert_eq!(MM_PER_MIL.to_bits(), 0.0254_f64.to_bits());
        assert_eq!(UM_PER_MM.to_bits(), 1000.0_f64.to_bits());
        assert_eq!(
            MM_PER_TYPOGRAPHIC_POINT.to_bits(),
            (25.4_f64 / 72.0).to_bits()
        );
        assert_eq!(
            TYPOGRAPHIC_POINTS_PER_MM.to_bits(),
            (72.0_f64 / 25.4).to_bits()
        );
    }

    /// #4001 A1: `mm_per` keeps the trunk literal of every arm.
    #[test]
    fn mm_per_keeps_each_units_trunk_value() {
        assert_eq!(mm_per(Unit::Mm).to_bits(), 1.0_f64.to_bits());
        assert_eq!(mm_per(Unit::Mil).to_bits(), 0.0254_f64.to_bits());
        assert_eq!(mm_per(Unit::Inch).to_bits(), 25.4_f64.to_bits());
        assert_eq!(mm_per(Unit::Micrometer).to_bits(), 0.001_f64.to_bits());
    }

    /// #4001 A1: shown text and the value it reads back as, pinned per unit.
    /// The read-back is the trunk operation: typed number times the trunk
    /// literal for the unit.
    #[test]
    fn lengths_format_and_read_back_as_on_trunk() {
        let cases: [(Unit, f64, [&str; 5]); 4] = [
            (
                Unit::Mm,
                1.0,
                ["0.000 mm", "1.270 mm", "0.025 mm", "25.400 mm", "-2.540 mm"],
            ),
            (
                Unit::Mil,
                0.0254,
                [
                    "0.00 mil",
                    "50.00 mil",
                    "1.00 mil",
                    "1000.00 mil",
                    "-100.00 mil",
                ],
            ),
            (
                Unit::Inch,
                25.4,
                [
                    "0.00000 in",
                    "0.05000 in",
                    "0.00100 in",
                    "1.00000 in",
                    "-0.10000 in",
                ],
            ),
            (
                Unit::Micrometer,
                0.001,
                ["0.0 um", "1270.0 um", "25.4 um", "25400.0 um", "-2540.0 um"],
            ),
        ];
        for (unit, trunk_mm_per, shown) in cases {
            for (mm, text) in [0.0, 1.27, 0.0254, 25.4, -2.54].into_iter().zip(shown) {
                assert_eq!(format_length_mm(mm, unit), text, "{mm} in {unit}");
                let field = length_field_text(mm, unit);
                let typed: f64 = field.parse().unwrap();
                let read = parse_length_field(&field, unit).unwrap();
                assert_eq!(read.to_bits(), (typed * trunk_mm_per).to_bits(), "{field}");
            }
        }
    }

    #[test]
    fn deltas_are_signed_from_a_to_b() {
        let m = Measurement::between(Point::new(5.0, 5.0), Point::new(2.0, 9.0));
        assert_eq!((m.dx_mm, m.dy_mm), (-3.0, 4.0));
        assert_eq!(m.distance_mm(), 5.0);
    }
}
