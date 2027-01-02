//! When a recovery copy that was read goes in, and what each kind keeps of
//! the document the copy replaces.

use std::path::PathBuf;
use std::time::SystemTime;

use signex_engine::pcb::BoardEngine;
use signex_engine::{NetClassCommand, ProjectGeneralCommand};
use signex_i18n::RenderTranslatable as _;
use signex_library::{Footprint, FpGrid, RowId, Symbol};
use signex_notebook::NotebookDocument;
use signex_types::net_class::NetClass;

use super::*;
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Signex, TabInfo};
use crate::autosave::DocStamp;
use crate::library::state::{EditorAddress, RowDraft};

const STAMP: DocStamp = DocStamp { revision: 1 };
const SYMBOL: &str = "/w/s.snxsym";

fn state() -> DocumentState {
    Signex::new().0.document_state
}

fn tab(path: &Path, kind: TabKind) -> TabInfo {
    TabInfo {
        title: "t".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind,
    }
}

/// The offer of the copy of `path`, answered with Restore: autosave waits.
fn answered(docs: &mut DocumentState, path: &Path) -> RecoveryOffer {
    docs.autosave.defer(path);
    assert!(!docs.autosave.needs_write(path, STAMP));
    assert!(docs.autosave.current_offer().is_none());
    RecoveryOffer {
        path: path.to_path_buf(),
        age_secs: 0,
        older_than_file: false,
        saved_age_secs: Some(0),
        checked_at: SystemTime::UNIX_EPOCH,
    }
}

fn symbol_file(names: &[&str]) -> SymbolFile {
    let mut file = SymbolFile::from_symbol(Symbol::empty(names[0]));
    for name in &names[1..] {
        file.symbols.push(Symbol::empty(*name));
    }
    file
}

/// An open symbol editor whose tab is at place 0.
fn with_symbol() -> (DocumentState, PathBuf) {
    let path = PathBuf::from(SYMBOL);
    let mut docs = state();
    let editor = SymbolDocument::new(path.clone(), symbol_file(&["A"]));
    docs.symbol_editors.insert(path.clone(), editor);
    let kind = TabKind::SymbolEditor(path.clone());
    docs.tabs.push(tab(&path, kind));
    assert!(!docs.is_document_dirty(&path));
    (docs, path)
}

#[test]
fn a_copy_goes_into_its_tab_and_is_not_offered_again() {
    let (mut docs, path) = with_symbol();
    let offer = answered(&mut docs, &path);
    let place = docs.place_copy(&path, &offer, None);
    assert!(matches!(place, CopyPlace::InItsTab));
    assert!(docs.autosave.current_offer().is_none());

    assert_eq!(docs.copy_taken(&path), None, "its copy was moved nowhere");
    assert!(docs.autosave.needs_write(&path, STAMP));
}

#[test]
fn a_holder_is_named_before_a_missing_tab_and_the_copy_stays() {
    let (mut docs, path) = with_symbol();
    docs.tabs.clear();
    let offer = answered(&mut docs, &path);
    let held = docs.place_copy(&path, &offer, Some("held by a script".into()));
    assert!(matches!(held, CopyPlace::Held(_)));
    assert_eq!(docs.autosave.current_offer(), Some(&offer));
    assert!(!docs.autosave.needs_write(&path, STAMP), "still protected");

    docs.autosave.pop_offer();
    let none = docs.place_copy(&path, &offer, None);
    assert!(matches!(none, CopyPlace::NoTab(_)));
    assert_eq!(docs.autosave.current_offer(), Some(&offer));
}

/// A copy of the right kind that no engine started on is not said to hold
/// something else. Either way it is on offer again.
#[test]
fn a_copy_that_did_not_go_in_says_which_reason_it_was() {
    for (why, said) in [
        (CopyNotTaken::OfAnotherKind, "holds no symbol"),
        (CopyNotTaken::NotLoaded, "could not be loaded"),
    ] {
        let (mut docs, path) = with_symbol();
        let offer = answered(&mut docs, &path);
        let text = docs.copy_not_taken(&path, offer.clone(), why);
        let text = text.render_en_us();
        assert!(text.contains(said), "{why:?}: {text}");
        let names_another = text.contains("holds no");
        assert_eq!(names_another, why == CopyNotTaken::OfAnotherKind, "{text}");
        assert_eq!(docs.autosave.current_offer(), Some(&offer), "{why:?}");
    }
}

/// A newer Signex's notebook is not said to hold no notebook. Either way the
/// copy is on offer again.
#[test]
fn a_copy_that_did_not_go_in_says_why() {
    let text = |token: &str| format!("+++\nformat = \"{token}\"\n+++\n= B\n");
    for token in ["snxnbk/1.99", "snxnbk/2"] {
        let newer = RestoredDocument::Notebook(text(token));
        assert_eq!(
            CopyNotTaken::of(&newer),
            CopyNotTaken::NewerFormat,
            "{token}"
        );
    }
    let another = RestoredDocument::Symbol(Box::new(symbol_file(&["A"])));
    assert_eq!(CopyNotTaken::of(&another), CopyNotTaken::OfAnotherKind);

    let path = Path::new("/w/notebook/design.snxnbk");
    for (why, said) in [
        (CopyNotTaken::NewerFormat, "written by a newer Signex"),
        (CopyNotTaken::OfAnotherKind, "holds no notebook"),
    ] {
        let mut docs = state();
        let offer = answered(&mut docs, path);
        let line = docs.copy_not_taken(path, offer.clone(), why);
        let line = line.render_en_us();
        assert!(line.contains(said), "{why:?}: {line}");
        let names_another = line.contains("holds no");
        assert_eq!(names_another, why == CopyNotTaken::OfAnotherKind, "{line}");
        assert_eq!(docs.autosave.current_offer(), Some(&offer), "{why:?}");
    }
}

#[test]
fn a_project_copy_needs_no_tab_and_drops_the_steps_of_the_old_data() {
    let mut docs = app_workspace("/w/foo", &[]).document_state;
    let (path, id) = (docs.projects[0].path.clone(), docs.projects[0].id);
    let offer = answered(&mut docs, &path);
    let place = docs.place_copy(&path, &offer, None);
    assert!(matches!(place, CopyPlace::BehindTheView));

    // An edit saved since: undo is there and the project is clean.
    let data = &mut docs.projects[0].data;
    let general = docs.general_history.entry(id).or_default();
    let command = ProjectGeneralCommand::SetDescription("typed".into());
    assert!(general.apply(data, command));
    let class = NetClass::named("Power");
    let classes = docs.net_class_history.entry(id).or_default();
    (classes.apply(&mut data.net_classes, NetClassCommand::Add { class })).expect("adds");
    assert!(classes.can_undo());
    assert!(!docs.is_document_dirty(&path));

    let mut copy = docs.projects[0].data.clone();
    copy.description = Some("restored".into());
    assert_eq!(docs.take_project_copy(&path, copy.clone()), Some(id));
    let held = docs.projects[0].data.description.as_deref();
    assert_eq!(held, Some("restored"));
    assert!(docs.is_document_dirty(&path));
    assert_eq!(docs.general_steps(id), (false, false));
    assert!(!docs.net_class_history[&id].can_undo());
    assert!(docs.take_owed_font_reads().is_empty(), "the same fonts");

    let fonts = serde_json::json!([{ "family": "Other Sans" }]);
    copy.restore_project_fonts_raw(Some(fonts));
    assert_eq!(docs.take_project_copy(&path, copy.clone()), Some(id));
    assert_eq!(docs.take_owed_font_reads(), [id]);
    assert_eq!(
        docs.take_project_copy(Path::new("/w/no.snxprj"), copy),
        None
    );
}

#[test]
fn a_symbol_copy_keeps_the_file_it_is_compared_with() {
    let (mut docs, path) = with_symbol();
    let old = docs.symbol_editors.get_mut(&path).expect("open");
    old.draft.save_generation = 3;
    let warned_at = old.draft.history_generation;

    assert!(docs.take_symbol_copy(&path, symbol_file(&["A", "B"])));
    let editor = &docs.symbol_editors[&path];
    assert_eq!(editor.draft.file.symbols.len(), 2);
    assert_eq!(editor.draft.baseline.symbols.len(), 1, "the file's");
    assert_eq!(editor.draft.save_generation, 3);
    assert_ne!(editor.draft.history_generation, warned_at);
    assert!(docs.is_document_dirty(&path));
    assert!(!docs.take_symbol_copy(Path::new("/w/no.snxsym"), symbol_file(&["A"])));
}

#[test]
fn a_footprint_copy_follows_the_snap_switch() {
    let path = Path::new("/w/f.snxfpt");
    let file = || FootprintFile::from_footprint(Footprint::empty("F"));
    for is_snap_enabled in [true, false] {
        let mut docs = state();
        let editor = FootprintDocument::new(path.to_path_buf(), file());
        docs.footprint_editors.insert(path.to_path_buf(), editor);
        assert!(!docs.is_document_dirty(path));
        assert!(docs.take_footprint_copy(path, file(), is_snap_enabled));
        let editor = &docs.footprint_editors[path];
        let is_disabled = editor.gui.state.global_snap_disabled;
        assert_eq!(is_disabled, !is_snap_enabled);
        assert!(docs.is_document_dirty(path));
    }
}

/// The file holds the grids of another window, which a save here kept: a
/// restore after the copy went in compares with them (#4566).
#[test]
fn a_footprint_copy_keeps_the_file_it_is_compared_with() {
    let path = Path::new("/w/f.snxfpt");
    let mut docs = state();
    let file = FootprintFile::from_footprint(Footprint::empty("F"));
    let mut editor = FootprintDocument::new(path.to_path_buf(), file);
    let theirs = vec![FpGrid::base(), FpGrid::base()];
    editor.draft.disk_grids.clone_from(&theirs);
    docs.footprint_editors.insert(path.to_path_buf(), editor);

    let copy = FootprintFile::from_footprint(Footprint::empty("Copied"));
    assert!(docs.take_footprint_copy(path, copy, true));
    let draft = &docs.footprint_editors[path].draft;
    assert_eq!(draft.file.footprints[0].name, "Copied");
    assert_eq!(draft.baseline.footprints[0].name, "F", "the file's");
    assert_eq!(draft.disk_grids, theirs);
}

#[test]
fn a_row_copy_is_one_undo_step() {
    let row = crate::library::component_preview::test_row();
    let id = RowId::from_uuid(row.row_id);
    let address = EditorAddress::new("/w/lib.snxlib".into(), "R".into(), id);
    let path = address.synthetic_tab_path();
    let mut docs = state();
    let draft = RowDraft::from_row(row.clone());
    docs.row_drafts.insert(address.clone(), draft);
    assert!(!docs.is_row_unsaved(&path));

    let mut copy = row;
    copy.class = signex_library::ComponentClass::new("Copied");
    assert!(docs.take_row_copy(&path, copy.clone()));
    let draft = &docs.row_drafts[&address];
    assert_eq!(draft.row.class, copy.class);
    assert_eq!(draft.steps(false), (true, false));
    assert!(docs.is_row_unsaved(&path));
}

#[test]
fn a_notebook_copy_goes_in_as_unsaved_text_only_where_text_is_taken() {
    let path = Path::new("/w/notebook/design.snxnbk");
    let mut docs = state();
    let id = docs.mint_project_id();
    let mut notebook = NotebookDocument::reading(path.to_path_buf());
    docs.notebooks.insert(id, notebook.clone());
    assert_eq!(docs.take_notebook_copy(path, "= B\n"), None, "being read");

    notebook.open_text("= A\n").expect("a notebook");
    docs.notebooks.insert(id, notebook);
    let elsewhere = Path::new("/w/no/design.snxnbk");
    assert_eq!(docs.take_notebook_copy(elsewhere, "= B\n"), None);
    let newer = "+++\nformat = \"snxnbk/1.99\"\n+++\n= B\n";
    assert_eq!(docs.take_notebook_copy(path, newer), None, "a newer copy");
    let same = docs.take_notebook_copy(path, "= A\n");
    assert_eq!(same, Some(NotebookCopy::SameText));
    assert!(!docs.is_document_dirty(path) && !docs.notebooks[&id].is_unsaved());

    let taken = docs.take_notebook_copy(path, "= B\n");
    assert_eq!(taken, Some(NotebookCopy::Replaced(id)));
    let held = &docs.notebooks[&id];
    assert_eq!(held.body.as_deref(), Some("= B\n"));
    assert_eq!(held.disk_text.as_deref(), Some("= A\n"), "the file's");
    assert!(held.is_unsaved() && docs.is_document_dirty(path));
}

#[test]
fn a_board_copy_goes_into_its_pcb_tab_only() {
    let path = Path::new("/w/b.snxpcb");
    let mut docs = state();
    let engine = BoardEngine::new(empty_board(), 1);
    docs.push_pcb_tab("b".into(), path.to_path_buf(), None, engine)
        .expect("the board tab");
    assert!(!docs.is_document_dirty(path));
    let mut copy = empty_board();
    copy.thickness = 2.4;
    assert!(docs.take_board_copy(path, copy.clone()));
    assert!(docs.is_document_dirty(path));
    let held = docs.pcb_board(path).expect("held").thickness;
    assert!((held - 2.4).abs() < f64::EPSILON);
    assert!(!docs.take_board_copy(Path::new("/w/no.snxpcb"), copy));
}
