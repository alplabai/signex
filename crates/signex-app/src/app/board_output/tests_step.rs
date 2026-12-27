//! #2488 — the board STEP export through `Signex::update` (File ▸ Export ▸
//! STEP 3D Model, the save dialog's answer, the made model) and through the
//! headless path.

use super::tests::{app_with_board, output};
use super::{BoardOutputMsg, BoardStepBuilt};
use signex_i18n::RenderTranslatable;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::protected_targets;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

fn headless(app: &mut Signex, operands: &[&str]) -> (CommandOutcome, iced::Task<Message>) {
    let command = AppCommandId::new("export_board_step").unwrap();
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args)
}

fn read_step(path: &std::path::Path) -> String {
    let bytes = std::fs::read(path).expect("the STEP file was written");
    String::from_utf8(bytes).expect("STEP is ASCII")
}

#[test]
fn the_command_is_live_on_a_board_and_asks_for_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(dir.path());
    assert!(crate::app::command::is_enabled(
        &AppCommandId::new("export_board_step").unwrap(),
        &app.command_context(None)
    ));
    let task = app.dispatch_board_output_message(BoardOutputMsg::StepExportRequested);
    assert_eq!(task.units(), 1, "the save dialog");
}

#[test]
fn the_chosen_file_gets_the_board_and_its_parts() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("board.step");
    let task = output(
        &mut app,
        BoardOutputMsg::StepPathChosen {
            board,
            path: crate::io_ports::SavePick::for_test(file.clone()),
        },
    );
    settle(&mut app, task);
    let text = read_step(&file);
    assert!(text.starts_with("ISO-10303-21;"));
    assert!(text.contains("AUTOMOTIVE_DESIGN"), "AP214 by default");
    assert_eq!(text.matches("=MANIFOLD_SOLID_BREP('Board'").count(), 1);
    assert!(text.contains("=SHELL_BASED_SURFACE_MODEL("), "the parts");
    assert!(app.document_view.error_notice.is_none());
}

#[test]
fn a_model_that_could_not_be_made_is_reported_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("board.step");
    let _model = output(
        &mut app,
        BoardOutputMsg::StepPathChosen {
            board: board.clone(),
            path: crate::io_ports::SavePick::for_test(file.clone()),
        },
    );
    let task = app.dispatch_board_output_message(BoardOutputMsg::StepBuilt {
        board,
        path: file.clone(),
        built: Err("the kernel failed".to_owned()),
    });
    assert_eq!(task.units(), 0, "no write");
    assert!(app.document_view.error_notice.is_some());
    settle(&mut app, task);
    assert!(!file.exists());
}

#[test]
fn warnings_name_dropped_holes_and_unread_models() {
    let built = BoardStepBuilt {
        step: signex_renderer::board3d::BoardStep {
            bytes: Vec::new(),
            parts: 0,
            dropped_holes: 2,
            pockets_left_out: 0,
        },
        unread_models: vec![("lib:fp@1".to_owned(), "not found".to_owned())],
    };
    let warnings = super::step::step_warnings(&built);
    assert_eq!(warnings.len(), 2);
    assert!(warnings[0].contains("2 hole(s)"));
    assert!(warnings[1].contains("lib:fp@1") && warnings[1].contains("not found"));
}

#[test]
fn the_cli_writes_the_board_step_in_the_asked_schema() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("out.stp");
    let document = format!("document={}", board.display());
    let path = format!("path={}", file.display());
    let (outcome, task) = headless(&mut app, &[&document, &path, "schema=ap242"]);
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(answer["schema"], "ap242");
    settle(&mut app, task);
    let text = read_step(&file);
    assert!(text.contains("AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF"));
    assert!(text.contains("FILE_NAME('out.stp'"));
}

/// The command as `signex-cli` runs it, every subject confined to the
/// project: it answers once the model is on disk, and a write that fails is
/// a refusal with the reason, not an answer. Since #4254 its folder `path`
/// meets the extension check first; the failing write itself is pinned by
/// `a_step_write_that_fails_is_a_refusal_naming_the_path`.
#[test]
fn a_headless_run_answers_only_for_a_written_step() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    app.configure_headless(Default::default());
    let document = format!("document={}", board.display());
    let file = elsewhere.path().join("board.step");

    let (written, _) = headless(&mut app, &[&document, &format!("path={}", file.display())]);
    assert!(
        matches!(written, CommandOutcome::Answered(_)),
        "{written:?}"
    );
    assert!(read_step(&file).starts_with("ISO-10303-21;"));

    let folder = elsewhere.path().display();
    let (failed, _) = headless(&mut app, &[&document, &format!("path={folder}")]);
    assert!(
        matches!(&failed, CommandOutcome::Disabled { reason }
            if reason.render_en_us().contains(&folder.to_string())),
        "{failed:?}"
    );
}

/// `path` naming a design file or a place in `.git` is refused and nothing
/// written; a STEP file already there is replaced.
#[test]
fn a_command_step_replaces_a_step_file_and_never_a_design_file() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let document = format!("document={}", board.display());
    let sheet = dir.path().join("main.snxsch");
    std::fs::write(&sheet, "the sheet").unwrap();
    let file = dir.path().join("board.step");
    std::fs::write(&file, "an older model").unwrap();

    for (target, word) in protected_targets(&sheet) {
        let path = format!("path={}", target.display());
        let (outcome, _) = headless(&mut app, &[&document, &path]);
        assert!(
            matches!(&outcome, CommandOutcome::Disabled { reason }
                if reason.render_en_us().contains(word)),
            "{outcome:?}"
        );
    }
    assert_eq!(std::fs::read(&sheet).unwrap(), b"the sheet");
    assert!(!dir.path().join(".git/out").exists());

    let (outcome, _) = headless(&mut app, &[&document, &format!("path={}", file.display())]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert!(read_step(&file).starts_with("ISO-10303-21;"));
}

/// `export_board_step` of `board` to `target`, its task run to the end.
fn step_to(app: &mut Signex, board: &std::path::Path, target: &std::path::Path) -> CommandOutcome {
    let document = format!("document={}", board.display());
    let path = format!("path={}", target.display());
    let (outcome, task) = headless(app, &[&document, &path]);
    settle(app, task);
    outcome
}

fn refusal(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// A STEP model goes into a `.step` or `.stp` file; the refusal of any
/// other file names both, and nothing is written (#4254).
#[test]
fn the_cli_refuses_a_file_that_is_not_step_and_names_both_extensions() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    for name in ["model.txt", "model.pdf", "model"] {
        let target = dir.path().join(name);
        let reason = refusal(&step_to(&mut app, &board, &target));
        assert!(!target.exists(), "{name}: nothing written");
        assert!(reason.contains(".step/.stp"), "{name}: {reason}");
    }
}

/// The extension is read in any letter case: `MODEL.STEP` and `Model.Stp`
/// are STEP files.
#[test]
fn the_cli_takes_a_step_extension_in_any_case() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    for name in ["MODEL.STEP", "Model.Stp"] {
        let target = dir.path().join(name);
        let outcome = step_to(&mut app, &board, &target);
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{name}: {outcome:?}"
        );
        assert!(read_step(&target).starts_with("ISO-10303-21;"), "{name}");
    }
}

/// A Signex document is one in any case: `BOARD.SNXPCB` is refused and
/// keeps its bytes.
#[test]
fn the_cli_refuses_a_design_file_whatever_its_case() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let shouted = dir.path().join("BOARD.SNXPCB");
    std::fs::write(&shouted, b"a design file").unwrap();
    let reason = refusal(&step_to(&mut app, &board, &shouted));
    assert_eq!(std::fs::read(&shouted).unwrap(), b"a design file");
    assert!(reason.contains("Signex document"), "{reason}");
}

/// A path into a `.git` folder is refused, also when `..` leads there.
#[test]
fn the_cli_refuses_a_path_into_a_git_folder_also_through_dot_dot() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let git = dir.path().join(".git");
    std::fs::create_dir(&git).unwrap();
    let climb = dir.path().join("out").join("..");
    for target in [
        git.join("model.step"),
        climb.join(".git").join("model.step"),
    ] {
        let reason = refusal(&step_to(&mut app, &board, &target));
        assert!(!git.join("model.step").exists(), "{}", target.display());
        assert!(reason.contains(".git folder"), "{reason}");
    }
}

/// A `.step` path the write cannot take (a folder of that name) is still a
/// refusal naming it, past the extension check.
#[test]
fn a_step_write_that_fails_is_a_refusal_naming_the_path() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    app.configure_headless(Default::default());
    let taken = elsewhere.path().join("model.step");
    std::fs::create_dir(&taken).unwrap();
    let reason = refusal(&step_to(&mut app, &board, &taken));
    assert!(reason.contains(&taken.display().to_string()), "{reason}");
    // the write's own refusal, past the extension check
    assert!(reason.contains("is not a regular file"), "{reason}");
    assert!(taken.is_dir(), "the folder is kept");
}

/// Start the command for `board` to `file`: its ticket, and the model's
/// making.
fn started(
    app: &mut Signex,
    board: &std::path::Path,
    file: &std::path::Path,
) -> (u64, iced::Task<Message>) {
    let command = AppCommandId::new("export_board_step").unwrap();
    let document = format!("document={}", board.display());
    let path = format!("path={}", file.display());
    let args = CommandArgs::parse_operands(&command, &[&document, &path]).expect("operands parse");
    match app.run_operands(&command, &args) {
        (CommandOutcome::Deferred { ticket }, task) => (ticket, task),
        (outcome, _) => panic!("not deferred: {outcome:?}"),
    }
}

/// The project closed while the model was made: its folder is released, so
/// the command is refused and nothing is written there.
#[test]
fn a_project_closed_while_the_model_is_made_takes_no_command_export() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("board.step");
    let (ticket, model) = started(&mut app, &board, &file);

    let closing = app.close_active_project();
    settle(&mut app, closing);
    assert!(app.document_state.projects.is_empty(), "closed");
    let (outcome, _) = app.settle_deferred(ticket, model);

    assert!(
        matches!(&outcome, CommandOutcome::Disabled { reason }
            if reason.render_en_us().contains("is not bound for writing")),
        "{outcome:?}"
    );
    assert!(!file.exists(), "nothing written");
}

/// A command's export cancelled in the status bar refuses the command.
#[test]
fn a_cancelled_command_export_refuses_the_command() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("board.step");
    let (ticket, task) = started(&mut app, &board, &file);

    let _ = output(&mut app, BoardOutputMsg::StepCancelRequested);
    let (outcome, _) = app.settle_deferred(ticket, task);

    assert!(
        matches!(&outcome, CommandOutcome::Disabled { reason }
            if reason.render_en_us().contains("cancelled")),
        "{outcome:?}"
    );
    assert!(!file.exists());
}

#[test]
fn the_cli_refuses_an_unknown_schema() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let document = format!("document={}", board.display());
    let path = format!("path={}", dir.path().join("x.step").display());
    let (outcome, task) = headless(&mut app, &[&document, &path, "schema=iges"]);
    assert!(
        matches!(&outcome, CommandOutcome::Disabled { reason } if reason.render_en_us().contains("ap214")),
        "{outcome:?}"
    );
    assert_eq!(task.units(), 0);
}

/// #2498: the board body is the first half of the bar, the file's faces
/// the second.
#[test]
fn the_export_percent_runs_through_the_body_then_the_file() {
    use super::step::overall_percent;
    use signex_renderer::board3d::BuildStage::{Body, StepFaces};
    assert_eq!(overall_percent(Body, 0, 10), 0);
    assert_eq!(overall_percent(Body, 5, 10), 25);
    assert_eq!(overall_percent(Body, 10, 10), 50);
    assert_eq!(overall_percent(StepFaces, 0, 40), 50);
    assert_eq!(overall_percent(StepFaces, 40, 40), 100);
    assert_eq!(overall_percent(StepFaces, 0, 0), 100, "nothing to write");
    assert_eq!(overall_percent(Body, 12, 10), 50, "never past its half");
}

/// #2498: a started export is tracked for the status bar until its model
/// comes back, and the bar's progress follows it.
#[test]
fn a_running_export_is_tracked_until_its_model_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("board.step");
    let task = output(
        &mut app,
        BoardOutputMsg::StepPathChosen {
            board,
            path: crate::io_ports::SavePick::for_test(file.clone()),
        },
    );
    let run = app
        .ui_state
        .board_output
        .step_export
        .as_ref()
        .expect("running");
    assert_eq!((run.path.as_path(), run.percent), (file.as_path(), 0));
    let _ = output(&mut app, BoardOutputMsg::StepProgressed(40));
    assert_eq!(
        app.ui_state
            .board_output
            .step_export
            .as_ref()
            .map(|r| r.percent),
        Some(40)
    );
    settle(&mut app, task);
    assert!(app.ui_state.board_output.step_export.is_none(), "it ended");
    assert!(file.exists());
}

/// #2498: a second export waits for the first; the CLI is refused.
#[test]
fn a_second_export_is_refused_while_one_runs() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let first = output(
        &mut app,
        BoardOutputMsg::StepPathChosen {
            board: board.clone(),
            path: crate::io_ports::SavePick::for_test(dir.path().join("a.step")),
        },
    );
    let second = output(
        &mut app,
        BoardOutputMsg::StepPathChosen {
            board: board.clone(),
            path: crate::io_ports::SavePick::for_test(dir.path().join("b.step")),
        },
    );
    assert_eq!(second.units(), 0, "nothing started");
    let document = format!("document={}", board.display());
    let path = format!("path={}", dir.path().join("c.step").display());
    let (outcome, task) = headless(&mut app, &[document.as_str(), path.as_str()]);
    assert!(
        matches!(&outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    assert_eq!(task.units(), 0);
    settle(&mut app, first);
    assert!(dir.path().join("a.step").exists());
    assert!(!dir.path().join("b.step").exists());
}

/// #2498: the status bar's cancel stops the export; nothing is written and
/// no error is shown.
#[test]
fn a_cancelled_export_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("board.step");
    let task = output(
        &mut app,
        BoardOutputMsg::StepPathChosen {
            board,
            path: crate::io_ports::SavePick::for_test(file.clone()),
        },
    );
    let _ = app.update(Message::Ui(crate::app::UiMsg::StatusBar(
        crate::app::StatusBarRequest::CancelStepExport,
    )));
    let run = app
        .ui_state
        .board_output
        .step_export
        .as_ref()
        .expect("running");
    assert!(run.is_cancelled());
    settle(&mut app, task);
    assert!(app.ui_state.board_output.step_export.is_none());
    assert!(!file.exists(), "nothing written");
    assert!(app.document_view.error_notice.is_none(), "no error");
}

/// #2498: `vias=false` leaves the vias out and says so in the answer.
#[test]
fn the_cli_can_leave_the_vias_out() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("no-vias.step");
    let document = format!("document={}", board.display());
    let path = format!("path={}", file.display());
    let (outcome, task) = headless(&mut app, &[&document, &path, "vias=false"]);
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(answer["vias"], false);
    settle(&mut app, task);
    assert!(read_step(&file).contains("=MANIFOLD_SOLID_BREP('Board'"));
}

/// #2498: without `vias` the model has no via hole walls and the answer
/// says `vias` is false; the menu's file dialog path leaves them out too.
#[test]
fn the_cli_leaves_the_vias_out_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("default.step");
    let document = format!("document={}", board.display());
    let path = format!("path={}", file.display());
    let (outcome, task) = headless(&mut app, &[&document, &path]);
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(answer["vias"], false);
    settle(&mut app, task);
    let text = read_step(&file);
    assert!(text.contains("=MANIFOLD_SOLID_BREP('Board'"));
    assert!(!text.contains("Hole "), "no via hole wall");

    let menu_file = dir.path().join("menu.step");
    let task = output(
        &mut app,
        BoardOutputMsg::StepPathChosen {
            board,
            path: crate::io_ports::SavePick::for_test(menu_file.clone()),
        },
    );
    settle(&mut app, task);
    assert!(!read_step(&menu_file).contains("Hole "), "no via hole wall");
}

/// #2498: `vias=true` cuts the via's hole wall into the board body.
#[test]
fn vias_true_cuts_the_vias() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("with-vias.step");
    let document = format!("document={}", board.display());
    let path = format!("path={}", file.display());
    let (outcome, task) = headless(&mut app, &[&document, &path, "vias=true"]);
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(answer["vias"], true);
    settle(&mut app, task);
    assert!(read_step(&file).contains("Hole "), "the via's hole wall");
}
