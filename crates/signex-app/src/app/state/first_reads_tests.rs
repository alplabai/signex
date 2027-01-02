//! What a document just read is held as: its tab and title, whether it goes
//! in over one held already, and whether a repair left it unsaved.

use signex_engine::pcb::BoardEngine;
use signex_library::{Footprint, Symbol};
use signex_types::block_diagram::parse_block_diagram;
use signex_types::schematic::SchematicSheet;

use super::*;
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::{Signex, TabInfo};

const DCDC: &str =
    include_str!("../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");

/// Nothing open; recovery copies are kept, as in the product.
fn state() -> DocumentState {
    let mut docs = Signex::new().0.document_state;
    docs.autosave.set_dir(Some("/recovery".into()));
    docs
}

fn symbol(name: &str) -> SymbolFile {
    SymbolFile::from_symbol(Symbol::empty(name))
}

fn footprint(name: &str) -> FootprintFile {
    FootprintFile::from_footprint(Footprint::empty(name))
}

fn diagram() -> ReadBlockDiagram {
    parse_block_diagram(DCDC).expect("the corpus diagram")
}

#[test]
fn only_a_repair_that_can_be_saved_is_unsaved() {
    assert!(repair_is_unsaved(true, false));
    assert!(!repair_is_unsaved(true, true), "read-only");
    assert!(!repair_is_unsaved(false, false), "nothing repaired");
}

/// The tab goes last and active, belongs to the file's project, and no sheet
/// stays in view behind it.
#[test]
fn a_read_symbol_opens_clean_in_a_new_active_tab() {
    let mut docs = app_workspace("/w/foo", &[]).document_state;
    let sheet = PathBuf::from("/w/foo/a.snxsch");
    open_with(&mut docs, &sheet, SchematicSheet::default());
    docs.tabs.push(TabInfo {
        title: "a".into(),
        path: sheet.clone(),
        project_id: Some(docs.projects[0].id),
        kind: TabKind::Schematic,
    });
    docs.active_tab = docs.tabs.len() - 1;
    docs.active_path = Some(sheet);
    assert!(docs.active_engine().is_some(), "a sheet is in view");
    let before = docs.tabs.len();
    let path = PathBuf::from("/w/foo/opamp.snxsym");

    docs.open_read_symbol(path.clone(), symbol("S"));

    assert_eq!(docs.tabs.len(), before + 1);
    assert_eq!(docs.active_tab, before);
    let tab = &docs.tabs[before];
    assert_eq!((tab.title.as_str(), &tab.path), ("opamp", &path));
    assert_eq!(tab.project_id, Some(docs.projects[0].id));
    assert!(matches!(&tab.kind, TabKind::SymbolEditor(held) if *held == path));
    assert_eq!(docs.active_path, None);
    assert!(!docs.is_document_dirty(&path));
}

/// A library names a footprint file by a uuid: the tab says the footprint's
/// name then, and the file's name otherwise.
#[test]
fn a_footprint_file_named_by_a_uuid_is_titled_by_its_footprint() {
    let mut docs = state();
    let by_uuid = PathBuf::from("/w/0190b3a0-7c1e-7000-8000-000000000001.snxfpt");
    docs.open_read_footprint(by_uuid, footprint("SOIC-8"), true);
    assert_eq!(docs.tabs[docs.active_tab].title, "SOIC-8");

    docs.open_read_footprint("/w/pkg.snxfpt".into(), footprint("SOIC-8"), true);
    assert_eq!(docs.tabs[docs.active_tab].title, "pkg");
}

#[test]
fn a_read_footprint_follows_the_snap_switch_it_is_given() {
    let mut docs = state();
    for is_snap_enabled in [true, false] {
        let path = PathBuf::from(format!("/w/{is_snap_enabled}.snxfpt"));
        docs.open_read_footprint(path.clone(), footprint("F"), is_snap_enabled);
        let editor = &docs.footprint_editors[&path];
        assert_eq!(editor.gui.state.global_snap_disabled, !is_snap_enabled);
    }
}

/// A repaired symbol is unsaved and takes no edit; without a repair, or an
/// editor, nothing changes.
#[test]
fn a_repaired_symbol_opens_unsaved_and_read_only() {
    let mut docs = state();
    let path = PathBuf::from("/w/s.snxsym");
    assert!(!docs.settle_opened_symbol(&path, true), "no editor");
    assert!(!docs.is_document_dirty(&path));

    docs.open_read_symbol(path.clone(), symbol("S"));
    assert!(!docs.settle_opened_symbol(&path, false), "no repair");
    assert!(!docs.is_document_dirty(&path));
    assert!(!docs.symbol_editors[&path].draft.is_read_only());

    assert!(docs.settle_opened_symbol(&path, true));
    assert!(docs.is_document_dirty(&path));
    assert!(docs.symbol_editors[&path].draft.is_read_only());
}

#[test]
fn a_read_board_gets_a_tab_and_is_due_its_recovery_check() {
    let mut docs = state();
    let path = PathBuf::from("/w/b.snxpcb");
    let before = docs.tabs.len();

    assert!(docs.hold_read_board(&path, "b".into(), empty_board()));

    assert_eq!(docs.tabs.len(), before + 1);
    assert!(docs.pcb_board(&path).is_some());
    assert_eq!(docs.recovery_check_due, std::slice::from_ref(&path));
    docs.settle_opened_board(&path, false);
    assert!(!docs.is_document_dirty(&path));
    docs.settle_opened_board(&path, true);
    assert!(docs.is_document_dirty(&path));
}

/// A board open already stays, with no second tab and no check.
#[test]
fn a_board_read_over_an_open_one_goes() {
    let mut docs = state();
    let path = PathBuf::from("/w/b.snxpcb");
    let mut held = empty_board();
    held.version = 7;
    let engine = BoardEngine::new(held, 1);
    docs.push_pcb_tab("b".into(), path.clone(), None, engine)
        .expect("the board tab");
    let tabs = docs.tabs.len();
    assert_ne!(empty_board().version, 7, "the two boards differ");

    assert!(!docs.hold_read_board(&path, "b".into(), empty_board()));

    assert_eq!(docs.tabs.len(), tabs);
    assert_eq!(docs.pcb_board(&path).map(|board| board.version), Some(7));
    assert!(docs.recovery_check_due.is_empty());
}

#[test]
fn a_read_diagram_is_held_clean_with_the_files_baseline() {
    let mut docs = state();
    let path = PathBuf::from("/w/d.snxblk");
    let hash = ContentHash::of(DCDC.as_bytes());

    assert!(docs.hold_read_diagram(&path, diagram(), hash));
    docs.owe_read_diagram_check(&path);

    assert!(!docs.is_document_dirty(&path));
    assert_eq!(docs.document_saves.baseline(&path), Some(hash));
    assert_eq!(docs.recovery_check_due, [path]);
}

/// The one held keeps its edits, and its baseline is not the new file's.
#[test]
fn a_diagram_held_already_wins_over_a_read() {
    let mut docs = state();
    let path = PathBuf::from("/w/d.snxblk");
    let hash = ContentHash::of(DCDC.as_bytes());
    assert!(docs.hold_read_diagram(&path, diagram(), hash));
    let editors = &mut docs.block_diagrams.editors;
    let held = editors.get_mut(&path).expect("held");
    held.diagram.blocks.clear();
    assert!(!diagram().diagram.blocks.is_empty(), "the edit is one");

    let newer = ContentHash::of(b"newer");
    assert!(!docs.hold_read_diagram(&path, diagram(), newer));

    let held = &docs.block_diagrams.editors[&path];
    assert!(held.diagram.blocks.is_empty());
    assert_eq!(docs.document_saves.baseline(&path), Some(hash));
}

#[test]
fn a_diagram_that_takes_no_edit_is_not_offered_its_copy() {
    let mut docs = state();
    let path = PathBuf::from("/w/d.snxblk");
    let mut read = diagram();
    read.token = format!("{}.999", read.token);
    assert!(read.is_read_only(), "{}", read.token);

    assert!(docs.hold_read_diagram(&path, read, ContentHash::of(b"d")));
    docs.owe_read_diagram_check(&path);

    assert!(docs.recovery_check_due.is_empty());
}
