//! Overwrite of the File Changed on Disk card, for every kind of document
//! and for a file no kind claims: the file is written as its own kind and
//! becomes what the next save compares with; a refused or unanswered write
//! leaves the record as it was, the document unsaved, and is said.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use iced::Task;
use signex_types::project::write_project;

use super::restore_commit_tests::{footprint_text, symbol_text};
use super::save_async_tests::empty_board;
use super::save_port_tests::{Scene, ctrl_s, edit, open_sheet, scene, with_tab};
use crate::app::handlers::menu::export::settle;
use crate::app::state::document_kinds::in_reverse_order;
use crate::app::state::{ErrorNotice, NoticeAction};
use crate::app::{
    FootprintDocument, Message, OverlayMsg, Signex, SymbolDocument, TabInfo, TabKind,
};
use crate::persist::{ContentHash, DiskDrift};
use crate::test_scope::OwnLines;

const DCDC: &str =
    include_str!("../../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");
const NOTEBOOK: &str = "+++\nformat = \"snxnbk/1\"\n+++\n= Power stage\nText\n";
const THEIRS: &[u8] = b"theirs";

/// One kind of document, opened unsaved in the scene's project.
struct Case {
    name: &'static str,
    /// Open it over a file that holds what it was loaded as.
    open: fn(&mut Scene) -> PathBuf,
    /// Begin its ordinary save.
    save: fn(&mut Signex, &Path) -> Task<Message>,
    /// The card's sentence when its save cannot begin.
    refused: &'static str,
}

const SHEET: Case = Case {
    name: "snxsch",
    open: |s| sheet(s, "ow_sheet.snxsch"),
    save: |app, _| ctrl_s(app),
    refused: "Failed to save active document",
};
const LOUD_SHEET: Case = Case {
    open: |s| sheet(s, "OW_SHEET_2.SNXSCH"),
    ..SHEET
};
/// Claimed by no kind, and saved as the sheet it was opened as.
const UNCLAIMED_SHEET: Case = Case {
    open: |s| sheet(s, "ow_sheet_3.txt"),
    ..SHEET
};
const BOARD: Case = Case {
    name: "snxpcb",
    open: |s| board(s, "ow_board.snxpcb"),
    save: |app, _| ctrl_s(app),
    refused: "Failed to save active document",
};
const LOUD_BOARD: Case = Case {
    open: |s| board(s, "OW_BOARD_2.SNXPCB"),
    ..BOARD
};
const PROJECT: Case = Case {
    name: "snxprj",
    open: project,
    save: |app, path| {
        let person = app.window_subject();
        let begun = app.begin_project_save_at(path, person);
        begun.expect("the project save begins")
    },
    refused: "Failed to save active document",
};
const DIAGRAM: Case = Case {
    name: "snxblk",
    open: diagram,
    save: |app, path| {
        let begun = app.begin_block_diagram_save(path);
        begun.expect("the diagram save begins")
    },
    refused: "Save failed",
};
const JOB: Case = Case {
    name: "snxout",
    open: job,
    save: save_job,
    refused: "Save failed",
};
const NOTEBOOK_PAGE: Case = Case {
    name: "snxnbk",
    open: notebook,
    save: save_notebook,
    refused: "Failed to save the Design Notebook",
};

/// The kinds whose file the store writes and whose save has a baseline.
const STORED: [Case; 8] = [
    SHEET,
    LOUD_SHEET,
    UNCLAIMED_SHEET,
    BOARD,
    LOUD_BOARD,
    PROJECT,
    DIAGRAM,
    JOB,
];

fn sheet(s: &mut Scene, name: &str) -> PathBuf {
    let path = s.dir.path().join(name);
    open_sheet(&mut s.app, &path);
    with_tab(&mut s.app, &path);
    edit(&mut s.app, &path, 1);
    path
}

fn board(s: &mut Scene, name: &str) -> PathBuf {
    let path = s.dir.path().join(name);
    let loaded = signex_types::format::SnxPcb::new(empty_board()).write_string();
    let loaded = loaded.expect("encode");
    std::fs::write(&path, &loaded).expect("the board file");
    s.app
        .open_pcb_tab(path.clone(), "board".into(), empty_board());
    let hash = ContentHash::of(loaded.as_bytes());
    s.app.record_disk_baseline(&path, hash);
    s.app.document_state.mark_document_dirty(&path);
    path
}

fn project(s: &mut Scene) -> PathBuf {
    let path = s.app.document_state.projects[0].path.clone();
    write_project(&path, &s.app.document_state.projects[0].data).expect("the project file");
    let loaded = std::fs::read(&path).expect("the project file");
    s.app.record_disk_baseline(&path, ContentHash::of(&loaded));
    s.app.document_state.projects[0].data.description = Some("mine".into());
    s.app.document_state.mark_document_dirty(&path);
    path
}

fn diagram(s: &mut Scene) -> PathBuf {
    let path = s.dir.path().join("ow_diagram.snxblk");
    std::fs::write(&path, DCDC).expect("the diagram");
    let open = s.app.open_block_diagram_file(path.clone());
    settle(&mut s.app, open);
    s.app.document_state.mark_document_dirty(&path);
    path
}

fn job(s: &mut Scene) -> PathBuf {
    let path = s.dir.path().join("ow_job.snxout");
    let draft = s.app.new_output_job_draft(path.clone(), None);
    settle(&mut s.app, draft);
    let first = save_job(&mut s.app, &path);
    settle(&mut s.app, first);
    s.app.document_state.mark_document_dirty(&path);
    path
}

fn save_job(app: &mut Signex, path: &Path) -> Task<Message> {
    let person = app.window_subject();
    let begun = app.begin_output_job_save(path, person, None);
    begun.expect("the job save begins")
}

fn notebook(s: &mut Scene) -> PathBuf {
    let folder = s.dir.path().join("notebook");
    std::fs::create_dir(&folder).expect("its folder");
    let path = folder.join("design.snxnbk");
    std::fs::write(&path, NOTEBOOK).expect("the notebook");
    let project = Some(s.project);
    let open = crate::app::NotebookMsg::OpenRequested { project };
    let open = s.app.update(Message::from(open));
    settle(&mut s.app, open);
    path
}

/// An unsaved document in `s` of the kind whose files end in `extension`.
pub(super) fn open_unsaved(s: &mut Scene, extension: &str) -> PathBuf {
    match extension {
        "snxsch" => sheet(s, "held.snxsch"),
        "snxpcb" => board(s, "held.snxpcb"),
        "snxprj" => project(s),
        "snxblk" => diagram(s),
        "snxout" => job(s),
        "snxnbk" => notebook(s),
        "snxsym" => draft(s, "held.snxsym", &symbol_text("part")),
        "snxfpt" => draft(s, "held.snxfpt", &footprint_text("part")),
        other => panic!("no kind here has {other} files"),
    }
}

fn save_notebook(app: &mut Signex, path: &Path) -> Task<Message> {
    let person = app.window_subject();
    let begun = app.begin_notebook_save_at(path, person);
    begun.expect("the notebook save begins")
}

fn raise_card(app: &mut Signex, path: &Path) {
    let card = ErrorNotice::disk_changed(path.to_path_buf(), DiskDrift::Changed);
    app.document_view.error_notice = Some(card);
}

/// `case` with its save refused because the file holds `THEIRS`, its card up.
/// The card is raised here: a diagram's own save says it without the choices.
fn conflicted(case: &Case) -> (Scene, PathBuf) {
    let mut s = scene();
    let path = (case.open)(&mut s);
    std::fs::write(&path, THEIRS).expect("an outside change");
    let save = (case.save)(&mut s.app, &path);
    settle(&mut s.app, save);
    assert_eq!(read(&path), THEIRS, "{}: the save is refused", case.name);
    raise_card(&mut s.app, &path);
    (s, path)
}

fn overwrite(app: &mut Signex) {
    let task = app.update(Message::Overlay(OverlayMsg::DiskConflictOverwriteChosen));
    settle(app, task);
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).expect("the file")
}

fn baseline(app: &Signex, path: &Path) -> Option<ContentHash> {
    app.document_state.document_saves.baseline(path)
}

fn is_dirty(app: &Signex, path: &Path) -> bool {
    app.document_state.is_document_dirty(path)
}

/// What the card in view says, in one line; "" when none is up.
pub(super) fn said(app: &Signex) -> String {
    let card = app.document_view.error_notice.as_ref();
    card.map_or_else(String::new, ErrorNotice::detail_line_en_us)
}

fn asks_again(app: &Signex) -> bool {
    let card = app.document_view.error_notice.as_ref();
    card.is_some_and(|card| matches!(card.action, Some(NoticeAction::DiskChanged { .. })))
}

/// Overwrite writes the document as the kind of file it is, and the next
/// save compares with what it wrote.
#[test]
fn overwrite_writes_each_kind_as_its_own_file() {
    for case in STORED {
        let (mut s, path) = conflicted(&case);
        overwrite(&mut s.app);

        let name = path.display();
        let written = read(&path);
        let token = format!("{}/", case.name);
        let text = String::from_utf8_lossy(&written);
        assert!(text.contains(&token), "{name}: {text}");
        let recorded = baseline(&s.app, &path);
        assert_eq!(recorded, Some(ContentHash::of(&written)), "{name}");
        assert!(!is_dirty(&s.app, &path), "{name}: saved");
        assert_eq!(said(&s.app), "", "{name}: no card");
    }
}

/// While the project's folder is renamed no Overwrite begins: nothing is
/// written, the record and the edits stay, and the card says why.
#[test]
fn a_refused_overwrite_leaves_the_file_and_says_why() {
    for case in STORED.into_iter().chain([NOTEBOOK_PAGE]) {
        let (mut s, path) = conflicted(&case);
        let renames = &mut s.app.document_state.project_folder_renames;
        renames.insert(s.project);
        let (recorded, dirty) = (baseline(&s.app, &path), is_dirty(&s.app, &path));
        let writes = s.writes();
        overwrite(&mut s.app);

        let name = path.display();
        assert_eq!(s.writes(), writes, "{name}: the store is not asked");
        assert_eq!(read(&path), THEIRS, "{name}");
        assert_eq!(baseline(&s.app, &path), recorded, "{name}");
        assert_eq!(is_dirty(&s.app, &path), dirty, "{name}");
        let said = said(&s.app);
        assert!(said.starts_with(case.refused), "{name}: {said}");
        assert!(said.contains("is being renamed"), "{name}: {said}");
    }
}

/// The store never answers the Overwrite: whether the file was replaced is
/// not known, so the record and the edits stay, and a card says it.
#[test]
fn an_overwrite_whose_answer_is_lost_keeps_the_record_and_the_edits() {
    for case in STORED {
        for lands in [false, true] {
            let (mut s, path) = conflicted(&case);
            let recorded = baseline(&s.app, &path);
            let drops = if lands {
                &s.watch.lands_then_drops
            } else {
                &s.watch.drops
            };
            drops.store(1, Ordering::SeqCst);
            overwrite(&mut s.app);

            let name = format!("{}, lands: {lands}", path.display());
            assert_eq!(read(&path) != THEIRS, lands, "{name}");
            assert_eq!(baseline(&s.app, &path), recorded, "{name}");
            assert!(is_dirty(&s.app, &path), "{name}: still unsaved");
            assert!(!said(&s.app).is_empty(), "{name}: it is said");
            assert!(!asks_again(&s.app), "{name}: nothing to choose");
        }
    }
}

/// A file nothing holds is not written. A project file and a board are told
/// apart by the extension; every other file, claimed or not, is taken for a
/// sheet.
#[test]
fn overwrite_of_a_file_nothing_holds_is_refused_by_its_extension() {
    let sheet = "no open schematic at";
    for (name, why) in [
        ("gone.snxsch", sheet),
        ("gone.snxpcb", "no open PCB at"),
        ("GONE_2.SNXPCB", "no open PCB at"),
        ("gone.snxprj", "no loaded project at"),
        ("GONE_2.SNXPRJ", "no loaded project at"),
        ("gone.snxblk", sheet),
        ("gone.snxsym", sheet),
        ("gone.snxfpt", sheet),
        ("gone.snxout", sheet),
        ("gone.snxnbk", sheet),
        ("gone.txt", sheet),
        ("gone", sheet),
    ] {
        let mut s = scene();
        let path = s.dir.path().join(name);
        std::fs::write(&path, THEIRS).expect("a file");
        raise_card(&mut s.app, &path);
        overwrite(&mut s.app);

        assert_eq!(s.writes(), 0, "{name}");
        assert_eq!(read(&path), THEIRS, "{name}");
        assert_eq!(baseline(&s.app, &path), None, "{name}");
        let said = said(&s.app);
        let sentence = "Failed to save active document";
        assert!(said.starts_with(sentence), "{name}: {said}");
        assert!(said.contains(why), "{name}: {said}");
    }
}

/// Messages names the choice once: the notebook and the job in their own
/// words, every other file in the general line.
#[test]
fn messages_says_once_that_the_file_is_overwritten() {
    for case in STORED.into_iter().chain([NOTEBOOK_PAGE]) {
        let (mut s, path) = conflicted(&case);
        let file = path.file_name().expect("a name").to_string_lossy();
        let general = format!("[save] Overwriting {file} as the user chose");
        let own = match case.name {
            "snxnbk" => format!("[notebook] Overwriting {file} as the user chose"),
            "snxout" => format!("Export Job {file}: overwriting the file as the user chose"),
            _ => general.clone(),
        };
        // Each overwrite is said by a handler that holds the app, on this
        // thread.
        let caught = OwnLines::begin();
        overwrite(&mut s.app);

        assert!(caught.count(&own) > 0, "{file}: said");
        if own != general {
            assert_eq!(caught.count(&general), 0, "{file}: said once");
        }
    }
}

/// A symbol or footprint in its editor, unsaved over a version of its file
/// another program changed too, its card up.
fn draft(s: &mut Scene, name: &str, text: &str) -> PathBuf {
    let path = s.dir.path().join(name);
    std::fs::write(&path, text).expect("the library file");
    let kind = if name.ends_with(".snxsym") {
        let file = signex_library::SymbolFile::from_toml_str(text).expect("a symbol");
        let mut editor = SymbolDocument::new(path.clone(), file.clone());
        editor.draft.file.symbols[0].description = "mine".into();
        editor.mark_dirty();
        let docs = &mut s.app.document_state;
        docs.symbol_editors.insert(path.clone(), editor);
        let mut theirs = file;
        theirs.symbols[0].description = "theirs".into();
        std::fs::write(&path, theirs.to_toml_string().expect("encode")).expect("theirs");
        TabKind::SymbolEditor(path.clone())
    } else {
        let file = signex_library::FootprintFile::from_toml_str(text).expect("a footprint");
        let mut editor = FootprintDocument::new(path.clone(), file.clone());
        editor.draft.file.footprints[0].description = "mine".into();
        editor.mark_dirty();
        let docs = &mut s.app.document_state;
        docs.footprint_editors.insert(path.clone(), editor);
        let mut theirs = file;
        theirs.footprints[0].description = "theirs".into();
        std::fs::write(&path, theirs.to_toml_string().expect("encode")).expect("theirs");
        TabKind::FootprintEditor(path.clone())
    };
    s.app.document_state.tabs.push(TabInfo {
        title: "part".into(),
        path: path.clone(),
        project_id: None,
        kind,
    });
    s.app.document_state.active_tab = s.app.document_state.tabs.len() - 1;
    s.app.document_state.mark_document_dirty(&path);
    let save = ctrl_s(&mut s.app);
    settle(&mut s.app, save);
    assert!(asks_again(&s.app), "{name}: the card is up");
    path
}

fn drafts() -> [(&'static str, String); 2] {
    [
        ("ow_part.snxsym", symbol_text("part")),
        ("ow_part.snxfpt", footprint_text("part")),
    ]
}

/// A library draft is merged into its file by its own save, not through the
/// document store, and leaves no baseline.
#[test]
fn overwrite_of_a_library_draft_merges_and_records_no_baseline() {
    for (name, text) in drafts() {
        let mut s = scene();
        let path = draft(&mut s, name, &text);
        overwrite(&mut s.app);

        let written = String::from_utf8(read(&path)).expect("text");
        assert!(written.contains("\"mine\""), "{name}: {written}");
        assert_eq!(s.writes(), 0, "{name}: not through the store");
        assert_eq!(baseline(&s.app, &path), None, "{name}");
        assert!(!is_dirty(&s.app, &path), "{name}: saved");
        assert_eq!(said(&s.app), "", "{name}: no card");
    }
}

#[test]
fn a_refused_overwrite_of_a_library_draft_leaves_the_file_and_says_why() {
    for (name, text) in drafts() {
        let mut s = scene();
        let path = draft(&mut s, name, &text);
        let theirs = read(&path);
        let renames = &mut s.app.document_state.project_folder_renames;
        renames.insert(s.project);
        overwrite(&mut s.app);

        assert_eq!(read(&path), theirs, "{name}");
        assert_eq!(baseline(&s.app, &path), None, "{name}");
        assert!(is_dirty(&s.app, &path), "{name}: still unsaved");
        let said = said(&s.app);
        assert!(said.starts_with("Save failed"), "{name}: {said}");
        assert!(said.contains("is being renamed"), "{name}: {said}");
    }
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn overwrite_answers_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 7] = [
        overwrite_writes_each_kind_as_its_own_file,
        a_refused_overwrite_leaves_the_file_and_says_why,
        an_overwrite_whose_answer_is_lost_keeps_the_record_and_the_edits,
        overwrite_of_a_file_nothing_holds_is_refused_by_its_extension,
        messages_says_once_that_the_file_is_overwritten,
        overwrite_of_a_library_draft_merges_and_records_no_baseline,
        a_refused_overwrite_of_a_library_draft_leaves_the_file_and_says_why,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
