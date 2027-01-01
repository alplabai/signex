//! #4210, Caner (2026-12-22): a project whose file holds a value this build
//! cannot read for `fab_outputs`, `router_tool_diameter` or `rules.min_slot`
//! opens with the default in use. Messages names the file, the setting, the
//! value and the default once per open, and a save writes the value back.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_types::document_id::DocumentId;
use signex_types::project::{ProjectData, UnreadSetting, encode_project, parse_project_bytes};

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::path_ops::settle;
use crate::app::{FileMsg, Message, Signex};
use crate::test_scope::OwnLines;

/// `data` as it reads back once `set` has changed its file: the way a
/// stored value this build cannot read gets into a project in a test.
pub(crate) fn reread(data: &ProjectData, path: &Path, set: impl FnOnce(&mut Value)) -> ProjectData {
    let mut value: Value = serde_json::from_slice(&encode_project(data).expect("encodes")).unwrap();
    set(&mut value);
    let bytes = serde_json::to_vec_pretty(&value).expect("json");
    parse_project_bytes(path, &bytes, |_| false).expect("reads")
}

/// A project file `<stem>.snxprj` in `dir` changed by `set`. It has an id,
/// so opening it adds none.
fn project_file(dir: &Path, stem: &str, set: impl FnOnce(&mut Value)) -> PathBuf {
    let path = dir.join(format!("{stem}.snxprj"));
    let mut source = app_workspace(&dir.to_string_lossy(), &[]);
    let data = &mut source.document_state.projects[0].data;
    data.document_id = Some(DocumentId::new());
    let data = reread(data, &path, set);
    signex_types::project::write_project(&path, &data).expect("project file");
    path
}

/// Open the project at `path`, check its one Messages line `line` (given
/// the file name) and that a save writes the file back byte for byte; the
/// loaded data.
fn opens_names_and_keeps(
    setting: UnreadSetting,
    raw: Value,
    line: impl FnOnce(&str) -> String,
) -> ProjectData {
    let dir = tempfile::tempdir().expect("tempdir");
    let stem = format!("Unread{}", uuid::Uuid::now_v7().simple());
    let key = setting.key_path();
    let stored = raw.clone();
    let path = project_file(dir.path(), &stem, |value| match key.split_once('.') {
        Some((section, key)) => {
            let mut rules = json!({"schema": 2});
            rules[key] = stored;
            value[section] = rules;
        }
        None => value[key] = stored,
    });
    let on_disk = std::fs::read(&path).expect("read");
    let expected = line(&format!("{stem}.snxprj"));
    // The open is handled in `update`, run by `settle` on this thread.
    let caught = OwnLines::begin();

    let (mut app, _task) = Signex::new();
    let open = || Message::File(FileMsg::Opened(Some(path.clone())));
    settle(&mut app, open());
    assert_eq!(
        caught.count(&expected),
        1,
        "Messages names the file, the setting, the value and the default: {expected}"
    );
    let data = (app.document_state.projects.iter())
        .find(|project| project.path == path)
        .expect("the project opens")
        .data
        .clone();
    assert_eq!(data.unread(setting).map(|v| v.raw().clone()), Some(raw));
    assert!(!app.document_state.is_document_dirty(&path), "not an edit");
    let saved = encode_project(&data).expect("encodes");
    assert_eq!(saved, on_disk, "a save writes the file back byte for byte");

    // Opening it again only shows the project already open: no second line.
    settle(&mut app, open());
    assert_eq!(app.document_state.projects.len(), 1);
    assert_eq!(caught.count(&expected), 1);
    data
}

#[test]
fn an_unreadable_fab_outputs_opens_with_the_defaults_named_in_messages() {
    let data = opens_names_and_keeps(UnreadSetting::FabOutputs, json!({"step": "yes"}), |file| {
        format!(
            "{file}: this version cannot read the fabrication outputs fab_outputs = \
             {{\"step\":\"yes\"}}, so the default outputs are in use. A save keeps the value as \
             it is until you change the outputs."
        )
    });
    assert_eq!(data.fab_outputs, None, "the defaults are in use");
}

#[test]
fn an_unreadable_router_tool_diameter_opens_with_none_named_in_messages() {
    let data = opens_names_and_keeps(UnreadSetting::RouterToolDiameter, json!("wide"), |file| {
        format!(
            "{file}: this version cannot read the router tool diameter router_tool_diameter = \
             \"wide\", so no router tool diameter is in use and inside corners are not checked. \
             A save keeps the value as it is until a fab tier or profile sets the diameter."
        )
    });
    assert_eq!(data.router_tool_diameter(), None, "none is in use");
}

#[test]
fn an_unreadable_min_slot_opens_with_none_named_in_messages() {
    let data = opens_names_and_keeps(UnreadSetting::MinSlot, json!(-1.0), |file| {
        format!(
            "{file}: this version cannot read the min slot rules.min_slot = -1.0, so no min \
             slot is in use and slots are not checked. A save keeps the value as it is until a \
             fab tier or profile sets the min slot."
        )
    });
    let rules = data.rules.as_ref().expect("the rules are read");
    assert_eq!(rules.min_slot(), None, "none is in use");
}

/// #4227: a board coordinate limit past the largest one is not used.
#[test]
fn an_unusable_board_coordinate_limit_opens_with_the_default_named_in_messages() {
    let setting = UnreadSetting::BoardCoordinateLimit;
    let data = opens_names_and_keeps(setting, json!(9000.0), |file| {
        format!(
            "{file}: this version cannot use the board coordinate limit \
             board_coordinate_limit_mm = 9000.0, so the default limit of 1000 mm from the board \
             file's zero point is in use. A save keeps the value as it is until the limit is set."
        )
    });
    assert_eq!(
        data.board_coordinate_limit_mm(),
        1000.0,
        "the default is in use"
    );
}

#[test]
fn a_project_that_reads_whole_has_no_unread_line() {
    let dir = tempfile::tempdir().expect("tempdir");
    let app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let data = &app.document_state.projects[0].data;
    let i18n = signex_i18n::I18n::en_us();
    let lines = super::unread_lines(Path::new("P.snxprj"), data, &i18n);
    assert!(lines.is_empty(), "{lines:?}");
}
