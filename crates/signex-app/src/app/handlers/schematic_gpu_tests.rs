//! Drawing sheets on the graphics card in the app (#199): when it asks about
//! the card, what it says in Messages, and the Hardware acceleration
//! preference. No test reads the environment.

use iced::futures::{FutureExt as _, StreamExt as _};
use iced::system::{Graphics, GraphicsDevice};
use iced_runtime::{Action, system};

use crate::app::state::Signex;
use crate::app::{Message, PreferencesMsg, WindowMsg};
use crate::diagnostics::{logged_count, said_on_this_thread};
use crate::preferences::{PrefMsg, PrefNav};
use crate::schematic_gpu::tests::{fallen_back, on_opengl, report};

/// The app booted from `prefs`, launched with the tester switch on or off.
fn launched(is_switch_on: bool, prefs: Option<&serde_json::Value>) -> Signex {
    let (app, _boot) =
        Signex::new_boxed_from(prefs, signex_commands::admission::ConfineRule::desktop());
    app.with_schematic_gpu_switch(is_switch_on)
}

fn send(app: &mut Signex, msg: PrefMsg) {
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(msg)));
}

fn open_preferences(app: &mut Signex) {
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
}

fn reported(app: &mut Signex, report: Graphics) {
    let _ = app.update(Message::Window(WindowMsg::GraphicsReported(report)));
}

/// The card built the GPU path's pipelines (`crate::gpu_check`).
fn built(app: &mut Signex) {
    let built = WindowMsg::PipelinesChecked(crate::gpu_check::Verdict::Built);
    let _ = app.update(Message::Window(built));
}

/// How often the main window's opening asks what draws the windows.
fn probes_at_open(app: &mut Signex) -> usize {
    let opened = WindowMsg::MainWindowOpened(iced::window::Id::unique());
    probes_in(app.update(Message::Window(opened)))
}

/// How often `task` asks what draws the windows. A task sends its request
/// when first polled, so this polls without waiting: timers and file reads
/// are not run out. The tests that expect one probe show that it sees them.
fn probes_in(task: iced::Task<Message>) -> usize {
    /// Enough for every task in the batch to be polled.
    const POLLS: usize = 200;
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return 0;
    };
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let mut probes = 0;
    {
        let _in_runtime = runtime.enter();
        for _ in 0..POLLS {
            match stream.next().now_or_never() {
                Some(Some(Action::System(system::Action::GetGraphics(_)))) => probes += 1,
                // Nothing left.
                Some(None) => break,
                // Another request, or a task still waiting.
                Some(Some(_)) | None => {}
            }
        }
        drop(stream);
    }
    runtime.shutdown_background();
    probes
}

/// A software driver with a name of its own, so its Messages line is too.
fn software_named(adapter: &str) -> Graphics {
    Graphics {
        adapter: adapter.to_owned(),
        ..report(GraphicsDevice::Software)
    }
}

#[test]
fn with_the_build_and_the_switch_off_nothing_changes() {
    let mut app = launched(false, None);
    assert_eq!(probes_at_open(&mut app), 0);

    for graphics in [fallen_back(), report(GraphicsDevice::Discrete)] {
        let mut app = launched(false, None);
        let before = said_on_this_thread();
        let _ = app.handle_graphics_reported(graphics);
        assert_eq!(said_on_this_thread(), before, "no Messages line");
        assert!(!app.schematic_on_gpu());
    }
}

#[test]
fn the_switch_asks_about_the_graphics_card_and_a_headless_run_does_not() {
    assert_eq!(probes_at_open(&mut launched(true, None)), 1);

    let (mut headless, _boot) =
        Signex::new_boxed_from(None, signex_commands::admission::ConfineRule::desktop());
    assert_eq!(probes_at_open(&mut headless), 0);
}

#[test]
fn the_card_is_asked_about_with_the_preference_off_too() {
    let off = serde_json::json!({ "hardware_acceleration": false });
    assert_eq!(probes_at_open(&mut launched(true, Some(&off))), 1);
}

#[test]
fn sheets_stay_on_the_cpu_until_the_report_names_hardware() {
    let mut app = launched(true, None);
    assert!(!app.schematic_on_gpu(), "no report yet");
    reported(&mut app, report(GraphicsDevice::Integrated));
    built(&mut app);
    assert!(app.schematic_on_gpu());

    for graphics in [
        fallen_back(),
        report(GraphicsDevice::Software),
        on_opengl(GraphicsDevice::Discrete),
    ] {
        let mut app = launched(true, None);
        reported(&mut app, graphics);
        assert!(!app.schematic_on_gpu(), "the switch goes through the probe");
    }
}

/// The middle of the main window showing a sheet with one wire, as the
/// software renderer draws it.
fn sheet_pixels(is_switch_on: bool, graphics: Graphics) -> Vec<u8> {
    let (app, main) = crate::canvas::overlay_camera_tests::graphite_app_with_selected_wire();
    let mut app = app.with_schematic_gpu_switch(is_switch_on);
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.selected.clear();
    canvas.fit_to_content();
    let viewport = iced::Rectangle::with_size(iced::Size::new(800.0, 600.0));
    assert!(canvas.resolve_pending_fit(viewport));
    reported(&mut app, graphics);
    built(&mut app);
    middle_pixels(&app, main)
}

#[test]
fn a_sheet_is_mounted_where_the_decision_says() {
    let plain = sheet_pixels(false, report(GraphicsDevice::Discrete));
    assert!(sheet_pixels(true, fallen_back()) == plain);
    assert!(sheet_pixels(true, on_opengl(GraphicsDevice::Discrete)) == plain);
    // Mounted on the GPU, this renderer leaves the wire out.
    assert!(sheet_pixels(true, report(GraphicsDevice::Discrete)) != plain);
}

#[test]
fn a_fallback_is_said_in_messages_once_per_run() {
    let mut app = launched(true, None);
    let line = "zq199-once";
    let before = logged_count(line);
    reported(&mut app, software_named(line));
    reported(&mut app, software_named(line));
    assert_eq!(logged_count(line), before + 1);

    // Nor do the switch's own changes say it again.
    open_preferences(&mut app);
    send(&mut app, PrefMsg::DraftHardwareAcceleration(false));
    send(&mut app, PrefMsg::DraftHardwareAcceleration(true));
    assert_eq!(logged_count(line), before + 1);
}

/// The software renderer's line names the feature; the technical reason stays
/// out of Messages.
#[test]
fn the_technical_reason_stays_out_of_messages() {
    let mut app = launched(true, None);
    let line = "Hardware acceleration: not in use, no compatible graphics card was found.";
    let (lines, reasons) = (logged_count(line), logged_count("zq199-reason"));
    reported(
        &mut app,
        Graphics {
            fallback: Some("zq199-reason".to_owned()),
            ..fallen_back()
        },
    );
    assert_eq!(logged_count("zq199-reason"), reasons);
    assert!(logged_count(line) > lines);
}

#[test]
fn nothing_is_said_with_the_preference_off_or_on_hardware() {
    let off = serde_json::json!({ "hardware_acceleration": false });
    let mut app = launched(true, Some(&off));
    reported(&mut app, software_named("zq199-off"));
    assert_eq!(logged_count("zq199-off"), 0);

    let mut app = launched(true, None);
    reported(
        &mut app,
        Graphics {
            adapter: "zq199-hardware".to_owned(),
            ..report(GraphicsDevice::Discrete)
        },
    );
    assert_eq!(logged_count("zq199-hardware"), 0);
}

#[test]
fn startup_reads_the_saved_preference_and_defaults_to_on() {
    for (prefs, expected) in [
        (serde_json::json!({}), true),
        (serde_json::json!({ "hardware_acceleration": true }), true),
        (serde_json::json!({ "hardware_acceleration": false }), false),
    ] {
        let (app, _boot) = Signex::new_boxed_from(
            Some(&prefs),
            signex_commands::admission::ConfineRule::desktop(),
        );
        assert_eq!(app.ui_state.schematic_gpu.saved, expected, "{prefs}");
        assert_eq!(app.ui_state.schematic_gpu.draft, expected, "{prefs}");
    }
}

#[test]
fn the_switch_applies_at_once_and_discard_brings_it_back() {
    let mut app = launched(true, None);
    reported(&mut app, report(GraphicsDevice::Discrete));
    built(&mut app);
    open_preferences(&mut app);

    send(&mut app, PrefMsg::DraftHardwareAcceleration(false));
    assert!(!app.schematic_on_gpu(), "live");
    assert!(app.ui_state.schematic_gpu.saved, "not saved yet");
    assert_eq!(
        app.ui_state.preferences_pages.dirty_pages,
        [PrefNav::Appearance]
    );

    send(&mut app, PrefMsg::DiscardAndClose);
    assert!(app.schematic_on_gpu());
    assert!(!app.ui_state.preferences_dirty);
}

#[test]
fn save_keeps_the_choice() {
    let mut app = launched(true, None);
    reported(&mut app, report(GraphicsDevice::Discrete));
    open_preferences(&mut app);
    send(&mut app, PrefMsg::DraftHardwareAcceleration(false));
    send(&mut app, PrefMsg::Save);
    assert!(!app.ui_state.schematic_gpu.saved);
    assert!(!app.ui_state.preferences_dirty);

    open_preferences(&mut app);
    assert!(!app.ui_state.schematic_gpu.draft);
    assert!(!app.schematic_on_gpu());
}

/// Restore defaults turns the switch on where its row shows, and leaves the
/// hidden preference alone elsewhere.
#[test]
fn restore_defaults_turns_the_shown_switch_on() {
    let off = serde_json::json!({ "hardware_acceleration": false });
    for is_switch_on in [false, true] {
        let mut app = launched(is_switch_on, Some(&off));
        open_preferences(&mut app);
        send(&mut app, PrefMsg::RestoreDefaults(PrefNav::Appearance));
        assert_eq!(app.ui_state.schematic_gpu.draft, is_switch_on);
        assert!(!app.ui_state.schematic_gpu.saved, "until Save");
    }
}

/// The preference is written where its row shows, and only there.
#[test]
fn the_preference_is_written_only_where_its_row_shows() {
    let hidden = launched(false, None).committed_pref_writes().len();
    let shown = launched(true, None).committed_pref_writes().len();
    assert_eq!(shown, hidden + 1);
}

/// Hardware acceleration and the PCB's GPU Render leave each other alone.
#[test]
fn the_pcb_gpu_render_preference_is_untouched() {
    let mut app = launched(true, None);
    reported(&mut app, report(GraphicsDevice::Discrete));
    open_preferences(&mut app);
    let pcb = app.ui_state.preferences_draft_pcb_gpu_render;

    send(&mut app, PrefMsg::DraftHardwareAcceleration(false));
    assert_eq!(app.ui_state.preferences_draft_pcb_gpu_render, pcb);
    assert_eq!(app.interaction_state.pcb_canvas.gpu_render, pcb);

    send(&mut app, PrefMsg::DraftPcbGpuRender(!pcb));
    assert!(!app.ui_state.schematic_gpu.draft);
}

// The board's GPU Render (#3698), with the sheets' GPU path not offered.

/// The app launched with GPU Render saved as on or off.
fn launched_with_gpu_render(is_on: bool) -> Signex {
    let prefs = serde_json::json!({ "pcb_gpu_render": is_on });
    launched(false, Some(&prefs))
}

fn board_on_gpu(app: &Signex) -> bool {
    app.pcb_on_gpu(&app.interaction_state.pcb_canvas)
}

#[test]
fn a_board_draws_on_the_gpu_only_once_its_renderer_draws_shaders() {
    for (graphics, is_drawn) in [
        (report(GraphicsDevice::Discrete), true),
        // A software driver draws shaders; the software renderer does not.
        (report(GraphicsDevice::Software), true),
        // Unlike a sheet, a board stays on the GPU on OpenGL.
        (on_opengl(GraphicsDevice::Integrated), true),
        (fallen_back(), false),
    ] {
        let mut app = launched_with_gpu_render(true);
        assert!(!board_on_gpu(&app), "no report yet");
        reported(&mut app, graphics.clone());
        assert_eq!(board_on_gpu(&app), is_drawn, "{graphics:?}");
        assert!(app.ui_state.pcb_gpu_render, "the preference stays on");

        let mut app = launched_with_gpu_render(false);
        reported(&mut app, graphics);
        assert!(!board_on_gpu(&app), "GPU Render is off");
    }
}

/// The middle of the main window showing a board, as the software renderer
/// draws it.
fn board_pixels(is_gpu_render_on: bool, graphics: Graphics) -> Vec<u8> {
    let mut app = launched_with_gpu_render(is_gpu_render_on);
    let main = open_board(&mut app);
    reported(&mut app, graphics);
    middle_pixels(&app, main)
}

/// Open a board in a new main window of `app`, fitted; that window.
fn open_board(app: &mut Signex) -> iced::window::Id {
    app.ui_state.first_run_tour_open = false;
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    let mut board = crate::app::handlers::document_files::save_async_tests::empty_board();
    board.outline = [(0.0, 0.0), (50.0, 0.0), (50.0, 30.0), (0.0, 30.0)]
        .into_iter()
        .map(|(x, y)| signex_types::pcb::Point::new(x, y))
        .collect();
    let opened = crate::app::FileMsg::PcbOpenFinished {
        disk: None,
        path: std::path::PathBuf::from("board.snxpcb"),
        title: "board".to_owned(),
        result: Ok(Box::new(board)),
    };
    let _ = app.update(Message::File(opened));
    app.sync_pcb_canvas_from_visible_board();
    app.interaction_state.pcb_canvas.fit_to_board();
    main
}

/// The middle of the `main` window, clear of the bars and panels around the
/// document, as the software renderer draws it.
fn middle_pixels(app: &Signex, main: iced::window::Id) -> Vec<u8> {
    const WIDTH: usize = 1400;
    const HEIGHT: usize = 900;
    let window = iced::Size::new(WIDTH as f32, HEIGHT as f32);
    let pixels = crate::layout_probe::draw_pixels(app.view(main), window);
    assert_eq!(pixels.len(), WIDTH * HEIGHT * 4);
    (HEIGHT / 4..HEIGHT * 3 / 4)
        .flat_map(|y| {
            let row = y * WIDTH;
            &pixels[(row + WIDTH / 4) * 4..(row + WIDTH * 3 / 4) * 4]
        })
        .copied()
        .collect()
}

#[test]
fn a_board_draws_completely_on_the_software_renderer_with_gpu_render_on() {
    let plain = board_pixels(false, fallen_back());
    assert!(board_pixels(true, fallen_back()) == plain);
    // Mounted on the GPU, this renderer leaves the board out.
    assert!(board_pixels(true, report(GraphicsDevice::Discrete)) != plain);
}

#[test]
fn gpu_render_asks_about_the_graphics_card_at_startup_or_when_turned_on() {
    assert_eq!(probes_at_open(&mut launched_with_gpu_render(true)), 1);

    let mut app = launched_with_gpu_render(false);
    assert_eq!(probes_at_open(&mut app), 0);
    let turn_on = || PreferencesMsg::Inner(PrefMsg::DraftPcbGpuRender(true));
    let task = app.update(Message::Preferences(turn_on()));
    assert_eq!(probes_in(task), 1);
    reported(&mut app, report(GraphicsDevice::Discrete));
    assert!(board_on_gpu(&app));
    let task = app.update(Message::Preferences(turn_on()));
    assert_eq!(probes_in(task), 0, "already known");
}

#[test]
fn a_board_kept_on_the_cpu_is_said_in_messages_once() {
    // On at startup.
    let mut app = launched_with_gpu_render(true);
    let line = "GPU Render: not in use, no compatible graphics card was found.";
    let (said, lines) = (said_on_this_thread(), logged_count(line));
    let _ = app.handle_graphics_reported(fallen_back());
    assert_eq!(said_on_this_thread(), said + 1);
    assert!(logged_count(line) > lines);
    send(&mut app, PrefMsg::DraftPcbGpuRender(false));
    send(&mut app, PrefMsg::DraftPcbGpuRender(true));
    assert_eq!(said_on_this_thread(), said + 1);

    // Turned on later.
    let mut app = launched_with_gpu_render(false);
    let said = said_on_this_thread();
    let _ = app.handle_graphics_reported(fallen_back());
    assert_eq!(said_on_this_thread(), said, "GPU Render is off");
    send(&mut app, PrefMsg::DraftPcbGpuRender(true));
    assert_eq!(said_on_this_thread(), said + 1);
    assert!(!board_on_gpu(&app));
}

// The 3D board view (#3711), with GPU Render off and sheets not offered.

/// A board shown in 3D in the main window; that window, and how often
/// entering the 3D view asked what draws the windows.
fn in_3d(app: &mut Signex) -> (iced::window::Id, usize) {
    let main = open_board(app);
    (main, probes_in(toggle_3d(app)))
}

fn toggle_3d(app: &mut Signex) -> iced::Task<Message> {
    use crate::app::{Board3dMsg, PcbMsg};

    app.update(Message::Pcb(PcbMsg::Board3d(Board3dMsg::Toggled)))
}

/// Whether the `main` window says the 3D view needs a graphics card.
fn says_3d_needs_a_card(app: &Signex, main: iced::window::Id) -> bool {
    let window = iced::Size::new(1400.0, 900.0);
    crate::layout_probe::lay_out_texts(app.view(main), window)
        .iter()
        .any(|t| t.text == "The 3D view needs a graphics card.")
}

#[test]
fn the_3d_view_says_it_needs_a_graphics_card_only_on_the_software_renderer() {
    for (graphics, is_said) in [
        (report(GraphicsDevice::Discrete), false),
        // A software driver draws shaders, slowly.
        (report(GraphicsDevice::Software), false),
        (on_opengl(GraphicsDevice::Integrated), false),
        (fallen_back(), true),
    ] {
        let mut app = launched_with_gpu_render(false);
        let (main, probes) = in_3d(&mut app);
        assert!(app.board_3d_in_view().is_some());
        assert_eq!(probes, 1, "entering the 3D view asks");
        assert!(!says_3d_needs_a_card(&app, main), "no report yet");
        reported(&mut app, graphics.clone());
        assert_eq!(says_3d_needs_a_card(&app, main), is_said, "{graphics:?}");
    }
}

#[test]
fn the_3d_view_asks_once_and_a_headless_run_never() {
    let mut app = launched_with_gpu_render(false);
    let _ = in_3d(&mut app);
    reported(&mut app, report(GraphicsDevice::Discrete));
    let _ = toggle_3d(&mut app);
    assert!(app.board_3d_in_view().is_none(), "back to the flat board");
    assert_eq!(probes_in(toggle_3d(&mut app)), 0, "already known");

    let (mut headless, _boot) =
        Signex::new_boxed_from(None, signex_commands::admission::ConfineRule::desktop());
    let (main, probes) = in_3d(&mut headless);
    assert!(headless.board_3d_in_view().is_some());
    assert_eq!(probes, 0);
    assert!(!says_3d_needs_a_card(&headless, main));
}
