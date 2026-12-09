//! #3673: every operand refusal is a catalog line
//! (`command_operands.ftl`) whose en-US text is the English the parser gave
//! before the catalog, byte for byte.

use signex_i18n::{RenderTranslatable, ids};

use super::operands::{ExpectedForm, OperandError};

/// `error` refuses with catalog line `id`, and renders `english` in en-US,
/// through the catalog and through `Display` alike.
fn assert_refusal(error: &OperandError, id: signex_i18n::MessageId, english: &str) {
    let reason = error.reason();
    assert_eq!(reason.id(), Some(id), "{error:?}");
    assert_eq!(reason.render_en_us(), english, "{error:?}");
    assert_eq!(error.to_string(), english, "{error:?}");
}

#[test]
fn every_operand_refusal_is_a_catalog_line_with_its_english() {
    let cases = [
        (
            OperandError::Malformed("at".into()),
            ids::COMMAND_OPERAND_MALFORMED,
            "`at` is not key=value",
        ),
        (
            OperandError::Unknown {
                command: "place_junction".into(),
                operand: "colour".into(),
            },
            ids::COMMAND_OPERAND_UNKNOWN,
            "`place_junction` takes no operand `colour`",
        ),
        (
            OperandError::Missing {
                command: "place_net_label".into(),
                operand: "text".into(),
            },
            ids::COMMAND_OPERAND_MISSING,
            "`place_net_label` needs the operand `text`",
        ),
        (
            OperandError::Duplicate("at".into()),
            ids::COMMAND_OPERAND_DUPLICATE,
            "operand `at` is given twice",
        ),
        (
            OperandError::Invalid {
                operand: "rotation".into(),
                expected: ExpectedForm::RightAngle,
                got: "45".into(),
            },
            ids::COMMAND_OPERAND_INVALID,
            "operand `rotation` must be a multiple of 90 degrees, got `45`",
        ),
        // The cap is written as digits only, never grouped.
        (
            OperandError::TooMany {
                operand: "ids".into(),
                max: 10_000,
            },
            ids::COMMAND_OPERAND_TOO_MANY,
            "operand `ids` names more than 10000 items",
        ),
    ];
    for (error, id, english) in &cases {
        assert_refusal(error, *id, english);
    }
}

/// The English each form gave before the catalog. Exhaustive, so a new form
/// does not compile until it has its line here.
fn english_of(form: ExpectedForm) -> &'static str {
    match form {
        ExpectedForm::Point => "x,y in mm",
        ExpectedForm::PointOrPinRef => {
            "x,y in mm, a pin reference like R1.2, or a sheet entry like Charger.SDA"
        }
        ExpectedForm::PointInRange => "x,y in mm within the drawing range",
        ExpectedForm::RightAngle => "a multiple of 90 degrees",
        ExpectedForm::Turn => "degrees within ±360",
        ExpectedForm::PlainText => "text without control characters",
        ExpectedForm::NonEmptyText => "non-empty text",
        ExpectedForm::PlainPath => "a path without control characters",
        ExpectedForm::AbsolutePath => "an absolute path",
        ExpectedForm::Bool => "true or false",
        ExpectedForm::Color => "#rrggbb",
        ExpectedForm::PlainDocument => {
            "a document id or an absolute path, without control characters"
        }
        ExpectedForm::Document => "a document id or an absolute path",
        ExpectedForm::Length => "a length in mm above zero",
        ExpectedForm::Uuids => "uuids, comma separated",
    }
}

#[test]
fn every_expected_form_is_one_catalog_line_with_its_english() {
    let mut seen = Vec::new();
    for form in ExpectedForm::ALL {
        let id = form.message_id();
        assert!(!seen.contains(&id), "{form:?} shares a line");
        seen.push(id);
        let error = OperandError::Invalid {
            operand: "at".into(),
            expected: form,
            got: "v".into(),
        };
        let english = format!("operand `at` must be {}, got `v`", english_of(form));
        assert_refusal(&error, ids::COMMAND_OPERAND_INVALID, &english);
    }
}

/// The parser's refusals carry the form, not English: a rotation off the
/// right angles names [`ExpectedForm::RightAngle`].
#[test]
fn the_parser_names_the_form_it_expected() {
    let command = crate::keymap::AppCommandId::new("place_net_label").unwrap();
    let error = super::CommandArgs::parse_operands(&command, &["at=0,0", "text=A", "rotation=45"])
        .unwrap_err();
    assert_eq!(
        error,
        OperandError::Invalid {
            operand: "rotation".into(),
            expected: ExpectedForm::RightAngle,
            got: "45".into(),
        }
    );
}

/// #3692: a refusal repeats the value as sent, bidi isolation marks
/// (U+2068, U+2069) included; only the marks the catalog adds around its
/// arguments are left out.
#[test]
fn a_refusal_repeats_a_value_with_isolation_marks_exactly() {
    let command = crate::keymap::AppCommandId::new("place_net_label").unwrap();
    let error =
        super::CommandArgs::parse_operands(&command, &["at=1\u{2068},2", "text=A"]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "operand `at` must be x,y in mm within the drawing range, got `1\u{2068},2`"
    );
    let values = [
        "\u{2069}",
        "a\u{2068}b\u{2069}c",
        "\u{FDD0}0\u{FDD1}\u{2068}",
    ];
    for got in values {
        let invalid = OperandError::Invalid {
            operand: "rotation".into(),
            expected: ExpectedForm::RightAngle,
            got: got.into(),
        };
        let english = format!("operand `rotation` must be a multiple of 90 degrees, got `{got}`");
        assert_eq!(invalid.to_string(), english, "{got:?}");
        let malformed = OperandError::Malformed(got.into());
        assert_eq!(
            malformed.to_string(),
            format!("`{got}` is not key=value"),
            "{got:?}"
        );
    }
}
