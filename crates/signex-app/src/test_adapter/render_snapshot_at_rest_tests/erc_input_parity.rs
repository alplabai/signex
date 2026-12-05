//! #2448 step 2: before Run ERC reads its active sheet from the engine
//! instead of the render snapshot, the two give the same input and the same
//! outcome at rest, with a sheet, the board or no sheet active.

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_types::schematic::SchematicSheet;

use super::{Fixture, Origin, fixture};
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

fn undo_redo(fx: &mut Fixture, id: &str) {
    let document = format!("document={}", fx.a.display());
    fx.run(id, &[&document], Origin::Person);
}

#[test]
fn erc_input_parity_with_a_sheet_active_after_open_edit_undo_and_redo() {
    let mut fx = fixture();
    let (paired, found) = assert_parity(fx.app(), "fresh open");
    assert!(paired, "a's render snapshot is paired in");
    assert!(found > 0, "the fixture has a finding");
    fx.place_text(&fx.a.clone(), Origin::Person);
    assert_eq!(fx.notes(&fx.a), 1, "the edit landed");
    assert!(assert_parity(fx.app(), "after an edit").0);
    undo_redo(&mut fx, "undo");
    assert_eq!(fx.notes(&fx.a), 0, "the undo landed");
    assert!(assert_parity(fx.app(), "after undo").0);
    undo_redo(&mut fx, "redo");
    assert_eq!(fx.notes(&fx.a), 1, "the redo landed");
    assert!(assert_parity(fx.app(), "after redo").0);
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
    undo_redo(&mut fx, "undo");
    assert_eq!(fx.notes(&fx.a), 0, "the undo landed");
    assert_parity(fx.app(), "board active after undo in a");
    undo_redo(&mut fx, "redo");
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
