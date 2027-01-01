//! What a landed branch switch does to each open document whose file it
//! changed. A notebook is in `switch_notebook_tests.rs`; which documents may
//! not change at all is in `document/tests/kind_boundaries/disk_changes.rs`.

use std::path::{Path, PathBuf};

use signex_library::{Footprint, FootprintFile, Symbol, SymbolFile};
use signex_types::block_diagram::BlockDiagram;
use signex_types::document_id::DocumentId;
use signex_types::schematic::SchematicSheet;

use crate::app::block_diagram::BlockDiagramEditor;
use crate::app::document_lease::tests::holder_host;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::document_kinds::in_reverse_order;
use crate::app::{FootprintDocument, Signex, SymbolDocument, TabKind};
use crate::persist::ContentHash;
use crate::test_adapter::boardless_tab;

const ROOT: &str = "/w/switch-reload";

/// The app, and `name` in the repository with a version on record.
fn app_with_file(name: &str) -> (Signex, PathBuf) {
    let mut app = app_workspace(ROOT, &[]);
    let path = Path::new(ROOT).join(name);
    app.record_disk_baseline(&path, ContentHash::of(b"read"));
    (app, path)
}

/// The number of reads that start when a switch changed `name`.
fn reads_started(app: &mut Signex, name: &str) -> usize {
    app.reload_clean_documents(Path::new(ROOT), &[PathBuf::from(name)])
        .units()
}

/// A page shares its board's path and starts no read of its own; a symbol
/// draft is held over a switch, which cannot change its file.
#[test]
fn a_switch_reads_the_file_of_a_sheet_and_a_board_tab_again_and_of_no_other() {
    let symbol = Path::new(ROOT).join("s.snxsym");
    let cases = [
        ("a.snxsch", TabKind::Schematic, 1),
        ("b.snxpcb", TabKind::Pcb, 1),
        ("b.snxpcb", TabKind::LayerStack, 0),
        ("b.snxpcb", TabKind::PolygonManager, 0),
        ("b.snxpcb", TabKind::LengthMatching, 0),
        ("s.snxsym", TabKind::SymbolEditor(symbol), 0),
        ("s.snxsym", TabKind::PinTable, 0),
        ("j.snxout", TabKind::OutputJob, 0),
        ("g.gbr", TabKind::GerberViewer, 0),
    ];
    for (name, kind, want) in cases {
        let (mut app, path) = app_with_file(name);
        app.document_state.tabs = vec![boardless_tab("t", &path, kind.clone())];
        assert_eq!(reads_started(&mut app, name), want, "{kind:?}");

        let (mut app, path) = app_with_file(name);
        app.document_state.tabs = vec![boardless_tab("t", &path, kind.clone())];
        app.document_state.mark_document_dirty(&path);
        assert_eq!(reads_started(&mut app, name), 0, "{kind:?}, unsaved");
    }
}

/// A clean sheet without a tab is dropped with its record, so the next open
/// reads the file. One with a tab, or with edits, stays.
#[test]
fn a_switch_drops_a_clean_parked_sheet_and_keeps_the_others() {
    for (has_tab, is_unsaved, is_kept) in [
        (false, false, false),
        (false, true, true),
        (true, false, true),
        (true, true, true),
    ] {
        let at = format!("tab: {has_tab}, unsaved: {is_unsaved}");
        let (mut app, path) = app_with_file("a.snxsch");
        open_with(&mut app.document_state, &path, SchematicSheet::default());
        if has_tab {
            let tab = boardless_tab("t", &path, TabKind::Schematic);
            app.document_state.tabs = vec![tab];
        }
        if is_unsaved {
            app.document_state.mark_document_dirty(&path);
        }

        let reads = reads_started(&mut app, "a.snxsch");

        assert_eq!(reads, usize::from(has_tab && !is_unsaved), "{at}");
        let docs = &app.document_state;
        assert_eq!(docs.engines.contains_key(&path), is_kept, "{at}");
        let has_record = docs.document_saves.baseline(&path).is_some();
        assert_eq!(has_record, is_kept, "{at}");
    }
}

/// The lease hook is asked about the open documents of these kinds in the
/// repository, with a tab or without. A symbol and a footprint are held over
/// a switch anyway, and a sheet elsewhere is not in its reach.
#[test]
fn a_switch_asks_for_the_lease_of_a_project_a_sheet_a_board_and_a_diagram() {
    let root = Path::new(ROOT);
    let mut app = app_workspace(ROOT, &[]);
    let docs = &mut app.document_state;
    for sheet in [root.join("a.snxsch"), PathBuf::from("/w/other/c.snxsch")] {
        open_with(docs, &sheet, SchematicSheet::default());
    }
    let board = root.join("b.snxpcb");
    docs.tabs.push(boardless_tab("b", &board, TabKind::Pcb));
    let diagram = root.join("d.snxblk");
    let editor = BlockDiagramEditor::created(BlockDiagram::with_id(DocumentId::new()));
    docs.block_diagrams.editors.insert(diagram.clone(), editor);
    let symbol = root.join("s.snxsym");
    let file = SymbolFile::from_symbol(Symbol::empty("s"));
    let editor = SymbolDocument::new(symbol.clone(), file);
    docs.symbol_editors.insert(symbol, editor);
    let footprint = root.join("f.snxfpt");
    let file = FootprintFile::from_footprint(Footprint::empty("f"));
    let editor = FootprintDocument::new(footprint.clone(), file);
    docs.footprint_editors.insert(footprint, editor);
    let project = docs.projects[0].path.clone();
    let (host, book) = holder_host();
    let app = app.with_extensions(host);

    let _paths = app.switch_job_paths(root);

    let book = book.lock().expect("the book");
    let mut asked: Vec<&Path> = book.asked.iter().map(|(path, _)| path.as_path()).collect();
    asked.sort();
    let sheet = root.join("a.snxsch");
    let mut want = [&*project, &*sheet, &*board, &*diagram];
    want.sort();
    assert_eq!(asked, want);
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn a_switch_does_the_same_with_the_kinds_in_reverse_order() {
    in_reverse_order(a_switch_asks_for_the_lease_of_a_project_a_sheet_a_board_and_a_diagram);
    in_reverse_order(a_switch_reads_the_file_of_a_sheet_and_a_board_tab_again_and_of_no_other);
    in_reverse_order(a_switch_drops_a_clean_parked_sheet_and_keeps_the_others);
}
