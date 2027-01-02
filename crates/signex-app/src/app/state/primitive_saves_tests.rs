//! What a save of a symbol or footprint is refused for, writes and leaves.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use signex_library::{Footprint, FootprintFile, FpGrid, Symbol, SymbolFile};
use uuid::Uuid;

use super::{PrimitiveRefusal, PrimitiveSnapshot, SaveCause, draft_saved_on};
use crate::app::core::save_refusal::LibraryRefusal;
use crate::app::{DocumentState, FootprintDocument, Signex, SymbolDocument, TabInfo, TabKind};

const SYMBOL: &str = "/w/a.snxsym";
const FOOTPRINT: &str = "/w/a.snxfpt";

/// The symbol at [`SYMBOL`] and the footprint at [`FOOTPRINT`], each open.
fn with_drafts() -> DocumentState {
    let mut docs = Signex::new().0.document_state;
    let (symbol, footprint) = (PathBuf::from(SYMBOL), PathBuf::from(FOOTPRINT));
    let file = SymbolFile::from_symbol(Symbol::empty("S"));
    let editor = SymbolDocument::new(symbol.clone(), file);
    docs.symbol_editors.insert(symbol, editor);
    let file = FootprintFile::from_footprint(Footprint::empty("F"));
    let editor = FootprintDocument::new(footprint.clone(), file);
    docs.footprint_editors.insert(footprint, editor);
    docs
}

fn symbol(docs: &mut DocumentState) -> &mut SymbolDocument {
    (docs.symbol_editors.get_mut(Path::new(SYMBOL))).expect("open")
}

/// An edit recorded on the symbol.
fn rename_symbol(docs: &mut DocumentState) {
    let editor = symbol(docs);
    editor.primitive_mut().name = "Renamed".into();
    editor.mark_dirty();
    docs.mark_document_dirty(Path::new(SYMBOL));
}

fn long_ago() -> DateTime<Utc> {
    DateTime::from_timestamp(0, 0).expect("a time")
}

fn tab(path: &str, kind: TabKind) -> TabInfo {
    TabInfo {
        title: String::new(),
        path: path.into(),
        project_id: None,
        kind,
    }
}

#[test]
fn a_repaired_symbol_takes_only_the_persons_save_and_its_library_is_said_first() {
    let mut docs = with_drafts();
    let path = Path::new(SYMBOL);
    let (person, other) = (SaveCause::Explicit, SaveCause::Other);
    assert_eq!(docs.primitive_save_refusal(path, other, None), None);

    symbol(&mut docs)
        .draft
        .open_repaired(SymbolDocument::HISTORY_DEPTH);
    let repaired = Some(PrimitiveRefusal::Repaired);
    assert_eq!(docs.primitive_save_refusal(path, other, None), repaired);
    assert_eq!(docs.primitive_save_refusal(path, person, None), None);

    let library = LibraryRefusal::OnServer("Parts".into());
    let refused = Some(PrimitiveRefusal::Library(library.clone()));
    for cause in [person, other] {
        let got = docs.primitive_save_refusal(path, cause, Some(library.clone()));
        assert_eq!(got, refused, "{cause:?}");
    }
}

#[test]
fn a_save_writes_the_changed_symbol_stamped_and_keeps_the_document_unsaved() {
    let mut docs = with_drafts();
    let path = Path::new(SYMBOL);
    rename_symbol(&mut docs);
    let (own, shared, kept) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    symbol(&mut docs).draft.cascade_owed = vec![own, shared];

    let snapshot = docs.take_primitive_snapshot(path, long_ago(), 7, &[shared, kept]);
    let Ok(PrimitiveSnapshot::Symbol {
        file,
        baseline,
        name,
        owed,
        write_repair,
    }) = snapshot
    else {
        panic!("a symbol is written");
    };
    assert_eq!(name, "Renamed");
    assert_eq!(file.symbols[0].updated, long_ago());
    assert_eq!(file.updated, long_ago());
    assert_eq!(baseline.symbols[0].name, "S");
    assert_eq!(owed, [own, shared, kept], "each row once");
    assert!(!write_repair);
    assert_eq!(docs.primitive_save_generation(path), Some(7));
    assert!(docs.is_document_dirty(path), "until the write lands");
}

#[test]
fn a_save_with_no_edit_stamps_nothing_and_one_with_no_editor_is_refused() {
    let mut docs = with_drafts();
    let taken = docs.take_primitive_snapshot(Path::new(SYMBOL), long_ago(), 1, &[]);
    let Ok(PrimitiveSnapshot::Symbol { file, .. }) = taken else {
        panic!("a symbol is written");
    };
    assert_ne!(file.symbols[0].updated, long_ago());
    let taken = docs.take_primitive_snapshot(Path::new(FOOTPRINT), long_ago(), 2, &[]);
    assert!(matches!(taken, Ok(PrimitiveSnapshot::Footprint { .. })));
    let taken = docs.take_primitive_snapshot(Path::new("/w/b.snxsym"), long_ago(), 3, &[]);
    assert!(taken.is_err());
}

/// #4576: the grids belong to the file, so its time moves and no footprint's.
#[test]
fn a_save_of_changed_grids_alone_stamps_the_file() {
    let mut docs = with_drafts();
    let path = Path::new(FOOTPRINT);
    let editor = docs.footprint_editors.get_mut(path).expect("open");
    assert!(!editor.is_dirty(), "as its file");
    editor.draft.file.grids = vec![FpGrid::base(), FpGrid::base()];
    editor.mark_dirty();

    let taken = docs.take_primitive_snapshot(path, long_ago(), 1, &[]);
    let Ok(PrimitiveSnapshot::Footprint { file, .. }) = taken else {
        panic!("a footprint is written");
    };
    assert_eq!(file.updated, long_ago());
    assert_ne!(file.footprints[0].updated, long_ago());
}

#[test]
fn a_queued_save_runs_once_the_file_is_free_and_only_for_the_editor_that_asked() {
    let mut docs = with_drafts();
    let path = PathBuf::from(SYMBOL);
    rename_symbol(&mut docs);
    symbol(&mut docs).draft.save_generation = 4;
    let running = docs.document_saves.begin_work(path.clone());
    docs.document_saves
        .queue_follow_up_asked(path.clone(), 4, false);
    assert!(docs.take_follow_up_saves(&path).is_empty(), "it waits on");

    drop(running);
    docs.document_saves.finish(&path);
    let asked = docs.take_follow_up_saves(&path);
    assert_eq!(asked.len(), 1);
    assert!(docs.is_follow_up_due(&asked[0]));

    symbol(&mut docs).draft.save_generation = 5;
    assert!(!docs.is_follow_up_due(&asked[0]), "another editor now");
}

#[test]
fn a_discarded_draft_names_its_own_tab() {
    let mut docs = with_drafts();
    docs.tabs.extend([
        tab(SYMBOL, TabKind::LibraryBrowser(SYMBOL.into())),
        tab(SYMBOL, TabKind::SymbolEditor(SYMBOL.into())),
    ]);
    let owed = Uuid::now_v7();
    symbol(&mut docs).draft.cascade_owed = vec![owed];
    assert_eq!(docs.primitive_owed_rows(Path::new(SYMBOL)), [owed]);

    assert_eq!(docs.discard_symbol_draft(Path::new(SYMBOL)), Some(1));
    assert!(docs.symbol_editors.is_empty());
    assert!(docs.primitive_owed_rows(Path::new(SYMBOL)).is_empty());
    let closes = docs.discard_footprint_draft(Path::new(FOOTPRINT));
    assert_eq!(closes, None, "no tab shows it");
    assert!(docs.footprint_editors.is_empty());
}

#[test]
fn a_save_on_the_pin_table_is_of_the_symbol_at_its_path() {
    let (own, held) = (Path::new("/w/tab"), Path::new(SYMBOL));
    let editor = TabKind::SymbolEditor(held.into());
    assert_eq!(draft_saved_on(&editor, own), held);
    assert_eq!(draft_saved_on(&TabKind::PinTable, held), held);
}
