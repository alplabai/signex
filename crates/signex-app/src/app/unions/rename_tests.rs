//! Esc in the Unions name field (#3529): the union goes back to its old name
//! with no step left, on the sheet in view or on another sheet, and the
//! canvas selection stays.

use std::path::{Path, PathBuf};

use signex_types::schematic::{
    Junction, Point, SchUnion, SchematicSheet, SelectedItem, SelectedKind,
};
use uuid::Uuid;

use super::UnionsMsg;
use crate::app::{EditMsg, Message, Signex, TabInfo, TabKind};

const UNION: Uuid = Uuid::from_u128(100);
const OLD_NAME: &str = "Input filter";

fn junction(n: u128) -> Junction {
    Junction {
        uuid: Uuid::from_u128(n),
        position: Point::new(n as f64 * 2.54, 0.0),
        ..Default::default()
    }
}

/// A sheet with three junctions, the first two in the union when `union`.
fn sheet(union: bool) -> SchematicSheet {
    let mut sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_owned(),
        junctions: (1..=3).map(junction).collect(),
        ..Default::default()
    };
    if union {
        sheet.unions.push(SchUnion {
            uuid: UNION,
            name: OLD_NAME.into(),
            tags: Vec::new(),
            members: vec![Uuid::from_u128(1), Uuid::from_u128(2)],
            locked: false,
        });
    }
    sheet
}

fn open(app: &mut Signex, path: &Path, sheet: SchematicSheet) {
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    app.document_state
        .engines
        .insert(path.to_path_buf(), engine);
    app.document_state.tabs.push(TabInfo {
        title: path.display().to_string(),
        path: path.to_path_buf(),
        project_id: None,
        kind: TabKind::Schematic,
    });
}

/// Sheet A in view; the union is on B when `union_on_b`, else on A. The
/// third junction of A is selected on the canvas.
fn app(union_on_b: bool) -> (Signex, PathBuf, PathBuf) {
    let (a, b) = (PathBuf::from("/p/a.snxsch"), PathBuf::from("/p/b.snxsch"));
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    open(&mut app, &a, sheet(!union_on_b));
    open(&mut app, &b, sheet(union_on_b));
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(a.clone());
    app.interaction_state.active_canvas_mut().selected = vec![selected_junction()];
    (app, a, b)
}

fn selected_junction() -> SelectedItem {
    SelectedItem::new(Uuid::from_u128(3), SelectedKind::Junction)
}

fn send(app: &mut Signex, msg: UnionsMsg) {
    let _ = app.update(Message::Edit(EditMsg::Unions(msg)));
}

fn name_on(app: &Signex, path: &Path) -> String {
    let doc = app.document_state.engines[path].document();
    signex_engine::unions::union_by_id(doc, UNION)
        .expect("the union")
        .name
        .clone()
}

fn position(app: &Signex, path: &Path) -> usize {
    app.document_state.engines[path].undo_position()
}

/// Pick the union on `sheet`, type a new name key by key, then press Esc.
fn type_then_escape(app: &mut Signex, sheet: &Path) {
    send(
        app,
        UnionsMsg::RowPicked {
            sheet: sheet.to_path_buf(),
            union: UNION,
        },
    );
    send(app, UnionsMsg::RenameEdited("O".into()));
    send(app, UnionsMsg::RenameEdited("Ou".into()));
    assert_eq!(name_on(app, sheet), "Ou", "renamed as typed");
    send(app, UnionsMsg::RenameCancelled);
}

/// Sheet A in view, the union picked on B: Esc puts B's name back
/// and leaves no step on B; A and its selection are untouched.
#[test]
fn escape_reverts_a_rename_on_a_sheet_not_in_view() {
    let (mut app, a, b) = app(true);
    let (before_a, before_b) = (position(&app, &a), position(&app, &b));
    type_then_escape(&mut app, &b);
    assert_eq!(name_on(&app, &b), OLD_NAME);
    assert_eq!(position(&app, &b), before_b, "no step left on B");
    assert_eq!(position(&app, &a), before_a, "A is not stepped");
    assert!(app.ui_state.unions.rename_draft.is_none());
    assert_eq!(
        app.interaction_state.active_canvas().selected,
        vec![selected_junction()]
    );
}

/// The union on the sheet in view: Esc puts the name back with no step and
/// keeps the canvas selection, which a rename never changes.
#[test]
fn escape_on_the_sheet_in_view_keeps_the_selection() {
    let (mut app, a, _b) = app(false);
    let before = position(&app, &a);
    type_then_escape(&mut app, &a);
    assert_eq!(name_on(&app, &a), OLD_NAME);
    assert_eq!(position(&app, &a), before, "no step left");
    assert_eq!(
        app.interaction_state.active_canvas().selected,
        vec![selected_junction()],
        "Esc in the field keeps the selection"
    );
}
