//! The pipeline check in the app (#199): sheets wait for it before they go on
//! the graphics card, and a refusal sends sheets and boards back to the CPU
//! canvas with one Messages line each. The check itself is
//! `canvas::gpu_mount_tests::check`.

use iced::futures::{FutureExt as _, StreamExt as _};
use iced::system::{Graphics, GraphicsDevice};
use iced_runtime::Action;

use crate::app::state::Signex;
use crate::app::{Message, WindowMsg};
use crate::gpu_check::Verdict;
use crate::schematic_gpu::tests::report;
use crate::schematic_gpu::{SheetDrawing, with_pipelines};
use crate::test_scope::OwnLines;

const SHEET_LINE: &str =
    "Hardware acceleration: not in use, the graphics card could not set up drawing.";
const BOARD_LINE: &str = "GPU Render: not in use, the graphics card could not set up drawing.";

fn refused() -> Verdict {
    Verdict::Refused("scene pipelines: Validation Error".to_owned())
}

/// The app with the tester switch on or off and GPU Render saved on or off.
fn launched(is_switch_on: bool, is_gpu_render_on: bool) -> Signex {
    let prefs = serde_json::json!({ "pcb_gpu_render": is_gpu_render_on });
    let (app, _boot) = Signex::new_boxed_from(Some(&prefs));
    app.with_schematic_gpu_switch(is_switch_on)
}

fn reported(app: &mut Signex, report: Graphics) {
    let _ = app.update(Message::Window(WindowMsg::GraphicsReported(report)));
}

fn checked(app: &mut Signex, verdict: Verdict) {
    let _ = app.update(Message::Window(WindowMsg::PipelinesChecked(verdict)));
}

fn board_on_gpu(app: &Signex) -> bool {
    app.pcb_on_gpu(&app.interaction_state.pcb_canvas)
}

#[test]
fn only_a_sheet_bound_for_the_gpu_waits_for_the_pipelines() {
    let card = report(GraphicsDevice::Discrete);
    let on_gpu = SheetDrawing::OnGpu(&card);
    assert_eq!(
        with_pipelines(on_gpu, None),
        SheetDrawing::CheckingPipelines
    );
    assert_eq!(with_pipelines(on_gpu, Some(&Verdict::Built)), on_gpu);
    assert_eq!(
        with_pipelines(on_gpu, Some(&refused())),
        SheetDrawing::PipelinesRefused
    );
    for kept_off in [
        SheetDrawing::NotOffered,
        SheetDrawing::Off,
        SheetDrawing::Checking,
        SheetDrawing::NoHardware,
    ] {
        for pipelines in [None, Some(Verdict::Built), Some(refused())] {
            assert_eq!(with_pipelines(kept_off, pipelines.as_ref()), kept_off);
        }
    }
}

#[test]
fn a_sheet_goes_on_the_gpu_once_the_pipelines_are_built() {
    let mut app = launched(true, false);
    reported(&mut app, report(GraphicsDevice::Discrete));
    assert!(
        !app.schematic_on_gpu(),
        "not before the pipelines are known"
    );
    assert!(app.ui_state.schematic_gpu.needs_preflight());
    checked(&mut app, Verdict::Built);
    assert!(app.schematic_on_gpu());
    assert!(!app.ui_state.schematic_gpu.needs_preflight());
}

#[test]
fn no_preflight_where_sheets_stay_on_the_cpu_anyway() {
    let off = serde_json::json!({ "hardware_acceleration": false });
    let (app, _boot) = Signex::new_boxed_from(Some(&off));
    let mut app = app.with_schematic_gpu_switch(true);
    reported(&mut app, report(GraphicsDevice::Discrete));
    assert!(
        !app.ui_state.schematic_gpu.needs_preflight(),
        "preference off"
    );

    let mut app = launched(true, false);
    assert!(
        !app.ui_state.schematic_gpu.needs_preflight(),
        "no report yet"
    );
    reported(&mut app, report(GraphicsDevice::Software));
    assert!(
        !app.ui_state.schematic_gpu.needs_preflight(),
        "software driver"
    );

    let mut app = launched(false, false);
    reported(&mut app, report(GraphicsDevice::Discrete));
    assert!(!app.ui_state.schematic_gpu.needs_preflight(), "not offered");
}

/// Before the sheet went on the GPU, or after: back to the CPU canvas for the
/// rest of the run, said once.
#[test]
fn a_refusal_keeps_sheets_on_the_cpu_and_is_said_once() {
    for is_built_first in [false, true] {
        let mut app = launched(true, false);
        reported(&mut app, report(GraphicsDevice::Discrete));
        if is_built_first {
            checked(&mut app, Verdict::Built);
            assert!(app.schematic_on_gpu());
        }
        // Each verdict is handled in `update`, on this thread.
        let caught = OwnLines::begin();
        checked(&mut app, refused());
        checked(&mut app, refused());
        checked(&mut app, Verdict::Built);
        assert!(!app.schematic_on_gpu(), "built first {is_built_first}");
        assert!(!app.ui_state.schematic_gpu.needs_preflight());
        assert_eq!(caught.count(SHEET_LINE), 1);
        let status = app
            .ui_state
            .schematic_gpu
            .drawing()
            .status_line(&app.ui_state.i18n)
            .map(|line| line.into_string());
        assert_eq!(
            status.as_deref(),
            Some("Not in use: the graphics card could not set up drawing.")
        );
    }
}

/// The board's GPU Render does not wait for the preflight, but a refusal
/// sends it to the CPU canvas with its own line.
#[test]
fn a_refusal_sends_a_board_to_the_cpu_and_is_said_once() {
    let mut app = launched(false, true);
    reported(&mut app, report(GraphicsDevice::Discrete));
    assert!(board_on_gpu(&app));
    // Each verdict is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    checked(&mut app, refused());
    checked(&mut app, refused());
    assert!(!board_on_gpu(&app));
    assert!(app.ui_state.pcb_gpu_render, "the preference stays on");
    assert_eq!(caught.count(BOARD_LINE), 1);

    // GPU Render off: nothing to say.
    let mut app = launched(false, false);
    reported(&mut app, report(GraphicsDevice::Discrete));
    // The verdict is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    checked(&mut app, refused());
    assert_eq!(caught.count(BOARD_LINE), 0);
}

/// Sheets kept on the CPU by a software driver while boards draw on the GPU:
/// a board refusal says the board line, and not the sheets' startup line a
/// second time (#3724).
#[test]
fn a_board_refusal_does_not_repeat_the_sheets_startup_line() {
    // Only this test's sheet line names this adapter.
    let adapter = "llvmpipe (pipeline_check_tests #3724)";
    let mut app = launched(true, true);
    // The report and verdict are handled in `update`, on this thread.
    let caught = OwnLines::begin();
    let software = Graphics {
        adapter: adapter.to_owned(),
        ..report(GraphicsDevice::Software)
    };
    reported(&mut app, software);
    assert_eq!(caught.count(adapter), 1, "said at startup");
    assert!(board_on_gpu(&app));
    checked(&mut app, refused());
    assert!(!board_on_gpu(&app));
    assert_eq!(caught.count(adapter), 1, "said once per run");
}

/// The listener never ends, so a headless run, which waits for its tasks to
/// end, starts none, and keeps the receiver should it be launched after all.
#[test]
fn a_headless_run_does_not_listen() {
    let (mut headless, _boot) = Signex::new_boxed_from(None);
    assert!(iced_runtime::task::into_stream(headless.watch_pipelines()).is_none());
    let mut app = headless.with_schematic_gpu_switch(false);
    assert!(iced_runtime::task::into_stream(app.watch_pipelines()).is_some());
}

/// The main window's opening starts the one listener, which turns what the
/// pipelines tell into messages.
#[test]
fn the_main_window_listens_to_the_check_once() {
    let mut app = launched(true, false);
    let first = app.watch_pipelines();
    let second = app.watch_pipelines();
    assert!(
        iced_runtime::task::into_stream(second).is_none(),
        "one listener"
    );
    app.ui_state
        .schematic_gpu
        .pipeline_check()
        .tell(Verdict::Built);
    let mut stream = iced_runtime::task::into_stream(first).expect("a listener");
    // The verdict is in the channel already; a few polls reach it.
    let told = (0..16).find_map(|_| stream.next().now_or_never().flatten());
    assert!(
        matches!(
            told,
            Some(Action::Output(Message::Window(
                WindowMsg::PipelinesChecked(Verdict::Built)
            )))
        ),
        "{:?}",
        told.map(|_| "another action")
    );
}

/// A sheet shown first in a window of its own, with the main window showing
/// none: the preflight runs there too, so the sheet goes on the GPU once the
/// card has built the pipelines, instead of "Checking…" for good.
#[test]
fn a_sheet_opened_first_in_an_undocked_window_leaves_checking() {
    use crate::canvas::gpu_mount_tests::{gpu, render_sized};

    let mut app = launched(true, false);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    let path = std::path::PathBuf::from("undocked.snxsch");
    app.open_schematic_tab(path.clone(), "undocked".to_owned(), Default::default());
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        crate::app::state::WindowKind::UndockedTab {
            path,
            title: "undocked".to_owned(),
        },
    );
    app.interaction_state
        .canvases
        .insert(window, crate::canvas::CanvasSlot::new());
    assert!(app.window_shows_sheet(window));
    reported(&mut app, report(GraphicsDevice::Discrete));
    assert!(app.ui_state.schematic_gpu.needs_preflight());

    let listener = app.watch_pipelines();
    let mut gpu = gpu();
    let size = iced::Size::new(1200.0, 800.0);
    render_sized(&mut gpu, app.view(window), size, 1.0);
    drop(gpu);
    let mut stream = iced_runtime::task::into_stream(listener).expect("a listener");
    let told = (0..16).find_map(|_| stream.next().now_or_never().flatten());
    let Some(Action::Output(message)) = told else {
        panic!("the undocked window's view ran no preflight: still checking");
    };
    let _ = app.update(message);
    assert!(app.schematic_on_gpu());
    assert!(!app.ui_state.schematic_gpu.needs_preflight());
}
