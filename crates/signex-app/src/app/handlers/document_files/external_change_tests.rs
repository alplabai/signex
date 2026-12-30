//! Reload from disk on the drifted-file card (#1826), end to end through
//! `update`: what the reloaded engine holds, which engines it leaves alone,
//! and the refusal when the sheet was edited while the file was read.

use std::path::{Path, PathBuf};

use signex_types::schematic::{Point, SchematicSheet, Wire};

use super::restore_commit_tests::collect_messages;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{FileMsg, Message, OverlayMsg, Signex};
use crate::persist::{ContentHash, DiskDrift};

/// The wire only the file on disk holds.
const ON_DISK: u128 = 0xD15C;
/// The wire only the open sheet holds.
const IN_MEMORY: u128 = 0x3E3;

fn wire(id: u128, y: f64) -> Wire {
    Wire {
        uuid: uuid::Uuid::from_u128(id),
        start: Point::new(10.16, y),
        end: Point::new(30.48, y),
        stroke_width: 0.0,
        color: None,
        locked: false,
        unknown_columns: Default::default(),
    }
}

fn sheet_with(id: u128) -> SchematicSheet {
    SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".into(),
        wires: vec![wire(id, 10.16)],
        ..Default::default()
    }
}

/// Writes the on-disk revision of `path` and returns its bytes.
fn write_disk_revision(path: &Path) -> String {
    let text = signex_types::format::SnxSchematic::new(sheet_with(ON_DISK))
        .write_string()
        .expect("encode");
    std::fs::write(path, &text).expect("write");
    text
}

fn wire_ids(app: &Signex, path: &Path) -> Vec<uuid::Uuid> {
    app.document_state.engines[path]
        .document()
        .wires
        .iter()
        .map(|w| w.uuid)
        .collect()
}

/// A save of `path` found the file changed: the card is up and the sheet
/// modified. The sheet was read from disk once, so it has a baseline.
fn save_found_drift(app: &mut Signex, path: &Path) {
    app.record_disk_baseline(path, ContentHash::of(b"as opened"));
    app.document_state.mark_document_dirty(path);
    app.handle_save_found_disk_drift(path.to_path_buf(), DiskDrift::Changed);
    assert!(app.document_view.error_notice.is_some(), "the card is up");
}

/// Click Reload and run the read; the completion is returned unapplied.
/// `update`'s other follow-ups (the project fs probe) are dropped.
fn click_reload(app: &mut Signex) -> Vec<Message> {
    let task = app.update(Message::Overlay(OverlayMsg::DiskConflictReloadChosen));
    let finished: Vec<Message> = collect_messages(task)
        .into_iter()
        .filter(|m| matches!(m, Message::File(FileMsg::DiskReloadFinished { .. })))
        .collect();
    assert_eq!(finished.len(), 1, "Reload started one read");
    finished
}

/// The reload let go of the file: the next disk poll stats it again.
fn assert_disk_poll_resumes(app: &mut Signex) {
    let polled = collect_messages(app.start_document_disk_poll());
    assert_eq!(polled.len(), 1, "one poll ran: {polled:?}");
    assert!(matches!(
        polled[0],
        Message::File(FileMsg::DocumentDiskPolled { .. })
    ));
}

fn deliver(app: &mut Signex, messages: Vec<Message>) {
    for message in messages {
        assert!(
            matches!(message, Message::File(FileMsg::DiskReloadFinished { .. })),
            "expected the reload completion, got {message:?}"
        );
        let _ = app.update(message);
    }
}

fn open(app: &mut Signex, path: &Path, id: u128) {
    let title = path
        .file_stem()
        .expect("stem")
        .to_string_lossy()
        .into_owned();
    app.open_schematic_tab(path.to_path_buf(), title, sheet_with(id));
}

#[test]
fn reloading_the_active_sheet_installs_the_file_and_leaves_it_saved() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let path: PathBuf = dir.path().join("reload_active.snxsch");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    open(&mut app, &path, IN_MEMORY);
    let text = write_disk_revision(&path);
    save_found_drift(&mut app, &path);

    let messages = click_reload(&mut app);
    deliver(&mut app, messages);

    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(path.as_path())
    );
    assert_eq!(wire_ids(&app, &path), vec![uuid::Uuid::from_u128(ON_DISK)]);
    assert!(!app.document_state.is_document_dirty(&path), "matches disk");
    assert_eq!(app.document_state.document_saves.failure(&path), None);
    assert_eq!(
        app.document_state.document_saves.baseline(&path),
        Some(ContentHash::of(text.as_bytes())),
        "the next save compares with the file just read"
    );
    assert!(app.document_view.error_notice.is_none(), "the card is gone");
    let told = "[reload] Reloaded reload_active.snxsch from disk";
    assert_eq!(crate::diagnostics::logged_count(told), 1);
    assert_disk_poll_resumes(&mut app);
}

#[test]
fn reloading_a_background_sheet_replaces_only_its_engine() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("reload_background.snxsch");
    let other = dir.path().join("reload_foreground.snxsch");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    open(&mut app, &path, IN_MEMORY);
    write_disk_revision(&path);
    save_found_drift(&mut app, &path);
    // The user moves to another sheet before choosing Reload.
    open(&mut app, &other, IN_MEMORY);
    let active_tab = app.document_state.active_tab;
    let foreground_uuid = app.document_state.engines[&other].document().uuid;
    let foreground_revision = app.document_state.engines[&other].revision();

    let messages = click_reload(&mut app);
    deliver(&mut app, messages);

    assert_eq!(wire_ids(&app, &path), vec![uuid::Uuid::from_u128(ON_DISK)]);
    assert!(!app.document_state.is_document_dirty(&path));
    assert_eq!(app.document_state.active_tab, active_tab, "focus stays");
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(other.as_path())
    );
    let engine = &app.document_state.engines[&other];
    assert_eq!(engine.document().uuid, foreground_uuid, "the same engine");
    assert_eq!(engine.revision(), foreground_revision, "and unedited");
    assert_eq!(
        wire_ids(&app, &other),
        vec![uuid::Uuid::from_u128(IN_MEMORY)]
    );
}

/// The bytes on disk are gone when the read runs: the sheet keeps its
/// engine, its edits and the failed save.
#[test]
fn a_reload_that_cannot_read_the_file_keeps_the_sheet_and_its_edits() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("reload_unreadable.snxsch");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    open(&mut app, &path, IN_MEMORY);
    save_found_drift(&mut app, &path);
    let revision = app.document_state.engines[&path].revision();

    let messages = click_reload(&mut app);
    deliver(&mut app, messages);

    assert_eq!(app.document_state.engines[&path].revision(), revision);
    assert!(app.document_state.is_document_dirty(&path));
    assert!(app.document_state.document_saves.failure(&path).is_some());
    let why = std::fs::read_to_string(&path).expect_err("the file is missing");
    let told = format!(
        "[reload] reload_unreadable.snxsch could not be read: {why}; the document keeps its edits"
    );
    assert_eq!(crate::diagnostics::logged_count(&told), 1);
}

/// The file holds something that is not a schematic any more.
#[test]
fn a_reload_that_cannot_parse_the_file_says_so_and_keeps_the_edits() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("reload_unparsed.snxsch");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    open(&mut app, &path, IN_MEMORY);
    std::fs::write(&path, "not a schematic").expect("write");
    save_found_drift(&mut app, &path);

    let messages = click_reload(&mut app);
    deliver(&mut app, messages);

    // Only the start: Messages cuts a line, and the parser's words are long.
    let told = "[reload] reload_unparsed.snxsch could not be parsed: ";
    assert_eq!(crate::diagnostics::logged_count(told), 1);
    assert_eq!(
        wire_ids(&app, &path),
        vec![uuid::Uuid::from_u128(IN_MEMORY)]
    );
    assert!(app.document_state.is_document_dirty(&path));
    assert!(app.document_state.document_saves.failure(&path).is_some());
}

/// The person closes the tab while Reload reads the file: nothing is
/// reloaded, and the unsaved edits stay parked as after any other close.
#[test]
fn a_reload_whose_tab_closed_meanwhile_says_so_and_keeps_the_parked_edits() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("reload_tab_closed.snxsch");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    open(&mut app, &path, IN_MEMORY);
    write_disk_revision(&path);
    save_found_drift(&mut app, &path);

    let messages = click_reload(&mut app);
    let close = crate::app::TabContextAction::Close(app.document_state.active_tab);
    let closed = app.update(Message::ContextMenu(crate::app::ContextMenuMsg::TabAction(
        close,
    )));
    crate::app::path_ops::settle_task(&mut app, closed);
    assert!(app.document_state.tabs.is_empty(), "the tab closed");
    deliver(&mut app, messages);

    let told = "[reload] reload_tab_closed.snxsch is no longer open; nothing was reloaded";
    assert_eq!(crate::diagnostics::logged_count(told), 1);
    assert!(app.document_state.tabs.is_empty(), "no tab comes back");
    assert_eq!(
        wire_ids(&app, &path),
        vec![uuid::Uuid::from_u128(IN_MEMORY)]
    );
    assert!(app.document_state.is_document_dirty(&path));
}

/// An edit of a sheet behind another tab counts as one in view does.
#[test]
fn an_edit_of_a_background_sheet_during_the_read_survives() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("reload_background_edited.snxsch");
    let other = dir.path().join("reload_in_view.snxsch");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    open(&mut app, &path, IN_MEMORY);
    write_disk_revision(&path);
    save_found_drift(&mut app, &path);
    open(&mut app, &other, IN_MEMORY);

    let messages = click_reload(&mut app);
    let edit = wire(0xED18, 20.32);
    let engine = app.document_state.engines.get_mut(&path).expect("open");
    engine
        .execute(signex_engine::Command::PlaceWireSegment { wire: edit.clone() })
        .expect("the edit");
    deliver(&mut app, messages);

    assert_eq!(
        wire_ids(&app, &path),
        vec![uuid::Uuid::from_u128(IN_MEMORY), edit.uuid]
    );
    assert!(app.document_state.is_document_dirty(&path));
}

/// The same for a board: what was edited while its file was read stays, unsaved,
/// and the card comes back.
#[test]
fn an_edit_of_a_board_during_the_read_survives() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("reload_edited_board.snxpcb");
    let text = "format = \"snxpcb/1\"\npcb_id = \"00000000-0000-0000-0000-000000000009\"\n";
    std::fs::write(&path, text).expect("write");
    let board = signex_types::format::SnxPcb::parse(text)
        .expect("parses")
        .board;
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.open_pcb_tab(path.clone(), "board".into(), board.clone());
    app.record_disk_baseline(&path, ContentHash::of(b"as opened"));

    let read = collect_messages(app.start_disk_reload(path.clone()));
    let mut edited = board;
    edited.thickness = 2.4;
    let index = app.document_state.active_tab;
    app.document_state.set_unsaved_pcb_board(index, edited);
    app.document_state.mark_document_dirty(&path);
    deliver(&mut app, read);

    let kept = app.document_state.pcb_board(&path).expect("open");
    assert!((kept.thickness - 2.4).abs() < 1e-9, "the edit is kept");
    assert!(app.document_state.is_document_dirty(&path));
    assert!(app.document_view.error_notice.is_some(), "asked again");
    assert_disk_poll_resumes(&mut app);
}

/// A History restore that starts while a poll reads writes the file itself:
/// that is no outside change, during the read or after it.
#[test]
fn a_poll_result_for_a_sheet_being_restored_raises_no_card() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("poll_restoring.snxsch");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    open(&mut app, &path, IN_MEMORY);
    app.record_disk_baseline(&path, ContentHash::of(b"as opened"));
    write_disk_revision(&path);

    let polled = collect_messages(app.start_document_disk_poll());
    assert_eq!(polled.len(), 1, "the poll read the file");
    let restores = &mut app.document_state.pending_restores;
    let generation = restores.begin(path.clone()).expect("no restore runs");
    for message in polled {
        let _ = app.update(message);
    }
    assert!(app.document_view.error_notice.is_none(), "dropped");
    assert!(
        collect_messages(app.start_document_disk_poll()).is_empty(),
        "the file is left alone while the restore runs"
    );

    let restores = &mut app.document_state.pending_restores;
    assert!(restores.finish(&path, generation));
    for message in collect_messages(app.start_document_disk_poll()) {
        let _ = app.update(message);
    }
    assert!(
        app.document_view.error_notice.is_some(),
        "a file that still differs is told once the restore ended"
    );
}

/// Two sheets changed outside before one poll: one card at a time, and the
/// second is told after the first is dismissed.
#[test]
fn two_sheets_changed_before_one_poll_are_both_told() {
    let dir = tempfile::tempdir().expect("tempdir");
    let paths = ["poll_first.snxsch", "poll_second.snxsch"].map(|name| dir.path().join(name));
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    for path in &paths {
        open(&mut app, path, IN_MEMORY);
        app.record_disk_baseline(path, ContentHash::of(b"as opened"));
        write_disk_revision(path);
    }

    let mut told = Vec::new();
    for _ in &paths {
        for message in collect_messages(app.start_document_disk_poll()) {
            let _ = app.update(message);
        }
        let card = app.document_view.error_notice.take().expect("a card");
        let Some(crate::app::state::NoticeAction::DiskChanged { path, .. }) = card.action else {
            panic!("the card asks about a file");
        };
        told.push(path);
    }

    assert_eq!(told, paths);
}

/// A failed restore dropped the sheet and left its tab: a Reload fills it.
#[test]
fn a_reload_brings_back_a_sheet_that_a_failed_restore_dropped() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("reload_dropped.snxsch");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    open(&mut app, &path, IN_MEMORY);
    let failure = crate::app::restore_job::RestoreFailure::NotReloaded {
        why: "could not be read".into(),
        unreadable: true,
    };
    let _ = app.apply_reloaded(app.document_state.active_tab, Err(failure), None);
    assert!(!app.document_state.engines.contains_key(&path), "dropped");
    write_disk_revision(&path);

    let read = collect_messages(app.start_disk_reload(path.clone()));
    deliver(&mut app, read);

    assert_eq!(wire_ids(&app, &path), vec![uuid::Uuid::from_u128(ON_DISK)]);
    assert!(!app.document_state.is_document_dirty(&path));
}

/// A repair made while reading is not in the file, so a sheet reloaded behind
/// another tab stays modified and still compares with the file just read.
#[test]
fn a_repaired_reload_behind_a_tab_stays_modified() {
    let mut app = app_workspace("/w/proj", &[]);
    let path = PathBuf::from("/w/proj/reload_repaired_behind.snxsch");
    open(&mut app, &path, IN_MEMORY);
    open(
        &mut app,
        Path::new("/w/proj/reload_repaired_front.snxsch"),
        IN_MEMORY,
    );
    let hash = ContentHash::of(b"with a repeated id");
    let reloaded = super::ReloadedFile {
        document: crate::app::restore_job::RestoreJobDocument::Schematic(Box::new(
            crate::app::sheet_repairs::tests::repaired_sheet(false),
        )),
        hash,
    };
    let stamp = app.document_state.edit_stamp(&path);

    let _ = app.handle_disk_reload_finished(path.clone(), stamp, Ok(Box::new(reloaded)));

    assert!(app.document_state.is_document_dirty(&path));
    assert!(wire_ids(&app, &path).is_empty(), "the read sheet is in");
    assert_eq!(
        app.document_state.document_saves.baseline(&path),
        Some(hash)
    );
}

#[test]
fn an_edit_made_while_the_file_is_read_refuses_the_reload_and_survives() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("reload_edited_meanwhile.snxsch");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    open(&mut app, &path, IN_MEMORY);
    write_disk_revision(&path);
    save_found_drift(&mut app, &path);
    let needle = "[reload] reload_edited_meanwhile.snxsch was edited while it reloaded; the \
                  edits were kept, nothing was reloaded";
    let before = crate::diagnostics::logged_count(needle);

    let messages = click_reload(&mut app);
    // The user draws a wire after the read started.
    let edit = wire(0xED17, 20.32);
    assert!(app.apply_engine_command(
        signex_engine::Command::PlaceWireSegment { wire: edit.clone() },
        true,
        true,
    ));
    deliver(&mut app, messages);

    assert_eq!(crate::diagnostics::logged_count(needle), before + 1);
    assert_eq!(
        wire_ids(&app, &path),
        vec![uuid::Uuid::from_u128(IN_MEMORY), edit.uuid],
        "the edit is kept and the file was not installed"
    );
    assert!(app.document_state.is_document_dirty(&path));
    assert!(
        app.document_state.document_saves.failure(&path).is_some(),
        "the next save still asks"
    );
    assert!(
        app.document_view.error_notice.is_some(),
        "the card comes back so the user chooses again"
    );
    assert_disk_poll_resumes(&mut app);
}
