//! BOM Studio's overage boxes: the default overage and the text a box reads
//! and shows. The overages themselves are the project's (#3715,
//! `bom_overage` and each line's `overage` in the `.snxprj`).

use signex_output::bom::studio::Overage;

/// What a project without an overage of its own uses: 2 %.
pub const DEFAULT: Overage = Overage::percent(2);

/// The overage a text box holds: a percentage with at most two decimals,
/// from 0 to 100 %. `None` for text that is none (the box keeps what was
/// typed and the overage stays as it was). `.` is the only decimal
/// separator: a comma is refused (#2182).
pub fn parse_percent(text: &str) -> Option<Overage> {
    let typed = text.trim().trim_end_matches('%').trim();
    let value = signex_types::measure::parse_engineering_number(typed).ok()?;
    if !(0.0..=100.0).contains(&value) {
        return None;
    }
    // Hundredths of a percent, rounded: 2.25 is 225.
    Some(Overage::from_basis_points((value * 100.0).round() as u32))
}

/// The text a box shows for `overage`: whole percent, or with decimals.
pub fn percent_text(overage: Overage) -> String {
    overage.label().trim_end_matches(" %").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_percentage_text_is_read_to_hundredths() {
        assert_eq!(parse_percent("2"), Some(Overage::percent(2)));
        // #2182: `.` is the only decimal separator; a comma is refused.
        assert_eq!(parse_percent(" 2,5 % "), None);
        assert_eq!(
            parse_percent(" 2.5 % "),
            Some(Overage::from_basis_points(250))
        );
        assert_eq!(parse_percent("2.25"), Some(Overage::from_basis_points(225)));
        assert_eq!(parse_percent("0"), Some(Overage::NONE));
        assert_eq!(parse_percent("-1"), None);
        assert_eq!(parse_percent("101"), None);
        assert_eq!(parse_percent("two"), None);
        assert_eq!(parse_percent(""), None);
    }

    #[test]
    fn the_text_of_an_overage_has_no_percent_sign() {
        assert_eq!(percent_text(Overage::percent(2)), "2");
        assert_eq!(percent_text(Overage::from_basis_points(250)), "2.5");
        assert_eq!(percent_text(Overage::from_basis_points(225)), "2.25");
    }
}
