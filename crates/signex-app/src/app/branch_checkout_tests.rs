//! #3076 (Caner, 2026-11-27): the app is modal while a branch switch's
//! checkout runs. Real messages go through `Signex::update` during a
//! checkout: a write is refused and never replayed, a task's completion and
//! a quit are held and run after it, and the switch's own result runs.

use std::path::{Path, PathBuf};

use signex_library::RowId;
use signex_vcs::change::{BranchTarget, SwitchRefusal};

use super::{DuringCheckout, during_checkout};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::project_git::{SwitchRequest, SwitchSurface};
use crate::app::state::ProjectId;
use crate::app::{
    FileMsg, Message, RenameDialogState, RenameMsg, Signex, TextEditMsg, UiMsg, WindowMsg,
};
use crate::library::LibraryMessage;
use crate::library::messages::EditorMsg;
use crate::library::stock_copy::StockCopyMsg;
use crate::task_driver::TaskDriver;
use crate::test_scope::OwnLines;

/// A project `P` in a folder of its own, its file, a sheet and a library on
/// disk, with a checkout to `other` running.
struct Fixture {
    app: Signex,
    id: ProjectId,
    root: PathBuf,
    _tmp: tempfile::TempDir,
}

const ON_DISK: &str = "as the checkout left it";
const REFUSED: &str = "Not done: a branch switch was running";

fn checking_out() -> Fixture {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().expect("a folder");
    let root = tmp.path().join("work");
    std::fs::create_dir_all(root.join("lib")).expect("the folders");
    let mut app = app_workspace(&root.to_string_lossy(), &["a.snxsch"]);
    let id = app.document_state.projects[0].id;
    let project = app.document_state.projects[0].path.clone();
    for file in [
        project.clone(),
        root.join("lib/parts.snxlib"),
        root.join("a.snxsch"),
    ] {
        std::fs::write(&file, ON_DISK).expect("a file");
    }
    app.document_state.mark_document_dirty(&project);
    app.document_state.branch_switch = Some(root.clone());
    app.begin_checkout("other".to_string());
    Fixture {
        app,
        id,
        root,
        _tmp: tmp,
    }
}

fn held(app: &Signex) -> usize {
    (app.interaction_state.branch_checkout.as_ref()).map_or(0, |checkout| checkout.held.len())
}

fn unchanged(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| text == ON_DISK)
}

fn library(fx: &Fixture) -> PathBuf {
    fx.root.join("lib/parts.snxlib")
}

/// The lines this test's thread logged: other tests running at the same
/// time do not move it.
fn said() -> u64 {
    crate::diagnostics::said_on_this_thread()
}

fn files_unchanged(fx: &Fixture, what: &str) {
    let project = fx.app.document_state.projects[0].path.clone();
    assert!(unchanged(&project), "{what}: the project file");
    assert!(unchanged(&library(fx)), "{what}: the library");
    assert!(unchanged(&fx.root.join("a.snxsch")), "{what}: the sheet");
}

/// Send `message` through `update` during the checkout: it is sorted as
/// refused, nothing is held, what `update` returns runs to the end, and the
/// files are as the checkout left them.
fn assert_refused(fx: &mut Fixture, message: Message, what: &str) {
    assert_eq!(
        during_checkout(&message),
        DuringCheckout::Refuse,
        "{what}: {message:?}"
    );
    let before = held(&fx.app);
    let task = fx.app.update(message);
    TaskDriver::new()
        .settle(&mut fx.app, task)
        .expect("the tasks settle");
    assert_eq!(held(&fx.app), before, "{what} is not held");
    files_unchanged(fx, what);
}

/// The checkout reports back (a refusal of the switch): what it hands back
/// runs through `update` to the end.
fn finish(fx: &mut Fixture) {
    let task = fx.app.finish_branch_switch(
        SwitchSurface::ProjectTab(fx.id),
        Err(SwitchRefusal::WouldOverwrite),
    );
    TaskDriver::new()
        .settle(&mut fx.app, task)
        .expect("the tasks settle");
    assert!(fx.app.interaction_state.branch_checkout.is_none());
}

fn library_writes(fx: &Fixture) -> [Message; 3] {
    let row = || RowId::from_uuid(uuid::Uuid::now_v7());
    [
        Message::Library(LibraryMessage::BrowserCellCommit {
            library_path: library(fx),
            table: "R".to_string(),
            row_id: row(),
            column: "Value".to_string(),
        }),
        Message::Library(LibraryMessage::EditorEvent {
            library_path: library(fx),
            table: "R".to_string(),
            row_id: row(),
            msg: EditorMsg::SaveDraft,
        }),
        Message::Library(LibraryMessage::StockCopy(StockCopyMsg::TargetPicked(
            library(fx),
        ))),
    ]
}

#[test]
fn the_switch_result_runs_completions_and_quits_wait_and_writes_are_refused() {
    let window = iced::window::Id::unique();
    let run = [
        Message::Ui(UiMsg::Noop),
        Message::Window(WindowMsg::WindowResizedFor(window, 800.0, 600.0)),
        Message::Window(WindowMsg::WindowFocused(window)),
    ];
    for message in run {
        assert_eq!(
            during_checkout(&message),
            DuringCheckout::Run,
            "{message:?}"
        );
    }
    let hold = [
        Message::Window(WindowMsg::QuitRequested),
        Message::Window(WindowMsg::WindowCloseRequested(window)),
        Message::Window(WindowMsg::CloseMainWindow),
        Message::Window(WindowMsg::NativeMenuFailed("boom".into())),
    ];
    for message in hold {
        assert_eq!(
            during_checkout(&message),
            DuringCheckout::Hold,
            "{message:?}"
        );
    }
    let refuse = [
        Message::File(FileMsg::Save),
        Message::Rename(RenameMsg::Submit),
        Message::TextEdit(TextEditMsg::Submit),
    ];
    for message in refuse {
        assert_eq!(
            during_checkout(&message),
            DuringCheckout::Refuse,
            "{message:?}"
        );
    }
}

/// A library cell commit, a Component editor save and a stock copy during
/// the checkout are refused, never replayed: after the checkout has
/// reported back the files are as it left them. Messages says so once.
#[test]
fn library_writes_during_the_checkout_are_refused_and_not_replayed() {
    let mut fx = checking_out();
    let before = said();
    let caught = OwnLines::begin();
    for message in library_writes(&fx) {
        assert_refused(&mut fx, message, "a library write");
    }
    assert_refused(&mut fx, Message::File(FileMsg::Save), "Save");
    assert_eq!(said(), before + 1, "one line for the checkout");
    let newest = caught.lines();
    assert!(
        newest.iter().any(|entry| entry.message.contains(REFUSED)),
        "the line says why"
    );

    finish(&mut fx);

    files_unchanged(&fx, "after the checkout");
}

/// A project-tree rename during the checkout is refused and not replayed:
/// the sheet stays where it was after the checkout has reported back.
#[test]
fn a_project_tree_rename_during_the_checkout_is_refused_and_not_replayed() {
    let mut fx = checking_out();
    let sheet = fx.root.join("a.snxsch");
    fx.app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: sheet.clone(),
        tree_path: vec![0, 0],
        buffer: "b".to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    assert_refused(&mut fx, Message::Rename(RenameMsg::Submit), "a rename");

    finish(&mut fx);

    assert!(unchanged(&sheet), "the sheet is where it was");
    assert!(!fx.root.join("b.snxsch").exists(), "no renamed file");
}

/// The completion of a task started before the switch is held and lands
/// once the checkout has reported back.
#[test]
fn a_completion_during_the_checkout_lands_after_it() {
    let mut fx = checking_out();
    let _ = fx
        .app
        .update(Message::Window(WindowMsg::NativeMenuFailed("boom".into())));
    assert_eq!(held(&fx.app), 1, "held");
    assert!(!fx.app.native_menu.has_failed(), "not yet");

    finish(&mut fx);

    assert!(fx.app.native_menu.has_failed(), "it landed");
}

/// A quit during the checkout waits for it; then its unsaved-changes prompt
/// runs (the project has unsaved edits).
#[test]
fn a_quit_during_the_checkout_runs_its_prompt_after_it() {
    let mut fx = checking_out();
    let _ = fx.app.update(Message::Window(WindowMsg::QuitRequested));
    assert_eq!(held(&fx.app), 1, "held");
    assert!(fx.app.ui_state.app_quit_confirm.is_none(), "no prompt yet");

    let released = fx.app.end_checkout();
    let messages = TaskDriver::new()
        .outputs(released)
        .expect("the held messages");
    assert_eq!(messages.len(), 1, "the quit, and only it");
    for message in messages {
        let _ = fx.app.update(message);
    }

    assert!(
        fx.app.ui_state.app_quit_confirm.is_some(),
        "the unsaved-changes prompt runs after the checkout"
    );
}

/// The per-save guard behind the modal state compares under the identity
/// rule: another spelling of the repository's folder is refused too.
#[test]
fn a_save_under_another_spelling_of_the_repository_is_refused() {
    let mut fx = checking_out();
    let _ = fx.app.end_checkout();
    let other = PathBuf::from(fx.root.to_string_lossy().to_uppercase());
    assert_ne!(other, fx.root, "fixture: another spelling");
    fx.app.document_state.branch_switch = Some(other);
    let Err(refused) = fx.app.begin_project_save(fx.id) else {
        panic!("the save is refused");
    };
    assert!(refused.to_string().contains("branch switch"), "{refused}");
    files_unchanged(&fx, "another spelling");
}

/// When the checkout reports back the app is modal no longer: the overlay
/// goes.
#[test]
fn the_overlay_shows_while_the_checkout_runs_and_goes_after_it() {
    let mut fx = checking_out();
    let window = iced::window::Id::unique();
    let size = iced::Size::new(1200.0, 800.0);
    let texts = |app: &Signex| -> Vec<String> {
        crate::layout_probe::lay_out_texts(app.view(window), size)
            .into_iter()
            .map(|laid_out| laid_out.text)
            .collect()
    };
    let title = signex_i18n::I18n::en_us()
        .message(signex_i18n::ids::PROJECT_VCS_SWITCHING_TITLE, &[])
        .into_string();
    assert!(texts(&fx.app).contains(&title), "the overlay is shown");

    finish(&mut fx);

    assert!(fx.app.checkout_branch().is_none());
    assert!(!texts(&fx.app).contains(&title), "the overlay is gone");
}

/// A switch does not start while a job that writes files runs: the app
/// would be modal while the job's result waited behind the checkout.
#[test]
fn a_switch_does_not_start_while_a_write_is_running() {
    let tmp = tempfile::tempdir().expect("a folder");
    let root = tmp.path().join("work");
    let mut app = app_workspace(&root.to_string_lossy(), &["a.snxsch"]);
    let id = app.document_state.projects[0].id;
    let asked_by = app.command_subject();
    app.library
        .stock_copies_in_flight
        .insert(root.join("lib/parts.snxlib"), asked_by);

    let _ = app.request_branch_switch(SwitchRequest {
        surface: SwitchSurface::ProjectTab(id),
        root: root.clone(),
        target: BranchTarget::Local("other".into()),
    });

    assert!(app.document_state.branch_switch.is_none(), "not started");
    assert!(app.interaction_state.branch_checkout.is_none(), "not modal");
}

/// A Project tab edit during the checkout is refused and not replayed: the
/// project's data is as it was after the checkout has reported back.
#[test]
fn a_project_tab_edit_during_the_checkout_is_refused_and_not_replayed() {
    let mut fx = checking_out();
    let edit = Message::Project(crate::app::ProjectMsg::Tab(
        crate::app::ProjectTabMsg::ExtensionDataEdited {
            project_id: fx.id,
            extension: "sample".into(),
            value: serde_json::json!({ "board": "A" }),
        },
    ));
    assert_refused(&mut fx, edit, "a Project tab edit");

    finish(&mut fx);

    let data = &fx.app.document_state.projects[0].data;
    assert!(data.extensions.is_empty(), "the edit was not replayed");
    files_unchanged(&fx, "after the checkout");
}

/// An export started during the checkout (the ERC report's chosen path,
/// which writes the report) is refused and not replayed: no file is made.
#[test]
fn an_export_started_during_the_checkout_is_refused_and_not_replayed() {
    let mut fx = checking_out();
    let report = fx.root.join("erc-report.txt");
    let start = Message::Export(crate::app::ExportMsg::ErcReportPathChosen(Ok(
        crate::io_ports::SavePick::for_test(report.clone()),
    )));
    assert_refused(&mut fx, start, "an export start");

    finish(&mut fx);

    assert!(!report.exists(), "the export was not replayed");
}

/// While the checkout runs the app subscribes to nothing a person types or
/// points at, and to no timer or poll: only the windows' focus, quit
/// requests, close requests, closed windows, resizes, and moves and
/// rescales, and the agent listener. A new subscription makes this fail
/// until it is added to the list here, on purpose.
#[test]
fn during_the_checkout_only_window_events_and_the_agent_listener_subscribe() {
    let fx = checking_out();
    let agent = fx.app.agent_listener_subscription().units();
    // window focus, quit requests, close requests, closed windows, resizes,
    // window events: moves, rescales, fullscreen changes
    // (`window_subscriptions::during_checkout`).
    const WINDOW_AND_QUIT: usize = 6;
    assert_eq!(fx.app.subscription().units(), agent + WINDOW_AND_QUIT);
}

/// Hand back what the checkout held and run it through `update`.
fn release_held(app: &mut Signex) {
    let released = app.end_checkout();
    let messages = TaskDriver::new()
        .outputs(released)
        .expect("the held messages");
    for message in messages {
        let _ = app.update(message);
    }
}

/// Number Schematic Sheets: the result of a read that started before the
/// switch is held during the checkout and lands after it, so the dialog
/// does not stay reading.
#[test]
fn a_sheet_numbering_read_lands_after_the_checkout() {
    use crate::app::{NumberingProblem, SheetNumberingMsg, SheetNumberingState};
    let mut fx = checking_out();
    let generation = 99;
    let reading = SheetNumberingState::reading(
        generation,
        fx.app.document_state.documents_epoch,
        fx.app.child_sheet_signature(),
        "P".to_string(),
        fx.root.join("a.snxsch"),
    );
    fx.app.ui_state.sheet_numbering = Some(reading);
    let result = Err(NumberingProblem::ReadFailed("the read failed".into()));
    let _ = fx.app.update(Message::from(SheetNumberingMsg::Read {
        generation,
        result,
    }));
    assert_eq!(held(&fx.app), 1, "held");
    let state = fx
        .app
        .ui_state
        .sheet_numbering
        .as_ref()
        .expect("the dialog");
    assert!(state.error.is_none(), "still reading during the checkout");

    release_held(&mut fx.app);

    let state = fx
        .app
        .ui_state
        .sheet_numbering
        .as_ref()
        .expect("the dialog");
    assert!(state.error.is_some(), "the read landed");
}

/// Assign Footprints: the same for its read.
#[test]
fn an_assign_footprints_read_lands_after_the_checkout() {
    use crate::app::{AssignFootprintsMsg, AssignFootprintsState};
    let mut fx = checking_out();
    let generation = 99;
    let epoch = fx.app.document_state.documents_epoch;
    fx.app.ui_state.assign_footprints =
        Some(Box::new(AssignFootprintsState::reading(generation, epoch)));
    let result = Err("the read failed".to_string());
    let _ = fx.app.update(Message::from(AssignFootprintsMsg::Read {
        generation,
        result,
    }));
    assert_eq!(held(&fx.app), 1, "held");
    let state = fx
        .app
        .ui_state
        .assign_footprints
        .as_ref()
        .expect("the dialog");
    assert!(state.error.is_none(), "still reading during the checkout");

    release_held(&mut fx.app);

    let state = fx
        .app
        .ui_state
        .assign_footprints
        .as_ref()
        .expect("the dialog");
    assert!(state.error.is_some(), "the read landed");
}

/// The notebook tab: its read, started before the switch, lands after the
/// checkout instead of being dropped, so the tab does not stay reading.
#[test]
fn a_notebook_read_started_before_the_switch_lands_after_the_checkout() {
    use signex_notebook::NotebookLoad;
    let mut fx = checking_out();
    let _ = fx.app.end_checkout();
    let open = fx
        .app
        .update(Message::from(crate::app::NotebookMsg::OpenRequested {
            project: Some(fx.id),
        }));
    let reading = |app: &Signex| app.document_state.notebooks[&fx.id].load == NotebookLoad::Reading;
    assert!(reading(&fx.app), "fixture: the read is in flight");
    fx.app.begin_checkout("other".to_string());

    for message in TaskDriver::new().outputs(open).expect("the read") {
        let _ = fx.app.update(message);
    }
    assert!(reading(&fx.app), "held: still reading during the checkout");

    release_held(&mut fx.app);

    assert!(!reading(&fx.app), "the read landed");
}

/// Enter on Enable Version Control's Confirm, from a field that still had
/// the keys under the overlay: refused, and not replayed after the checkout,
/// so no repository is made on the new branch.
#[test]
fn enable_version_control_confirm_during_the_checkout_is_refused_and_not_replayed() {
    let mut fx = checking_out();
    let confirm = Message::EnableVersionControl(crate::app::EnableVersionControlMsg::Confirm);
    assert_refused(&mut fx, confirm, "Enable Version Control's Confirm");

    finish(&mut fx);

    assert!(!fx.root.join(".git").exists(), "no repository was made");
    files_unchanged(&fx, "after the checkout");
}

/// A library table add or rename confirmed with Enter, a theme or language
/// change, an ERC run and a Parameter Manager column add are refused.
#[test]
fn enter_confirmed_dialog_writes_are_refused_during_the_checkout() {
    let mut fx = checking_out();
    let theme = fx.app.ui_state.theme_id;
    let writes = [
        Message::Library(LibraryMessage::BrowserConfirmAddTable {
            library_path: library(&fx),
        }),
        Message::Library(LibraryMessage::BrowserConfirmRenameTable {
            library_path: library(&fx),
        }),
        Message::Ui(UiMsg::ThemeChanged(
            signex_types::theme::ThemeId::GraphiteDark,
        )),
        Message::Erc(crate::app::ErcMsg::Run),
        Message::ParameterManager(crate::app::ParameterManagerMsg::ColumnAdded),
    ];
    for message in writes {
        assert_refused(&mut fx, message, "an Enter-confirmed write");
    }
    assert_eq!(fx.app.ui_state.theme_id, theme, "the theme did not change");

    finish(&mut fx);

    assert_eq!(fx.app.ui_state.theme_id, theme, "nor after the checkout");
    files_unchanged(&fx, "after the checkout");
}

/// The results the fork's window reads deliver are held, not refused, and
/// an agent edit's reads landing are refused.
#[test]
fn window_reads_are_held_and_agent_edit_results_are_refused() {
    assert_eq!(
        during_checkout(&Message::Window(WindowMsg::MainWindowMonitorSizeRead(None))),
        DuringCheckout::Hold
    );
    assert_eq!(
        during_checkout(&Message::Window(WindowMsg::WindowFullscreenChanged(
            iced::window::Id::unique(),
            false
        ))),
        DuringCheckout::Hold
    );
    assert_eq!(
        during_checkout(&Message::Window(WindowMsg::GraphicsReported(
            crate::schematic_gpu::tests::fallen_back()
        ))),
        DuringCheckout::Hold
    );
    // The listener sends a verdict only once: refusing it would leave sheets
    // on a GPU path that draws nothing (#3724).
    assert_eq!(
        during_checkout(&Message::Window(WindowMsg::PipelinesChecked(
            crate::gpu_check::Verdict::Refused("held".to_owned())
        ))),
        DuringCheckout::Hold
    );
}

/// An extension's own task result: the lease state the hook answers from.
#[derive(Debug)]
struct LeaseTaken;

/// Counts the messages its `update` received.
struct Counter(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl crate::extension::Extension for Counter {
    fn name(&self) -> &str {
        "counter"
    }

    fn update(&mut self, _message: crate::extension::ExtensionMsg) -> iced::Task<Message> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        iced::Task::none()
    }
}

/// #3076: an extension's message during the checkout (it may be its own
/// task's result, such as a lease taken by another user) is held, not
/// dropped, and reaches the extension once the checkout has reported back.
#[test]
fn an_extension_result_during_the_checkout_reaches_it_after_the_checkout() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let received = std::sync::Arc::new(AtomicUsize::new(0));
    let counter = Box::new(Counter(std::sync::Arc::clone(&received)));
    let host = crate::extension::ExtensionHost::install(vec![counter]).expect("installs");
    let mut app = app_workspace("/w/checkout_ext", &[]).with_extensions(host);
    app.begin_checkout("other".to_string());
    let owner = crate::extension::ExtensionId::new("counter").expect("a name");
    let message = Message::Extension(crate::extension::ExtensionMsg::new(owner, LeaseTaken));
    assert_eq!(during_checkout(&message), DuringCheckout::Hold);

    let _ = app.update(message);
    assert_eq!(held(&app), 1, "held");
    assert_eq!(
        received.load(Ordering::SeqCst),
        0,
        "not during the checkout"
    );

    let released = app.end_checkout();
    TaskDriver::new()
        .settle(&mut app, released)
        .expect("the tasks settle");
    assert_eq!(received.load(Ordering::SeqCst), 1, "delivered after it");
}

/// What the checkout held runs in the order it came.
#[test]
fn held_messages_run_in_the_order_they_came() {
    let mut fx = checking_out();
    for name in ["first", "second"] {
        let _ = fx
            .app
            .update(Message::Window(WindowMsg::NativeMenuFailed(name.into())));
    }
    let released = fx.app.end_checkout();
    let messages = TaskDriver::new().outputs(released).expect("the held");
    let names: Vec<String> = messages
        .into_iter()
        .map(|message| match message {
            Message::Window(WindowMsg::NativeMenuFailed(name)) => name,
            other => panic!("not a held message: {other:?}"),
        })
        .collect();
    assert_eq!(names, ["first", "second"]);
}

/// A running library import holds off a switch, and its cancel, a
/// person's action, is refused during a checkout.
#[test]
fn a_running_library_import_holds_off_a_switch_and_its_cancel_is_refused() {
    use crate::library::messages::LibraryImportMsg;
    let cancel = Message::Library(LibraryMessage::Import(LibraryImportMsg::CancelRequested));
    assert_eq!(
        during_checkout(&cancel),
        DuringCheckout::Refuse,
        "a cancel is a person's action"
    );
    let tmp = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&tmp.path().to_string_lossy(), &["a.snxsch"]);
    assert!(!app.a_write_is_running(), "fixture: nothing runs");
    app.library.import.running = Some(running_import(tmp.path()));
    assert!(
        app.a_write_is_running(),
        "a running import holds off a switch"
    );
}

/// An import's global-library record result is held; an answer in the
/// primitive picker's copy prompt is refused.
#[test]
fn an_import_record_result_is_held_and_a_primitive_picker_answer_refused() {
    use crate::library::PrimitivePickerMsg;
    use crate::library::messages::LibraryImportMsg;
    let held = [
        Message::Library(LibraryMessage::Import(LibraryImportMsg::GlobalRecorded {
            file: PathBuf::from("imported.snxlib"),
            result: Err("failed".into()),
        })),
        Message::Library(LibraryMessage::PrimitivePicker(
            PrimitivePickerMsg::CopyDeclined,
        )),
    ];
    assert_eq!(
        during_checkout(&held[0]),
        DuringCheckout::Hold,
        "an import's result"
    );
    assert_eq!(
        during_checkout(&held[1]),
        DuringCheckout::Refuse,
        "a person's answer in the picker"
    );
}

/// Board, annotate, Update PCB and autosave messages are sorted one level
/// deeper: a DRC result and an autosave tick are held; an annotate run, an
/// Update PCB execute, a recovery restore and an extension's message are
/// refused.
#[test]
fn board_annotate_update_pcb_and_autosave_writes_are_refused() {
    let held = [
        Message::Autosave(crate::autosave::AutosaveMsg::Ticked),
        Message::Autosave(crate::autosave::AutosaveMsg::JournalCleared),
    ];
    for message in held {
        assert_eq!(
            during_checkout(&message),
            DuringCheckout::Hold,
            "{message:?}"
        );
    }
    let refused = [
        Message::UpdatePcb(crate::app::UpdatePcbMsg::ExecuteRequested),
        Message::UpdatePcb(crate::app::UpdatePcbMsg::ValidateRequested),
        Message::Annotate(crate::app::AnnotateMsg::ReprefixConfirmed),
        Message::Pcb(crate::app::PcbMsg::DrcRequested),
        Message::Pcb(crate::app::PcbMsg::UnfillRequested),
    ];
    for message in refused {
        assert_eq!(
            during_checkout(&message),
            DuringCheckout::Refuse,
            "{message:?}"
        );
    }
}

/// The checkout takes the keyboard focus from every text field when it
/// begins: the task the switch's start returns carries the unfocus
/// operation.
#[test]
fn a_switch_takes_the_keyboard_focus_when_its_checkout_begins() {
    use iced::futures::StreamExt as _;
    let tmp = tempfile::tempdir().expect("a folder");
    let root = tmp.path().join("work");
    let mut app = app_workspace(&root.to_string_lossy(), &["a.snxsch"]);
    let id = app.document_state.projects[0].id;

    let task = app.request_branch_switch(SwitchRequest {
        surface: SwitchSurface::ProjectTab(id),
        root,
        target: BranchTarget::Local("other".into()),
    });

    assert!(app.interaction_state.branch_checkout.is_some(), "modal now");
    let stream = iced_runtime::task::into_stream(task).expect("the start's work");
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let widget_operations = runtime.block_on(
        stream
            .filter(|action| std::future::ready(matches!(action, iced_runtime::Action::Widget(_))))
            .count(),
    );
    assert_eq!(widget_operations, 1, "the unfocus of every text field");
}

/// A Save All whose volume probes still run holds off a switch until the
/// probes land.
#[test]
fn a_save_all_probing_its_volumes_holds_off_a_switch() {
    let tmp = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&tmp.path().join("work").to_string_lossy(), &["a.snxsch"]);
    // A document no open project owns: its folder is probed first.
    let loose = tmp.path().join("loose").join("loose.snxsch");
    let task = app.begin_save_all(
        "Save All",
        std::slice::from_ref(&loose),
        &[],
        crate::app::contracts::SaveAllNext::Nothing,
    );
    assert_eq!(app.document_state.save_all_probes, 1, "probing");
    assert!(app.a_write_is_running(), "a switch does not start now");

    TaskDriver::new()
        .settle(&mut app, task)
        .expect("the Save All settles");

    assert_eq!(app.document_state.save_all_probes, 0, "the probes landed");
}

/// A library import running into `dir`, as `start_library_import` leaves it.
fn running_import(dir: &Path) -> crate::library_import::run_state::ImportRun {
    crate::library_import::run_state::ImportRun {
        output: dir.join("Imported"),
        mode: crate::library_import::run::RunMode::Import,
        target: crate::library_import::run_state::MountTarget::Global,
        cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        stage: Default::default(),
        progress: None,
    }
}

/// A library import that started before the switch: its progress and its
/// result are held during the checkout, not refused, and land after it in
/// the order they came. The import then no longer counts as running, so
/// `start_library_import`'s "an import is running" guard does not refuse
/// the next one.
#[test]
fn a_library_imports_progress_and_result_are_held_and_land_after_the_checkout() {
    use crate::library::messages::LibraryImportMsg;
    use crate::library_import::error::ImportError;
    use crate::library_import::events::ProgressEvent;
    use crate::library_import::run::RunFailure;
    use crate::library_import::run_state::{ImportFinished, MountTarget};
    let mut fx = checking_out();
    fx.app.library.import.running = Some(running_import(&fx.root));
    let progress = Message::Library(LibraryMessage::Import(LibraryImportMsg::ProgressReported(
        ProgressEvent::Other("write".into()),
    )));
    let finished = Message::Library(LibraryMessage::Import(LibraryImportMsg::Finished(
        Box::new(ImportFinished {
            result: Err(RunFailure::new(ImportError::WaitFailed {
                detail: "the converter stopped".into(),
            })),
            target: MountTarget::Global,
        }),
    )));
    for message in [progress, finished] {
        assert_eq!(
            during_checkout(&message),
            DuringCheckout::Hold,
            "{message:?}"
        );
        let _ = fx.app.update(message);
    }
    assert_eq!(held(&fx.app), 2, "both held");
    let run = fx
        .app
        .library
        .import
        .running
        .as_ref()
        .expect("still running");
    assert!(run.progress.is_none(), "the progress waits too");

    release_held(&mut fx.app);

    assert!(
        fx.app.library.import.running.is_none(),
        "the import finished"
    );
    assert!(fx.app.library.import.last.is_some(), "its result is kept");
    assert!(
        !fx.app.a_write_is_running(),
        "a later switch or import may start"
    );
}

/// A Restore whose read of the recovery copy is still running holds off a
/// switch: the checkout would refuse the read's result, use up the offer
/// and leave autosave paused for that document. Once the read lands the
/// switch may start and autosave writes for the document again.
#[test]
fn a_recovery_restore_still_reading_holds_off_a_switch() {
    use crate::autosave::recovery::LoadError;
    use crate::autosave::{AutosaveMsg, DocStamp, RecoveryChoice, RecoveryOffer, RestoreLoaded};

    let tmp = tempfile::tempdir().expect("a folder");
    let root = tmp.path().join("work");
    let mut app = app_workspace(&root.to_string_lossy(), &["a.snxsch"]);
    let id = app.document_state.projects[0].id;
    let path = root.join("a.snxsch");
    crate::app::handlers::menu::export::tests::open_with(
        &mut app.document_state,
        &path,
        Default::default(),
    );
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "a".into(),
        path: path.clone(),
        project_id: Some(id),
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state
        .autosave
        .set_dir(Some(tmp.path().join("autosave")));
    let offer = RecoveryOffer {
        path: path.clone(),
        age_secs: 0,
        older_than_file: false,
        saved_age_secs: Some(0),
        checked_at: std::time::SystemTime::UNIX_EPOCH,
    };
    app.document_state.autosave.offer(offer.clone());
    let stamp = DocStamp { revision: 1 };

    // The read's task is not run: it is still reading.
    let _reading = app.update(Message::Autosave(AutosaveMsg::Recovery(
        RecoveryChoice::Restore,
    )));
    assert!(app.a_write_is_running(), "a switch does not start now");
    assert!(
        !app.document_state.autosave.needs_write(&path, stamp),
        "fixture: autosave waits for the read"
    );
    let _ = app.request_branch_switch(SwitchRequest {
        surface: SwitchSurface::ProjectTab(id),
        root: root.clone(),
        target: BranchTarget::Local("other".into()),
    });
    assert!(app.document_state.branch_switch.is_none(), "not started");
    assert!(app.interaction_state.branch_checkout.is_none(), "not modal");

    let task = app.update(Message::Autosave(AutosaveMsg::RestoreLoaded(
        RestoreLoaded {
            path: path.clone(),
            offer,
            looked_under: Default::default(),
            result: Err(LoadError::Missing("removed meanwhile".into())),
        },
    )));
    TaskDriver::new()
        .settle(&mut app, task)
        .expect("the landing settles");

    assert!(!app.a_write_is_running(), "a switch may start");
    assert!(
        app.document_state.autosave.needs_write(&path, stamp),
        "autosave writes for the document again"
    );
}

/// Caner (2026-11-29): an Export Job's results are held and land after the
/// checkout; starting a run or opening a job is refused.
#[test]
fn an_export_jobs_results_are_held_and_its_starts_are_refused() {
    use crate::app::output_job::{AutoMsg, JobDocMsg, ScannedJobs};
    use crate::app::{ExportMsg, OutputJobMsg as J};
    let job = |m: J| Message::Export(ExportMsg::OutputJob(m));
    let held = [
        job(J::Document(JobDocMsg::Loaded {
            path: PathBuf::from("/p/a.snxout"),
            result: Err("gone".into()),
        })),
        job(J::Auto(AutoMsg::JobsScanned {
            saved: PathBuf::from("/p/a.snxsch"),
            asked_by: None,
            scanned: ScannedJobs {
                found_at: Signex::new().0.document_state.read_revision(),
                jobs: Vec::new(),
            },
        })),
    ];
    for message in &held {
        assert_eq!(
            during_checkout(message),
            DuringCheckout::Hold,
            "{message:?}"
        );
    }
    let refused = [
        job(J::RunRequested),
        job(J::JobPicked(None)),
        job(J::PngRequested),
        job(J::OpenRequested),
        job(J::NewRequested),
    ];
    for message in &refused {
        assert_eq!(
            during_checkout(message),
            DuringCheckout::Refuse,
            "{message:?}"
        );
    }
}

/// #4151: the pointer crossing an extension panel's body writes nothing, so
/// it runs during a checkout; the dock's own actions stay refused.
#[test]
fn the_pointer_over_an_extension_panel_runs_during_the_checkout() {
    use crate::dock::{DockMessage, PanelPosition};
    for pointer in [
        DockMessage::ExtensionPanelPointerEntered("ext.sample.notes"),
        DockMessage::ExtensionPanelPointerLeft("ext.sample.notes"),
    ] {
        let message = Message::Dock(pointer);
        assert_eq!(
            during_checkout(&message),
            DuringCheckout::Run,
            "{message:?}"
        );
    }
    let close = Message::Dock(DockMessage::ClosePanel(PanelPosition::Right, 0));
    assert_eq!(during_checkout(&close), DuringCheckout::Refuse);
}

/// #4080, #4081: an edit's task result started before the switch (a file
/// dialog's answer, a read, a finished write, a listing a dialog or a
/// command client waits for) is held; the person's actions of the same
/// families stay refused.
#[test]
fn edit_task_results_are_held_and_edit_actions_refused() {
    use std::sync::Arc;

    use crate::app::images::PlaceDialogMsg;
    use crate::app::rich_note::RichNoteMsg;
    use crate::app::{
        DeviceSheetMsg, EditMsg, ImagesMsg, PlacementExtrasMsg, SheetSyncMsg, TablesMsg,
    };
    let edit = Message::Edit;
    let sheet = PathBuf::from("/p/a.snxsch");
    let held = [
        edit(EditMsg::Extras(PlacementExtrasMsg::DesignBlockPicked(None))),
        edit(EditMsg::Extras(PlacementExtrasMsg::ImportGraphicsPicked(
            None,
        ))),
        edit(EditMsg::SheetSync(SheetSyncMsg::CreateSymbolPicked {
            target: sheet.clone(),
            file: None,
        })),
        edit(EditMsg::SheetSync(SheetSyncMsg::ChildRead {
            generation: 1,
            result: Err("gone".into()),
        })),
        edit(EditMsg::SheetSync(SheetSyncMsg::DiskChecked {
            generation: 1,
            result: Ok(Vec::new()),
        })),
        edit(EditMsg::DeviceSheet(DeviceSheetMsg::Listed {
            generation: 1,
            result: Err("gone".into()),
        })),
        edit(EditMsg::DeviceSheet(DeviceSheetMsg::LibrarySheetsRead {
            epoch: 0,
            reads: Arc::new(Vec::new()),
        })),
        edit(EditMsg::Tables(TablesMsg::TableOfContentsWritten {
            project_id: ProjectId::test_id(1),
            path: sheet.clone(),
            result: Ok(()),
        })),
        edit(EditMsg::Tables(TablesMsg::CsvImportRead {
            sheet: sheet.clone(),
            table: uuid::Uuid::nil(),
            picked: None,
        })),
        edit(EditMsg::Tables(TablesMsg::CsvExportPicked {
            path: crate::io_ports::SavePick::for_test("/p/table.csv"),
            text: String::new(),
        })),
        edit(EditMsg::Tables(TablesMsg::CsvExported {
            path: PathBuf::from("/p/table.csv"),
            result: Ok(()),
        })),
        edit(EditMsg::Images(ImagesMsg::FilePicked(None))),
        edit(EditMsg::Images(ImagesMsg::FolderShown(Ok(())))),
        edit(EditMsg::Images(ImagesMsg::Dialog(PlaceDialogMsg::Listed {
            target: sheet.clone(),
            files: Vec::new(),
        }))),
        Message::TextEdit(TextEditMsg::RichNote(RichNoteMsg::Compiled {
            outcomes: Arc::new(Vec::new()),
        })),
    ];
    for message in &held {
        assert_eq!(
            during_checkout(message),
            DuringCheckout::Hold,
            "{message:?}"
        );
    }
    let refused = [
        edit(EditMsg::Undo),
        edit(EditMsg::DeleteSelected),
        edit(EditMsg::Paste),
        edit(EditMsg::Extras(PlacementExtrasMsg::DesignBlockRequested)),
        edit(EditMsg::SheetSync(SheetSyncMsg::ApplyRequested)),
        edit(EditMsg::DeviceSheet(DeviceSheetMsg::PlaceRequested)),
        edit(EditMsg::Tables(TablesMsg::CsvExportRequested(
            uuid::Uuid::nil(),
        ))),
        edit(EditMsg::Images(ImagesMsg::PlaceRequested)),
        edit(EditMsg::Images(ImagesMsg::Dialog(
            PlaceDialogMsg::PlacePressed,
        ))),
        Message::TextEdit(TextEditMsg::Submit),
        Message::TextEdit(TextEditMsg::RichNote(RichNoteMsg::ApplyPressed)),
    ];
    for message in &refused {
        assert_eq!(
            during_checkout(message),
            DuringCheckout::Refuse,
            "{message:?}"
        );
    }
}

/// A running power port rename with job `job` on the fixture's sheet, read
/// at the current documents epoch.
fn running_rail_rename(fx: &mut Fixture, job: u64) {
    use crate::app::core::rail_rename::{RailRename, RunningRename};
    let rename = RailRename::new(
        fx.root.join("a.snxsch"),
        uuid::Uuid::nil(),
        "VCC".to_string(),
        "VDD".to_string(),
    );
    fx.app.document_state.rail_rename.running = Some(RunningRename {
        job,
        rename,
        epoch: fx.app.document_state.documents_epoch,
        project: fx.id,
        read: None,
    });
}

/// The state the rename of [`running_rail_rename`] reads its project in.
fn rename_hold(fx: &Fixture) -> crate::app::command::queries::ReadHold {
    let docs = &fx.app.document_state;
    let sheets = crate::app::state::reads::ProjectReads::Sheets;
    let read = docs.whole_read_of(&fx.root.join("a.snxsch"), sheets);
    crate::app::command::queries::ReadHold::now(docs, read)
}

/// #4079: a power port rename's read that lands during the checkout is
/// held, not dropped: the rename stays running until it lands after the
/// checkout, then finishes (here refused with its reason), so the next
/// rename is free to start.
#[test]
fn a_power_port_rename_read_is_held_and_finishes_after_the_checkout() {
    use crate::app::RailRenameMsg;
    let mut fx = checking_out();
    running_rail_rename(&mut fx, 7);
    let read = Message::from(RailRenameMsg::Read {
        job: 7,
        hold: rename_hold(&fx),
        result: Err("the read failed".into()),
    });
    assert_eq!(during_checkout(&read), DuringCheckout::Hold);

    let _ = fx.app.update(read);
    assert_eq!(held(&fx.app), 1, "held");
    assert!(
        fx.app.document_state.rail_rename.running.is_some(),
        "still running during the checkout"
    );

    release_held(&mut fx.app);

    assert!(
        fx.app.document_state.rail_rename.running.is_none(),
        "the rename finished, so the next one can start"
    );
}

/// #4079: a disk check held through a checkout that moved the files is
/// stale once it lands, so the rename reads the sheets again instead of
/// writing what it read from the other branch.
#[test]
fn a_held_power_port_rename_disk_check_reads_again_after_files_moved() {
    use crate::app::RailRenameMsg;
    let mut fx = checking_out();
    running_rail_rename(&mut fx, 7);
    let checked = Message::from(RailRenameMsg::DiskChecked {
        job: 7,
        hold: rename_hold(&fx),
        result: Ok(Vec::new()),
    });
    assert_eq!(during_checkout(&checked), DuringCheckout::Hold);
    let _ = fx.app.update(checked);
    assert_eq!(held(&fx.app), 1, "held");

    // The landing moved the files under the read.
    fx.app.document_state.note_documents_changed();
    release_held(&mut fx.app);

    let state = &fx.app.document_state.rail_rename;
    let again = (state.running.as_ref())
        .map(|running| (running.job, running.rename.attempts))
        .or_else(|| state.queue.front().map(|rename| (0, rename.attempts)));
    let (job, attempts) = again.expect("the rename is read again");
    assert_ne!(job, 7, "not written from the held read");
    assert_eq!(attempts, 1, "one more read");
}
