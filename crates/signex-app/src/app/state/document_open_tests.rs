//! What an open does with a document that is shown, held, being read or being
//! saved, and the order it asks in. No file is read here.

use std::cell::Cell;
use std::path::{Path, PathBuf};

use signex_engine::pcb::BoardEngine;

use super::*;
use crate::app::core::block_diagram_editor::BlockDiagramEditor;
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::path_ops::PathOpKind;
use crate::app::state::scope::CaseFold;
use crate::app::{FootprintDocument, Signex, SymbolDocument};

const SHEET: &str = "/w/a.snxsch";
const BOARD: &str = "/w/b.snxpcb";
const SYMBOL: &str = "/w/s.snxsym";
const FOOTPRINT: &str = "/w/f.snxfpt";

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

fn rename(docs: &mut DocumentState, path: &Path) {
    let paths = vec![path.to_path_buf()];
    docs.pending_path_ops
        .begin(PathOpKind::Rename, paths, CaseFold::PRESERVE);
}

fn hold_sheet(docs: &mut DocumentState, path: &Path) {
    let sheet = signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    docs.insert_engine(path.to_path_buf(), engine);
}

fn hold_symbol(docs: &mut DocumentState, path: &Path) {
    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("S"));
    let draft = SymbolDocument::new(path.to_path_buf(), file);
    docs.symbol_editors.insert(path.to_path_buf(), draft);
}

fn hold_footprint(docs: &mut DocumentState, path: &Path) {
    let footprint = signex_library::Footprint::empty("F");
    let file = signex_library::FootprintFile::from_footprint(footprint);
    let draft = FootprintDocument::new(path.to_path_buf(), file);
    docs.footprint_editors.insert(path.to_path_buf(), draft);
}

const FROM_A_FILE: PrimitiveOpenAnswers = PrimitiveOpenAnswers {
    stock: None,
    has_footprint_editor: true,
    from_tree: false,
};

fn primitive(docs: &DocumentState, path: &str, answers: PrimitiveOpenAnswers) -> PrimitiveOpen {
    docs.plan_primitive_open(Path::new(path), answers)
        .expect("not refused")
}

#[test]
fn a_file_opens_by_the_first_thing_that_is_true_of_it() {
    let path = Path::new(SHEET);
    let mut docs = state();
    assert_eq!(docs.plan_file_open(path).unwrap(), FileOpen::WithItsProject);

    assert!(docs.pending_opens.insert(path.to_path_buf()));
    docs.pending_opens.mark_behind(path, false);
    assert!(docs.pending_opens.is_behind(path));
    assert_eq!(docs.plan_file_open(path).unwrap(), FileOpen::AlreadyReading);
    assert!(!docs.pending_opens.is_behind(path), "it lands in front now");

    // The read still runs, and a save of the file begins: a Save As that got
    // there first (#1089).
    docs.pending_opens.mark_behind(path, false);
    let _writing = docs.document_saves.begin(path.to_path_buf(), Vec::new());
    assert_eq!(docs.plan_file_open(path).unwrap(), FileOpen::BeingSaved);
    assert!(docs.pending_opens.is_behind(path), "nothing else changed");

    docs.tabs.push(tab(path, TabKind::Schematic));
    assert_eq!(docs.plan_file_open(path).unwrap(), FileOpen::ShowTab);

    rename(&mut docs, path);
    let why = docs.plan_file_open(path).unwrap_err().to_string();
    assert!(why.contains("was not opened"), "{why}");
}

#[test]
fn a_held_sheet_is_shown_only_with_unsaved_edits() {
    let path = Path::new(SHEET);
    let mut docs = state();
    assert_eq!(docs.plan_sheet_without_tab(path), NoTabOpen::Read);
    hold_sheet(&mut docs, path);
    assert_eq!(docs.tab_holding(path), None);
    assert!(!docs.is_document_dirty(path));
    assert_eq!(docs.plan_sheet_without_tab(path), NoTabOpen::Read);
    docs.mark_document_dirty(path);
    assert_eq!(docs.plan_sheet_without_tab(path), NoTabOpen::ShowHeld);
}

#[test]
fn a_board_closed_unsaved_is_shown_and_one_closed_clean_is_read() {
    let path = Path::new(BOARD);
    for (is_dirty, want) in [(true, NoTabOpen::ShowHeld), (false, NoTabOpen::Read)] {
        let mut docs = state();
        let engine = BoardEngine::new(empty_board(), 1);
        docs.push_pcb_tab("b".into(), path.to_path_buf(), None, engine)
            .expect("the board tab");
        if is_dirty {
            docs.mark_document_dirty(path);
        }
        docs.release_closing_board(0, true);
        docs.tabs.clear();
        assert_eq!(docs.holds_pcb(path), is_dirty, "as its close left it");
        assert_eq!(docs.plan_board_without_tab(path), want);
    }
}

#[test]
fn a_document_brings_the_project_of_its_own_name() {
    let project = |path: &str| companion_project(Path::new(path));
    let beside = |path: &str| Some(PathBuf::from(path));
    assert_eq!(project(SHEET), beside("/w/a.snxprj"));
    assert_eq!(project("/w/a.b.SNXSCH"), beside("/w/a.b.snxprj"));
    assert_eq!(project("/"), None);
}

#[test]
fn a_project_is_read_only_when_it_is_open_nowhere_and_not_being_saved() {
    let mut docs = app_workspace("/w/foo", &[]).document_state;
    let (held, id) = (docs.projects[0].path.clone(), docs.projects[0].id);
    let other = Path::new("/w/link/ProjectA.snxprj");
    let none = || None;

    let asked = Cell::new(false);
    let linked = || {
        asked.set(true);
        None
    };
    let plan = docs.plan_project_open(&held, linked).unwrap();
    assert_eq!(plan, ProjectOpen::Show(id));
    assert!(!asked.get(), "the disk is not asked about an open path");

    let plan = docs.plan_project_open(other, none).unwrap();
    assert_eq!(plan, ProjectOpen::Read);

    let _writing = docs.document_saves.begin(other.to_path_buf(), Vec::new());
    let why = docs.plan_project_open(other, none).unwrap_err().to_string();
    assert!(why.starts_with("A save to that project file is still running"));
    assert!(why.ends_with("ProjectA.snxprj"), "{why}");

    // An open project is shown though that save runs.
    let plan = docs.plan_project_open(other, || Some(id)).unwrap();
    assert_eq!(plan, ProjectOpen::ShowLinked(id));

    rename(&mut docs, &held);
    let why = docs.plan_project_open(&held, none).unwrap_err().to_string();
    assert!(why.contains("was not opened"), "open or not: {why}");
}

#[test]
fn a_run_that_holds_a_project_is_named_once_it_has_an_entry() {
    let path = Path::new("/w/P.snxprj");
    let unnamed = held_by_run(path, None, "").to_string();
    assert_eq!(
        unnamed,
        "P.snxprj is being edited by another signex-cli run, so it was not opened. \
         Open it again when that run has ended."
    );
    let named = held_by_run(path, Some(41), "/r/41.json").to_string();
    assert!(named.contains("(process 41)"), "{named}");
    assert!(named.ends_with("remove /r/41.json"), "{named}");
}

#[test]
fn a_stock_part_is_copied_even_when_a_tab_holds_it() {
    let mut docs = state();
    let kind = TabKind::SymbolEditor(SYMBOL.into());
    docs.tabs.push(tab(Path::new(SYMBOL), kind));
    let stock = |kind, has_footprint_editor| PrimitiveOpenAnswers {
        stock: Some(kind),
        has_footprint_editor,
        ..FROM_A_FILE
    };
    let symbol = primitive(&docs, SYMBOL, stock(StockPrimitiveKind::Symbol, false));
    assert!(matches!(
        symbol,
        PrimitiveOpen::CopyStock(StockPrimitiveKind::Symbol)
    ));
    let footprint = stock(StockPrimitiveKind::Footprint, false);
    let footprint = primitive(&docs, FOOTPRINT, footprint);
    assert!(matches!(footprint, PrimitiveOpen::NoFootprintEditor));
    let own = primitive(&docs, SYMBOL, FROM_A_FILE);
    assert!(matches!(own, PrimitiveOpen::ShowTab(0)));
}

#[test]
fn an_unsaved_draft_wins_over_its_file_and_a_clean_one_does_not() {
    let mut docs = state();
    hold_symbol(&mut docs, Path::new(SYMBOL));
    hold_footprint(&mut docs, Path::new(FOOTPRINT));
    assert!(docs.tabs.is_empty(), "both are held from closed tabs");
    let symbol = primitive(&docs, SYMBOL, FROM_A_FILE);
    assert!(matches!(symbol, PrimitiveOpen::Read(ReadJob::DirectSymbol)));

    docs.mark_document_dirty(Path::new(SYMBOL));
    docs.mark_document_dirty(Path::new(FOOTPRINT));
    let footprint = primitive(&docs, FOOTPRINT, FROM_A_FILE);
    assert!(matches!(
        footprint,
        PrimitiveOpen::ShowHeld(TabKind::FootprintEditor(_))
    ));
    let PrimitiveOpen::ShowHeld(kind) = primitive(&docs, SYMBOL, FROM_A_FILE) else {
        panic!("the draft is shown");
    };
    docs.active_path = Some(SHEET.into());
    docs.reattach_held_draft(SYMBOL.into(), kind);
    assert_eq!(docs.active_tab, docs.tabs.len() - 1);
    assert_eq!(docs.tabs[docs.active_tab].title, "s");
    assert_eq!(docs.active_path, None, "no sheet is in view");
    assert!(docs.is_document_dirty(Path::new(SYMBOL)));
}

#[test]
fn a_primitive_is_read_by_its_extension_and_by_who_asked() {
    let docs = state();
    let tree = PrimitiveOpenAnswers {
        from_tree: true,
        ..FROM_A_FILE
    };
    let symbol = primitive(&docs, "/w/S.SNXSYM", tree);
    assert!(matches!(symbol, PrimitiveOpen::ReadTreeSymbol));
    let footprint = primitive(&docs, FOOTPRINT, tree);
    assert!(matches!(
        footprint,
        PrimitiveOpen::Read(ReadJob::Footprint { from_tree: true })
    ));
    let without = PrimitiveOpenAnswers {
        has_footprint_editor: false,
        ..tree
    };
    let footprint = primitive(&docs, FOOTPRINT, without);
    assert!(matches!(footprint, PrimitiveOpen::NoFootprintEditor));
    let other = docs.plan_primitive_open(Path::new("/w/x.TXT"), FROM_A_FILE);
    assert_eq!(
        other.unwrap_err().to_string(),
        "/w/x.TXT is not a symbol or footprint file (.txt)"
    );
}

#[test]
fn a_diagram_is_read_once_and_then_shown() {
    let path = Path::new("/w/d.snxblk");
    let mut docs = state();
    assert_eq!(docs.plan_diagram_open(path), DiagramOpen::Read);
    assert_eq!(docs.plan_diagram_open(path), DiagramOpen::AlreadyReading);
    let text = include_str!("../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");
    let read = signex_types::block_diagram::parse_block_diagram(text).expect("parses");
    let editor = BlockDiagramEditor::opened(read);
    (docs.block_diagrams.editors).insert(path.to_path_buf(), editor);
    docs.block_diagrams.opening.remove(path);
    assert_eq!(docs.plan_diagram_open(path), DiagramOpen::Show);
}

#[test]
fn a_link_leads_to_the_document_a_tab_still_shows() {
    let (held, link) = (Path::new(SHEET), Path::new("/link/a.snxsch"));
    let real = Path::new("/real/a.snxsch");
    let mut docs = state();
    (docs.document_saves).set_real_path(held.to_path_buf(), real.to_path_buf());
    assert_eq!(docs.open_through_link(link, real), None, "its tab is gone");
    docs.tabs.push(tab(held, TabKind::Schematic));
    assert_eq!(docs.open_through_link(link, real).as_deref(), Some(held));
    assert_eq!(docs.open_through_link(held, real), None, "itself");
}
