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

/// The answer depends on the way of opening, not on the kind alone: a symbol
/// with a tab asks, one held without a tab does not.
#[test]
fn only_some_ways_of_opening_are_refused_inside_an_undocked_window() {
    use DocumentSwitch::{
        ErcSheet, HeldPrimitive, HeldSheet, LibraryBrowser, PrimitiveTab, Read, Row,
    };
    for (switch, what) in [
        (PrimitiveTab, "Opening a symbol or footprint"),
        (Read, "Opening a document"),
        (HeldSheet, "Switching to a sheet"),
        (ErcSheet, "Showing a sheet"),
    ] {
        assert!(may_switch_document(switch, false).is_ok(), "{switch:?}");
        let why = may_switch_document(switch, true).unwrap_err().to_string();
        let rest = "was not done from inside an undocked window; do it in the main window.";
        assert_eq!(why, format!("{what} {rest}"));
    }
    for switch in [HeldPrimitive, Row, LibraryBrowser] {
        assert!(may_switch_document(switch, false).is_ok(), "{switch:?}");
        assert!(may_switch_document(switch, true).is_ok(), "{switch:?}");
    }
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

/// A project that is gone is not asked about, and one being renamed keeps
/// nobody from opening the sheet beside it.
#[test]
fn a_sheet_opens_without_a_project_that_is_gone_or_busy() {
    let sheet = Path::new(SHEET);
    let project = Path::new("/w/a.snxprj");
    let mut docs = state();
    let plan = docs.plan_companion_open(sheet, |asked| {
        assert_eq!(asked, project);
        false
    });
    assert!(matches!(plan, CompanionOpen::Load(path) if path == project));

    rename(&mut docs, project);
    let gone = docs.plan_companion_open(sheet, |_| true);
    assert!(matches!(gone, CompanionOpen::NoProject));
    let CompanionOpen::Busy(why) = docs.plan_companion_open(sheet, |_| false) else {
        panic!("the project is being renamed");
    };
    assert!(why.to_string().contains("was not opened"), "{why}");
}

#[test]
fn a_tree_row_opens_by_the_first_thing_that_is_true_of_it() {
    let path = Path::new("/w/parts.snxlib");
    let mut docs = state();
    let plan = docs.plan_tree_open(path, |_| false).unwrap();
    assert_eq!(plan, TreeOpen::ByItsKind);

    let library = TabKind::LibraryBrowser(path.to_path_buf());
    docs.tabs.push(tab(path, library));
    let at = docs.tabs.len() - 1;
    let plan = docs.plan_tree_open(path, |_| false).unwrap();
    assert_eq!(plan, TreeOpen::ShowTab(at));
    let plan = docs.plan_tree_open(path, |_| true).unwrap();
    assert_eq!(plan, TreeOpen::MissingLibrary, "before its tab");

    rename(&mut docs, path);
    let looked = Cell::new(false);
    let refused = docs.plan_tree_open(path, |_| {
        looked.set(true);
        true
    });
    assert!(refused.is_err());
    assert!(!looked.get(), "the disk is not asked about a moving file");
}

/// The read would give the old bytes as a clean tab, and its save would
/// overwrite what the running one writes (#4564).
#[test]
fn a_tree_row_of_a_sheet_or_board_is_not_opened_while_it_is_being_saved() {
    for (path, kind) in [(SHEET, TabKind::Schematic), (BOARD, TabKind::Pcb)] {
        let path = Path::new(path);
        let mut docs = state();
        let _writing = docs.document_saves.begin(path.to_path_buf(), Vec::new());
        assert_eq!(docs.plan_file_open(path).unwrap(), FileOpen::BeingSaved);
        let plan = docs.plan_tree_open(path, |_| false).unwrap();
        assert_eq!(plan, TreeOpen::BeingSaved);

        docs.tabs.push(tab(path, kind));
        let at = docs.tabs.len() - 1;
        let plan = docs.plan_tree_open(path, |_| false).unwrap();
        assert_eq!(plan, TreeOpen::ShowTab(at), "its own tab is shown");
    }

    let symbol = Path::new(SYMBOL);
    let mut docs = state();
    let _writing = docs.document_saves.begin(symbol.to_path_buf(), Vec::new());
    let plan = docs.plan_tree_open(symbol, |_| false).unwrap();
    assert_eq!(plan, TreeOpen::ByItsKind, "a symbol asks as it did");
}

/// Nothing is read then, so nothing waits for the save.
#[test]
fn a_tree_row_shows_an_unsaved_document_held_without_a_tab_during_its_save() {
    for path in [SHEET, BOARD] {
        let path = Path::new(path);
        let mut docs = state();
        if path == Path::new(SHEET) {
            hold_sheet(&mut docs, path);
            docs.mark_document_dirty(path);
        } else {
            let engine = BoardEngine::new(empty_board(), 1);
            docs.push_pcb_tab("b".into(), path.to_path_buf(), None, engine)
                .expect("the board tab");
            docs.mark_document_dirty(path);
            docs.release_closing_board(0, true);
            docs.tabs.clear();
        }
        let _writing = docs.document_saves.begin(path.to_path_buf(), Vec::new());

        assert_eq!(docs.tab_holding(path), None);
        let plan = docs.plan_tree_open(path, |_| false).unwrap();
        assert_eq!(plan, TreeOpen::ByItsKind, "{}", path.display());
    }
}

/// A History restore writes under a save's claim, and a tab reopened while it
/// runs takes the restored version (#859). File > Open waits for it, as it
/// did before the other ways asked (#4564).
#[test]
fn a_sheet_or_board_a_restore_still_writes_is_opened_except_by_file_open() {
    for path in [SHEET, BOARD] {
        let path = Path::new(path);
        let mut docs = state();
        let _writing = docs.document_saves.begin(path.to_path_buf(), Vec::new());
        assert!(docs.pending_restores.begin(path.to_path_buf()).is_some());
        docs.pending_restores.cancel_retaining(path);

        let plan = docs.plan_tree_open(path, |_| false).unwrap();
        assert_eq!(plan, TreeOpen::ByItsKind);
        assert_eq!(docs.plan_sheet_start(path).unwrap(), SheetStart::Read);
        assert_eq!(docs.plan_file_open(path).unwrap(), FileOpen::BeingSaved);
    }
}

/// A link, a jump or a step to a sheet (#4564).
#[test]
fn a_sheet_reached_by_a_step_is_read_only_when_nothing_moves_or_writes_it() {
    let path = Path::new(SHEET);
    let mut docs = state();
    assert_eq!(docs.tab_holding(path), None);
    assert_eq!(docs.plan_sheet_start(path).unwrap(), SheetStart::Read);

    let _writing = docs.document_saves.begin(path.to_path_buf(), Vec::new());
    assert_eq!(docs.plan_sheet_start(path).unwrap(), SheetStart::BeingSaved);
    let other = docs.plan_sheet_start(Path::new("/w/other.snxsch"));
    assert_eq!(other.unwrap(), SheetStart::Read);
    docs.document_saves.finish(path);
    assert_eq!(docs.plan_sheet_start(path).unwrap(), SheetStart::Read);

    let _writing = docs.document_saves.begin(path.to_path_buf(), Vec::new());
    rename(&mut docs, path);
    let why = docs.plan_sheet_start(path).unwrap_err().to_string();
    assert!(why.contains("was not opened"), "the rename first: {why}");
}

#[test]
fn a_project_is_read_only_when_it_is_open_nowhere_and_not_being_saved() {
    let mut docs = app_workspace("/w/foo", &[]).document_state;
    let (held, id) = (docs.projects[0].path.clone(), docs.projects[0].id);
    let other = Path::new("/w/link/ProjectA.snxprj");

    // The disk is not asked about an open path.
    let plan = docs.plan_project_open(&held).unwrap();
    assert_eq!(plan, ProjectOpen::Show(id));

    let plan = docs.plan_project_open(other).unwrap();
    assert_eq!(plan, ProjectOpen::AskLinks);
    docs.check_project_read(other).unwrap();

    // The links are still asked while a save of the file runs, so an open
    // project is shown; only a read is refused.
    let _writing = docs.document_saves.begin(other.to_path_buf(), Vec::new());
    let plan = docs.plan_project_open(other).unwrap();
    assert_eq!(plan, ProjectOpen::AskLinks);
    let why = docs.check_project_read(other).unwrap_err().to_string();
    assert!(why.starts_with("A save to that project file is still running"));
    assert!(why.ends_with("ProjectA.snxprj"), "{why}");

    rename(&mut docs, &held);
    let why = docs.plan_project_open(&held).unwrap_err().to_string();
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
