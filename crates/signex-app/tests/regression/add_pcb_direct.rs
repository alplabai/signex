//! #3475 (Caner, 2026-12-02): Add PCB on a project with a setup makes the
//! board from that setup with no dialog, opens its tab and shows a toast
//! naming the setup, whose "Change…" opens the project's rules. "New PCB
//! with different setup…" opens the New PCB dialog from File ▸ New, the
//! Projects tree, the command palette and a bound key. Add PCB on a project
//! with no setup still opens the dialog.

use std::collections::VecDeque;
use std::path::PathBuf;

use signex_app::app::{
    CommandPaletteMsg, ContextMenuMsg, Message, ProjectTreeAction, SetupKind, Signex, TabKind,
    ToastMsg, UiMsg, UpdatePcbMsg,
};
use signex_app::keymap::{
    AppCommandId, ShortcutBinding, ShortcutBindingAction, ShortcutContext, ShortcutTrigger,
};
use signex_app::task_driver::TaskDriver;
use signex_i18n::RenderTranslatable as _;
use signex_types::project::{ProjectDefaults, ProjectSetup, SetupProfile};

use crate::document_setup::{add_project, board_at, copper, send};
use crate::menu_support::menu_row;

struct Rig {
    app: Signex,
    board: PathBuf,
    _tmp: tempfile::TempDir,
}

fn rig_with(defaults: ProjectDefaults) -> Rig {
    let _ = signex_app::diagnostics::init_logging();
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.document_state.setup_profiles.clear();
    add_project(&mut app, tmp.path(), "demo", defaults);
    Rig {
        app,
        board: tmp.path().join("demo.snxpcb"),
        _tmp: tmp,
    }
}

/// A project that saved the Advanced setup: 6 layers, 0.1 mm clearance.
fn with_setup() -> Rig {
    rig_with(ProjectSetup::from_profile(SetupProfile::Advanced).defaults())
}

/// Send `message` and run what it starts up to the new board. The task the
/// board's toast returns is its timeout, which a full drive would wait out,
/// so it is not run.
fn add(app: &mut Signex, message: Message) {
    let mut driver = TaskDriver::new();
    let mut queue = VecDeque::from([message]);
    while let Some(message) = queue.pop_front() {
        let board_made = matches!(
            message,
            Message::UpdatePcb(UpdatePcbMsg::NewPcbPathChecked { .. })
        );
        let task = app.update(message);
        if !board_made {
            queue.extend(driver.outputs(task).expect("the task ran"));
        }
    }
}

/// A UI message refreshes the panel context, which builds the Projects
/// tree; the project row's key.
fn tree_key(app: &mut Signex) -> signex_widgets::tree_view::TreeKey {
    send(
        app,
        Message::Ui(signex_app::app::UiMsg::GridPickerSelect(1.0)),
    );
    signex_widgets::tree_view::key_of(&app.document_view.panel_ctx.project_tree, &[0])
        .expect("the project row")
}

fn tree(action: ProjectTreeAction) -> Message {
    Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(action))
}

/// The board was made from the Advanced setup with no dialog, its tab is
/// the active one, and one toast names the board and the setup.
fn assert_made_from_the_setup(rig: &Rig) {
    let app = &rig.app;
    assert!(app.ui_state.document_setup.is_none(), "no dialog");
    let board = board_at(app, &rig.board).expect("the board");
    assert_eq!(copper(board), 6, "the project's Advanced layers");
    assert_eq!(board.setup.as_ref().map(|s| s.clearance), Some(0.1));
    let docs = &app.document_state;
    assert_eq!(
        docs.tabs[docs.active_tab].path, rig.board,
        "its tab is open"
    );
    assert_eq!(
        docs.projects[0].data.pcb_file.as_deref(),
        Some("demo.snxpcb")
    );
    assert!(!rig.board.exists(), "nothing written before Save");
    let shown = app.ui_state.toasts.shown();
    assert_eq!(shown.len(), 1, "one toast");
    let text = shown[0]
        .text
        .render_en_us()
        .replace(['\u{2068}', '\u{2069}'], "");
    assert!(
        text.starts_with("demo.snxpcb created from project setup: "),
        "{text}"
    );
    assert!(text.contains("6 layers"), "{text}");
    assert!(text.contains("0.1 mm clearance"), "{text}");
    assert!(shown[0].opens.is_some(), "it offers Change…");
    assert!(shown[0].undo.is_none(), "it offers no Undo");
}

#[test]
fn add_pcb_from_file_new_makes_the_board_from_the_project_setup() {
    let mut rig = with_setup();
    add(&mut rig.app, menu_row("new_pcb_document"));
    assert_made_from_the_setup(&rig);
}

#[test]
fn add_pcb_from_the_projects_tree_makes_the_board_from_the_project_setup() {
    let mut rig = with_setup();
    let key = tree_key(&mut rig.app);
    add(&mut rig.app, tree(ProjectTreeAction::AddNewPcb(key)));
    assert_made_from_the_setup(&rig);
}

/// Update PCB's Create PCB (no board yet) takes Add PCB's path: the board
/// from the project setup, with the same toast, and the dialog reads it.
#[test]
fn update_pcbs_create_pcb_makes_the_board_from_the_project_setup() {
    let mut rig = with_setup();
    let project = rig.app.document_state.projects[0].id;
    send(
        &mut rig.app,
        Message::from(UpdatePcbMsg::RequestedForProject(project)),
    );
    let state = rig.app.ui_state.update_pcb.as_ref().expect("Update PCB");
    assert!(state.lacks_board(), "it offers Create PCB");
    add(
        &mut rig.app,
        Message::from(UpdatePcbMsg::CreatePcbRequested),
    );
    assert_made_from_the_setup(&rig);
    let state = rig.app.ui_state.update_pcb.as_ref().expect("Update PCB");
    assert_eq!(state.board(), Some(rig.board.as_path()), "it has its board");
}

/// Update PCB's Create PCB on a project with no setup opens the New PCB
/// dialog, as Add PCB does.
#[test]
fn update_pcbs_create_pcb_without_a_project_setup_opens_the_dialog() {
    let mut rig = rig_with(ProjectDefaults::default());
    let project = rig.app.document_state.projects[0].id;
    send(
        &mut rig.app,
        Message::from(UpdatePcbMsg::RequestedForProject(project)),
    );
    send(
        &mut rig.app,
        Message::from(UpdatePcbMsg::CreatePcbRequested),
    );
    assert_dialog_and_nothing_made(&rig, "Update PCB ▸ Create PCB");
}

/// The toast's "Change…" closes it and opens the project's Rules tab.
#[test]
fn the_toasts_change_link_opens_the_projects_rules() {
    let mut rig = with_setup();
    add(&mut rig.app, menu_row("new_pcb_document"));
    let toast = rig.app.ui_state.toasts.shown()[0].id;
    send(
        &mut rig.app,
        Message::Ui(UiMsg::Toast(ToastMsg::LinkPressed(toast))),
    );
    assert!(
        rig.app.ui_state.toasts.shown().is_empty(),
        "the toast closes"
    );
    let project = rig.app.document_state.projects[0].id;
    let docs = &rig.app.document_state;
    assert!(
        matches!(docs.tabs[docs.active_tab].kind, TabKind::Rules(id) if id == project),
        "the Rules tab of the project is in view"
    );
}

/// The dialog is open for the fixture's project and nothing is made.
fn assert_dialog_and_nothing_made(rig: &Rig, entry: &str) {
    let app = &rig.app;
    let state = app.ui_state.document_setup.as_ref();
    let state = state.unwrap_or_else(|| panic!("{entry}: no dialog"));
    assert_eq!(state.kind, SetupKind::Pcb, "{entry}");
    assert_eq!(Some(state.project), app.document_state.active_project);
    assert!(board_at(app, &rig.board).is_none(), "{entry}: no board");
    assert!(
        app.document_state.projects[0].data.pcb_file.is_none(),
        "{entry}"
    );
    assert!(app.ui_state.toasts.shown().is_empty(), "{entry}: no toast");
}

/// Bind `Ctrl+Alt+F10` to New PCB with different setup… and press it.
fn press_a_bound_key(app: &mut Signex) {
    let ShortcutTrigger::KeySequence(mut strokes) = ShortcutTrigger::parse("Ctrl+Alt+F10").unwrap()
    else {
        panic!("a key");
    };
    let profiles = &mut app.ui_state.keymap_profiles;
    profiles
        .active_profile_mut()
        .bindings
        .push(ShortcutBinding {
            action: ShortcutBindingAction::Command(
                AppCommandId::new("new_pcb_with_different_setup").unwrap(),
            ),
            context: ShortcutContext::Global,
            triggers: vec![ShortcutTrigger::KeySequence(strokes.clone())],
            platform: None,
        });
    app.ui_state.active_keymap = app.ui_state.keymap_profiles.compile_active().into();
    send(
        app,
        Message::Ui(UiMsg::KeymapStroke {
            window: None,
            stroke: strokes.remove(0),
        }),
    );
}

fn palette(app: &mut Signex, query: &str) {
    send(app, Message::CommandPalette(CommandPaletteMsg::Open));
    send(
        app,
        Message::CommandPalette(CommandPaletteMsg::QueryChanged(query.into())),
    );
    send(
        app,
        Message::CommandPalette(CommandPaletteMsg::ExecuteSelected),
    );
}

/// New PCB with different setup… opens the dialog, on a project with a
/// setup, from every entry point; nothing is made until Create.
#[test]
fn new_pcb_with_different_setup_opens_the_dialog_from_every_entry_point() {
    type Entry = (&'static str, fn(&mut Signex));
    let entries: [Entry; 4] = [
        ("File/New/PCB with Different Setup…", |app| {
            send(app, menu_row("new_pcb_with_different_setup"))
        }),
        (
            "Projects ▸ Add New ▸ PCB with different setup…",
            |app| {
                let key = tree_key(app);
                send(
                    app,
                    tree(ProjectTreeAction::AddNewPcbWithDifferentSetup(key)),
                )
            },
        ),
        ("palette", |app| palette(app, "PCB with different setup")),
        ("a bound key", press_a_bound_key),
    ];
    for (entry, press) in entries {
        let mut rig = with_setup();
        press(&mut rig.app);
        assert_dialog_and_nothing_made(&rig, entry);
    }
}

/// A project with no setup: Add PCB opens the dialog, as before #3475.
/// One way to ask for a new board: its label and the messages it sends.
type AddPcbEntry = (&'static str, fn(&mut Signex));

#[test]
fn add_pcb_without_a_project_setup_opens_the_dialog() {
    let entries: [AddPcbEntry; 2] = [
        ("File/New/PCB", |app| {
            send(app, menu_row("new_pcb_document"))
        }),
        ("Projects ▸ Add New ▸ PCB", |app| {
            let key = tree_key(app);
            send(app, tree(ProjectTreeAction::AddNewPcb(key)))
        }),
    ];
    for (entry, press) in entries {
        let mut rig = rig_with(ProjectDefaults::default());
        press(&mut rig.app);
        assert_dialog_and_nothing_made(&rig, entry);
    }
}

/// #3519: a project whose stored board rules the dialog would not create
/// (a via drill as wide as the via) gets the dialog, not a board made from
/// them, even with every task Add PCB starts run.
#[test]
fn add_pcb_with_stored_board_rules_in_error_opens_the_dialog() {
    let mut defaults = ProjectSetup::from_profile(SetupProfile::Advanced).defaults();
    let pcb = defaults.pcb.as_mut().expect("the stored board rules");
    pcb.via_drill_mm = pcb.via_diameter_mm;
    let mut rig = rig_with(defaults);
    add(&mut rig.app, menu_row("new_pcb_document"));
    assert_dialog_and_nothing_made(&rig, "File/New/PCB, drill as wide as the via");
}

/// A second Add PCB is refused: the project holds one board (#1312).
#[test]
fn a_second_add_pcb_is_refused_and_shows_no_second_toast() {
    let mut rig = with_setup();
    add(&mut rig.app, menu_row("new_pcb_document"));
    let tabs = rig.app.document_state.tabs.len();
    add(&mut rig.app, menu_row("new_pcb_document"));
    assert_eq!(rig.app.document_state.tabs.len(), tabs);
    assert!(rig.app.document_view.error_notice.is_some(), "it says why");
    assert_eq!(rig.app.ui_state.toasts.shown().len(), 1, "no second toast");
}
