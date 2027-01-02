//! Which work each caller counts as unsaved. One state is asked by all of
//! them, so a set joined with another one shows here.

use std::path::{Path, PathBuf};

use signex_engine::pcb::BoardEngine;
use signex_library::{RowId, Symbol, SymbolFile};
use signex_types::project::{LibraryEntry, LibraryEntryKind};
use signex_types::schematic::SchematicSheet;

use super::{TypedSheets, UnsavedDocuments};
use crate::app::SymbolDocument;
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::{CaseFold, DocumentState};
use crate::library::state::EditorAddress;

pub(in crate::app::state) fn p(path: &str) -> PathBuf {
    PathBuf::from(path)
}

pub(in crate::app::state) const SHEET: &str = "/w/p/a.snxsch";
pub(in crate::app::state) const CLEAN_SHEET: &str = "/w/p/b.snxsch";
pub(in crate::app::state) const BOARD: &str = "/w/p/board.snxpcb";
pub(in crate::app::state) const LIBRARY: &str = "/w/p/parts.snxlib";
pub(in crate::app::state) const SYMBOL: &str = "/w/p/symbols/s.snxsym";
pub(in crate::app::state) const PROJECT: &str = "/w/p/ProjectA.snxprj";
pub(in crate::app::state) const LOOSE: &str = "/w/other/x.snxsch";

/// What is unsaved in [`docs`], sorted.
pub(in crate::app::state) fn unsaved() -> Vec<PathBuf> {
    [LOOSE, PROJECT, SHEET, SYMBOL].map(p).to_vec()
}

/// The project in `/w/p`, which lists its library, and a loose sheet beside
/// it. Everything was read from its file; then the sheet `a`, the symbol, the
/// project's settings and the loose sheet were edited. The sheet `b` and the
/// board are as their files.
pub(in crate::app::state) fn docs() -> DocumentState {
    let mut docs = app_workspace("/w/p", &["a.snxsch", "b.snxsch"]).document_state;
    docs.projects[0].data.libraries = vec![LibraryEntry {
        path: p("parts.snxlib"),
        kind: LibraryEntryKind::ProjectLocal,
        library_id: None,
        unknown: Default::default(),
    }];
    for path in [SHEET, CLEAN_SHEET, LOOSE] {
        open_with(&mut docs, &p(path), SchematicSheet::default());
        docs.mark_installed_engine_saved(&p(path), true);
        assert!(docs.engines[&p(path)].is_at_save_point());
    }
    let project = Some(docs.projects[0].id);
    let board = BoardEngine::new(empty_board(), 1);
    docs.push_pcb_tab("board".into(), p(BOARD), project, board)
        .expect("the path holds no board");
    let file = SymbolFile::from_symbol(Symbol::empty("s"));
    let symbol = SymbolDocument::new(p(SYMBOL), file);
    docs.symbol_editors.insert(p(SYMBOL), symbol);
    assert_eq!(docs.unsaved_files(), Vec::<PathBuf>::new());

    for path in [SHEET, SYMBOL, PROJECT, LOOSE] {
        docs.mark_document_dirty(&p(path));
    }
    assert_eq!(docs.unsaved_files(), unsaved());
    assert_eq!(docs.unsaved_drafts(), [p(SYMBOL)]);
    docs
}

pub(in crate::app::state) fn row(library: &str) -> EditorAddress {
    EditorAddress::new(p(library), "parts".to_string(), RowId::new())
}

fn no_typed() -> TypedSheets {
    TypedSheets {
        title_blocks: Vec::new(),
        variables: Vec::new(),
        notes: Vec::new(),
        zones: Vec::new(),
    }
}

/// The title count, Save All's enablement and Exit: the sketch a board has
/// not taken and the rows count too.
#[test]
fn all_unsaved_work_holds_the_sketch_and_the_rows() {
    let docs = docs();
    let row = row(LIBRARY);
    let all = docs.unsaved_work(UnsavedDocuments {
        files: vec![p(BOARD)],
        rows: vec![row.clone()],
    });
    let mut files = unsaved();
    files.push(p(BOARD));
    files.sort();
    assert_eq!(all.files, files);
    assert_eq!(all.rows, [row]);
}

/// A board that is unsaved already and owes a sketch too is one file.
#[test]
fn a_board_with_edits_and_a_sketch_is_listed_once() {
    let mut docs = docs();
    docs.mark_document_dirty(&p(BOARD));
    let all = docs.unsaved_work(UnsavedDocuments {
        files: vec![p(BOARD)],
        rows: Vec::new(),
    });
    assert_eq!(all.files.iter().filter(|f| **f == p(BOARD)).count(), 1);
}

#[test]
fn the_interface_is_asked_only_when_no_file_is_unsaved() {
    let mut docs = docs();
    assert!(docs.has_unsaved_work(|| panic!("a file is unsaved already")));
    for path in unsaved() {
        docs.mark_document_clean(&path);
    }
    assert_eq!(docs.unsaved_files(), Vec::<PathBuf>::new());
    assert!(!docs.has_unsaved_work(|| false));
    assert!(docs.has_unsaved_work(|| true));
}

/// Save All takes the files and the rows; a sketch is in its board by then,
/// and one its board refused holds the whole pass.
#[test]
fn save_all_writes_every_file_and_row_once_all_settled() {
    let mut docs = docs();
    let row = row(LIBRARY);
    let work = docs.save_all_work(true, vec![row.clone()]).expect("work");
    assert_eq!(work.files, unsaved());
    assert_eq!(work.rows, std::slice::from_ref(&row));
    assert_eq!(docs.save_all_work(false, vec![row.clone()]), None);

    for path in unsaved() {
        docs.mark_document_clean(&path);
    }
    let rows_only = docs.save_all_work(true, vec![row.clone()]).expect("work");
    assert_eq!((rows_only.files, rows_only.rows), (Vec::new(), vec![row]));
    assert_eq!(docs.save_all_work(true, Vec::new()), None);
}

/// A case-sensitive volume with the host's separator rule: the fixture's
/// project path is joined, so it carries the host separator.
const CASE_SENSITIVE: CaseFold = CaseFold::from_probe(false);

/// Exclude: what lies under the target, never the project's own file.
#[test]
fn an_exclude_counts_the_files_under_its_target_without_the_project_file() {
    let docs = docs();
    let under = |target| docs.unsaved_under(no_typed(), &p(target), CASE_SENSITIVE);
    assert_eq!(under("/w/p"), [p(SHEET), p(SYMBOL)]);
    assert_eq!(under(SHEET), [p(SHEET)]);
    assert_eq!(under(CLEAN_SHEET), Vec::<PathBuf>::new());
    assert_eq!(under(PROJECT), Vec::<PathBuf>::new());
}

/// Exclude alone counts a sheet that has only a value still typed. Each kind
/// of typed value counts for itself.
#[test]
fn each_kind_of_typed_value_makes_its_sheet_unsaved_for_an_exclude() {
    let docs = docs();
    let typed = || vec![p(CLEAN_SHEET), p(LOOSE)];
    let of_each_kind = [
        TypedSheets {
            title_blocks: typed(),
            ..no_typed()
        },
        TypedSheets {
            variables: typed(),
            ..no_typed()
        },
        TypedSheets {
            notes: typed(),
            ..no_typed()
        },
        TypedSheets {
            zones: typed(),
            ..no_typed()
        },
    ];
    for (kind, typed) in of_each_kind.into_iter().enumerate() {
        let found = docs.unsaved_under(typed, Path::new("/w/p"), CASE_SENSITIVE);
        assert_eq!(found, [p(SHEET), p(CLEAN_SHEET), p(SYMBOL)], "{kind}");
    }
    let save_all = docs.save_all_work(true, Vec::new()).expect("work");
    assert!(!save_all.files.contains(&p(CLEAN_SHEET)));
}

#[test]
fn one_sheet_typed_under_another_spelling_is_named_once() {
    let docs = docs();
    let typed = TypedSheets {
        notes: vec![p("/w/p/A.snxsch")],
        ..no_typed()
    };
    let folds = docs.unsaved_under(typed, &p("/w/p"), CaseFold::from_probe(true));
    assert_eq!(folds, [p("/w/p/A.snxsch"), p(SYMBOL)]);
}
