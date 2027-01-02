//! Which Save As may start. Each test starts from two open sheets, the board
//! of a PCB tab and a symbol, and changes one thing.

use std::path::Path;

use signex_engine::Engine;
use signex_engine::pcb::BoardEngine;
use signex_types::schematic::SchematicSheet;

use super::{CardSaveAs, CopyAsked, CopyName, PrimitiveSaveAs, TabInView, copy_name};
use crate::app::DocumentKey;
use crate::app::board_reuse::tests::board;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{DocumentState, DraftFile};
use crate::app::{TabInfo, TabKind};

const A: &str = "/w/a.snxsch";
const B: &str = "/w/b.snxsch";
const COPY: &str = "/w/copy.snxsch";
const BOARD: &str = "/w/c.snxpcb";
const SYMBOL: &str = "/w/s.snxsym";

/// The places of the tabs of [`scene`].
const A_TAB: usize = 0;
const B_TAB: usize = 1;
const BOARD_TAB: usize = 2;

fn open_tab(docs: &mut DocumentState, path: &str, kind: TabKind) {
    docs.tabs.push(TabInfo {
        title: path.into(),
        path: path.into(),
        project_id: None,
        kind,
    });
}

fn scene() -> DocumentState {
    let mut docs = app_workspace("/w", &["a.snxsch", "b.snxsch"]).document_state;
    for path in [A, B] {
        let engine = Engine::new(SchematicSheet::default()).expect("the sheet opens");
        docs.insert_engine(path.into(), engine);
        open_tab(&mut docs, path, TabKind::Schematic);
    }
    let engine = BoardEngine::new(board(), 1);
    docs.push_pcb_tab("c".into(), BOARD.into(), None, engine)
        .expect("the path holds no board");
    assert_eq!(docs.tab_holding(Path::new(A)), Some(A_TAB));
    assert_eq!(docs.tab_holding(Path::new(B)), Some(B_TAB));
    assert_eq!(docs.tab_holding(Path::new(BOARD)), Some(BOARD_TAB));
    docs
}

/// The refusal of a Save As of the sheet `a` onto `to`, asked with `tab` in
/// front and `sheet` in view.
fn refusal(docs: &DocumentState, to: &str, tab: usize, sheet: &str) -> Option<String> {
    let key = DocumentKey::Schematic(A.into());
    let asked = CopyAsked {
        from: Path::new(A),
        to: Path::new(to),
        key: &key,
        noun: "schematic",
        extension: "snxsch",
        is_sheet_in_view: true,
    };
    let sheet = Some(Path::new(sheet));
    let checked = docs.check_save_as(&asked, TabInView { tab, sheet });
    checked.err().map(|why| format!("{why:#}"))
}

#[test]
fn a_sheet_in_front_may_be_copied_to_a_new_file_and_onto_its_own() {
    let docs = scene();
    assert_eq!(refusal(&docs, COPY, A_TAB, A), None);
    assert_eq!(refusal(&docs, A, A_TAB, A), None);
}

#[test]
fn a_copy_is_refused_when_another_tab_is_in_front() {
    let docs = scene();
    for tab in [B_TAB, BOARD_TAB, docs.tabs.len()] {
        let why = refusal(&docs, COPY, tab, A).expect("refused");
        assert!(why.contains("no longer the schematic"), "{why}");
    }
}

/// A tab, an open still running, and unsaved edits without a tab each hold
/// the target.
#[test]
fn a_copy_onto_another_open_document_is_refused() {
    let open = |docs: &DocumentState, to: &str| {
        let why = refusal(docs, to, A_TAB, A).unwrap_or_default();
        why.contains("that file is open, still opening, or holds unsaved edits")
    };
    let mut docs = scene();
    assert!(open(&docs, B), "its tab");
    assert!(!open(&docs, COPY));

    docs.pending_opens.insert(COPY.into());
    assert!(open(&docs, COPY), "its open still runs");

    let mut docs = scene();
    let engine = Engine::new(SchematicSheet::default()).expect("the sheet opens");
    docs.insert_engine(COPY.into(), engine);
    docs.mark_document_dirty(Path::new(COPY));
    assert_eq!(docs.tab_holding(Path::new(COPY)), None);
    assert!(open(&docs, COPY), "its edits");
}

#[test]
fn a_restore_of_the_target_is_said_before_its_name_is() {
    let mut docs = scene();
    let wrong_name = "/w/copy.txt";
    let why = refusal(&docs, wrong_name, A_TAB, A).expect("refused");
    assert!(why.contains("must be a .snxsch file"), "{why}");

    docs.pending_restores
        .begin(wrong_name.into())
        .expect("it begins");
    let restoring = refusal(&docs, wrong_name, A_TAB, A).expect("refused");
    let plain = docs.refuse_save_while_restoring(Path::new(wrong_name));
    assert_eq!(restoring, plain.expect_err("it runs").to_string());
}

#[test]
fn a_copy_onto_a_file_being_written_waits() {
    let mut docs = scene();
    let _job = docs.begin_store_job(Path::new(COPY), b"new".to_vec(), None);
    assert!(docs.document_saves.is_saving(Path::new(COPY)));
    let why = refusal(&docs, COPY, A_TAB, A).expect("refused");
    assert!(why.contains("is still running"), "{why}");
}

/// A sheet that waits for its project's bodies has none to embed in a copy;
/// its own file takes them as they are.
#[test]
fn a_sheet_without_its_bodies_is_saved_onto_its_own_file_only() {
    let mut docs = scene();
    let mut sheet = SchematicSheet::default();
    sheet.unknown.bodies_pending = true;
    let engine = Engine::new(sheet).expect("the sheet opens");
    docs.insert_engine(A.into(), engine);

    assert!(refusal(&docs, COPY, A_TAB, A).is_some());
    assert_eq!(refusal(&docs, A, A_TAB, A), None);
}

/// A board's tab names it, and the sheet in view does not: its own file is
/// no other open document.
#[test]
fn a_board_may_be_saved_onto_its_own_file() {
    let docs = scene();
    let key = DocumentKey::Pcb(BOARD.into());
    let asked = CopyAsked {
        from: Path::new(BOARD),
        to: Path::new(BOARD),
        key: &key,
        noun: "PCB",
        extension: "snxpcb",
        is_sheet_in_view: false,
    };
    let in_view = TabInView {
        tab: BOARD_TAB,
        sheet: None,
    };
    assert!(docs.check_save_as(&asked, in_view).is_ok());
    let as_a_sheet = CopyAsked {
        is_sheet_in_view: true,
        ..asked
    };
    assert!(docs.check_save_as(&as_a_sheet, in_view).is_err());
}

/// What the Save As of the symbol `s` does, whose picked name is `picked` and
/// its file `to`; `found` is what the disk has there.
fn symbol_to(
    docs: &DocumentState,
    picked: &str,
    to: &str,
    found: DraftFile,
) -> Result<PrimitiveSaveAs, String> {
    let (from, to) = (Path::new(SYMBOL), Path::new(to));
    docs.plan_primitive_save_as(from, Path::new(picked), to, "snxsym", || found)
        .map_err(|why| why.to_string())
}

fn symbol_plan(name: CopyName, is_own_file: bool) -> Result<PrimitiveSaveAs, String> {
    Ok(PrimitiveSaveAs { name, is_own_file })
}

#[test]
fn a_symbol_is_copied_to_a_symbol_file_that_nothing_restores() {
    let mut docs = scene();
    let to = "/w/t.snxsym";
    let asked = |docs: &DocumentState, to: &str| symbol_to(docs, to, to, DraftFile::Missing);
    let copied = symbol_plan(CopyName::AsPicked, false);
    assert_eq!(asked(&docs, to), copied);
    let project = asked(&docs, "/w/p.snxprj").expect_err("refused");
    assert!(project.contains("project file"), "{project}");
    docs.pending_restores.begin(to.into()).expect("it begins");
    assert!(asked(&docs, to).is_err());
}

/// The dialog asked about the name as it was picked. A name completed here
/// is another file, which nobody agreed to replace.
#[test]
fn a_completed_name_that_is_taken_is_not_written() {
    let docs = scene();
    let to = "/w/t.snxsym";
    let asked = |picked: &str, found| symbol_to(&docs, picked, to, found);
    let completed = symbol_plan(CopyName::Completed, false);
    assert_eq!(asked("/w/t", DraftFile::Missing), completed);
    let taken = symbol_plan(CopyName::Taken, false);
    assert_eq!(asked("/w/t", DraftFile::OnDisk), taken);
    let replaced = symbol_plan(CopyName::AsPicked, false);
    assert_eq!(asked(to, DraftFile::OnDisk), replaced);

    let to = Path::new(to);
    let unasked = copy_name(to, to, || panic!("the disk is not asked"));
    assert_eq!(unasked, CopyName::AsPicked);
}

/// Any spelling of the symbol's own file is that file (#2676), and its name
/// without the extension is a file nobody was asked about.
#[test]
fn a_symbol_saved_onto_its_own_file_moves_nothing() {
    let docs = scene();
    let asked = |picked: &str, to: &str| symbol_to(&docs, picked, to, DraftFile::OnDisk);
    for own in [SYMBOL, "/w/S.snxsym", "/w/x/../s.snxsym"] {
        let plan = symbol_plan(CopyName::AsPicked, true);
        assert_eq!(asked(own, own), plan, "{own}");
    }
    let taken = symbol_plan(CopyName::Taken, true);
    assert_eq!(asked("/w/s", SYMBOL), taken);
}

#[test]
fn a_card_opens_the_save_as_of_a_document_that_has_a_tab() {
    let mut docs = scene();
    open_tab(&mut docs, SYMBOL, TabKind::SymbolEditor(SYMBOL.into()));
    let asked = |path: &str| docs.plan_card_save_as(Path::new(path));
    assert_eq!(asked(A), Some(CardSaveAs::OfPath));
    assert_eq!(asked(BOARD), Some(CardSaveAs::OfPath));
    assert_eq!(asked(SYMBOL), Some(CardSaveAs::OfTab));
    assert_eq!(asked(COPY), None, "no tab holds it");
}
