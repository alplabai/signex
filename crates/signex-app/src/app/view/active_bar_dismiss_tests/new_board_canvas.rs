//! #3848: a board just made by Add PCB from the project setup, still
//! unsaved, driven through the whole main-window view: an armed tool's
//! cursor follows the pointer over the canvas and a click places, on a
//! board of every setup profile.

use signex_types::project::SetupProfile;

use super::*;
use crate::app::UpdatePcbMsg;

/// The main window with a project, and a board added to it from
/// `profile`'s setup as Add PCB adds it once the path check found no file.
fn app_with_added_board(
    profile: SetupProfile,
) -> (
    Signex,
    iced::window::Id,
    std::path::PathBuf,
    tempfile::TempDir,
) {
    // Messages records nothing until the logger is installed.
    let _ = crate::diagnostics::init_logging();
    let (mut app, main) = app();
    let dir = tempfile::tempdir().unwrap();
    let mut workspace = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &[],
    );
    let project = workspace.document_state.projects.remove(0);
    let id = project.id;
    app.document_state.projects.push(project);
    let path = dir.path().join("ProjectA.snxpcb");
    let _ = app.update(Message::UpdatePcb(UpdatePcbMsg::NewPcbPathChecked {
        project: id,
        path: path.clone(),
        exists: Ok(false),
        rules: Some(profile.pcb(profile.default_layers())),
        fab: profile.fab_template(),
        setup_summary: None,
    }));
    assert_eq!(app.active_tab_path().as_deref(), Some(path.as_path()));
    (app, main, path, dir)
}

fn tool_cursor(app: &Signex) -> Option<signex_types::pcb::Point> {
    app.interaction_state
        .pcb_tool
        .as_ref()
        .and_then(|s| s.cursor)
}

fn messages_panel() -> Vec<String> {
    crate::diagnostics::recent_entries()
        .into_iter()
        .map(|entry| entry.message)
        .collect()
}

/// Arm `command` as a pick in `window` (`None`: the main window) does.
fn arm_in(app: &mut Signex, command: &str, window: Option<iced::window::Id>) {
    let id = crate::keymap::AppCommandId::new(command).expect("a command");
    let args = crate::app::command::CommandArgs::none();
    let _ = app.dispatch_command(&id, args, window);
    assert!(app.interaction_state.pcb_tool.is_some(), "{command} armed");
}

/// Where the probe arms its tools and where its pointer moves and clicks.
struct Probe {
    label: &'static str,
    /// The window the tools are armed in (`None`: main).
    armed_in: Option<iced::window::Id>,
    /// The window whose view takes the pointer.
    view: iced::window::Id,
    canvas: iced::Rectangle,
    /// Lay the view out before arming, so its camera fits first.
    settle: bool,
}

/// With Polygon Pour armed the cursor follows the pointer, and with Via
/// armed a click places one via on the board at `path`.
fn follows_and_places(app: &mut Signex, path: &std::path::Path, probe: &Probe) {
    let label = probe.label;
    let mut ev = EventLoop::new();
    let canvas = probe.canvas;
    let a = Point::new(canvas.center_x(), canvas.center_y());
    let b = Point::new(canvas.center_x() + 120.0, canvas.center_y() + 60.0);
    if probe.settle {
        ev.move_to(app, probe.view, a);
        ev.move_to(app, probe.view, a);
    }
    arm_in(app, "place_board_polygon_pour", probe.armed_in);
    ev.move_to(app, probe.view, a);
    let at_a = tool_cursor(app);
    ev.move_to(app, probe.view, b);
    let at_b = tool_cursor(app);
    assert!(
        at_a.is_some() && at_b.is_some() && at_a != at_b,
        "{label}: the cursor did not follow the pointer: {at_a:?} then {at_b:?}; \
         messages {:?}; Messages panel {:?}",
        ev.messages,
        messages_panel()
    );
    let before = app
        .document_state
        .pcb_board(path)
        .map_or(0, |board| board.vias.len());
    arm_in(app, "place_board_via", probe.armed_in);
    ev.click(app, probe.view, a, Button::Left);
    let vias = app
        .document_state
        .pcb_board(path)
        .map_or(0, |board| board.vias.len());
    assert_eq!(
        vias,
        before + 1,
        "{label}: the click placed no via; messages {:?}; Messages panel {:?}",
        ev.messages,
        messages_panel()
    );
}

#[test]
fn a_tool_on_a_board_added_from_the_setup_follows_the_pointer_and_places() {
    for profile in SetupProfile::ALL {
        let (mut app, main, path, _dir) = app_with_added_board(profile);
        let probe = Probe {
            label: profile.token(),
            armed_in: None,
            view: main,
            canvas: app.canvas_bounds(),
            settle: true,
        };
        follows_and_places(&mut app, &path, &probe);
    }
}

/// The tab of `path` moved to a window of its own.
fn undock(app: &mut Signex, path: &std::path::Path) -> iced::window::Id {
    let index = app
        .document_state
        .tabs
        .iter()
        .position(|t| t.path == path)
        .expect("the tab");
    let before: Vec<iced::window::Id> = app.ui_state.windows.keys().copied().collect();
    let _ = app.update(Message::Window(crate::app::WindowMsg::UndockTab(index)));
    let window = *app
        .ui_state
        .windows
        .keys()
        .find(|id| !before.contains(id))
        .expect("a window");
    let _ = app.update(Message::Window(crate::app::WindowMsg::UndockedTabOpened {
        path: path.to_path_buf(),
        id: window,
    }));
    window
}

fn window_canvas(app: &Signex, window: iced::window::Id) -> iced::Rectangle {
    app.canvas_bounds_sized(Some(window), (WINDOW.width, WINDOW.height))
}

/// Probe 1: the added board undocked; its tools armed and clicked there.
#[test]
fn probe_an_added_board_in_an_undocked_window() {
    let (mut app, _main, path, _dir) = app_with_added_board(SetupProfile::Hdi);
    let window = undock(&mut app, &path);
    let probe = Probe {
        label: "armed and clicked in the undocked window",
        armed_in: Some(window),
        view: window,
        canvas: window_canvas(&app, window),
        settle: true,
    };
    follows_and_places(&mut app, &path, &probe);
}

/// The Messages lines `act` adds: only entries after a mark taken first, so
/// a test running beside it cannot answer for it.
fn lines_said(app: &mut Signex, act: impl FnOnce(&mut Signex)) -> Vec<String> {
    let mark = crate::diagnostics::newest_entry_id();
    act(app);
    crate::diagnostics::entries_since(mark)
        .entries
        .into_iter()
        .map(|entry| entry.message.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

/// `command` from main's keyboard arms nothing, and Messages carries a line
/// with `why`.
fn keyboard_refusal_says(app: &mut Signex, command: &str, why: &str) {
    let id = crate::keymap::AppCommandId::new(command).expect("a command");
    let lines = lines_said(app, |app| {
        let _ = app.dispatch_command(&id, crate::app::command::CommandArgs::none(), None);
    });
    assert!(
        app.interaction_state.pcb_tool.is_none(),
        "main shows no board, so nothing arms there"
    );
    let line = format!("Command: {command} did nothing: {why}");
    assert!(
        lines.iter().any(|said| said.contains(&line)),
        "Messages says {why:?}: {lines:?}"
    );
}

/// A tool picked by its message, past the command gate (the bar's row, a
/// form), arms nothing in main with no board there, and says `why`.
fn picked_tool_refusal_says(app: &mut Signex, why: &str) {
    let pick = crate::app::PcbMsg::PlaceToolPicked(crate::app::pcb_tools::BoardPlaceTool::Via);
    let lines = lines_said(app, |app| {
        let _ = app.update(Message::Pcb(pick));
    });
    assert!(app.interaction_state.pcb_tool.is_none(), "nothing arms");
    assert!(
        lines.iter().any(|said| said.contains(why)),
        "Messages says {why:?}: {lines:?}"
    );
}

/// No board open anywhere: the pick says so in the gate's words.
#[test]
fn a_tool_picked_with_no_board_open_says_none_is_open() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _main) = app();
    picked_tool_refusal_says(&mut app, "No PCB is open");
}

/// The board undocked: the pick in main says it is in another window.
#[test]
fn a_tool_picked_while_the_board_is_in_another_window_says_so() {
    let (mut app, _main, path, _dir) = app_with_added_board(SetupProfile::Hdi);
    let _window = undock(&mut app, &path);
    picked_tool_refusal_says(&mut app, "The board is open in another window.");
}

/// Probe 1b: the board undocked, a board tool asked for from main's
/// keyboard. Main shows no board, so nothing arms; Messages says the board
/// is in another window (#3848).
#[test]
fn a_board_tool_asked_for_while_the_board_is_in_another_window_says_so() {
    let (mut app, _main, path, _dir) = app_with_added_board(SetupProfile::Hdi);
    let _window = undock(&mut app, &path);
    keyboard_refusal_says(
        &mut app,
        "place_board_polygon_pour",
        "The board is open in another window. Use the tool there, or open the board in this window.",
    );
}

/// A read-only board in main and another board undocked: a board tool from
/// main's keyboard keeps the gate's words. Main shows a board, so the
/// other window is not the reason (#3848).
#[test]
fn a_board_tool_on_a_read_only_board_in_main_keeps_the_gates_words() {
    let (mut app, _main, first, _dir) = app_with_added_board(SetupProfile::Hdi);
    let _window = undock(&mut app, &first);
    // A project holds one board: the second board is another project's.
    let other = tempfile::tempdir().unwrap();
    let mut workspace = crate::app::handlers::menu::export::tests::app_workspace(
        &other.path().to_string_lossy(),
        &[],
    );
    let mut project = workspace.document_state.projects.remove(0);
    // The first project was minted by another app's counter: take an id
    // no project of this app holds.
    let id = loop {
        let id = app.document_state.mint_project_id();
        if app.document_state.project_by_id(id).is_none() {
            break id;
        }
    };
    project.id = id;
    app.document_state.projects.push(project);
    let second = other.path().join("ProjectB.snxpcb");
    let profile = SetupProfile::Hdi;
    let _ = app.update(Message::UpdatePcb(UpdatePcbMsg::NewPcbPathChecked {
        project: id,
        path: second.clone(),
        exists: Ok(false),
        rules: Some(profile.pcb(profile.default_layers())),
        fab: profile.fab_template(),
        setup_summary: None,
    }));
    assert_eq!(app.active_tab_path().as_deref(), Some(second.as_path()));
    assert!(app.window_shows_board(None), "main shows the second board");
    assert!(
        app.board_shown_in_another_window(None),
        "the first board is in the undocked window"
    );
    let mut board = app
        .document_state
        .pcb_board(&second)
        .expect("a board")
        .clone();
    board.unknown.newer_minor_source = Some("snxpcb/1.99".into());
    *app.document_state
        .board_engine_mut(&second)
        .expect("an engine") = signex_engine::pcb::BoardEngine::new(board, 1);

    let id = crate::keymap::AppCommandId::new("place_board_via").expect("a command");
    let lines = lines_said(&mut app, |app| {
        let _ = app.dispatch_command(&id, crate::app::command::CommandArgs::none(), None);
    });
    let said: Vec<&String> = lines
        .iter()
        .filter(|line| line.contains("place_board_via"))
        .collect();
    assert!(
        said.iter()
            .any(|line| line.contains("or the board is read-only")),
        "{lines:?}"
    );
    assert!(
        !said.iter().any(|line| line.contains("another window")),
        "{lines:?}"
    );
}

/// No board open anywhere: the refusal keeps its old text.
#[test]
fn a_board_tool_asked_for_with_no_board_open_says_none_is_open() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _main) = app();
    keyboard_refusal_says(
        &mut app,
        "place_board_via",
        "No PCB is open, or the board is read-only",
    );
}

/// Probe 2: Add PCB while an undocked schematic window is the acting one.
#[test]
fn probe_add_pcb_while_another_window_acts() {
    let (mut app, main) = app();
    let sheet = app.active_tab_path().expect("the sheet");
    let other = undock(&mut app, &sheet);
    let dir = tempfile::tempdir().unwrap();
    let mut workspace = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &[],
    );
    let profile = SetupProfile::Hdi;
    let mut project = workspace.document_state.projects.remove(0);
    project.data.project_defaults.pcb = Some(profile.pcb(profile.default_layers()));
    let id = project.id;
    app.document_state.projects.push(project);
    let path = dir.path().join("ProjectA.snxpcb");
    // Add PCB is asked in the other window; its path check lands as a task
    // result, which no window scopes.
    let _ = app.run_in_window_document(other, |app| app.add_pcb(Some(id)));
    let _ = app.update(Message::UpdatePcb(UpdatePcbMsg::NewPcbPathChecked {
        project: id,
        path: path.clone(),
        exists: Ok(false),
        rules: Some(profile.pcb(profile.default_layers())),
        fab: profile.fab_template(),
        setup_summary: None,
    }));
    assert!(
        app.document_state.pcb_board(&path).is_some(),
        "the board opened"
    );
    let tabs: Vec<_> = app
        .document_state
        .tabs
        .iter()
        .map(|t| t.path.clone())
        .collect();
    assert_eq!(
        app.active_tab_path().as_deref(),
        Some(path.as_path()),
        "main does not show the added board; tabs {tabs:?}, active {}, windows {:?}",
        app.document_state.active_tab,
        app.ui_state.windows.keys().collect::<Vec<_>>()
    );
    let probe = Probe {
        label: "added while another window acts",
        armed_in: None,
        view: main,
        canvas: app.canvas_bounds(),
        settle: true,
    };
    follows_and_places(&mut app, &path, &probe);
}

/// Probe 3: the tool armed and used before any frame laid the canvas out,
/// the first frame at zero size.
#[test]
fn probe_a_canvas_whose_camera_never_fit() {
    let (mut app, main, path, _dir) = app_with_added_board(SetupProfile::Hdi);
    let mut renderer = crate::layout_probe::headless_renderer();
    let ui = iced_runtime::UserInterface::build(
        app.view(main),
        Size::ZERO,
        iced_runtime::user_interface::Cache::default(),
        &mut renderer,
    );
    drop(ui.into_cache());
    let probe = Probe {
        label: "no fit before the first pointer move",
        armed_in: None,
        view: main,
        canvas: app.canvas_bounds(),
        settle: false,
    };
    follows_and_places(&mut app, &path, &probe);
}

/// Probe 4: the project written to disk, opened from there, then Add PCB.
#[test]
fn probe_add_pcb_in_a_project_opened_from_disk() {
    let (mut app, main) = app();
    let dir = tempfile::tempdir().unwrap();
    let mut workspace = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &[],
    );
    let mut project = workspace.document_state.projects.remove(0);
    let profile = SetupProfile::Hdi;
    project.data.project_defaults.pcb = Some(profile.pcb(profile.default_layers()));
    signex_types::project::write_project(&project.path, &project.data).expect("written");
    let _ = app
        .open_document_path(project.path.clone())
        .expect("the project opens");
    let id = app
        .document_state
        .projects
        .iter()
        .find(|p| p.path == project.path)
        .expect("loaded")
        .id;
    let path = dir.path().join("ProjectA.snxpcb");
    let _ = app.update(Message::UpdatePcb(UpdatePcbMsg::NewPcbPathChecked {
        project: id,
        path: path.clone(),
        exists: Ok(false),
        rules: None,
        fab: profile.fab_template(),
        setup_summary: None,
    }));
    assert_eq!(app.active_tab_path().as_deref(), Some(path.as_path()));
    let probe = Probe {
        label: "project opened from disk",
        armed_in: None,
        view: main,
        canvas: app.canvas_bounds(),
        settle: true,
    };
    follows_and_places(&mut app, &path, &probe);
}

/// #3848 (Caner, 2026-12-12, "drop any click"): a click that arrives with
/// a fit of the board pending fits the view and still reaches the tool when
/// the view did not move; a click whose fit moved the view is dropped, as
/// the user aimed at the frame drawn before it, and the next click places.
/// A pointer move always goes through.
#[test]
fn a_click_a_fit_moved_the_view_under_is_dropped_and_one_it_kept_places() {
    let (mut app, main, path, _dir) = app_with_added_board(SetupProfile::Hdi);
    let mut ev = EventLoop::new();
    let canvas = app.canvas_bounds();
    let a = Point::new(canvas.center_x(), canvas.center_y());
    ev.move_to(&mut app, main, a);
    ev.move_to(&mut app, main, a);
    arm_in(&mut app, "place_board_via", None);
    app.interaction_state.pcb_canvas.fit_to_board();
    ev.frame(&mut app, main, a, press(Button::Left));
    ev.frame(&mut app, main, a, release(Button::Left));
    let vias = |app: &Signex| {
        app.document_state
            .pcb_board(&path)
            .map_or(0, |b| b.vias.len())
    };
    assert_eq!(
        vias(&app),
        1,
        "a fit that kept the view used the click up: {:?}",
        ev.messages
    );

    // The view panned away, then a fit queued: the press that fits it back
    // is dropped, and the next click places.
    app.interaction_state.pcb_canvas.pan_by(240.0, 0.0);
    app.interaction_state.pcb_canvas.fit_to_board();
    let c = Point::new(a.x + 40.0, a.y + 40.0);
    ev.frame(&mut app, main, c, press(Button::Left));
    ev.frame(&mut app, main, c, release(Button::Left));
    assert_eq!(
        vias(&app),
        1,
        "a press that moved the view placed: {:?}",
        ev.messages
    );
    ev.click(&mut app, main, c, Button::Left);
    assert_eq!(vias(&app), 2, "the next click places: {:?}", ev.messages);

    app.interaction_state.pcb_canvas.fit_to_board();
    let b = Point::new(a.x + 120.0, a.y + 60.0);
    ev.messages.clear();
    ev.move_to(&mut app, main, b);
    assert!(
        ev.messages.iter().any(|m| matches!(
            m,
            Message::PcbCanvas(crate::pcb_canvas::PcbCanvasMsg::PointerMoved { .. })
        )),
        "the move was used up by the fit: {:?}",
        ev.messages
    );
}

/// #3848 (Caner, 2026-12-12): a right press whose fit moved the view is
/// dropped with its release, so it opens no menu and keeps the tool; the
/// next right-click ends the tool as usual.
#[test]
fn a_right_click_a_fit_moved_the_view_under_keeps_the_tool_and_opens_no_menu() {
    let (mut app, main, _path, _dir) = app_with_added_board(SetupProfile::Hdi);
    let mut ev = EventLoop::new();
    let canvas = app.canvas_bounds();
    let a = Point::new(canvas.center_x(), canvas.center_y());
    ev.move_to(&mut app, main, a);
    ev.move_to(&mut app, main, a);
    arm_in(&mut app, "place_board_via", None);
    app.interaction_state.pcb_canvas.pan_by(240.0, 0.0);
    app.interaction_state.pcb_canvas.fit_to_board();
    ev.frame(&mut app, main, a, press(Button::Right));
    ev.frame(&mut app, main, a, release(Button::Right));
    assert!(
        app.interaction_state.pcb_tool.is_some(),
        "the dropped right-click kept the tool: {:?}",
        ev.messages
    );
    assert!(app.interaction_state.context_menu.is_none(), "no menu");
    ev.click(&mut app, main, a, Button::Right);
    assert!(
        app.interaction_state.pcb_tool.is_none(),
        "the next right-click ends the tool: {:?}",
        ev.messages
    );
}

/// The added board and a sheet tiled side by side in the main window.
#[test]
fn probe_an_added_board_tiled_beside_a_sheet() {
    let (mut app, main, path, _dir) = app_with_added_board(SetupProfile::Hdi);
    let tile = crate::keymap::AppCommandId::new("tile_windows_vertically").expect("a command");
    let _ = app.dispatch_command(&tile, crate::app::command::CommandArgs::none(), None);
    assert!(app.tiled_pane_view().is_some(), "tiled");
    assert_eq!(app.active_tab_path().as_deref(), Some(path.as_path()));
    let probe = Probe {
        label: "tiled beside a sheet",
        armed_in: None,
        view: main,
        canvas: app.canvas_bounds(),
        settle: true,
    };
    follows_and_places(&mut app, &path, &probe);
}

/// The main window resized while the added board is shown.
#[test]
fn probe_an_added_board_after_a_window_resize() {
    let (mut app, main, path, _dir) = app_with_added_board(SetupProfile::Hdi);
    let mut ev = EventLoop::new();
    let canvas = app.canvas_bounds();
    let a = Point::new(canvas.center_x(), canvas.center_y());
    ev.move_to(&mut app, main, a);
    let _ = app.update(Message::Ui(crate::app::UiMsg::WindowResized(1100.0, 700.0)));
    ev.move_to(&mut app, main, a);
    let _ = app.update(Message::Ui(crate::app::UiMsg::WindowResized(
        WINDOW.width,
        WINDOW.height,
    )));
    let probe = Probe {
        label: "after a window resize",
        armed_in: None,
        view: main,
        canvas: app.canvas_bounds(),
        settle: true,
    };
    follows_and_places(&mut app, &path, &probe);
}

/// Caner's flow (#3848): New Project from the setup dialog on the HDI card
/// (8 layers), the writes landed, then Add PCB from the setup the project
/// stored, with the sheet tab showing. Via, Track and Polygon Pour all work.
#[test]
fn probe_the_setup_dialog_flow_on_hdi() {
    use crate::app::handlers::document_files::new_project::{
        NewProjectLayout, NewProjectPlan, RuleSeed, write_new_project_files_with,
    };
    let (mut app, main) = app();
    let dir = tempfile::tempdir().unwrap();
    let chosen = dir.path().join("HdiBoard.snxprj");
    let setup = signex_types::project::ProjectSetup::from_profile(SetupProfile::Hdi);
    assert_eq!(setup.pcb.copper_layers, 8);
    let plan = NewProjectPlan {
        layout: NewProjectLayout::InPlace,
        setup: Some(setup),
        ..Default::default()
    };
    let written =
        write_new_project_files_with(&chosen, &RuleSeed::default(), &plan).expect("written");
    let _ = app.update(Message::File(crate::app::FileMsg::NewProjectWritten {
        path: chosen.clone(),
        result: Ok(written.clone()),
        profile_writes: None,
        rules_from: None,
    }));
    let id = app
        .document_state
        .projects
        .iter()
        .find(|p| p.path == written)
        .expect("the project opened")
        .id;
    let stored = app
        .resolved_project_setup(id)
        .expect("the stored setup")
        .setup;
    let path = dir.path().join("HdiBoard.snxpcb");
    let _ = app.update(Message::UpdatePcb(UpdatePcbMsg::NewPcbPathChecked {
        project: id,
        path: path.clone(),
        exists: Ok(false),
        rules: Some(stored.pcb),
        fab: stored.fab,
        setup_summary: Some("HDI".into()),
    }));
    assert_eq!(
        app.active_tab_path().as_deref(),
        Some(path.as_path()),
        "the board shows; Messages panel {:?}",
        messages_panel()
    );
    let canvas = app.canvas_bounds();
    let probe = Probe {
        label: "setup dialog, HDI",
        armed_in: None,
        view: main,
        canvas,
        settle: true,
    };
    follows_and_places(&mut app, &path, &probe);

    let mut ev = EventLoop::new();
    let a = Point::new(canvas.center_x() - 100.0, canvas.center_y());
    let b = Point::new(canvas.center_x() + 100.0, canvas.center_y());
    arm_in(&mut app, "place_board_track", None);
    ev.click(&mut app, main, a, Button::Left);
    ev.click(&mut app, main, b, Button::Left);
    let segments = app
        .document_state
        .pcb_board(&path)
        .map_or(0, |board| board.segments.len());
    assert!(
        segments > 0,
        "setup dialog, HDI: Track placed nothing; messages {:?}; Messages panel {:?}",
        ev.messages,
        messages_panel()
    );
}
