//! The value a part placed from a row carries (#3131): the row's own first,
//! the symbol's comment only when the row has nothing. Several rows sharing
//! one symbol (resistor values of a database library) each keep their value.

use crate::component::ComponentRow;

/// `ComponentRow.parameters` key holding the part's value ("10k", "100 nF").
/// Keys compare without letter case, so a class template's `value` is it too.
pub const VALUE_PARAM: &str = "Value";

impl ComponentRow {
    /// The row's [`VALUE_PARAM`] parameter as shown, `None` when absent or
    /// blank. The exact spelling wins; otherwise, of the keys differing
    /// only in case, the first in sorted key order (`VALUE` before `value`),
    /// whatever order the row was built in.
    pub fn value_param(&self) -> Option<String> {
        let exact = self.parameters.get(VALUE_PARAM);
        exact
            .or_else(|| {
                self.parameters
                    .iter()
                    .filter(|(key, _)| key.eq_ignore_ascii_case(VALUE_PARAM))
                    .min_by(|(a, _), (b, _)| a.cmp(b))
                    .map(|(_, value)| value)
            })
            .map(|value| value.display().trim().to_owned())
            .filter(|value| !value.is_empty())
    }

    /// The value a part placed from this row takes: its [`VALUE_PARAM`]
    /// parameter, else its primary MPN, else `symbol_comment`. A blank step
    /// counts as none. Power ports and flags have their own rule (the app's
    /// `library::place`).
    pub fn placed_value(&self, symbol_comment: &str) -> String {
        if let Some(value) = self.value_param() {
            return value;
        }
        let mpn = self.primary_mpn.mpn.trim();
        if !mpn.is_empty() {
            return mpn.to_owned();
        }
        symbol_comment.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ParamValue;
    use crate::component::tests::fixture_row;

    fn row(value: Option<(&str, ParamValue)>, mpn: &str) -> ComponentRow {
        let mut row = fixture_row();
        row.primary_mpn.mpn = mpn.to_owned();
        if let Some((key, value)) = value {
            row.parameters.insert(key.to_owned(), value);
        }
        row
    }

    fn text(s: &str) -> ParamValue {
        ParamValue::Text(s.to_owned())
    }

    #[test]
    fn the_value_parameter_comes_first() {
        let row = row(Some(("Value", text("10k"))), "CRCW080510K0FKEA");
        assert_eq!(row.placed_value("R"), "10k");
    }

    #[test]
    fn without_a_value_parameter_the_mpn_is_used() {
        let row = row(None, "CRCW080510K0FKEA");
        assert_eq!(row.placed_value("R"), "CRCW080510K0FKEA");
    }

    #[test]
    fn without_a_value_or_an_mpn_the_symbol_comment_is_used() {
        assert_eq!(row(None, "").placed_value("R"), "R");
    }

    #[test]
    fn a_blank_step_counts_as_none() {
        let row = row(Some(("Value", text("  "))), " ");
        assert_eq!(row.placed_value("R"), "R");
    }

    #[test]
    fn a_template_spelled_value_key_is_the_value_parameter() {
        let row = row(Some(("value", text("74HC00"))), "");
        assert_eq!(row.placed_value("74HC"), "74HC00");
    }

    #[test]
    fn the_exact_spelling_wins_over_another_case() {
        let mut row = row(Some(("value", text("lower"))), "");
        row.parameters.insert("Value".into(), text("exact"));
        assert_eq!(row.placed_value("R"), "exact");
    }

    #[test]
    fn of_several_case_variants_the_first_in_sorted_order_is_the_value() {
        for order in [["value", "VALUE", "vALue"], ["vALue", "value", "VALUE"]] {
            let mut row = row(None, "");
            for key in order {
                row.parameters.insert(key.to_owned(), text(key));
            }
            assert_eq!(row.value_param().as_deref(), Some("VALUE"), "{order:?}");
        }
    }

    #[test]
    fn a_measurement_value_reads_as_shown() {
        let measured = ParamValue::Measurement {
            value: 4700.0,
            unit: "ohm".into(),
        };
        let shown = measured.display();
        let row = row(Some(("Value", measured)), "MPN");
        assert_eq!(row.placed_value("R"), shown.trim());
    }

    #[test]
    fn two_rows_sharing_a_symbol_keep_their_own_values() {
        let first = row(Some(("Value", text("10k"))), "");
        let mut second = row(Some(("Value", text("4k7"))), "");
        second.symbol_ref = first.symbol_ref;
        assert_eq!(first.placed_value("R"), "10k");
        assert_eq!(second.placed_value("R"), "4k7");
    }
}
