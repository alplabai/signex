//! #4227: the project's board coordinate limit. A project without the key
//! saves the same bytes; a usable value is read and written as a top-level
//! number; a value this build cannot use opens with the default, is named as
//! unread and is written back unchanged until the limit is set.

use std::path::Path;

use super::{
    BOARD_COORDINATE_LIMIT_DEFAULT_MM, BOARD_COORDINATE_LIMIT_MAX_MM, UnreadSetting,
    is_usable_board_coordinate_limit,
};
use crate::project::{ProjectData, encode_project, parse_project_bytes};

const NONE_SET: &str = r#"{
  "active_variant": null,
  "dir": "",
  "enable_git": false,
  "format": "snxprj/1",
  "libraries": [],
  "name": "P",
  "pcb_file": null,
  "schematic_root": null,
  "sheets": [],
  "variant_definitions": []
}"#;

/// The project with the limit stored as `value`, a JSON text.
fn with_limit(value: &str) -> String {
    NONE_SET.replace(
        "\n  \"dir\"",
        &format!("\n  \"board_coordinate_limit_mm\": {value},\n  \"dir\""),
    )
}

fn opened(json: &str) -> ProjectData {
    parse_project_bytes(Path::new("P.snxprj"), json.as_bytes(), |_| false).unwrap()
}

fn written(data: &ProjectData) -> String {
    String::from_utf8(encode_project(data).unwrap()).unwrap()
}

#[test]
fn a_project_without_the_limit_uses_the_default_and_saves_the_same_bytes() {
    let data = opened(NONE_SET);
    assert_eq!(data.board_coordinate_limit_setting(), None);
    assert_eq!(
        data.board_coordinate_limit_mm(),
        BOARD_COORDINATE_LIMIT_DEFAULT_MM
    );
    assert!(data.unread_settings().is_empty());
    assert_eq!(written(&data), NONE_SET);
}

#[test]
fn a_set_limit_is_written_as_a_top_level_number_and_read_back() {
    let mut data = opened(NONE_SET);
    data.set_board_coordinate_limit(Some(2500.0));
    assert_eq!(written(&data), with_limit("2500.0"));
    let again = opened(&written(&data));
    assert_eq!(again.board_coordinate_limit_mm(), 2500.0);
    assert_eq!(written(&again), with_limit("2500.0"));
    // Cleared, the key goes and the bytes are the plain project's again.
    data.set_board_coordinate_limit(None);
    assert_eq!(written(&data), NONE_SET);
}

#[test]
fn an_unusable_limit_opens_with_the_default_and_is_kept_until_set() {
    for stored in ["0", "-5.0", "5000.5", "\"wide\"", "[]"] {
        let file = with_limit(stored);
        let mut data = opened(&file);
        assert_eq!(
            data.board_coordinate_limit_mm(),
            BOARD_COORDINATE_LIMIT_DEFAULT_MM,
            "{stored}"
        );
        let named: Vec<_> = data.unread_settings().into_iter().map(|(s, _)| s).collect();
        assert_eq!(named, [UnreadSetting::BoardCoordinateLimit], "{stored}");
        assert_eq!(
            (data.unread(UnreadSetting::BoardCoordinateLimit)).map(|v| v.text()),
            Some(stored.to_string()),
        );
        assert_eq!(written(&data), file, "{stored}: kept as written");

        let kept = data.unread(UnreadSetting::BoardCoordinateLimit).cloned();
        data.set_board_coordinate_limit(Some(100.0));
        assert!(data.unread_settings().is_empty(), "{stored}");
        assert_eq!(written(&data), with_limit("100.0"));
        // Undo puts the unread value back.
        data.restore_board_coordinate_limit_raw(None, kept);
        assert_eq!(written(&data), file, "{stored}: undone");
    }
}

/// An undo snapshot holds the value as stored, so putting it back keeps
/// the bytes: `2500` stays `2500`, not `2500.0`, and a `null` stays.
#[test]
fn the_raw_value_put_back_keeps_the_bytes() {
    for stored in ["2500", "null", "2500.25"] {
        let file = with_limit(stored);
        let mut data = opened(&file);
        let raw = data.board_coordinate_limit_raw().cloned();
        let unread = data.unread(UnreadSetting::BoardCoordinateLimit).cloned();
        data.set_board_coordinate_limit(Some(100.0));
        data.restore_board_coordinate_limit_raw(raw, unread);
        assert_eq!(written(&data), file, "{stored}");
    }
}

#[test]
fn the_largest_limit_is_five_metres_and_a_limit_is_above_zero() {
    assert!(is_usable_board_coordinate_limit(
        BOARD_COORDINATE_LIMIT_MAX_MM
    ));
    assert!(is_usable_board_coordinate_limit(0.001));
    for refused in [0.0, -1.0, 5000.001, f64::NAN, f64::INFINITY] {
        assert!(!is_usable_board_coordinate_limit(refused), "{refused}");
    }
    assert_eq!(BOARD_COORDINATE_LIMIT_MAX_MM, 5000.0);
    assert_eq!(BOARD_COORDINATE_LIMIT_DEFAULT_MM, 1000.0);
}
