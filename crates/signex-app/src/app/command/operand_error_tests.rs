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
        ExpectedForm::PointForms => "one point in mm written x,y, (x,y), [x,y] or [x y]",
        ExpectedForm::SinglePoint => "one point in mm, not a list separated by ;",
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

fn parsed(command: &str, operands: &[&str]) -> Result<super::CommandArgs, OperandError> {
    let command = crate::keymap::AppCommandId::new(command).unwrap();
    super::CommandArgs::parse_operands(&command, operands)
}

/// #2182: an angle, a view turn or a length typed with a comma is refused
/// with the reason, `1,000` too, and never read as another number; the same
/// value with `.` reads.
#[test]
fn a_number_operand_with_a_comma_is_refused_with_the_reason() {
    let document = std::env::temp_dir().join("rooms.snxpcb");
    let document = format!("document={}", document.display());
    for typed in ["1,5", "1,000"] {
        let cases = [
            (
                "place_net_label",
                vec![
                    "at=0,0".to_string(),
                    "text=A".into(),
                    format!("rotation={typed}"),
                ],
                "rotation",
            ),
            ("view_rotate", vec![format!("degrees={typed}")], "degrees"),
            (
                "create_rooms_from_sheets",
                vec![document.clone(), format!("margin={typed}")],
                "margin",
            ),
        ];
        for (command, operands, operand) in cases {
            let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
            let error = parsed(command, &operands).unwrap_err();
            assert_eq!(
                error,
                OperandError::CommaDecimal {
                    operand: operand.into(),
                    got: typed.into(),
                }
            );
            let english =
                format!("operand `{operand}` got `{typed}`: Use '.' as the decimal separator.");
            assert_refusal(&error, ids::COMMAND_OPERAND_COMMA_DECIMAL, &english);
        }
    }
    assert!(
        parsed(
            "create_rooms_from_sheets",
            &[document.as_str(), "margin=1.5"]
        )
        .is_ok()
    );
    assert!(parsed("view_rotate", &["degrees=1.5"]).is_ok());
}

/// #2182, what does not change: a point is `x,y` (`1,27` is x 1, y 27) and
/// a list splits on its commas.
#[test]
fn a_point_and_a_list_still_split_on_their_commas() {
    let args = parsed("place_net_label", &["at=1,27", "text=A"]).unwrap();
    assert_eq!(
        args.operand("at"),
        Some(&super::OperandValue::Point(1.0, 27.0))
    );
    let (a, b) = (uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2));
    let ids = format!("ids={a},{b}");
    let args = parsed("save_snippet", &["name=amp", ids.as_str()]).unwrap();
    assert_eq!(
        args.operand("ids"),
        Some(&super::OperandValue::Targets(vec![a, b]))
    );
}

/// #2182 review: an operand whose text has a comma but is no number
/// (`abc,d`, `1,2,3`) gets its form's refusal, not the comma one.
#[test]
fn a_comma_in_text_that_is_no_number_gets_the_forms_refusal() {
    for typed in ["abc,d", "1,2,3", ","] {
        let degrees = format!("degrees={typed}");
        let error = parsed("view_rotate", &[degrees.as_str()]).unwrap_err();
        assert_eq!(
            error,
            OperandError::Invalid {
                operand: "degrees".into(),
                expected: ExpectedForm::Turn,
                got: typed.into(),
            },
            "{typed:?}"
        );
        assert!(!error.to_string().contains("decimal separator"), "{error}");
    }
}

/// #2182: a point operand reads `(x,y)`, `[x,y]` and `[x y]` as it reads
/// `x,y`, spaces inside allowed.
#[test]
fn a_point_operand_takes_every_accepted_form() {
    for typed in [
        "5.08,10.16",
        "(5.08,10.16)",
        "( 5.08 , 10.16 )",
        "[5.08,10.16]",
        "[5.08 10.16]",
        " [ 5.08  10.16 ] ",
    ] {
        let at = format!("at={typed}");
        let args = parsed("place_junction", &[at.as_str()]).unwrap();
        assert_eq!(
            args.operand("at"),
            Some(&super::OperandValue::Point(5.08, 10.16)),
            "{typed:?}"
        );
    }
}

/// #2182: mismatched brackets, a missing or extra coordinate and a mixed
/// form are refused naming the accepted forms; `;` (a list of points) is
/// refused as one point is taken; a `[x y]` pair typed with decimal commas
/// gets the decimal reason. None is read as a pin reference.
#[test]
fn a_malformed_point_operand_is_refused_naming_the_forms() {
    let forms = "one point in mm written x,y, (x,y), [x,y] or [x y]";
    for typed in [
        "(5.08,10.16",
        "(5.08,10.16]",
        "[5.08 10.16",
        "5.08,10.16)",
        "(5.08,)",
        "[5.08]",
        "[]",
        "[1 2 3]",
        "[1, 2 3]",
        "(1 2)",
        "R1.2,",
    ] {
        let at = format!("at={typed}");
        let error = parsed("place_junction", &[at.as_str()]).unwrap_err();
        assert_eq!(
            error,
            OperandError::Invalid {
                operand: "at".into(),
                expected: ExpectedForm::PointForms,
                got: typed.into(),
            },
            "{typed:?}"
        );
        let english = format!("operand `at` must be {forms}, got `{typed}`");
        assert_refusal(&error, ids::COMMAND_OPERAND_INVALID, &english);
    }
    for typed in ["0,0; 10.16,0", "[0 0; 10.16 0]"] {
        let at = format!("at={typed}");
        let error = parsed("place_junction", &[at.as_str()]).unwrap_err();
        let english = format!(
            "operand `at` must be one point in mm, not a list separated by ;, got `{typed}`"
        );
        assert_refusal(&error, ids::COMMAND_OPERAND_INVALID, &english);
    }
    let error = parsed("place_junction", &["at=[1,5 2,5]"]).unwrap_err();
    assert_eq!(
        error,
        OperandError::CommaDecimal {
            operand: "at".into(),
            got: "[1,5 2,5]".into(),
        }
    );
}

/// #2182 review: a pin reference to a sheet or designator whose name opens
/// with brackets is still a pin reference, as before the bracket forms, and is
/// kept as typed; a malformed point with a `.` is not one.
#[test]
fn a_bracketed_sheet_pin_reference_still_resolves() {
    for (typed, designator, pin) in [
        ("(PSU).VIN", "(PSU)", "VIN"),
        ("[A].SDA", "[A]", "SDA"),
        ("(Power Stage).EN", "(Power Stage)", "EN"),
        ("(old) PSU.VIN", "(old) PSU", "VIN"),
        ("[v2] Charger.SDA", "[v2] Charger", "SDA"),
    ] {
        let at = format!("at={typed}");
        let args = parsed("place_junction", &[at.as_str()]).unwrap();
        assert_eq!(
            args.operand("at"),
            Some(&super::OperandValue::PinRef {
                designator: designator.into(),
                pin: pin.into(),
            }),
            "{typed:?}"
        );
        assert_eq!(
            args.operand_texts().get("at").map(String::as_str),
            Some(typed)
        );
    }
    for typed in ["[5.08 10.16", "[1.5]", "(1.5 2)", "(1,2).5"] {
        let at = format!("at={typed}");
        let error = parsed("place_junction", &[at.as_str()]).unwrap_err();
        assert!(
            matches!(error, OperandError::Invalid { .. }),
            "{typed:?}: {error:?}"
        );
    }
}
