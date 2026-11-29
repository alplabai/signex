//! The STEP file checks the footprint editor attaches with (#3132); the
//! file read itself is the app's (dispatch/library/step_file_read_tests.rs).

use super::*;

#[test]
fn either_extension_in_any_case_is_a_step_name() {
    for name in ["body.step", "body.stp", "BODY.STEP", "Body.Stp"] {
        assert!(has_step_extension(std::path::Path::new(name)), "{name}");
    }
    for name in ["body.wrl", "body.txt", "body", "body.step.bak"] {
        assert!(!has_step_extension(std::path::Path::new(name)), "{name}");
    }
}

#[test]
fn other_text_is_not_a_step_file() {
    for body in [&b"solid cube\nendsolid\n"[..], b"", b"\0\x01\x02"] {
        assert_eq!(check_step_bytes(body), Err(StepFileRefusal::NotStep));
    }
    assert_eq!(check_step_bytes(b"ISO-10303-21;\n"), Ok(()));
}

#[test]
fn a_byte_order_mark_and_leading_blank_lines_are_allowed() {
    assert!(has_step_header(b"\xEF\xBB\xBFISO-10303-21;\n"));
    assert!(has_step_header(b"\r\n  ISO-10303-21;\n"));
    assert!(!has_step_header(b"HEADER;\nISO-10303-21;\n"));
}

/// The size check is the model limit the file format already has.
#[test]
fn a_size_over_the_model_limit_is_refused_with_its_size() {
    assert_eq!(refuse_size(MAX_MODEL_BYTES), Ok(()));
    assert_eq!(
        refuse_size(MAX_MODEL_BYTES + 1),
        Err(StepFileRefusal::TooLarge {
            size: MAX_MODEL_BYTES + 1
        })
    );
}
