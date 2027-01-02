//! What a symbol's or footprint's save leaves once its write ended. Each
//! test starts from a draft the save's own snapshot was taken of.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use signex_library::{Footprint, FootprintFile, FpGrid, Symbol, SymbolFile};
use uuid::Uuid;

use super::SettledPrimitive;
use crate::app::state::{DocumentState, PrimitiveSnapshot};
use crate::app::{FootprintDocument, Signex, SymbolDocument, TabInfo, TabKind};
use crate::persist::{PrimitiveWritten, WrittenContainer};

const SYMBOL: &str = "/w/a.snxsym";
const FOOTPRINT: &str = "/w/a.snxfpt";
/// The generation of the save a test lands.
const SAVE: u64 = 7;

fn long_ago() -> DateTime<Utc> {
    DateTime::from_timestamp(0, 0).expect("a time")
}

fn symbol(docs: &mut DocumentState) -> &mut SymbolDocument {
    (docs.symbol_editors.get_mut(Path::new(SYMBOL))).expect("open")
}

fn rename_symbol(docs: &mut DocumentState, name: &str) {
    symbol(docs).primitive_mut().name = name.into();
    docs.mark_document_dirty(Path::new(SYMBOL));
}

fn show(docs: &mut DocumentState, kind: TabKind, path: &str) {
    docs.tabs.push(TabInfo {
        title: String::new(),
        path: path.into(),
        project_id: None,
        kind,
    });
}

/// What a write of `snapshot` that still owes `owed` reports.
fn written(snapshot: PrimitiveSnapshot, owed: Vec<Uuid>) -> PrimitiveWritten {
    let (file, id) = match snapshot {
        PrimitiveSnapshot::Symbol { mut file, .. } => {
            file.symbols[0].version = "9.9.9".into();
            let id = file.symbols[0].uuid;
            (WrittenContainer::Symbol(file), id)
        }
        PrimitiveSnapshot::Footprint { mut file, .. } => {
            file.footprints[0].version = "9.9.9".into();
            let id = file.footprints[0].uuid;
            let disk_grids = file.grids.clone();
            (WrittenContainer::Footprint { file, disk_grids }, id)
        }
    };
    PrimitiveWritten {
        file,
        versions: HashMap::from([(id, "9.9.9".to_string())]),
        commit_message: "Save S".into(),
        library: None,
        cascaded_rows: Vec::new(),
        cascade_owed: owed,
        cascaded_elsewhere: Vec::new(),
    }
}

/// The symbol at [`SYMBOL`], renamed, with its save under way; and what the
/// write will report.
fn saving_symbol(owed: Vec<Uuid>) -> (DocumentState, PrimitiveWritten) {
    let mut docs = Signex::new().0.document_state;
    let path = PathBuf::from(SYMBOL);
    let file = SymbolFile::from_symbol(Symbol::empty("S"));
    docs.symbol_editors
        .insert(path.clone(), SymbolDocument::new(path.clone(), file));
    assert!(!docs.is_document_dirty(&path), "as its file");
    rename_symbol(&mut docs, "Renamed");
    let snapshot = docs.take_primitive_snapshot(&path, long_ago(), SAVE, &[]);
    let snapshot = snapshot.expect("a symbol is open");
    assert!(!symbol(&mut docs).is_dirty(), "the snapshot took the edit");
    assert!(docs.is_document_dirty(&path), "until the write lands");
    (docs, written(snapshot, owed))
}

fn settle(docs: &mut DocumentState, done: PrimitiveWritten) -> SettledPrimitive {
    docs.settle_written_primitive(Path::new(SYMBOL), SAVE, done, &HashSet::new())
}

fn is_symbol_open(docs: &DocumentState) -> bool {
    docs.symbol_editors.contains_key(Path::new(SYMBOL))
}

#[test]
fn a_saved_symbol_matches_its_file_and_stays_while_something_shows_it() {
    let path = Path::new(SYMBOL);
    let undocked = HashSet::from([PathBuf::from(SYMBOL)]);
    for (has_tab, undocked, stays) in [
        (true, HashSet::new(), true),
        (false, undocked, true),
        (false, HashSet::new(), false),
    ] {
        let (mut docs, done) = saving_symbol(Vec::new());
        if has_tab {
            show(&mut docs, TabKind::SymbolEditor(SYMBOL.into()), SYMBOL);
        }
        let settled = docs.settle_written_primitive(path, SAVE, done, &undocked);
        assert!(settled.edited_in_place);
        assert!(settled.file_owes.is_empty());
        assert!(!docs.is_document_dirty(path));
        assert_eq!(is_symbol_open(&docs), stays);
        if stays {
            let draft = &symbol(&mut docs).draft;
            assert_eq!(draft.file.symbols[0].version, "9.9.9");
            assert!(draft.file.changed_since(&draft.baseline).is_empty());
        }
    }
}

#[test]
fn a_saved_footprint_matches_its_file() {
    let mut docs = Signex::new().0.document_state;
    let path = PathBuf::from(FOOTPRINT);
    let file = FootprintFile::from_footprint(Footprint::empty("F"));
    docs.footprint_editors
        .insert(path.clone(), FootprintDocument::new(path.clone(), file));
    let kind = TabKind::FootprintEditor(FOOTPRINT.into());
    show(&mut docs, kind, FOOTPRINT);
    docs.mark_document_dirty(&path);
    let snapshot = docs.take_primitive_snapshot(&path, long_ago(), SAVE, &[]);
    let snapshot = snapshot.expect("a footprint is open");
    assert!(docs.is_document_dirty(&path), "until the write lands");

    let done = written(snapshot, Vec::new());
    let settled = docs.settle_written_primitive(&path, SAVE, done, &HashSet::new());
    assert!(settled.edited_in_place);
    assert!(!docs.is_document_dirty(&path));
    let draft = &docs.footprint_editors[&path].draft;
    assert_eq!(draft.file.footprints[0].version, "9.9.9");
    assert_eq!(draft.baseline.footprints[0].version, "9.9.9");
}

/// The edit made while the write ran is the draft's alone: the document is
/// unsaved for it and no longer for the save.
#[test]
fn an_edit_made_while_the_write_ran_stays_unsaved() {
    let (mut docs, done) = saving_symbol(Vec::new());
    let path = Path::new(SYMBOL);
    rename_symbol(&mut docs, "Later");
    assert!(settle(&mut docs, done).edited_in_place);
    assert!(docs.is_document_dirty(path));
    assert!(is_symbol_open(&docs), "no tab shows it, and it is unsaved");
    assert!(!docs.is_document_stored_dirty(path), "the save holds none");
    let draft = &symbol(&mut docs).draft;
    assert_eq!(draft.baseline.symbols[0].name, "Renamed");
    assert_eq!(draft.file.symbols[0].name, "Later");
}

#[test]
fn rows_still_owed_keep_the_saved_document_unsaved() {
    let row = Uuid::now_v7();
    let (mut docs, done) = saving_symbol(vec![row]);
    let path = Path::new(SYMBOL);
    let settled = settle(&mut docs, done);
    assert!(settled.edited_in_place);
    assert!(settled.file_owes.is_empty(), "the open editor owes them");
    assert_eq!(docs.primitive_owed_rows(path), [row]);
    assert!(docs.is_document_dirty(path));
    assert!(!docs.is_document_stored_dirty(path));
}

/// The editor was closed and the file opened again while the write ran. The
/// new one was handed the rows the file owed; the write paid one of them.
#[test]
fn an_editor_opened_meanwhile_is_left_alone_but_for_the_rows_that_were_paid() {
    let (paid, still) = (Uuid::now_v7(), Uuid::now_v7());
    for (still_owed, is_unsaved) in [(vec![still], true), (Vec::new(), false)] {
        let (mut docs, done) = saving_symbol(still_owed.clone());
        let path = PathBuf::from(SYMBOL);
        let PrimitiveWritten { file, .. } = &done;
        let WrittenContainer::Symbol(file) = file else {
            panic!("a symbol was written");
        };
        let mut reopened = SymbolDocument::new(path.clone(), file.clone());
        reopened.draft.cascade_owed = vec![paid, still];
        docs.symbol_editors.insert(path.clone(), reopened);
        show(&mut docs, TabKind::SymbolEditor(path.clone()), SYMBOL);
        docs.mark_primitive_owes_rows(&path);
        assert!(!docs.is_primitive_saved_from(&path, SAVE));

        let settled = settle(&mut docs, done);
        assert!(!settled.edited_in_place);
        assert_eq!(settled.file_owes, still_owed);
        assert_eq!(docs.primitive_owed_rows(&path), still_owed);
        assert_eq!(symbol(&mut docs).is_dirty(), is_unsaved);
    }
}

#[test]
fn an_editor_opened_meanwhile_and_edited_stays_unsaved_once_its_rows_are_paid() {
    let (mut docs, done) = saving_symbol(Vec::new());
    let path = PathBuf::from(SYMBOL);
    let file = SymbolFile::from_symbol(Symbol::empty("S"));
    let mut reopened = SymbolDocument::new(path.clone(), file);
    reopened.draft.cascade_owed = vec![Uuid::now_v7()];
    docs.symbol_editors.insert(path.clone(), reopened);
    rename_symbol(&mut docs, "Mine");
    settle(&mut docs, done);
    assert!(docs.primitive_owed_rows(&path).is_empty());
    assert!(symbol(&mut docs).is_dirty());
    assert_eq!(symbol(&mut docs).draft.file.symbols[0].name, "Mine");
}

/// The snap grids are content of the file like a pad is (#4576).
#[test]
fn a_footprint_opened_meanwhile_with_only_its_grids_changed_stays_unsaved() {
    let mut docs = Signex::new().0.document_state;
    let path = PathBuf::from(FOOTPRINT);
    let file = FootprintFile::from_footprint(Footprint::empty("F"));
    docs.footprint_editors.insert(
        path.clone(),
        FootprintDocument::new(path.clone(), file.clone()),
    );
    show(&mut docs, TabKind::FootprintEditor(path.clone()), FOOTPRINT);
    docs.mark_document_dirty(&path);
    let snapshot = docs.take_primitive_snapshot(&path, long_ago(), SAVE, &[]);
    let done = written(snapshot.expect("a footprint is open"), Vec::new());

    let mut reopened = FootprintDocument::new(path.clone(), file);
    assert!(!reopened.is_dirty(), "fixture: as its file");
    reopened.draft.cascade_owed = vec![Uuid::now_v7()];
    let grids = vec![FpGrid::base(), FpGrid::base()];
    reopened.draft.file.grids.clone_from(&grids);
    let draft = &reopened.draft;
    assert!(
        draft.file.changed_since(&draft.baseline).is_empty(),
        "fixture: no footprint changed"
    );
    docs.footprint_editors.insert(path.clone(), reopened);
    docs.mark_document_dirty(&path);
    assert!(!docs.is_primitive_saved_from(&path, SAVE), "fixture");

    docs.settle_written_primitive(&path, SAVE, done, &HashSet::new());

    assert!(docs.primitive_owed_rows(&path).is_empty(), "paid");
    let editor = &docs.footprint_editors[&path];
    assert!(editor.is_dirty(), "the grids are not saved");
    assert_eq!(editor.draft.file.grids, grids);
}

#[test]
fn a_landed_write_ends_an_earlier_failure_and_that_of_a_file_no_editor_holds() {
    let from = Path::new("/w/old.snxsym");
    for is_from_open in [false, true] {
        let (mut docs, _) = saving_symbol(Vec::new());
        let path = Path::new(SYMBOL);
        if is_from_open {
            let file = SymbolFile::from_symbol(Symbol::empty("Old"));
            let editor = SymbolDocument::new(from.into(), file);
            docs.symbol_editors.insert(from.into(), editor);
        }
        for failed in [path, from] {
            (docs.document_saves).record_failure(failed.into(), "disk full".into());
        }
        docs.primitive_write_landed(path, SAVE, Some(from));
        assert_eq!(docs.document_saves.failure(path), None);
        assert_eq!(docs.document_saves.failure(from).is_some(), is_from_open);
    }
}

/// A file repaired as it was read takes no edit until the repair is on disk.
#[test]
fn a_written_repair_frees_only_the_editor_it_was_taken_from() {
    for (generation, is_read_only) in [(SAVE, false), (SAVE + 1, true)] {
        let (mut docs, _) = saving_symbol(Vec::new());
        let editor = symbol(&mut docs);
        editor.draft.open_repaired(SymbolDocument::HISTORY_DEPTH);
        assert!(editor.draft.is_read_only());
        docs.primitive_write_landed(Path::new(SYMBOL), generation, None);
        assert_eq!(symbol(&mut docs).draft.is_read_only(), is_read_only);
    }
}

#[test]
fn a_failed_write_leaves_the_draft_unsaved_at_every_undo_depth() {
    let (mut docs, _) = saving_symbol(Vec::new());
    let path = Path::new(SYMBOL);
    assert!(
        !symbol(&mut docs).draft.history.is_dirty(),
        "the snapshot's"
    );
    docs.primitive_save_failed(path, Some(path), "disk full".into());
    assert!(symbol(&mut docs).is_dirty());
    assert!(symbol(&mut docs).draft.history.is_dirty());
    assert_eq!(docs.document_saves.failure(path), Some("disk full"));
}

/// The draft was closed while the write ran: Save All still names the file.
#[test]
fn a_failed_write_with_no_draft_left_is_kept_for_the_file() {
    let (mut docs, _) = saving_symbol(Vec::new());
    let path = Path::new(SYMBOL);
    docs.discard_symbol_draft(path);
    docs.primitive_save_failed(path, None, "disk full".into());
    assert!(!is_symbol_open(&docs));
    assert_eq!(docs.document_saves.failure(path), Some("disk full"));
}

#[test]
fn a_save_stopped_over_a_changed_file_drops_the_save_that_waited() {
    for has_draft in [true, false] {
        let (mut docs, _) = saving_symbol(Vec::new());
        let path = Path::new(SYMBOL);
        (docs.document_saves).queue_follow_up_asked(path.into(), SAVE, false);
        if !has_draft {
            docs.discard_symbol_draft(path);
        }
        let draft = has_draft.then_some(path);
        docs.primitive_save_stopped(path, draft, "changed on disk".into());
        assert!(docs.take_follow_up_saves(path).is_empty());
        let editor = docs.symbol_editors.get(path);
        assert_eq!(editor.is_some_and(|open| open.is_dirty()), has_draft);
        assert_eq!(docs.document_saves.failure(path).is_some(), has_draft);
    }
}
