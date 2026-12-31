//! #2470: the board writers on the agent channel. `export_board_report`,
//! `export_board_pdf` and `fabrication_outputs` write only inside the named
//! board's project folder, never over a Signex document or an existing file
//! without `overwrite=true`, and are answered once the file is written, so a
//! write that is refused (a link out of the project) is refused on the
//! socket too.

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_types::schematic::SchematicSheet;

use super::{Pending, app_in, call, call_pending, call_settled, fixture, settle_pending};
use crate::app::project_git::{ProjectGitMsg, SwitchDone};
use crate::app::{Message, Signex};
use crate::keymap::permission::AgentPermissionMode as Mode;
use crate::task_driver::TaskDriver;

/// The corpus regulator board: it has an outline, so its PDF and its
/// fabrication files can be made.
fn regulator() -> signex_types::pcb::PcbBoard {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../signex-types/tests/corpus/pcb/real/linear-regulator.snxpcb");
    let text = std::fs::read_to_string(file).expect("the corpus board");
    signex_types::format::SnxPcb::parse(&text)
        .expect("it parses")
        .board
}

/// The fixture's project in `dir` with the regulator board saved as
/// `P.snxpcb` and open behind `b`; the board's path. The child sheet the
/// open ones place is on disk: no open sheet has the parts of this board, so
/// a drawing of it reads the closed sheets for the parts not fitted.
fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    write_the_child(dir);
    let mut app = app_in(dir);
    let board = regulator();
    let path = dir.join("P.snxpcb");
    let text = signex_types::format::SnxPcb::new(board.clone())
        .write_string()
        .expect("encode");
    std::fs::write(&path, text).expect("write the board");
    app.open_pcb_tab(path.clone(), "P.snxpcb".to_string(), board);
    app.document_state.projects[0].data.pcb_file = Some("P.snxpcb".to_string());
    let project = app.document_state.projects[0].id;
    for tab in &mut app.document_state.tabs {
        tab.project_id = Some(project);
    }
    fixture::activate(&mut app, &dir.join("b.snxsch"));
    crate::app::handlers::menu::export::tests::bind_projects(&mut app);
    (app, path)
}

/// Write `power.snxsch`, the empty child sheet the fixture's sheets place.
fn write_the_child(dir: &Path) {
    let child = SchematicSheet {
        uuid: uuid::Uuid::from_u128(0x3814),
        paper_size: "A4".into(),
        ..SchematicSheet::default()
    };
    let text = signex_types::format::SnxSchematic::new(child)
        .write_string()
        .expect("encode");
    std::fs::write(dir.join("power.snxsch"), text).expect("write the child sheet");
}

/// Run `pending` until `file` is on disk. The app has not heard of the write
/// yet: what is left of the request tells it.
fn run_until_written(app: &mut Signex, pending: Pending, file: &Path) -> Pending {
    let Pending { mut task, answer } = pending;
    loop {
        let brought = TaskDriver::new().outputs(task).expect("the work ran");
        if file.is_file() {
            let task = Task::batch(brought.into_iter().map(Task::done));
            return Pending { task, answer };
        }
        assert!(!brought.is_empty(), "nothing wrote {}", file.display());
        task = Task::batch(brought.into_iter().map(|message| app.update(message)));
    }
}

fn reason(reply: &Value) -> &str {
    reply["reason"].as_str().unwrap_or_default()
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

fn report(app: &mut Signex, board: &Path, target: &Path, extra: Value) -> Value {
    let mut args = json!({"document": text(board), "kind": "bom", "path": text(target)});
    if let (Some(args), Some(extra)) = (args.as_object_mut(), extra.as_object()) {
        args.extend(extra.clone());
    }
    call_settled(app, "export_board_report", args)
}

#[test]
fn a_report_is_answered_once_written_and_replaced_only_with_overwrite() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, board) = app_with_board(dir.path());
    let csv = dir.path().join("bom.csv");
    let written = report(&mut app, &board, &csv, json!({}));
    assert_eq!(written["status"], "answered", "{written}");
    assert!(csv.is_file(), "the CSV is written in the project");

    let again = report(&mut app, &board, &csv, json!({}));
    assert_eq!(again["status"], "refused", "{again}");
    assert!(reason(&again).contains("overwrite=true"), "{again}");
    let replaced = report(&mut app, &board, &csv, json!({"overwrite": true}));
    assert_eq!(replaced["status"], "answered", "{replaced}");
}

/// The data-loss case: a writer aimed at the project's own board is refused
/// whatever `overwrite` says, and the board's bytes do not change.
#[test]
fn a_signex_document_is_never_a_target_and_its_bytes_stay() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, board) = app_with_board(dir.path());
    let before = std::fs::read(&board).expect("the board");
    for overwrite in [false, true] {
        let reply = report(&mut app, &board, &board, json!({"overwrite": overwrite}));
        assert_eq!(reply["status"], "refused", "{reply}");
        assert!(reason(&reply).contains("Signex document"), "{reply}");
        let pdf = call_settled(
            &mut app,
            "export_board_pdf",
            json!({"document": text(&board), "path": text(&board), "overwrite": overwrite}),
        );
        assert_eq!(pdf["status"], "refused", "{pdf}");
    }
    assert_eq!(std::fs::read(&board).expect("the board"), before);
}

#[test]
fn a_git_folder_and_the_wrong_extension_are_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, board) = app_with_board(dir.path());
    let git = dir.path().join(".git").join("bom.csv");
    let reply = report(&mut app, &board, &git, json!({}));
    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(reason(&reply).contains(".git"), "{reply}");
    let fab = call_settled(
        &mut app,
        "fabrication_outputs",
        json!({"document": text(&board), "path": text(&dir.path().join(".GIT"))}),
    );
    assert_eq!(fab["status"], "refused", "{fab}");

    let pdf = call_settled(
        &mut app,
        "export_board_pdf",
        json!({"document": text(&board), "path": text(&dir.path().join("board.csv"))}),
    );
    assert_eq!(pdf["status"], "refused", "{pdf}");
    assert!(reason(&pdf).contains(".pdf"), "{pdf}");
}

#[test]
fn the_pdf_and_the_fabrication_files_are_written_inside_the_project() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, board) = app_with_board(dir.path());
    let pdf = dir.path().join("board.pdf");
    let reply = call_settled(
        &mut app,
        "export_board_pdf",
        json!({"document": text(&board), "path": text(&pdf)}),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(std::fs::read(&pdf).expect("written").starts_with(b"%PDF"));

    let fab = dir.path().join("fab");
    let reply = call_settled(
        &mut app,
        "fabrication_outputs",
        json!({"document": text(&board), "path": text(&fab), "kinds": "gerber,drill"}),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
    let files = reply["data"]["files"].as_array().expect("files");
    assert!(!files.is_empty(), "{reply}");
    for file in files {
        let path = PathBuf::from(file["path"].as_str().expect("a path"));
        assert!(path.starts_with(&fab) && path.is_file(), "{file}");
    }
}

/// Without the child sheet, which parts are fitted is unknown.
#[test]
fn a_board_pdf_is_refused_naming_a_child_sheet_that_is_not_there() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, board) = app_with_board(dir.path());
    std::fs::remove_file(dir.path().join("power.snxsch")).expect("the child sheet");
    let pdf = dir.path().join("board.pdf");

    let reply = call_settled(
        &mut app,
        "export_board_pdf",
        json!({"document": text(&board), "path": text(&pdf)}),
    );

    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(reason(&reply).contains("power.snxsch"), "{reply}");
    assert!(reason(&reply).contains("is not there"), "{reply}");
    assert!(!pdf.exists(), "a PDF was written");
}

/// #3684: the permission mode is met again only by owed work that has not
/// run. An export Full auto let in writes on a worker; set to Plan while it
/// writes, its reply still reports the files it wrote, not a refusal.
#[test]
fn an_export_written_before_the_mode_became_plan_reports_its_files() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, board) = app_with_board(dir.path());
    let fab = dir.path().join("fab");
    let args = json!({"document": text(&board), "path": text(&fab), "kinds": "gerber,drill"});
    let pending = call_pending(&mut app, "fabrication_outputs", args);
    let project = dir.path().join("P.snxprj");
    app.agent
        .permission
        .project_modes
        .insert(project, Mode::Plan);

    let reply = settle_pending(&mut app, pending);

    assert_eq!(reply["status"], "answered", "{reply}");
    let files = reply["data"]["files"].as_array().expect("files");
    assert!(!files.is_empty(), "{reply}");
    for file in files {
        let path = PathBuf::from(file["path"].as_str().expect("a path"));
        assert!(path.starts_with(&fab) && path.is_file(), "{file}");
    }
}

/// #3700: an export whose worker wrote its files while the agent session
/// ended (`end`) reports them, with a note that the session ended, and its
/// Messages line is logged, never a refusal for files on disk.
fn export_written_after_the_session_ended(end: fn(&mut Signex), why: &str) {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, board) = app_with_board(dir.path());
    let fab = dir.path().join("fab");
    let args = json!({"document": text(&board), "path": text(&fab), "kinds": "gerber,drill"});
    let pending = call_pending(&mut app, "fabrication_outputs", args);
    end(&mut app);

    let reply = settle_pending(&mut app, pending);

    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(reason(&reply).contains("session ended"), "{reply}");
    assert!(reason(&reply).contains(why), "{reply}");
    let files = reply["data"]["files"].as_array().expect("files");
    assert!(!files.is_empty(), "{reply}");
    for file in files {
        let path = PathBuf::from(file["path"].as_str().expect("a path"));
        assert!(path.starts_with(&fab) && path.is_file(), "{file}");
    }
    let messages = reply["messages"].as_array().expect("messages");
    assert!(!messages.is_empty(), "the export's Messages line: {reply}");
}

#[test]
fn an_export_written_when_connections_went_off_reports_its_files() {
    export_written_after_the_session_ended(
        |app| app.ui_state.agent_connections_enabled = false,
        "agent connections are off",
    );
}

#[test]
fn an_export_written_when_the_session_token_changed_reports_its_files() {
    export_written_after_the_session_ended(
        |app| app.agent.rotate_ids(),
        "the session token is missing or wrong",
    );
}

/// #3814: `export_board_report` and `export_board_pdf` write their file on
/// a worker too. When agent connections went off after the write and before
/// the reply, the reply is the real result with a note that the session
/// ended, never a refusal for a file on disk.
#[test]
fn a_board_report_and_pdf_written_when_connections_went_off_report_their_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, board) = app_with_board(dir.path());
    let csv = dir.path().join("bom.csv");
    let pdf = dir.path().join("board.pdf");
    let report_args = json!({"document": text(&board), "kind": "bom", "path": text(&csv)});
    let pdf_args = json!({"document": text(&board), "path": text(&pdf)});
    for (id, args, file) in [
        ("export_board_report", report_args, &csv),
        ("export_board_pdf", pdf_args, &pdf),
    ] {
        app.ui_state.agent_connections_enabled = true;
        let pending = call_pending(&mut app, id, args);
        let pending = run_until_written(&mut app, pending, file);
        app.ui_state.agent_connections_enabled = false;

        let reply = settle_pending(&mut app, pending);

        assert_eq!(reply["status"], "answered", "{id}: {reply}");
        assert!(reason(&reply).contains("session ended"), "{id}: {reply}");
        assert!(
            reason(&reply).contains("agent connections are off"),
            "{id}: {reply}"
        );
        assert!(file.is_file(), "{id}: the file is on disk");
    }
}

/// #4445: the PDF first reads a closed sheet for the parts not fitted, and is
/// drawn and written once that landed. A session that ends in between turns
/// it away: nothing is written yet, so nothing is reported as written.
#[test]
fn a_board_pdf_is_not_written_when_the_session_ended_before_its_write() {
    type EndSession = fn(&mut Signex);
    let ends: [(EndSession, &str); 2] = [
        (
            |app| app.ui_state.agent_connections_enabled = false,
            "agent connections are off",
        ),
        (
            |app| app.agent.rotate_ids(),
            "the session token is missing or wrong",
        ),
    ];
    for (end, why) in ends {
        let dir = tempfile::tempdir().expect("temp dir");
        let (mut app, board) = app_with_board(dir.path());
        let pdf = dir.path().join("board.pdf");
        let args = json!({"document": text(&board), "path": text(&pdf)});
        let pending = call_pending(&mut app, "export_board_pdf", args);
        end(&mut app);

        let reply = settle_pending(&mut app, pending);

        assert_eq!(reply["status"], "refused", "{reply}");
        assert!(reason(&reply).contains(why), "{reply}");
        assert!(!reason(&reply).contains("session ended"), "{reply}");
        assert!(!pdf.exists(), "{why}: a PDF was written");
    }
}

/// #3814: a board report whose write was refused (a folder linking out of
/// the project) wrote nothing, so a closed gate still turns its reply away.
#[cfg(unix)]
#[test]
fn a_board_report_that_was_not_written_is_turned_away_by_a_closed_gate() {
    let dir = tempfile::tempdir().expect("temp dir");
    let outside = tempfile::tempdir().expect("temp dir");
    let (mut app, board) = app_with_board(dir.path());
    std::os::unix::fs::symlink(outside.path(), dir.path().join("out")).expect("link");
    let csv = dir.path().join("out").join("bom.csv");
    let args = json!({"document": text(&board), "kind": "bom", "path": text(&csv)});
    let pending = call_pending(&mut app, "export_board_report", args);
    app.ui_state.agent_connections_enabled = false;

    let reply = settle_pending(&mut app, pending);

    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(!reason(&reply).contains("session ended"), "{reply}");
    assert_eq!(std::fs::read_dir(outside.path()).expect("read").count(), 0);
}

/// The gate refuses a relative path (the operand is not a path) and one
/// with `..`; a path that only shares a prefix with the project folder is
/// refused by the write, which resolves both.
#[test]
fn a_relative_path_a_dot_dot_and_a_sibling_folder_are_refused() {
    let base = tempfile::tempdir().expect("temp dir");
    let project = base.path().join("p");
    let sibling = base.path().join("pp");
    std::fs::create_dir_all(&project).expect("project folder");
    std::fs::create_dir_all(&sibling).expect("sibling folder");
    let (mut app, board) = app_with_board(&project);

    let relative = call(
        &mut app,
        "export_board_report",
        json!({"document": text(&board), "kind": "bom", "path": "bom.csv"}),
    );
    assert_eq!(relative["status"], "refused", "{relative}");
    assert!(reason(&relative).contains("absolute"), "{relative}");

    let up = project.join("..").join("pp").join("bom.csv");
    let dotdot = report(&mut app, &board, &up, json!({}));
    assert_eq!(dotdot["status"], "refused", "{dotdot}");
    assert!(reason(&dotdot).contains("without `..`"), "{dotdot}");

    for (id, target) in [
        ("export_board_report", sibling.join("bom.csv")),
        ("export_board_pdf", sibling.join("board.pdf")),
        ("fabrication_outputs", sibling.join("fab")),
    ] {
        let mut args = json!({"document": text(&board), "path": text(&target)});
        if id == "export_board_report" {
            args["kind"] = json!("bom");
        }
        let reply = call_settled(&mut app, id, args);
        assert_eq!(reply["status"], "refused", "{id}: {reply}");
    }
    assert_eq!(std::fs::read_dir(&sibling).expect("read").count(), 0);
}

/// The checkout of another branch over `project` changed the file of its
/// board and reported back. The switch is over for an export once the board
/// is read again, which the task returned does.
fn switch_branch(app: &mut Signex, project: &Path) -> Task<Message> {
    app.document_state
        .begin_branch_switch(project.to_path_buf());
    app.begin_checkout("other".to_string());
    let done = SwitchDone {
        root: project.to_path_buf(),
        branch: "other".to_string(),
        changed: vec![PathBuf::from("P.snxpcb")],
        reopen: Vec::new(),
        projects: Vec::new(),
    };
    let switched = ProjectGitMsg::BranchSwitched {
        project_id: app.document_state.projects[0].id,
        result: Ok(done),
    };
    app.update(switched.into())
}

/// What `fabrication_outputs` into `folder` is answered when it is asked for
/// during a branch switch. What the request itself left to run is dropped, so
/// an answer comes only from the run that starts when the switch is over. The
/// assembly drawing makes that run read a closed sheet before it writes.
fn fabrication_after_a_switch(
    app: &mut Signex,
    (project, board): (&Path, &Path),
    folder: &Path,
) -> Value {
    let landing = switch_branch(app, project);
    let args = json!({
        "document": text(board),
        "path": text(folder),
        "kinds": "gerber,assembly_pdf",
    });
    let Pending { task, mut answer } = call_pending(app, "fabrication_outputs", args);
    assert!(matches!(answer.try_recv(), Ok(None)), "it waits");
    assert!(!folder.exists(), "nothing is written while it waits");
    drop(task);

    let task = landing;
    settle_pending(app, Pending { task, answer })
}

/// #4445: exports that waited keep their target rules.
#[test]
fn an_export_that_waited_for_a_switch_writes_only_inside_the_project() {
    let base = tempfile::tempdir().expect("temp dir");
    let project = base.path().join("p");
    let sibling = base.path().join("pp");
    std::fs::create_dir_all(&project).expect("project folder");
    std::fs::create_dir_all(&sibling).expect("sibling folder");
    let (mut app, board) = app_with_board(&project);

    let inside = project.join("fab");
    let reply = fabrication_after_a_switch(&mut app, (&project, &board), &inside);
    assert_eq!(reply["status"], "answered", "{reply}");
    let files = reply["data"]["files"].as_array().expect("files");
    assert!(!files.is_empty(), "{reply}");
    for file in files {
        let path = PathBuf::from(file["path"].as_str().expect("a path"));
        assert!(path.starts_with(&inside) && path.is_file(), "{file}");
    }

    let outside = sibling.join("fab");
    let reply = fabrication_after_a_switch(&mut app, (&project, &board), &outside);
    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(std::fs::read_dir(&sibling).expect("read").count(), 0);
}

/// A folder in the project that links out of it: the write is refused, the
/// socket says so, and nothing lands where the link points.
#[cfg(unix)]
#[test]
fn a_link_out_of_the_project_is_refused_on_the_socket_and_not_written() {
    let dir = tempfile::tempdir().expect("temp dir");
    let outside = tempfile::tempdir().expect("temp dir");
    let (mut app, board) = app_with_board(dir.path());
    std::os::unix::fs::symlink(outside.path(), dir.path().join("out")).expect("link");

    let csv = report(
        &mut app,
        &board,
        &dir.path().join("out").join("bom.csv"),
        json!({}),
    );
    assert_eq!(csv["status"], "refused", "{csv}");
    assert!(reason(&csv).contains("lies outside the project"), "{csv}");

    let pdf = call_settled(
        &mut app,
        "export_board_pdf",
        json!({"document": text(&board), "path": text(&dir.path().join("out").join("b.pdf"))}),
    );
    assert_eq!(pdf["status"], "refused", "{pdf}");

    let fab = call_settled(
        &mut app,
        "fabrication_outputs",
        json!({"document": text(&board), "path": text(&dir.path().join("out").join("fab")), "kinds": "gerber"}),
    );
    assert_eq!(fab["status"], "refused", "{fab}");
    assert_eq!(std::fs::read_dir(outside.path()).expect("read").count(), 0);
}

/// The project folder reached through a link (macOS's `/var` is
/// `/private/var`, a linked home): a path spelled through the link is not
/// refused for its spelling, as the write resolves both.
#[cfg(unix)]
#[test]
fn a_project_reached_through_a_link_is_written_through_either_spelling() {
    let base = tempfile::tempdir().expect("temp dir");
    let real = base.path().join("real");
    std::fs::create_dir_all(&real).expect("folder");
    let linked = base.path().join("linked");
    std::os::unix::fs::symlink(&real, &linked).expect("link");
    let (mut app, board) = app_with_board(&linked);
    for (folder, name) in [(&linked, "a.csv"), (&real, "b.csv")] {
        let reply = report(&mut app, &board, &folder.join(name), json!({}));
        assert_eq!(reply["status"], "answered", "{name}: {reply}");
        assert!(real.join(name).is_file(), "{name}");
    }
}
