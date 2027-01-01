//! #2155: `open_document` and `new_document` run their `path` operand through
//! their operand handlers, and the result is what the menu entry and its dialog
//! produce; a refusal reaches the Messages log and the error notice.

use signex_i18n::RenderTranslatable;
use std::path::{Path, PathBuf};

use super::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::diagnostics::{entries_since, init_logging, newest_entry_id};
use crate::io_ports::HeadlessAnswers;
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::task_driver::TaskDriver;
use crate::test_scope::OwnLines;

/// The tests share one log and one headless picker, so they take turns.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn headless_app() -> (Signex, HeadlessAnswers) {
    let answers = HeadlessAnswers::default();
    let (mut app, _boot) = Signex::new();
    app.configure_headless(answers.clone());
    (app, answers)
}

fn command(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a valid id")
}

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    TaskDriver::new().settle(app, task).expect("settles");
}

/// Where the log stands now; what is logged after it is `messages_since`.
fn log_mark() -> Option<u64> {
    let _ = init_logging();
    newest_entry_id()
}

/// The log lines after `mark` that name `needle` (a path or an extension
/// unique to the test, so a test in another module cannot satisfy it).
fn messages_since(mark: Option<u64>, needle: &str) -> Vec<String> {
    entries_since(mark)
        .entries
        .into_iter()
        .map(|entry| entry.message)
        .filter(|message| message.contains(needle))
        .collect()
}

/// The lines `caught` holds that name `needle`.
fn messages_in(caught: &OwnLines, needle: &str) -> Vec<String> {
    (caught.messages().into_iter())
        .filter(|message| message.contains(needle))
        .collect()
}

fn notice(app: &Signex) -> Option<(String, String)> {
    app.document_view
        .error_notice
        .as_ref()
        .map(|n| (n.title.render_en_us(), n.detail.render_en_us()))
}

/// Run `name path=<path> [extra..]` as an in-process request does, and answer
/// as a headless run does.
fn run_with_operand(app: &mut Signex, name: &str, path: &Path, extra: &[&str]) -> CommandOutcome {
    let id = command(name);
    let mut operands = vec![format!("path={}", path.display())];
    operands.extend(extra.iter().map(|e| e.to_string()));
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&id, &refs).expect("operands");
    let snapshot = app.open_snapshot(&args);
    let (outcome, task) = app.run_operands(&id, &args);
    match outcome {
        CommandOutcome::Ran => app.settle_and_answer_new_document(&id, snapshot, task).0,
        other => other,
    }
}

/// The dialog route: the menu entry with `path` answered.
fn run_with_dialog(app: &mut Signex, answers: &HeadlessAnswers, menu: MenuMessage, path: &Path) {
    answers.replace_all([("path".to_string(), path.display().to_string())]);
    let task = app.update(Message::Menu(menu));
    settle(app, task);
}

fn write_schematic(path: &Path) {
    let text = signex_types::format::SnxSchematic::new(signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        ..Default::default()
    })
    .write_string()
    .expect("encode");
    std::fs::write(path, text).expect("write schematic");
}

/// What a surface leaves open: each document's path and kind, and the tab.
fn open_set(app: &Signex) -> (Vec<(Option<PathBuf>, String)>, Option<PathBuf>) {
    let mut docs: Vec<_> = app
        .document_entries()
        .into_iter()
        .map(|entry| (entry.path, entry.kind.as_str().to_string()))
        .collect();
    docs.sort();
    (docs, app.document_state.active_path.clone())
}

fn dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("snx-2155-file")
        .tempdir()
        .expect("temp dir")
}

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

#[test]
fn open_document_with_a_path_opens_what_the_dialog_route_opens() {
    let _serial = serial();
    let dir = dir();
    let sheet = dir.path().join("a.snxsch");
    write_schematic(&sheet);

    let (mut by_dialog, answers) = headless_app();
    run_with_dialog(&mut by_dialog, &answers, MenuMessage::OpenProject, &sheet);
    let (mut by_operand, _) = headless_app();
    let outcome = run_with_operand(&mut by_operand, "open_document", &sheet, &[]);

    let CommandOutcome::Answered(answer) = outcome else {
        panic!("open_document did not answer: {outcome:?}");
    };
    assert_eq!(answer["kind"], "schematic", "{answer}");
    assert_eq!(answer["path"], sheet.display().to_string());
    let (docs, active) = open_set(&by_operand);
    assert!(docs.iter().any(|(path, _)| path.as_ref() == Some(&sheet)));
    assert_eq!(open_set(&by_dialog), (docs, active));
}

/// A dialog answer left over from an earlier command never names the document
/// an operand run opened.
#[test]
fn the_path_operand_wins_over_a_leftover_dialog_answer() {
    let _serial = serial();
    let dir = dir();
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    write_schematic(&a);
    write_schematic(&b);
    let (mut app, answers) = headless_app();
    answers.replace_all([("path".to_string(), a.display().to_string())]);

    let outcome = run_with_operand(&mut app, "open_document", &b, &[]);

    let CommandOutcome::Answered(answer) = outcome else {
        panic!("open_document did not answer: {outcome:?}");
    };
    assert_eq!(answer["path"], b.display().to_string(), "{answer}");
}

#[test]
fn new_document_with_a_path_creates_what_the_dialog_route_creates() {
    let _serial = serial();
    let dir = dir();
    let by_dialog_dir = dir.path().join("dialog");
    let by_operand_dir = dir.path().join("operand");
    for sub in [&by_dialog_dir, &by_operand_dir] {
        std::fs::create_dir(sub).expect("dir");
    }

    let (mut by_dialog, answers) = headless_app();
    let dialog_project = by_dialog_dir.join("p.snxprj");
    run_with_dialog(
        &mut by_dialog,
        &answers,
        MenuMessage::NewProject,
        &dialog_project,
    );
    let (mut by_operand, _) = headless_app();
    let project = by_operand_dir.join("p.snxprj");
    let outcome = run_with_operand(&mut by_operand, "new_document", &project, &[]);

    let CommandOutcome::Answered(answer) = outcome else {
        panic!("new_document did not answer: {outcome:?}");
    };
    assert_eq!(answer["kind"], "project", "{answer}");
    assert!(by_operand_dir.join("p/p.snxprj").is_file(), "the .snxprj");
    assert!(
        by_operand_dir.join("p/p.snxsch").is_file(),
        "the companion sheet"
    );
    let names = |app: &Signex, root: &Path| -> Vec<_> {
        open_set(app)
            .0
            .into_iter()
            .map(|(path, kind)| (path.map(|p| p.strip_prefix(root).unwrap().to_owned()), kind))
            .collect()
    };
    assert_eq!(
        names(&by_operand, &by_operand_dir),
        names(&by_dialog, &by_dialog_dir)
    );
}

/// A file that is not there fails on the read worker, not in the handler: the
/// handler says `Ran`, and the run is refused because no document appeared.
#[test]
fn a_missing_file_ran_the_open_but_made_no_document_and_the_read_failure_is_logged() {
    let _serial = serial();
    let dir = dir();
    let gone = dir.path().join("gone.snxsch");
    let (mut app, _) = headless_app();
    let mark = log_mark();

    let outcome = run_with_operand(&mut app, "open_document", &gone, &[]);

    assert!(
        matches!(&outcome, CommandOutcome::Disabled { reason } if reason.render_en_us().contains("made no document")),
        "{outcome:?}"
    );
    let named = gone.display().to_string();
    assert!(
        !messages_since(mark, &named).is_empty(),
        "the read failure is logged"
    );
}

/// The handler's own refusal: the reason, the log line and the Open Failed
/// notice all name the file, and they are what the dialog route leaves.
#[test]
fn an_unsupported_file_is_refused_with_its_reason_in_the_log_and_the_notice() {
    let _serial = serial();
    let dir = dir();
    let file = dir.path().join("x.zq2155");
    let needle = "zq2155";

    // Both routes refuse with the app, on this thread.
    let (mut by_dialog, answers) = headless_app();
    let dialog_caught = OwnLines::begin();
    run_with_dialog(&mut by_dialog, &answers, MenuMessage::OpenProject, &file);
    let dialog_log = messages_in(&dialog_caught, needle);

    let (mut app, _) = headless_app();
    let id = command("open_document");
    let operand = format!("path={}", file.display());
    let args = CommandArgs::parse_operands(&id, &[operand.as_str()]).expect("operands");
    let caught = OwnLines::begin();
    let (outcome, _) = app.run_operands(&id, &args);

    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("not refused: {outcome:?}");
    };
    let reason = reason.render_en_us();
    assert!(
        reason.contains("unsupported file type: .zq2155"),
        "{reason}"
    );
    let log = messages_in(&caught, needle);
    assert!(
        log.iter()
            .any(|m| m.contains("Failed to open document path")),
        "logged: {log:?}"
    );
    let (title, detail) = notice(&app).expect("the Open Failed notice");
    assert!(detail.contains(needle), "{title}: {detail}");
    assert_eq!(log, dialog_log, "the Messages entries are the menu's");
    assert_eq!(notice(&app), notice(&by_dialog), "the notice is the menu's");
}

#[test]
fn a_second_new_project_at_one_path_is_refused_and_logged_whatever_overwrite_says() {
    let _serial = serial();
    let dir = dir();
    let project = dir.path().join("p.snxprj");
    let (mut app, _) = headless_app();
    assert!(matches!(
        run_with_operand(&mut app, "new_document", &project, &[]),
        CommandOutcome::Answered(_)
    ));
    let mark = log_mark();

    let outcome = run_with_operand(&mut app, "new_document", &project, &["overwrite=true"]);

    assert!(
        matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    let named = dir.path().display().to_string();
    let log = messages_since(mark, &named);
    assert!(
        log.iter()
            .any(|m| m.contains("Failed to create new project")),
        "logged: {log:?}"
    );
}

/// Run `name` with `operands` through the headless entry, which arms and
/// clears the refusal slot (#4064), and settle what it left.
fn run_headless(app: &mut Signex, name: &str, operands: &[&str]) -> CommandOutcome {
    let id = command(name);
    let args = CommandArgs::parse_operands(&id, operands).expect("operands");
    let (outcome, task) = app.run_headless_command_in_test(&id, args);
    settle(app, task);
    outcome
}

fn refused(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// #4064: the read failure the chain already knows is the answer, not a
/// pointer to Messages, and the slot is empty afterwards.
#[test]
fn open_document_of_a_file_that_cannot_be_read_answers_with_the_read_failure() {
    let _serial = serial();
    let dir = dir();
    let gone = dir.path().join("gone4064.snxsch");
    let (mut app, _) = headless_app();
    let operand = format!("path={}", gone.display());

    let reason = refused(&run_headless(&mut app, "open_document", &[&operand]));

    assert!(reason.contains("made no document: "), "{reason}");
    assert!(reason.contains("read schematic"), "{reason}");
    assert!(reason.contains("gone4064.snxsch"), "{reason}");
    assert!(!reason.contains("Messages says why"), "{reason}");
    assert!(!app.document_state.command_refusal.is_armed());
}

/// #4064: a person's failed open arms nothing, so a command on the same path
/// that fails another way answers with its own reason only.
#[test]
fn a_command_after_a_persons_failed_open_answers_with_its_own_reason() {
    let _serial = serial();
    let dir = dir();
    let sheet = dir.path().join("twice4064.snxsch");
    let (mut app, answers) = headless_app();
    run_with_dialog(&mut app, &answers, MenuMessage::OpenProject, &sheet);
    assert!(
        !app.document_state.command_refusal.is_armed(),
        "a person's open arms nothing"
    );
    std::fs::write(&sheet, "[[[ not a schematic").expect("write garbage");
    let operand = format!("path={}", sheet.display());

    let reason = refused(&run_headless(&mut app, "open_document", &[&operand]));

    assert!(reason.contains("parse schematic"), "{reason}");
    assert!(!reason.contains("read schematic"), "{reason}");
}

/// #4064: each request sees only its own failure, and a success leaves the
/// slot empty.
#[test]
fn a_second_request_does_not_see_the_first_ones_reason() {
    let _serial = serial();
    let dir = dir();
    let (gone, bad, good) = (
        dir.path().join("first4064.snxsch"),
        dir.path().join("second4064.snxsch"),
        dir.path().join("good4064.snxsch"),
    );
    std::fs::write(&bad, "[[[ not a schematic").expect("write garbage");
    write_schematic(&good);
    let (mut app, _) = headless_app();
    let path = |p: &Path| format!("path={}", p.display());

    let first = refused(&run_headless(&mut app, "open_document", &[&path(&gone)]));
    let second = refused(&run_headless(&mut app, "open_document", &[&path(&bad)]));

    assert!(first.contains("first4064.snxsch"), "{first}");
    assert!(second.contains("second4064.snxsch"), "{second}");
    assert!(!second.contains("first4064.snxsch"), "{second}");
    let outcome = run_headless(&mut app, "open_document", &[&path(&good)]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert!(!app.document_state.command_refusal.is_armed());
}

/// #4064: the create worker's refusal of the location is the answer. The
/// folder already holds a project, so a project without its own folder is
/// refused there.
#[test]
fn new_project_with_profile_into_a_folder_that_refuses_answers_the_create_failure() {
    let _serial = serial();
    let dir = dir();
    std::fs::write(dir.path().join("Old.snxprj"), b"").expect("old project");
    let (mut app, _) = headless_app();
    let location = format!("location={}", dir.path().display());

    let reason = refused(&run_headless(
        &mut app,
        "new_project_with_profile",
        &["name=New4064", &location, "make_folder=false"],
    ));

    assert!(reason.contains("a project already exists in"), "{reason}");
    assert!(!reason.contains("Messages says why"), "{reason}");
    assert!(!dir.path().join("New4064.snxprj").exists());
    assert!(!app.document_state.command_refusal.is_armed());
}

#[test]
fn a_new_project_path_that_is_not_a_project_file_is_refused_with_its_reason() {
    let _serial = serial();
    let dir = dir();
    let file = dir.path().join("p.txt");
    let (mut app, _) = headless_app();
    let id = command("new_document");
    let operand = format!("path={}", file.display());
    let args = CommandArgs::parse_operands(&id, &[operand.as_str()]).expect("operands");
    let mark = log_mark();

    let (outcome, _) = app.run_operands(&id, &args);

    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("not refused: {outcome:?}");
    };
    let reason = reason.render_en_us();
    assert!(reason.contains("must end in .snxprj"), "{reason}");
    let log = messages_since(mark, &file.display().to_string());
    assert!(
        log.iter()
            .any(|m| m.contains("Failed to create new project")),
        "logged: {log:?}"
    );
    let (_, detail) = notice(&app).expect("the notice");
    assert!(detail.contains(&file.display().to_string()), "{detail}");
}

fn library_browser_tabs(app: &Signex) -> usize {
    app.document_state
        .tabs
        .iter()
        .filter(|tab| matches!(tab.kind, crate::app::TabKind::LibraryBrowser(_)))
        .count()
}

/// #4062: a command client's `open_document` of a library is refused before
/// anything opens, in any letter case and by the dialog answer too, and the
/// answer says what to do instead.
#[test]
fn open_document_of_a_library_is_refused_with_why_and_opens_nothing() {
    let _serial = serial();
    let dir = dir();
    let (mut app, answers) = headless_app();
    for name in ["BenchLib.snxlib", "Upper.SNXLIB"] {
        let library = dir.path().join(name);
        let operand = format!("path={}", library.display());
        let before = open_set(&app);

        let reason = refused(&run_headless(&mut app, "open_document", &[&operand]));

        assert!(reason.contains("a library is not a document"), "{reason}");
        assert!(reason.contains("`query_library`"), "{reason}");
        assert!(reason.contains("`document_info`"), "{reason}");
        assert_eq!(open_set(&app), before, "{name}: nothing opened");
        assert_eq!(library_browser_tabs(&app), 0, "{name}: no Library Browser");
        assert!(!app.library.pending_mounts.contains_key(&library));
        assert!(!app.document_state.command_refusal.is_armed());
    }

    let library = dir.path().join("Answered.snxlib");
    answers.replace_all([("path".to_string(), library.display().to_string())]);
    let id = command("open_document");
    let (outcome, task) = app.run_headless_command_in_test(&id, CommandArgs::none());
    settle(&mut app, task);
    assert!(
        refused(&outcome).contains("a library is not a document"),
        "the dialog answer is refused too: {outcome:?}"
    );
    assert_eq!(library_browser_tabs(&app), 0);
}

/// #4062: the refusal is the command client's only. A person's File ▸ Open
/// of a library still opens it in the Library Browser.
#[test]
fn a_persons_open_of_a_library_still_opens_the_library_browser() {
    use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
    use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
    use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};

    let _serial = serial();
    let dir = dir();
    let library = dir.path().join("Parts").join("Parts.snxlib");
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: uuid::Uuid::now_v7(),
        library: LibrarySection {
            name: "Parts".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    LocalGitAdapter::init(&library, manifest, options).expect("init library");
    let (mut app, _boot) = Signex::new();

    let task = app
        .open_path_reported(library.clone())
        .expect("the window's open is not refused");
    settle(&mut app, task);

    assert_eq!(library_browser_tabs(&app), 1, "the Library Browser opened");
}
