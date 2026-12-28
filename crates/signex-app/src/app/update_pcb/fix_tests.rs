//! The footprint Update PCB's Choose footprint... sets on a part (#2326):
//! what refuses it and in which order, a locked part, the one undo step, and
//! what is drawn anew.

use std::path::{Path, PathBuf};

use signex_engine::Engine;
use signex_library::PrimitiveRef;
use signex_types::schematic::{InstancePath, Symbol};
use uuid::Uuid;

use super::UpdatePcbMsg;
use super::tests::headless_project_with;
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::{Message, Signex};
use crate::diagnostics::{entries_since, newest_entry_id};

const PART: Uuid = Uuid::from_u128(0x2326_0199);
const REFERENCE: &str = "R199";
const NOT_SET: &str = "Update PCB: the part's footprint was not set";
const CHANNEL: &str = "is a compiled view";
/// How the read-only sheet's own line starts; [`NOT_SET`] names the cause too.
const READ_ONLY: &str = "Not changed: demo.snxsch is read-only";

fn picked() -> PrimitiveRef {
    PrimitiveRef::new(Uuid::from_u128(0x2326_000a), Uuid::from_u128(0x2326_000b))
}

fn part(locked: bool) -> Symbol {
    Symbol {
        uuid: PART,
        lib_id: "R".to_string(),
        reference: REFERENCE.to_string(),
        value: "10k".to_string(),
        locked,
        ..Default::default()
    }
}

fn sheet_path(dir: &Path) -> PathBuf {
    dir.join("demo.snxsch")
}

fn send(app: &mut Signex, msg: UpdatePcbMsg) {
    let task = app.update(Message::from(msg));
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("settled");
}

/// The dialog open on a project whose sheet holds the part and whose board
/// has no footprint for it.
fn dialog_open(dir: &Path, locked: bool) -> Signex {
    let _ = crate::diagnostics::init_logging();
    let board = signex_types::project::SetupProfile::Standard
        .pcb(4)
        .new_board();
    let mut app = headless_project_with(dir, board, vec![part(locked)]);
    app.document_state.mark_document_clean(&sheet_path(dir));
    send(&mut app, UpdatePcbMsg::Requested { apply: false });
    let state = app.ui_state.update_pcb.as_ref().expect("the dialog");
    assert!(state.is_ready(), "{:?}", state.failure());
    app
}

fn pick(app: &mut Signex) {
    let chosen = UpdatePcbMsg::FootprintChosen {
        sheet: InstancePath::root(),
        part: PART,
        footprint: picked(),
    };
    send(app, chosen);
}

fn footprint(app: &Signex, dir: &Path) -> String {
    let engine = &app.document_state.engines[&sheet_path(dir)];
    let part = engine.document().symbols.iter().find(|s| s.uuid == PART);
    part.expect("the part").footprint.clone()
}

fn steps(app: &Signex, dir: &Path) -> usize {
    app.document_state.engines[&sheet_path(dir)].undo_position()
}

/// The lines Messages took after `mark` that hold one of `wanted`.
fn lines_with(mark: Option<u64>, wanted: &[&str]) -> Vec<String> {
    entries_since(mark)
        .entries
        .into_iter()
        .map(|entry| entry.message)
        .filter(|line| wanted.iter().any(|part| line.contains(part)))
        .collect()
}

/// `pick` changes nothing and says `reason`, then that it was not set.
fn assert_not_set(app: &mut Signex, dir: &Path, reason: &str) {
    let at = steps(app, dir);
    let mark = newest_entry_id();

    pick(app);

    let wanted = [CHANNEL, HELD_REASON, READ_ONLY, REFERENCE, NOT_SET];
    let said = lines_with(mark, &wanted);
    assert_eq!(said.len(), 2, "{reason}: {said:?}");
    assert!(said[0].contains(reason), "{reason}: {said:?}");
    assert!(said[1].starts_with(NOT_SET), "{reason}: {said:?}");
    assert_eq!(footprint(app, dir), "", "{reason}");
    assert_eq!(steps(app, dir), at, "{reason}: no undo step");
    let path = sheet_path(dir);
    assert!(!app.document_state.is_document_dirty(&path), "{reason}");
}

#[test]
fn a_picked_footprint_names_the_channel_then_the_lease_then_read_only() {
    for (channel, leased, reason) in [
        (true, true, CHANNEL),
        (false, true, HELD_REASON),
        (false, false, READ_ONLY),
    ] {
        let tmp = tempfile::tempdir().expect("tmp");
        let (host, book) = holder_host();
        let mut app = dialog_open(tmp.path(), false).with_extensions(host);
        let path = sheet_path(tmp.path());
        let mut newer = app.document_state.engines[&path].document().clone();
        newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
        let engine = Engine::new(newer).expect("engine");
        app.document_state.engines.insert(path.clone(), engine);
        if channel {
            place_as_repeat(&mut app, &path);
            app.set_shown_channel(path.clone(), Some(1));
        }
        if leased {
            hold(&book, &path);
        }

        assert_not_set(&mut app, tmp.path(), reason);
    }
}

/// The part's one command is a batch: a locked part is skipped and named,
/// not refused.
#[test]
fn a_picked_footprint_skips_a_locked_part_and_names_it() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = dialog_open(tmp.path(), true);
    let skipped = format!("Skipped 1 locked object(s): {REFERENCE}");
    assert_not_set(&mut app, tmp.path(), &skipped);
}

#[test]
fn a_picked_footprint_is_one_undo_step_and_is_shown() {
    let tmp = tempfile::tempdir().expect("tmp");
    let dir = tmp.path();
    let mut app = dialog_open(dir, false);
    let at = steps(&app, dir);
    let info = &mut app.document_view.panel_ctx.selection_info;
    info.push(("2326".into(), "kept".into()));
    let canvas = app.interaction_state.active_canvas();
    let (content, overlay) = (canvas.content_cache_clears, canvas.overlay_cache_clears);

    pick(&mut app);

    assert_eq!(
        footprint(&app, dir),
        crate::library::place::lib_id_of(&picked())
    );
    assert_eq!(steps(&app, dir), at + 1);
    let path = sheet_path(dir);
    assert!(app.document_state.is_document_dirty(&path));
    let canvas = app.interaction_state.active_canvas();
    assert!(canvas.content_cache_clears > content, "the canvas");
    assert!(canvas.overlay_cache_clears > overlay, "the overlay");
    let info = &app.document_view.panel_ctx.selection_info;
    assert!(info.iter().all(|(name, _)| name != "2326"), "Properties");
    assert!(app.apply_engine_undo(true));
    assert_eq!(footprint(&app, dir), "");
}
