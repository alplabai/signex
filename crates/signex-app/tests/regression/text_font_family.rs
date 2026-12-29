//! #510 - a font family set from the Properties panel goes through the
//! engine (undoable), is stored on the item as typed, and a family this
//! machine lacks is reported once per document in the Messages panel while
//! the stored name is left alone.

use signex_app::app::contracts::EditMsg;
use signex_app::app::{Message, Signex, TabInfo, TabKind};
use signex_app::dock::DockMessage;
use signex_app::panels::PanelMsg;
use signex_types::schematic::{HAlign, Label, LabelType, Point, SchematicSheet, TextNote, VAlign};
use std::path::{Path, PathBuf};

const MISSING: &str = "Surely Not Installed 510";

fn label(id: uuid::Uuid) -> Label {
    Label {
        uuid: id,
        ..Label::new("VIN", Point::new(20.0, 20.0), LabelType::Net)
    }
}

fn note(id: uuid::Uuid) -> TextNote {
    TextNote {
        uuid: id,
        text: "note".to_string(),
        position: Point::new(40.0, 40.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

fn app_with(sheet: SchematicSheet, path: &Path) -> Signex {
    let _ = signex_app::diagnostics::init_logging();
    // The scan is a startup Task; a fixed catalog keeps this test off the
    // machine's fonts.
    signex_app::fonts::catalog::install(signex_app::fonts::catalog::FontCatalog::from_families([
        "Fira Mono",
    ]));
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    let (mut app, _task) = Signex::new();
    app.document_state
        .engines
        .insert(path.to_path_buf(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "fonts".to_string(),
        path: path.to_path_buf(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path.to_path_buf());
    app
}

fn set_family(app: &mut Signex, target: signex_engine::TextTarget, family: Option<&str>) {
    let _ = app.update(Message::Dock(DockMessage::Panel(
        PanelMsg::EditTextFontFamily(target, family.map(str::to_string)),
    )));
}

/// The notices for `document`, without Fluent's isolation marks. The
/// diagnostics buffer is process-wide, so notices other tests in this binary
/// raised for their own documents are filtered out by the sheet the notice's
/// actions act on (#3401: the text names no sheet, it counts them).
fn missing_notices(app: &Signex, document: &str) -> Vec<String> {
    app.document_view
        .panel_ctx
        .diagnostics
        .iter()
        .filter(|entry| match &entry.link {
            Some(signex_app::diagnostics::MessageLink::MissingFont {
                document: on,
                family,
            }) => family == MISSING && on.file_name().is_some_and(|name| name == document),
            _ => false,
        })
        .map(|entry| entry.message.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn label_family(app: &Signex, path: &Path, id: uuid::Uuid) -> Option<String> {
    app.document_state.engines[path]
        .document()
        .labels
        .iter()
        .find(|label| label.uuid == id)
        .and_then(|label| label.font_family.clone())
}

#[test]
fn a_family_edit_is_stored_as_typed_and_undone_with_one_undo() {
    let id = uuid::Uuid::now_v7();
    let path = PathBuf::from("font-edit.snxsch");
    let sheet = SchematicSheet {
        labels: vec![label(id)],
        ..Default::default()
    };
    let mut app = app_with(sheet, &path);

    set_family(
        &mut app,
        signex_engine::TextTarget::Label(id),
        Some(MISSING),
    );
    assert_eq!(
        label_family(&app, &path, id).as_deref(),
        Some(MISSING),
        "a family this machine lacks is still what the document stores"
    );
    assert!(
        app.document_state.is_document_dirty(&path)
            || app
                .document_state
                .is_document_dirty(&app.document_state.tabs[0].path)
    );

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(label_family(&app, &path, id), None);
}

#[test]
fn a_missing_family_is_reported_once_per_document() {
    let (first, second) = (uuid::Uuid::now_v7(), uuid::Uuid::now_v7());
    let path = PathBuf::from("font-notice.snxsch");
    let sheet = SchematicSheet {
        labels: vec![label(first), label(second)],
        text_notes: vec![note(uuid::Uuid::now_v7())],
        ..Default::default()
    };
    let mut app = app_with(sheet, &path);

    set_family(
        &mut app,
        signex_engine::TextTarget::Label(first),
        Some(MISSING),
    );
    let after_first = missing_notices(&app, "font-notice.snxsch");
    assert_eq!(after_first.len(), 1, "{after_first:?}");
    // Caner (2026-12-02), #3401 Q6: the notice counts texts and sheets.
    assert!(
        after_first[0].starts_with(&format!("Font “{MISSING}” is missing"))
            && after_first[0].contains("1 text on 1 sheet is drawn with Iosevka"),
        "{}",
        after_first[0]
    );

    // A second item naming the same family does not repeat the notice.
    set_family(
        &mut app,
        signex_engine::TextTarget::Label(second),
        Some(MISSING),
    );
    assert_eq!(missing_notices(&app, "font-notice.snxsch").len(), 1);
}

#[test]
fn the_sheet_default_family_is_set_through_the_engine_and_undone() {
    let path = PathBuf::from("font-default.snxsch");
    let mut app = app_with(SchematicSheet::default(), &path);

    let _ = app.update(Message::Dock(DockMessage::Panel(
        PanelMsg::SetDocumentFontFamily(Some(MISSING.to_string())),
    )));
    assert_eq!(
        app.document_state.engines[&path]
            .document()
            .font_family
            .as_deref(),
        Some(MISSING)
    );

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(
        app.document_state.engines[&path].document().font_family,
        None
    );
}
