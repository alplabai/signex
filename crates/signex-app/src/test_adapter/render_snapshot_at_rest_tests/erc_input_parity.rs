//! #2448 step 2: before Run ERC reads its active sheet from the engine
//! instead of the render snapshot, the two give the same input and the same
//! outcome at rest, with a sheet, the board or no sheet active.
//!
//! With the board active or no sheet open, both sides have `active == None`,
//! so outcome parity there holds by construction; the evidence in those cases
//! is that no stale sheet snapshot is paired with the board.

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet, SheetPin};

use super::{Fixture, Origin, fixture, fixture_with, sheet};
use crate::app::Signex;
use crate::app::core::checks::erc::ErcRunOutcome;

type ActivePair = Option<(PathBuf, SchematicSheet)>;

fn encoded(active: &ActivePair) -> Option<(PathBuf, serde_json::Value)> {
    let (path, sheet) = active.as_ref()?;
    Some((path.clone(), serde_json::to_value(sheet).expect("encode")))
}

/// The outcome with its maps in path order, so equal runs print equal.
fn canonical(outcome: &ErcRunOutcome) -> String {
    let by_path: BTreeMap<_, _> = outcome.by_path.iter().collect();
    let frames: BTreeMap<_, _> = outcome.page_frames.iter().collect();
    format!(
        "{by_path:#?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{frames:?}\n{:?}",
        outcome.warnings,
        outcome.infos,
        outcome.rule_set,
        outcome.waived_hidden,
        outcome.waived_findings,
        outcome.lapsed_waivers,
        outcome.checked,
    )
}

/// Run ERC's input from the render snapshot equals the one from the engine,
/// and so do the two runs' outcomes. Returns whether a render snapshot was
/// paired in, and how many findings the run filed.
fn assert_parity(app: &Signex, state: &str) -> (bool, usize) {
    let [(render_active, render), (engine_active, engine)] = app.erc_runs_render_and_engine();
    assert_eq!(
        encoded(&render_active),
        encoded(&engine_active),
        "{state}: the active sheet Run ERC reads is not the engine document"
    );
    assert_eq!(
        canonical(&render),
        canonical(&engine),
        "{state}: ERC from the render snapshot differs from ERC from the engine"
    );
    let found = render.by_path.values().map(Vec::len).sum();
    (render_active.is_some(), found)
}

/// [`assert_parity`] with a sheet active: its render snapshot is paired in
/// and the run finds something, so the parity is not vacuous.
fn assert_sheet_parity(app: &Signex, state: &str) {
    let (paired, found) = assert_parity(app, state);
    assert!(
        paired,
        "{state}: the active sheet's render snapshot is paired in"
    );
    assert!(found > 0, "{state}: the run has a finding");
}

/// Run command `id` on `a`.
fn run_on_a(fx: &mut Fixture, id: &str) {
    let document = format!("document={}", fx.a.display());
    fx.run(id, &[&document], Origin::Person);
}

#[test]
fn erc_input_parity_with_a_sheet_active_after_open_edit_undo_and_redo() {
    let mut fx = fixture();
    assert_sheet_parity(fx.app(), "fresh open");
    fx.place_text(&fx.a.clone(), Origin::Person);
    assert_eq!(fx.notes(&fx.a), 1, "the edit landed");
    assert_sheet_parity(fx.app(), "after an edit");
    run_on_a(&mut fx, "undo");
    assert_eq!(fx.notes(&fx.a), 0, "the undo landed");
    assert_sheet_parity(fx.app(), "after undo");
    run_on_a(&mut fx, "redo");
    assert_eq!(fx.notes(&fx.a), 1, "the redo landed");
    assert_sheet_parity(fx.app(), "after redo");
}

#[test]
fn erc_input_parity_with_a_sheet_active_after_an_edit_is_saved() {
    let mut fx = fixture();
    fx.place_text(&fx.a.clone(), Origin::Person);
    run_on_a(&mut fx, "save_document");
    let saved = std::fs::read_to_string(&fx.a).expect("read a back");
    let on_disk = signex_types::format::SnxSchematic::parse(&saved);
    assert!(
        on_disk.is_ok_and(|s| s.sheet.text_notes.len() == 1),
        "the edit was saved"
    );
    assert_sheet_parity(fx.app(), "after save");
}

/// `a` with a sheet symbol for `b` whose pin `SUB` no label in `b` answers.
fn parent_of_b() -> SchematicSheet {
    let mut parent = sheet(0);
    parent.child_sheets.push(ChildSheet {
        uuid: uuid::Uuid::now_v7(),
        name: "b".into(),
        filename: "b.snxsch".into(),
        position: Point::new(152.4, 50.8),
        size: (25.4, 25.4),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![SheetPin {
            uuid: uuid::Uuid::now_v7(),
            name: "SUB".into(),
            direction: "input".into(),
            position: Point::new(152.4, 55.88),
            rotation: 0.0,
            auto_generated: false,
            user_moved: false,
        }],
        instances: Vec::new(),
        library_sheet: None,
    });
    parent
}

#[test]
fn erc_input_parity_in_a_hierarchy_with_parent_and_child_each_active() {
    let mut fx = fixture_with(parent_of_b());
    assert_sheet_parity(fx.app(), "parent active");
    let [(_, outcome), _] = fx.app().erc_runs_render_and_engine();
    assert!(
        format!("{:?}", outcome.by_path).contains("SUB"),
        "the unanswered sheet pin is a finding, so the hierarchy is checked"
    );
    let b = fx.b.clone();
    fx.adapter.activate(&b).expect("the child has a tab");
    assert_sheet_parity(fx.app(), "child active");
    fx.place_text(&b, Origin::Person);
    assert_sheet_parity(fx.app(), "child active after an edit");
    let a = fx.a.clone();
    fx.adapter.activate(&a).expect("the parent has a tab");
    assert_sheet_parity(fx.app(), "parent active after an edit to the child");
}

#[test]
fn erc_input_parity_with_the_board_active_after_an_edit_undo_and_redo() {
    let mut fx = fixture();
    fx.place_text(&fx.a.clone(), Origin::Person);
    let board = fx.board.clone();
    fx.adapter.activate(&board).expect("the board has a tab");
    let (paired, found) = assert_parity(fx.app(), "board active after an edit to a");
    assert!(!paired, "no render snapshot is paired with the board");
    assert!(found > 0, "a is still checked");
    run_on_a(&mut fx, "undo");
    assert_eq!(fx.notes(&fx.a), 0, "the undo landed");
    assert_parity(fx.app(), "board active after undo in a");
    run_on_a(&mut fx, "redo");
    assert_eq!(fx.notes(&fx.a), 1, "the redo landed");
    assert_parity(fx.app(), "board active after redo in a");
}

#[test]
fn erc_input_parity_with_no_sheet_open() {
    let mut fx = fixture();
    for path in [fx.a.clone(), fx.b.clone()] {
        fx.adapter.activate(&path).expect("a tab");
        fx.run("close_active_document", &[], Origin::Person);
    }
    let ds = &fx.app().document_state;
    assert_eq!(ds.tabs.len(), 1, "only the board is left");
    assert!(ds.engines.is_empty(), "no sheet engine is left");
    assert!(!assert_parity(fx.app(), "only the board open").0);
    fx.run("close_active_document", &[], Origin::Person);
    assert!(fx.app().document_state.tabs.is_empty(), "no tab is left");
    assert!(!assert_parity(fx.app(), "no tab open").0);
}
