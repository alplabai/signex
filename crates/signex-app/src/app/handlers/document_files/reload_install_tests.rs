//! What a file read back does to its open document, for every kind that has
//! a reader: a restore and a reload put it in the place of the old one, and
//! a file that cannot be read back drops the old one, so that no save writes
//! it over the file.

use std::path::{Path, PathBuf};

use signex_types::block_diagram::parse_block_diagram;
use signex_types::format::{RepairedObject, SheetLoadRepair};
use signex_types::pcb::PcbBoard;
use signex_types::schematic::SchematicSheet;

use super::reload_sheet::{FinishedRead, ReadSource};
use super::restore_commit_tests::commit_revision;
use super::save_async_tests::empty_board;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::restore_job::{RestoreFailure, RestoreJobDocument};
use crate::app::state::ErrorNotice;
use crate::app::state::document_kinds::in_reverse_order;
use crate::app::{
    BoardSketchMsg, FootprintDocument, Message, PcbMsg, Signex, SymbolDocument, TabInfo, TabKind,
};
use crate::persist::ContentHash;

const DCDC: &str =
    include_str!("../../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");

const OLD: &str = "old";
const NEW: &str = "new";

/// One kind of document with a reader. Its content is `OLD` or `NEW`.
struct Case {
    file: &'static str,
    /// Open the old document in a tab, in view.
    open: fn(&mut Signex, &Path),
    /// The new document, as its reader hands it over.
    read: fn() -> RestoreJobDocument,
    /// What the open document is; `None` once it is dropped.
    shown: fn(&Signex, &Path) -> Option<&'static str>,
    /// Whether its tab stays when the document is dropped.
    keeps_tab: bool,
}

const SHEET: Case = Case {
    file: "in_sheet.snxsch",
    open: |app, path| app.open_schematic_tab(path.to_path_buf(), "sheet".into(), sheet(OLD)),
    read: || RestoreJobDocument::Schematic(Box::new(sheet(NEW))),
    shown: |app, path| {
        let engine = app.document_state.engines.get(path)?;
        Some(if engine.document().paper_size == "A3" {
            NEW
        } else {
            OLD
        })
    },
    keeps_tab: true,
};

const BOARD: Case = Case {
    file: "in_board.snxpcb",
    open: |app, path| app.open_pcb_tab(path.to_path_buf(), "board".into(), board(OLD)),
    read: || RestoreJobDocument::Pcb(Box::new(board(NEW))),
    shown: |app, path| {
        let held = app.document_state.pcb_board(path)?;
        Some(if held.version == NEW_BOARD { NEW } else { OLD })
    },
    keeps_tab: true,
};

const SYMBOL: Case = Case {
    file: "in_part.snxsym",
    open: |app, path| {
        let editor = SymbolDocument::new(path.to_path_buf(), symbol(OLD));
        let docs = &mut app.document_state;
        docs.symbol_editors.insert(path.to_path_buf(), editor);
        push_tab(app, path, TabKind::SymbolEditor(path.to_path_buf()));
    },
    read: || RestoreJobDocument::Symbol(Box::new(symbol(NEW))),
    shown: |app, path| {
        let editor = app.document_state.symbol_editors.get(path)?;
        Some(named(&editor.draft.file.symbols[0].name))
    },
    keeps_tab: true,
};

const FOOTPRINT: Case = Case {
    file: "in_part.snxfpt",
    open: |app, path| {
        let editor = FootprintDocument::new(path.to_path_buf(), footprint(OLD));
        let docs = &mut app.document_state;
        docs.footprint_editors.insert(path.to_path_buf(), editor);
        push_tab(app, path, TabKind::FootprintEditor(path.to_path_buf()));
    },
    read: || RestoreJobDocument::Footprint(Box::new(footprint(NEW))),
    shown: |app, path| {
        let editor = app.document_state.footprint_editors.get(path)?;
        Some(named(&editor.draft.file.footprints[0].name))
    },
    keeps_tab: true,
};

/// A tab with no diagram shows nothing, so it goes with its diagram.
const DIAGRAM: Case = Case {
    file: "in_flow.snxblk",
    open: |app, path| {
        std::fs::write(path, DCDC).expect("the diagram");
        let open = app.open_block_diagram_file(path.to_path_buf());
        settle(app, open);
    },
    read: || {
        let text = DCDC.replacen("name = \"Power In\"", "name = \"new\"", 1);
        RestoreJobDocument::BlockDiagram(Box::new(parse_block_diagram(&text).expect("parses")))
    },
    shown: |app, path| {
        let editor = app.document_state.block_diagrams.editors.get(path)?;
        let is_new = editor.diagram.blocks.iter().any(|block| block.name == NEW);
        Some(if is_new { NEW } else { OLD })
    },
    keeps_tab: false,
};

const CASES: [Case; 5] = [SHEET, BOARD, SYMBOL, FOOTPRINT, DIAGRAM];

const NEW_BOARD: u32 = 7;

fn sheet(which: &str) -> SchematicSheet {
    SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: if which == NEW { "A3" } else { "A4" }.into(),
        ..Default::default()
    }
}

fn board(which: &str) -> PcbBoard {
    let version = if which == NEW { NEW_BOARD } else { 1 };
    PcbBoard {
        version,
        ..empty_board()
    }
}

fn symbol(name: &str) -> signex_library::SymbolFile {
    signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty(name))
}

fn footprint(name: &str) -> signex_library::FootprintFile {
    signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty(name))
}

fn named(name: &str) -> &'static str {
    if name == NEW { NEW } else { OLD }
}

fn push_tab(app: &mut Signex, path: &Path, kind: TabKind) {
    app.document_state.tabs.push(TabInfo {
        title: "part".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
}

/// An app whose project keeps versions, with `case`'s old document open and
/// unsaved.
struct Open {
    app: Signex,
    path: PathBuf,
    _dir: tempfile::TempDir,
}

impl Open {
    fn new(case: &Case, in_view: bool) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(case.file);
        commit_revision(dir.path(), &path, "a version\n");
        let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
        app.document_state.projects[0].data.enable_git = true;
        crate::test_adapter::saves_to_disk(&mut app);
        (case.open)(&mut app, &path);
        if !in_view {
            let other = dir.path().join("in_front.snxsch");
            app.open_schematic_tab(other, "front".into(), sheet(OLD));
        }
        app.document_state.mark_document_dirty(&path);
        let open = Self {
            app,
            path,
            _dir: dir,
        };
        let is_active = open.tab() == Some(open.app.document_state.active_tab);
        assert_eq!(is_active, in_view, "{}", case.file);
        assert_eq!((case.shown)(&open.app, &open.path), Some(OLD));
        assert_eq!(open.commits(), Vec::<String>::new());
        open
    }

    fn tab(&self) -> Option<usize> {
        let tabs = &self.app.document_state.tabs;
        tabs.iter().position(|tab| tab.path == self.path)
    }

    fn is_dirty(&self) -> bool {
        self.app.document_state.is_document_dirty(&self.path)
    }

    /// The messages of the commits that wait.
    fn commits(&self) -> Vec<String> {
        let commits = &self.app.document_state.version_queue.queued();
        commits.iter().map(|c| c.message.clone()).collect()
    }

    /// Land `outcome` in the tab at `tab`: whether the document was
    /// installed, and whether a repair left it differing from its file.
    fn land_in(
        &mut self,
        tab: usize,
        outcome: Result<RestoreJobDocument, RestoreFailure>,
        source: ReadSource,
    ) -> (bool, bool) {
        let read = FinishedRead {
            read_from: self.app.document_state.edit_stamp(&self.path),
            source,
        };
        let (_task, installed, repaired) = self.app.apply_reloaded_reporting(tab, outcome, read);
        (installed, repaired)
    }

    fn land(
        &mut self,
        outcome: Result<RestoreJobDocument, RestoreFailure>,
        source: ReadSource,
    ) -> (bool, bool) {
        let tab = self.tab().expect("its tab");
        self.land_in(tab, outcome, source)
    }

    fn said(&self) -> Option<String> {
        let card = self.app.document_view.error_notice.as_ref();
        card.map(ErrorNotice::detail_line_en_us)
    }
}

fn restore() -> ReadSource {
    ReadSource::Restore(None)
}

fn reload() -> ReadSource {
    ReadSource::Disk(ContentHash::of(b"read"))
}

/// Run `check` on every kind, its document in view and behind another tab.
fn on_each_kind(check: impl Fn(&Case, Open, String)) {
    for case in CASES {
        for in_view in [true, false] {
            let at = format!("{}, in view: {in_view}", case.file);
            check(&case, Open::new(&case, in_view), at);
        }
    }
}

/// The document is the file's now, and the restore is committed.
#[test]
fn a_restore_puts_the_file_in_the_place_of_the_document_and_commits_it() {
    on_each_kind(|case, mut open, at| {
        let landed = open.land(Ok((case.read)()), restore());

        assert_eq!(landed, (true, false), "{at}");
        assert_eq!((case.shown)(&open.app, &open.path), Some(NEW), "{at}");
        assert!(!open.is_dirty(), "{at}");
        assert_eq!(open.commits(), [format!("Restore {}", case.file)], "{at}");
        assert_eq!(open.said(), None, "{at}");
    });
}

/// A reload lands the same way and commits nothing.
#[test]
fn a_reload_puts_the_file_in_the_place_of_the_document_and_commits_nothing() {
    on_each_kind(|case, mut open, at| {
        let landed = open.land(Ok((case.read)()), reload());

        assert_eq!(landed, (true, false), "{at}");
        assert_eq!((case.shown)(&open.app, &open.path), Some(NEW), "{at}");
        assert!(!open.is_dirty(), "{at}");
        assert_eq!(open.commits(), Vec::<String>::new(), "{at}");
        assert_eq!(open.said(), None, "{at}");
    });
}

fn repair() -> SheetLoadRepair {
    SheetLoadRepair::CopyDropped {
        object: RepairedObject {
            kind: "wire",
            name: String::new(),
            position: 2,
        },
        uuid: uuid::Uuid::from_u128(7),
    }
}

/// What a read of the file gave.
type FileRead = fn() -> RestoreJobDocument;

/// A repair made while reading is not in the file, so the document stays
/// unsaved. A restored sheet is committed as it was written; a board is not
/// committed until it is saved.
#[test]
fn a_repaired_document_stays_unsaved() {
    let repaired_sheet = || {
        let mut sheet = sheet(NEW);
        sheet.unknown.load_repairs.push(repair());
        RestoreJobDocument::Schematic(Box::new(sheet))
    };
    let repaired_board = || {
        let mut board = board(NEW);
        board.unknown.load_repairs.push(repair());
        RestoreJobDocument::Pcb(Box::new(board))
    };
    let committed = [format!("Restore {}", SHEET.file)];
    let cases: [(Case, FileRead, &[String]); 2] = [
        (SHEET, repaired_sheet, &committed),
        (BOARD, repaired_board, &[]),
    ];
    for (case, read, committed) in cases {
        for in_view in [true, false] {
            for (source, commits) in [(restore(), committed), (reload(), &[][..])] {
                let at = format!("{}, in view: {in_view}, {source:?}", case.file);
                let mut open = Open::new(&case, in_view);
                let landed = open.land(Ok(read()), source);

                assert_eq!(landed, (true, true), "{at}");
                assert_eq!((case.shown)(&open.app, &open.path), Some(NEW), "{at}");
                assert!(open.is_dirty(), "{at}");
                assert_eq!(open.commits(), commits, "{at}");
            }
        }
    }
}

const ADVICE_UNREADABLE: &str = "Close and reopen the tab once the file can be read.";
const ADVICE_MALFORMED: &str =
    "Reopening would read the same bytes again; restore a different revision instead.";

fn not_reloaded(why: &str, unreadable: bool) -> RestoreFailure {
    RestoreFailure::NotReloaded {
        why: why.into(),
        unreadable,
    }
}

fn card(path: &Path, why: &str, advice: &str) -> String {
    let path = path.display();
    format!(
        "{path} was restored but {why}. The restored file was not committed to version control. \
         {advice}"
    )
}

/// The file holds another version than the document, which is dropped: a save
/// finds nothing to write over the file.
#[test]
fn a_file_that_cannot_be_read_back_drops_the_document_and_says_why() {
    let whys = [
        ("could not be read: gone", true, ADVICE_UNREADABLE),
        ("could not be parsed: bad", false, ADVICE_MALFORMED),
    ];
    for (why, unreadable, advice) in whys {
        on_each_kind(|case, mut open, at| {
            let landed = open.land(Err(not_reloaded(why, unreadable)), restore());

            assert_eq!(landed, (false, false), "{at}");
            assert_eq!((case.shown)(&open.app, &open.path), None, "{at}");
            assert!(!open.is_dirty(), "{at}");
            assert_eq!(open.tab().is_some(), case.keeps_tab, "{at}");
            assert_eq!(open.commits(), Vec::<String>::new(), "{at}");
            assert_eq!(open.said(), Some(card(&open.path, why, advice)), "{at}");
        });
    }
}

/// Nothing was restored: the document and its edits stay.
#[test]
fn a_restore_that_wrote_nothing_keeps_the_document() {
    on_each_kind(|case, mut open, at| {
        let failure = RestoreFailure::NotRestored("the version is gone".into());
        let landed = open.land(Err(failure), restore());

        assert_eq!(landed, (false, false), "{at}");
        assert_eq!((case.shown)(&open.app, &open.path), Some(OLD), "{at}");
        assert!(open.is_dirty(), "{at}");
        assert!(open.tab().is_some(), "{at}");
        assert_eq!(open.said().as_deref(), Some("the version is gone"), "{at}");
    });
}

/// A page of a board is not what a restore reads back: the failure is said,
/// and the board is not dropped through it.
#[test]
fn a_failure_landed_in_a_page_drops_nothing() {
    let mut open = Open::new(&BOARD, true);
    let path = open.path.clone();
    push_tab(&mut open.app, &path, TabKind::LayerStack);
    let page = open.app.document_state.active_tab;
    let why = "could not be parsed: bad";
    let landed = open.land_in(page, Err(not_reloaded(why, false)), restore());

    assert_eq!(landed, (false, false));
    assert_eq!((BOARD.shown)(&open.app, &path), Some(OLD));
    assert!(!open.is_dirty());
    assert_eq!(open.said(), Some(card(&path, why, ADVICE_MALFORMED)));
}

/// #2234: a sketch drawn on the old board must not be applied to what the
/// file holds, so sketch mode ends, whether or not the file could be read.
#[test]
fn a_board_read_back_ends_its_sketch_mode() {
    let bad = || Err(not_reloaded("could not be parsed: bad", false));
    let read = || Ok((BOARD.read)());
    let reads: [(ReadSource, Result<_, _>); 3] =
        [(restore(), read()), (reload(), read()), (restore(), bad())];
    for (source, outcome) in reads {
        let at = format!("{source:?}, read: {}", outcome.is_ok());
        let mut open = Open::new(&BOARD, true);
        let toggled = Message::Pcb(PcbMsg::Sketch(BoardSketchMsg::ModeToggled));
        let _entered = open.app.update(toggled);
        assert!(open.app.interaction_state.board_sketch.is_some(), "{at}");
        open.land(outcome, source);
        assert!(open.app.interaction_state.board_sketch.is_none(), "{at}");
    }
}

/// #897: a zone hole the renderer cannot cut out is said when a board is
/// read back, as when it opens.
#[test]
fn a_board_read_back_with_an_unusable_zone_hole_lists_the_report() {
    let mut open = Open::new(&BOARD, true);
    let mut read = board(NEW);
    let zone = serde_json::json!({
        "uuid": uuid::Uuid::now_v7(), "net": 1, "net_name": "GND", "layer": "TopCopper",
        "outline": [{"x": 0.0, "y": 0.0}, {"x": 9.0, "y": 0.0}, {"x": 9.0, "y": 9.0}],
        "holes": [[{"x": 1.0, "y": 1.0}, {"x": 2.0, "y": 1.0}]]
    });
    read.zones = vec![serde_json::from_value(zone).expect("a zone")];
    let report = format!("{}: zone GND on TopCopper", open.path.display());
    // The board is installed with the app, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    open.land(Ok(RestoreJobDocument::Pcb(Box::new(read))), restore());
    assert_eq!(caught.count(&report), 1);
}

/// #4227: a board read again from disk with its outline past the board
/// coordinate limit is installed as it is, and Messages names the outline
/// once per read, as when it opens.
#[test]
fn a_board_read_back_with_an_item_past_the_coordinate_limit_names_it() {
    let mut open = Open::new(&BOARD, true);
    let corner = |x: f64, y: f64| signex_types::pcb::Point { x, y };
    let mut read = board(NEW);
    read.outline = vec![corner(0.0, 0.0), corner(1500.0, 0.0), corner(1500.0, 9.0)];
    let report = "in_board.snxpcb: 1 item lies outside the board coordinate limit of 1000 mm \
                  from the board file's zero point: the board outline. The board opens as it is";
    let before = crate::diagnostics::logged_count(report);
    for round in 1..=2 {
        let document = RestoreJobDocument::Pcb(Box::new(read.clone()));
        let (installed, _) = open.land(Ok(document), reload());
        assert!(installed, "read {round}");
        assert_eq!(
            crate::diagnostics::logged_count(report),
            before + round,
            "read {round}"
        );
    }
    let shown = open
        .app
        .document_state
        .pcb_board(&open.path)
        .expect("the board");
    assert_eq!(shown.outline, read.outline, "kept as the file holds it");
}

/// #4486, #4536 review: a board read again from disk whose via has a side
/// with its own mask expansion and no tenting cell says so in Messages,
/// whole, once per read, as when it opens.
#[test]
fn a_board_read_back_with_a_via_covered_without_tenting_names_it() {
    use crate::app::load_gateway::via_tenting_note_tests as note;
    let _ = crate::diagnostics::logged_count("");
    let mut open = Open::new(&BOARD, true);
    let mut read = board(NEW);
    let two_layers = note::board(vec![note::via(1, note::own_top_expansion())]);
    read.layers = two_layers.layers;
    read.vias = two_layers.vias;
    for round in 1..=2 {
        let document = RestoreJobDocument::Pcb(Box::new(read.clone()));
        let (installed, _) = open.land(Ok(document), reload());
        assert!(installed, "read {round}");
        let notes = note::notes_about(&open.path);
        assert_eq!(notes.len(), round, "read {round}: {notes:?}");
        assert!(notes[0].contains("1 via has"), "{}", notes[0]);
        assert!(
            notes[0].ends_with("Either way this note stops."),
            "{}",
            notes[0]
        );
    }
}

/// The editor made for the file read back follows the app's snap switch.
#[test]
fn a_footprint_read_back_keeps_snapping_switched_off() {
    let mut open = Open::new(&FOOTPRINT, true);
    open.app.ui_state.snap_enabled = false;
    open.land(Ok((FOOTPRINT.read)()), restore());
    let editor = &open.app.document_state.footprint_editors[&open.path];
    assert!(editor.gui.state.global_snap_disabled);
}

/// A library is read again by its tab, through its adapter; with none open
/// at the path there is nothing to do.
#[test]
fn a_restored_library_is_left_to_its_tab() {
    let mut open = Open::new(&SHEET, true);
    let library = open.path.with_file_name("parts.snxlib");
    push_tab(
        &mut open.app,
        &library,
        TabKind::LibraryBrowser(library.clone()),
    );
    let tab = open.app.document_state.active_tab;
    let landed = open.land_in(tab, Ok(RestoreJobDocument::Library), restore());

    assert_eq!(landed, (true, false));
    assert_eq!(open.commits(), Vec::<String>::new());
    assert_eq!(open.said(), None);
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn every_read_lands_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 10] = [
        a_restore_puts_the_file_in_the_place_of_the_document_and_commits_it,
        a_reload_puts_the_file_in_the_place_of_the_document_and_commits_nothing,
        a_repaired_document_stays_unsaved,
        a_file_that_cannot_be_read_back_drops_the_document_and_says_why,
        a_restore_that_wrote_nothing_keeps_the_document,
        a_failure_landed_in_a_page_drops_nothing,
        a_board_read_back_ends_its_sketch_mode,
        a_board_read_back_with_an_unusable_zone_hole_lists_the_report,
        a_footprint_read_back_keeps_snapping_switched_off,
        a_restored_library_is_left_to_its_tab,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
