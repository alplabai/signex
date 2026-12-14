//! #2182: an engineering number typed with a comma is refused with one
//! reason, and what keeps `,` as a separator does not change: a sketch
//! expression's arguments and an imported CSV file's fields. Points and
//! lists: `command::operand_error_tests`.

use signex_i18n::{I18n, ids, t};

use super::{refusal_text, refusal_words};

#[test]
fn a_comma_number_is_refused_in_the_catalog_words() {
    let i18n = I18n::en_us();
    for typed in ["1,27", "1,000"] {
        let otherwise = t!(i18n, ids::PCB_STACK_NOT_A_NUMBER, "text" => typed);
        let words = refusal_words(&i18n, typed, otherwise).into_string();
        assert_eq!(words, "Use '.' as the decimal separator.");
        assert_eq!(
            refusal_text(typed, "other".into()),
            signex_types::measure::COMMA_DECIMAL_REASON
        );
    }
    let otherwise = t!(i18n, ids::PCB_STACK_NOT_A_NUMBER, "text" => "abc");
    let words = refusal_words(&i18n, "abc", otherwise).into_string();
    assert!(words.contains("abc"), "{words}");
    assert_eq!(refusal_text("abc", "other".into()), "other");
    // Review of #2182: the comma reason only for a number typed with a
    // comma; other text with one keeps the generic refusal.
    assert_eq!(
        refusal_text("0,25mm", "other".into()),
        signex_types::measure::COMMA_DECIMAL_REASON
    );
    for text in ["abc,d", "1,2,3", ","] {
        assert_eq!(refusal_text(text, "other".into()), "other", "{text:?}");
        let otherwise = t!(i18n, ids::PCB_STACK_NOT_A_NUMBER, "text" => text);
        let words = refusal_words(&i18n, text, otherwise).into_string();
        assert!(!words.contains("decimal separator"), "{text:?}: {words}");
    }
}

/// A sketch expression keeps `,` between its arguments.
#[test]
fn a_sketch_expression_still_splits_its_arguments_on_commas() {
    let node = signex_expr::parse("max(1, 2.5)").expect("an expression");
    let value = signex_expr::eval(&node, &signex_expr::NoBindings).expect("a value");
    assert_eq!(value.value, 2.5);
}

/// An imported CSV file splits on `,`; a quoted field keeps its comma.
#[test]
fn a_csv_import_still_splits_on_commas() {
    let rows = signex_output::parameter_csv::records("Name,Value\nR1,\"1,27\"\nR2,2.54\n");
    assert_eq!(
        rows,
        vec![
            vec!["Name".to_string(), "Value".to_string()],
            vec!["R1".to_string(), "1,27".to_string()],
            vec!["R2".to_string(), "2.54".to_string()],
        ]
    );
}
