//! #3971: opening or editing a board returns from `update` without filling
//! its pours: the board job does that off the update loop, and its message
//! installs the result. Driven through `Signex::update`; the job's task is
//! held back to see the board while it is owed, then the job is run here
//! and landed through `update` ([`land_jobs`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use pcb_geom::ClickMode;
use signex_engine::pcb::BoardCommand;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{JobTicket, RatsnestKey, poured_board};
use crate::app::{FileMsg, InputMsg, Message, PcbMsg, Signex, UiMsg};
use crate::pcb_canvas::PcbCanvasMsg;

/// An app whose board work runs as jobs, as the app's does, with its main
/// window known.
pub(super) fn app(dir: &Path) -> (Signex, iced::window::Id) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.interaction_state.pcb_ratsnest.run_jobs();
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    (app, main)
}

/// Open `board` at `path` through `update`; the task it returns (the
/// board job among it), not run.
pub(super) fn open(app: &mut Signex, path: &Path, board: PcbBoard) -> iced::Task<Message> {
    app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path: path.to_path_buf(),
        title: "board".into(),
        result: Ok(Box::new(board)),
    }))
}

pub(super) fn active_key(app: &Signex) -> RatsnestKey {
    app.active_board_work_key().expect("a board in view")
}

/// Land every board job in flight through `update`, each run here on this
/// thread as the blocking pool would run it, until none is left (a landing
/// may start the next). No runtime and no other task of an update runs, so
/// the tests see the same order under any load. The tasks `update` returned
/// are dropped unrun: a test holds them only to keep the job from landing.
pub(crate) fn land_jobs(app: &mut Signex) {
    land_jobs_where(app, |_| true);
}

/// Start the job the board in view owes, if none runs (a test that set the
/// board up without `update` started none), then [`land_jobs`]: what a test
/// that reads fills, ratsnest lines, counts or a Repour's report after an
/// edit calls before it reads them (#3984).
pub(crate) fn land_board_work(app: &mut Signex) {
    let _ = app.sync_board_work();
    land_jobs(app);
}

/// [`land_jobs`] for the board at `path` alone: other boards' jobs stay in
/// flight.
pub(super) fn land_jobs_of(app: &mut Signex, path: &Path) {
    land_jobs_where(app, |board| board == path);
}

fn land_jobs_where(app: &mut Signex, wanted: impl Fn(&Path) -> bool) {
    for _ in 0..32 {
        let ratsnest = &app.interaction_state.pcb_ratsnest;
        let mut in_flight = ratsnest.jobs_in_flight().into_iter();
        let Some((path, revision, job)) = in_flight.find(|(p, ..)| wanted(p)) else {
            return;
        };
        // A closed board's job lands unused either way. Its pours keep the
        // gaps the job was started with (#4299).
        let result = match app.document_state.pcb_board(&path) {
            Some(board) => {
                let gaps = app.board_pour_edge_gaps(&path, board);
                Ok(Arc::new(ratsnest.work_here(board, gaps)))
            }
            None => Err("the board closed".to_string()),
        };
        let _ = app.update(Message::Pcb(PcbMsg::BoardWorkDone {
            key: (path, revision),
            job,
            result,
            ticket: JobTicket::default(),
        }));
    }
    panic!("the board jobs kept starting new ones");
}

/// What the main canvas draws of each pour: `None` for an outline alone.
pub(super) fn drawn_fills(app: &Signex) -> Vec<usize> {
    let snapshot = (app.interaction_state.pcb_canvas)
        .active_renderer_snapshot()
        .expect("the board is drawn");
    (snapshot.zones.iter())
        .map(|zone| zone.fill.as_ref().map_or(0, Vec::len))
        .collect()
}

pub(super) fn status(app: &Signex, window: iced::window::Id) -> Option<String> {
    app.status_activity(window).map(|activity| activity.text)
}

#[test]
fn an_opened_board_shows_at_once_with_its_pours_updating_until_the_job_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _held = open(&mut app, &path, poured_board());
    let key = active_key(&app);

    // `update` returned without filling: the pours are outlines, marked.
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(
        ratsnest.fills_for(&key).is_none(),
        "nothing was filled in update"
    );
    assert!(ratsnest.job_in_flight(&path), "the job was started");
    assert_eq!(drawn_fills(&app), [0, 0], "outlines only");
    assert!(
        app.status_board(main)
            .expect("a board")
            .connections
            .is_none()
    );
    let note = status(&app, main).expect("the status says so");
    assert!(note.contains("updating"), "{note}");
    assert!(app.document_view.panel_ctx.polygons_updating);

    // The board is usable meanwhile: a click selects, the view pans.
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::Clicked {
        at: Point::new(8.0, 10.0),
        tolerance_mm: 0.05,
        mode: ClickMode::Replace,
    }));
    assert!(!app.interaction_state.pcb_selection.selection().is_empty());
    let canvas = &app.interaction_state.pcb_canvas;
    let before = canvas.camera_ref().offset();
    canvas.pan_by(40.0, 0.0);
    assert_ne!(canvas.camera_ref().offset(), before);

    // The job lands: filled, counted, the marks gone.
    land_jobs(&mut app);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.fills_for(&key).is_some());
    assert!(drawn_fills(&app).iter().all(|pieces| *pieces > 0), "filled");
    assert!(app.status_board(main).unwrap().connections.is_some());
    assert_eq!(status(&app, main), None);
    assert!(!app.document_view.panel_ctx.polygons_updating);
}

#[test]
fn an_edit_keeps_drawing_the_last_fills_until_its_job_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _held = open(&mut app, &path, poured_board());
    land_jobs(&mut app);
    let filled = drawn_fills(&app);
    move_u1(&mut app, &path, 12.0);
    let _held = app.update(Message::Ui(UiMsg::Noop));
    let note = status(&app, main).expect("the status says so");
    assert!(note.contains("updating"), "{note}");
    assert_eq!(drawn_fills(&app), filled, "the previous copper stays drawn");
    land_jobs(&mut app);
    assert_eq!(status(&app, main), None);
}

/// A tool's note wins over the updating note: the measure prompt shows
/// while the job runs, and the updating note once the tool is put away.
#[test]
fn a_live_measure_note_wins_over_the_updating_note() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _held = open(&mut app, &path, poured_board());
    app.interaction_state.current_tool = crate::app::Tool::Measure;
    let measure =
        (app.ui_state.i18n).message_plain(signex_i18n::ids::PANELS_STATUS_BAR_MEASURE_FIRST, &[]);
    assert_eq!(status(&app, main), Some(measure), "the tool's note");
    app.interaction_state.current_tool = crate::app::Tool::Select;
    let note = status(&app, main).expect("the updating note");
    assert!(note.contains("updating"), "{note}");
}

pub(super) fn move_u1(app: &mut Signex, path: &Path, x: f64) {
    let command = BoardCommand::MoveFootprint {
        footprint: Uuid::from_u128(0x10),
        to: Point::new(x, 10.0),
    };
    app.execute_board_commands(path, vec![command], None)
        .expect("the move runs");
}

/// A burst of edits while a job runs starts no second job for the board;
/// when the first lands stale, one job for the last revision runs, and its
/// result is what is installed.
#[test]
fn a_burst_of_edits_runs_one_job_at_a_time_and_installs_the_last_revision() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path: PathBuf = dir.path().join("board.snxpcb");
    let _first = open(&mut app, &path, poured_board());
    let opened = active_key(&app);
    for step in 1..=5 {
        move_u1(&mut app, &path, 10.0 + f64::from(step));
        let _ = app.update(Message::Ui(UiMsg::Noop));
        assert_eq!(app.interaction_state.pcb_ratsnest.jobs_started(), 1);
    }
    let last = active_key(&app);
    assert!(last.1 > opened.1);
    land_jobs(&mut app);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert_eq!(
        ratsnest.jobs_started(),
        2,
        "one more, for the last revision"
    );
    assert!(ratsnest.fills_for(&opened).is_none());
    let board = app.active_pcb().expect("the board");
    let full = pcb_geom::fills_and_rats(board, None);
    assert_eq!(ratsnest.fills_for(&last), Some(&full.fills));
    assert_eq!(ratsnest.lines(), full.lines.as_slice());
    assert_eq!(ratsnest.counts_for(&last.0, last.1), Some(&full.counts));
}

fn drag(app: &mut Signex, from: Point, to: Point) -> iced::Task<Message> {
    app.update(Message::PcbCanvas(PcbCanvasMsg::FootprintDragged {
        from,
        to,
        tolerance_mm: 0.05,
        leaves_tracks: false,
    }))
}

/// A job landing mid-drag keeps the carry's preview and the board under
/// it (no second preview build, no fill in `update`); the drop then
/// shows the copper of the board as dropped.
#[test]
fn a_job_landing_mid_drag_keeps_the_preview_and_the_drop_shows_its_copper() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _opened = open(&mut app, &path, poured_board());
    land_jobs(&mut app);
    move_u1(&mut app, &path, 12.0);
    let _held = app.update(Message::Ui(UiMsg::Noop));
    // U1's pad 1 sits at (10, 10) after the move.
    let (from, to) = (Point::new(10.0, 10.0), Point::new(16.0, 12.0));
    let _ = drag(&mut app, from, to);
    let canvas = &app.interaction_state.pcb_canvas;
    assert!(canvas.previews_drag(), "the carry is previewed");
    assert_eq!(canvas.drag_preview_moving_builds(), 1);
    let base = canvas.drag_pour_base().expect("the board under the carry");

    land_jobs(&mut app);
    let key = active_key(&app);
    assert!(app.interaction_state.pcb_ratsnest.fills_for(&key).is_some());
    let canvas = &app.interaction_state.pcb_canvas;
    assert!(canvas.previews_drag(), "the preview stays");
    assert_eq!(canvas.drag_preview_moving_builds(), 1, "nor moved again");
    let kept = canvas.drag_pour_base().expect("still the board under it");
    assert!(
        std::sync::Arc::ptr_eq(&base, &kept),
        "the board under the carry was not filled again"
    );

    let _dropped = app.update(Message::PcbCanvas(PcbCanvasMsg::FootprintDropped {
        from,
        to,
    }));
    land_jobs(&mut app);
    assert!(!app.interaction_state.pcb_canvas.previews_drag());
    let key = active_key(&app);
    let board = app.active_pcb().expect("the board");
    let full = pcb_geom::zone_fills(board);
    assert_eq!(
        app.interaction_state.pcb_ratsnest.fills_for(&key),
        Some(&full),
        "the dropped board's job landed"
    );
    assert!(drawn_fills(&app).iter().all(|pieces| *pieces > 0), "drawn");
}

/// Esc after a job landed mid-drag puts back the board the job filled:
/// what the canvas draws then is what a fresh draw of the board gives.
#[test]
fn esc_after_a_job_landed_mid_drag_restores_the_landed_copper() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _opened = open(&mut app, &path, poured_board());
    land_jobs(&mut app);
    let before_edit = drawn_fills(&app);
    move_u1(&mut app, &path, 12.0);
    let _held = app.update(Message::Ui(UiMsg::Noop));
    let _ = drag(&mut app, Point::new(10.0, 10.0), Point::new(16.0, 12.0));
    land_jobs(&mut app);
    assert!(app.interaction_state.pcb_canvas.previews_drag());
    let key = active_key(&app);

    // The first-run tour follows the shared test prefs; open, it takes the Esc.
    app.ui_state.first_run_tour_open = false;
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window: None }));
    assert!(!app.interaction_state.pcb_canvas.previews_drag(), "ended");
    assert_eq!(active_key(&app), key, "nothing moved");
    let restored = format!(
        "{:?}",
        app.interaction_state.pcb_canvas.active_renderer_snapshot()
    );
    app.sync_pcb_canvas_from_visible_board();
    let fresh = format!(
        "{:?}",
        app.interaction_state.pcb_canvas.active_renderer_snapshot()
    );
    assert_eq!(restored, fresh, "the landed board, not the one before it");
    assert_eq!(drawn_fills(&app).len(), before_edit.len());
    assert!(drawn_fills(&app).iter().all(|pieces| *pieces > 0), "filled");
}
