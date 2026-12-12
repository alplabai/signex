//! #3250: the checklist's file commands. `project_export_checklist_csv`
//! writes only by the export rule (no Signex document, no file replaced
//! without `overwrite=true`, nothing but a regular file replaced) and is
//! answered only once the file is written; a command waiting on its file
//! work is answered when its project closes meanwhile; a failed import,
//! template save or library read from the tab is said in Messages.

use iced::Task;
use signex_i18n::RenderTranslatable;
use signex_types::project::ChecklistTemplate;

use super::ChecklistMsg;
use super::library_tests::{app_as_jberg, click};
use super::tests::{refusal, settle, start};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::io_ports::HeadlessAnswers;
use crate::keymap::AppCommandId;

/// Run catalog command `id` on the project with `operands`, its task not
/// driven yet.
fn begin(app: &mut Signex, id: &str, operands: &[&str]) -> (CommandOutcome, Task<Message>) {
    let document = format!("document={}", app.document_state.projects[0].path.display());
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    app.run_operands(&command, &args)
}

/// The outcome of the command that waits on `ticket`, once `task` is driven.
fn finish(app: &mut Signex, ran: (CommandOutcome, Task<Message>)) -> CommandOutcome {
    match ran {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (other, _) => panic!("the command did not wait for its file: {other:?}"),
    }
}

/// Close Project on the clean project `id`, its sheet references resolved
/// at once.
fn close_project(app: &mut Signex, id: ProjectId) {
    use crate::app::{ContextMenuMsg, ProjectMsg, ProjectTreeAction};
    let _resolve = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        ProjectTreeAction::CloseProject(vec![id.to_string()]),
    )));
    let result = app.resolve_sheet_refs_blocking();
    let _closed = app.update(Message::Project(ProjectMsg::CloseRefsResolved {
        project_id: id,
        result,
    }));
}

fn reason_of(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn the_csv_command_never_writes_over_a_signex_document_or_an_unconfirmed_file() {
    let (mut app, id, dir) = app_as_jberg();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    let project = app.document_state.projects[0].path.clone();
    let sheet = dir.path().join("a.snxsch");
    std::fs::write(&sheet, "sheet").expect("the sheet");
    let before = std::fs::read(&project).expect("the project file");
    for target in [&project, &sheet] {
        let path = format!("path={}", target.display());
        let reason = refusal(
            &mut app,
            "project_export_checklist_csv",
            &[path.as_str(), "overwrite=true"],
        );
        assert!(reason.contains("names a Signex document"), "{reason}");
    }
    assert_eq!(std::fs::read(&project).expect("the project file"), before);
    assert_eq!(std::fs::read(&sheet).expect("the sheet"), b"sheet");

    let text = dir.path().join("notes.txt");
    let path = format!("path={}", text.display());
    let reason = refusal(&mut app, "project_export_checklist_csv", &[path.as_str()]);
    assert!(reason.contains("is a .csv file"), "{reason}");

    // A file already there is replaced only with `overwrite=true`.
    let kept = dir.path().join("kept.csv");
    std::fs::write(&kept, "keep").expect("the CSV");
    let path = format!("path={}", kept.display());
    let ran = begin(&mut app, "project_export_checklist_csv", &[path.as_str()]);
    let reason = reason_of(finish(&mut app, ran));
    assert!(reason.contains("pass overwrite=true"), "{reason}");
    assert_eq!(std::fs::read(&kept).expect("the CSV"), b"keep");
    let operands = [path.as_str(), "overwrite=true"];
    let ran = begin(&mut app, "project_export_checklist_csv", &operands);
    let replaced = finish(&mut app, ran);
    assert!(
        matches!(replaced, CommandOutcome::Answered(_)),
        "{replaced:?}"
    );
    let csv = std::fs::read_to_string(&kept).expect("the CSV");
    assert!(csv.starts_with("id,stage,state"), "{csv}");

    // A folder is never replaced, even with `overwrite=true`.
    let folder = dir.path().join("folder.csv");
    std::fs::create_dir(&folder).expect("the folder");
    let path = format!("path={}", folder.display());
    let operands = [path.as_str(), "overwrite=true"];
    let ran = begin(&mut app, "project_export_checklist_csv", &operands);
    let reason = reason_of(finish(&mut app, ran));
    assert!(reason.contains("is not a regular file"), "{reason}");
    assert!(folder.is_dir());
}

/// ADR-0006 N12 (2026-12-12): a headless run's export is confined by the
/// app, as an agent's is: a file outside the project folder (and outside
/// every `--allow-path` folder) is refused and not written; one inside is.
#[test]
fn a_headless_export_outside_the_project_is_refused() {
    let (mut app, id, dir) = app_as_jberg();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    app.configure_headless(HeadlessAnswers::default());
    let outside = tempfile::tempdir().expect("a folder outside");
    let barred = outside.path().join("list.csv");
    let path = format!("path={}", barred.display());
    let outcome = match begin(&mut app, "project_export_checklist_csv", &[path.as_str()]) {
        ran @ (CommandOutcome::Deferred { .. }, _) => finish(&mut app, ran),
        (other, _) => other,
    };
    let reason = reason_of(outcome);
    assert!(reason.contains("outside"), "{reason}");
    assert!(!barred.exists(), "nothing written outside");

    let kept = dir.path().join("list.csv");
    let path = format!("path={}", kept.display());
    let ran = begin(&mut app, "project_export_checklist_csv", &[path.as_str()]);
    let written = finish(&mut app, ran);
    assert!(
        matches!(written, CommandOutcome::Answered(_)),
        "{written:?}"
    );
    assert!(kept.exists());
}

#[test]
fn the_csv_command_is_answered_only_once_the_file_is_written() {
    let (mut app, id, dir) = app_as_jberg();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    let file = dir.path().join("out").join("list.csv");
    let path = format!("path={}", file.display());
    let ran = begin(&mut app, "project_export_checklist_csv", &[path.as_str()]);
    assert!(!file.exists(), "nothing is written before the task runs");
    let CommandOutcome::Answered(value) = finish(&mut app, ran) else {
        panic!("the written CSV was not answered");
    };
    assert_eq!(value["rows"], 6);
    assert_eq!(value["path"], file.display().to_string());
    assert!(file.is_file());

    // The write fails (a file where its folder should be): refused, not
    // answered as written.
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, "x").expect("the blocker");
    let path = format!("path={}", blocker.join("list.csv").display());
    let ran = begin(&mut app, "project_export_checklist_csv", &[path.as_str()]);
    let reason = reason_of(finish(&mut app, ran));
    assert!(reason.contains("could not write CSV"), "{reason}");
}

#[test]
fn a_command_waiting_on_its_file_is_answered_when_its_project_closes() {
    let (mut source, source_id, _source_dir) = app_as_jberg();
    start(&mut source, source_id, ChecklistTemplate::PrototypeBuild);
    let project = &source.document_state.projects[0];
    signex_types::project::write_project(&project.path, &project.data).expect("the source");
    let path = format!("path={}", project.path.display());

    let (mut app, id, _dir) = app_as_jberg();
    let ran = begin(&mut app, "project_import_checklist", &[path.as_str()]);
    close_project(&mut app, id);
    assert!(app.document_state.project_by_id(id).is_none(), "closed");
    let reason = reason_of(finish(&mut app, ran));
    assert!(reason.contains("the project was closed"), "{reason}");
}

#[test]
fn a_failed_import_from_the_tab_is_said_in_messages() {
    let (mut app, id, dir) = app_as_jberg();
    let answers = HeadlessAnswers::default();
    app.configure_headless(answers.clone());
    let picked = dir.path().join("other.zz3250imp");
    std::fs::write(&picked, "{}").expect("the picked file");
    answers.replace_all([("path".to_string(), picked.display().to_string())]);
    let before = crate::diagnostics::logged_count("zz3250imp");
    let task = click(&mut app, id, "Import from another project…");
    settle(&mut app, task);
    assert!(
        super::tests::tab(&app, id).notice.is_some(),
        "the tab says it"
    );
    assert_eq!(
        crate::diagnostics::logged_count("zz3250imp"),
        before + 1,
        "Messages says it too"
    );
}

/// A ticket for `project_save_checklist_template` on the project, as the
/// command takes it before its library write.
fn save_ticket(app: &mut Signex) -> crate::app::agent::WaitingCommand {
    let document = format!("document={}", app.document_state.projects[0].path.display());
    let command = AppCommandId::new("project_save_checklist_template").expect("a catalog id");
    let operands = [document.as_str(), "name=Bring-up"];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    app.wait_for_command(&command, &args)
}

/// The completion `msg` for project `id` delivered, and the answer of the
/// command waiting on `ticket`.
fn deliver(app: &mut Signex, id: ProjectId, ticket: u64, msg: ChecklistMsg) -> CommandOutcome {
    let task = app.update(super::message(id, msg));
    app.settle_deferred(ticket, task).0
}

#[test]
fn a_template_save_that_lands_after_its_project_closed_is_answered_by_its_result() {
    let (mut app, id, _dir) = app_as_jberg();
    let refused_ticket = save_ticket(&mut app);
    let saved_ticket = save_ticket(&mut app);
    close_project(&mut app, id);

    // The library refused the write: refused with why, and said in Messages.
    let before = crate::diagnostics::logged_count("zz3250save");
    let failed = ChecklistMsg::TemplateSaved {
        saved: Err("zz3250save".into()),
        name: "Bring-up".into(),
        waiting: Some(refused_ticket.clone()),
    };
    let reason = reason_of(deliver(&mut app, id, refused_ticket.ticket, failed));
    assert!(reason.contains("the template was not saved"), "{reason}");
    assert!(
        crate::diagnostics::logged_count("zz3250save") > before,
        "Messages says it"
    );

    // The library took it: answered as saved, the file being written.
    let took = ChecklistMsg::TemplateSaved {
        saved: Ok(Vec::new()),
        name: "Bring-up".into(),
        waiting: Some(saved_ticket.clone()),
    };
    let CommandOutcome::Answered(value) = deliver(&mut app, id, saved_ticket.ticket, took) else {
        panic!("a saved template was not answered as saved");
    };
    assert_eq!(value["name"], "Bring-up");
}

/// A tab save that lands after its project closed was not dropped: nothing
/// says "the edit was dropped" for it.
#[test]
fn a_template_the_library_took_after_its_project_closed_is_not_logged_as_dropped() {
    let (mut app, id, _dir) = app_as_jberg();
    close_project(&mut app, id);
    let before = crate::diagnostics::said_on_this_thread();
    let took = ChecklistMsg::TemplateSaved {
        saved: Ok(Vec::new()),
        name: "Bring-up".into(),
        waiting: None,
    };
    let task = app.update(super::message(id, took));
    settle(&mut app, task);
    assert_eq!(crate::diagnostics::said_on_this_thread(), before);
}

#[test]
fn a_library_read_that_lands_after_its_project_closed_is_refused() {
    let (mut app, id, _dir) = app_as_jberg();
    let waiting = save_ticket(&mut app);
    close_project(&mut app, id);
    let read = ChecklistMsg::LibraryRead {
        read: Ok(Vec::new()),
        then: super::LibraryUse::List,
        waiting: Some(waiting.clone()),
    };
    let reason = reason_of(deliver(&mut app, id, waiting.ticket, read));
    assert!(reason.contains("the project was closed"), "{reason}");
}

/// The tab's template save and library read failures reach Messages, not
/// only the tab's notice.
#[test]
fn a_failed_template_save_or_library_read_from_the_tab_is_said_in_messages() {
    let (mut app, id, _dir) = app_as_jberg();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    for (needle, msg) in [
        (
            "zz3250tabsave",
            ChecklistMsg::TemplateSaved {
                saved: Err("zz3250tabsave".into()),
                name: "Bring-up".into(),
                waiting: None,
            },
        ),
        (
            "zz3250tabread",
            ChecklistMsg::LibraryRead {
                read: Err("zz3250tabread".into()),
                then: super::LibraryUse::Show,
                waiting: None,
            },
        ),
    ] {
        let before = crate::diagnostics::logged_count(needle);
        let task = app.update(super::message(id, msg));
        settle(&mut app, task);
        assert!(super::tests::tab(&app, id).notice.is_some(), "{needle}");
        assert_eq!(
            crate::diagnostics::logged_count(needle),
            before + 1,
            "{needle}: Messages says it"
        );
    }
}
