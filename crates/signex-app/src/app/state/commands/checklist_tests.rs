//! What the checklist edit commands plan, asked of the core alone: the day
//! and the person are the call's, never read from a clock.

use signex_types::project::{ChecklistTemplate, EditStamp};

use super::super::CORE_COMMANDS;
use super::*;
use crate::app::Signex;
use crate::app::core::call_context::CallContext;
use crate::app::document_ids::DocumentTarget;
use crate::app::handlers::menu::export::tests::app_workspace;

fn stamp() -> EditStamp {
    EditStamp::new(Some("2026-01-15"), Some("j.berg"))
}

/// What `id` plans from `given` for the first project of `app`.
fn plan_of(
    app: &Signex,
    id: &str,
    given: &[(&str, OperandValue)],
) -> Result<CommandPlan, PlanRefusal> {
    let project = &app.document_state.projects[0];
    let document = DocumentTarget::Path(project.path.display().to_string());
    let call = CallContext {
        stamp: stamp(),
        ..app.call_context(app.resolve_document_target(&document))
    };
    let mut operands: OperandValues = (given.iter())
        .map(|(name, value)| ((*name).to_string(), value.clone()))
        .collect();
    operands.insert("document".to_string(), OperandValue::Document(document));
    let (_, plan) = (CORE_COMMANDS.iter())
        .find(|(command, _)| *command == id)
        .expect("a command of the core");
    plan(&app.document_state, &call, &operands)
}

fn text_value(text: &str) -> OperandValue {
    OperandValue::Text(text.to_string())
}

/// The plan of `id` for the shell, from `given`.
fn checklist_plan(app: &Signex, id: &str, given: &[(&str, OperandValue)]) -> ChecklistPlan {
    match plan_of(app, id, given) {
        Ok(CommandPlan::Checklist(plan)) => plan,
        other => panic!("{id}: {other:?}"),
    }
}

/// The edit `id` plans from `texts`, and whether its answer names a new item.
fn planned(id: &str, texts: &[(&str, &str)]) -> (ProjectChecklistCommand, bool) {
    let app = app_workspace("/p", &["a.snxsch"]);
    let project = &app.document_state.projects[0];
    let given: Vec<_> = (texts.iter())
        .map(|(name, text)| (*name, text_value(text)))
        .collect();

    match plan_of(&app, id, &given) {
        Ok(CommandPlan::Project(ProjectPlan {
            project: planned_for,
            edit: Some(ProjectEdit::Checklist(command)),
            answer: ProjectAnswer::Checklist { user, adds_item },
        })) => {
            assert_eq!(planned_for, project.id, "{id}");
            assert_eq!(user, "j.berg", "{id}");
            (command, adds_item)
        }
        other => panic!("{id}: {other:?}"),
    }
}

#[test]
fn each_command_plans_its_edit_with_the_stamp_of_the_call() {
    let add = ProjectChecklistCommand::AddItem {
        stage: "layout".into(),
        title: "Panel rails".into(),
        stamp: stamp(),
    };
    let texts = [("stage", "layout"), ("text", "Panel rails")];
    assert_eq!(planned("project_add_checklist_item", &texts), (add, true));

    let set = ProjectChecklistCommand::SetField {
        item: "7".into(),
        field: ChecklistField::Owner,
        text: "jb".into(),
        stamp: stamp(),
    };
    let texts = [("item", " 7 "), ("field", " owner "), ("value", "jb")];
    assert_eq!(planned("project_set_checklist_item", &texts), (set, false));

    let waive = ProjectChecklistCommand::SetState {
        item: "7".into(),
        state: ItemState::Waived,
        reason: Some("Not panelised".into()),
        stamp: stamp(),
    };
    let texts = [
        ("item", "7"),
        ("state", "waived"),
        ("reason", "Not panelised"),
    ];
    assert_eq!(
        planned("project_set_checklist_state", &texts),
        (waive, false)
    );

    let remove = ProjectChecklistCommand::RemoveItem { item: "7".into() };
    assert_eq!(
        planned("project_remove_checklist_item", &[("item", " 7 ")]),
        (remove, false)
    );
}

/// The export replaces a file only where the call says so, and is planned
/// without a checklist too: the file is judged first, by the shell.
#[test]
fn an_export_plans_its_file_and_whether_it_may_replace_one() {
    let app = app_workspace("/p", &["a.snxsch"]);
    let project = app.document_state.projects[0].id;
    let id = "project_export_checklist_csv";
    let path = ("path", OperandValue::Path("out/list.csv".into()));
    let replaces = |overwrite: &[(&str, OperandValue)]| {
        let given = [std::slice::from_ref(&path), overwrite].concat();
        match checklist_plan(&app, id, &given) {
            ChecklistPlan::ExportCsv {
                project: planned_for,
                path,
                replace,
            } => {
                assert_eq!(planned_for, project);
                assert_eq!(path, PathBuf::from("out/list.csv"));
                replace
            }
            other => panic!("not an export: {other:?}"),
        }
    };

    assert!(!replaces(&[]));
    assert!(!replaces(&[("overwrite", OperandValue::Bool(false))]));
    assert!(replaces(&[("overwrite", OperandValue::Bool(true))]));
}

/// A start names its template, built in or saved. A reset names the one the
/// checklist started from, whatever kind it is.
#[test]
fn a_start_and_a_reset_plan_their_template() {
    let mut app = app_workspace("/p", &["a.snxsch"]);
    let project = app.document_state.projects[0].id;
    let saved = TemplateRef::Saved("House rules".into());
    for (key, template) in [
        (" blank ", TemplateRef::Builtin(ChecklistTemplate::Blank)),
        (" user:House rules ", saved.clone()),
    ] {
        let given = [("template", text_value(key))];
        let started = checklist_plan(&app, "project_start_checklist", &given);
        let planned = ChecklistPlan::FromTemplate {
            project,
            template,
            reset: false,
        };
        assert_eq!(started, planned, "{key}");
    }

    let data = &mut app.document_state.projects[0].data;
    data.start_design_checklist(Some(&saved.key()), Vec::new(), &stamp())
        .expect("it starts");
    let reset = checklist_plan(&app, "project_reset_checklist", &[]);
    let planned = ChecklistPlan::FromTemplate {
        project,
        template: saved,
        reset: true,
    };
    assert_eq!(reset, planned);
}

#[test]
fn a_run_plans_every_item_or_the_one_named() {
    let app = app_workspace("/p", &["a.snxsch"]);
    let project = app.document_state.projects[0].id;
    let id = "project_run_checklist";
    let all = ChecklistPlan::Run {
        project,
        item: None,
    };
    assert_eq!(checklist_plan(&app, id, &[]), all);

    let unknown = plan_of(&app, id, &[("item", text_value(" 7 "))]);
    let Err(PlanRefusal::Named(why)) = unknown else {
        panic!("not refused: {unknown:?}");
    };
    assert_eq!(
        why,
        problem_refusal(&ChecklistProblem::UnknownItem("7".into()))
    );
}

/// A call with no `value` clears the field; one with no `reason` is the
/// checklist's to refuse.
#[test]
fn what_is_left_out_is_planned_as_left_out() {
    let (set, _) = planned(
        "project_set_checklist_item",
        &[("item", "7"), ("field", "notes")],
    );
    let ProjectChecklistCommand::SetField { text, .. } = set else {
        panic!("not a field: {set:?}");
    };
    assert_eq!(text, "");

    let (waive, _) = planned(
        "project_set_checklist_state",
        &[("item", "7"), ("state", "waived")],
    );
    let ProjectChecklistCommand::SetState { reason, .. } = waive else {
        panic!("not a state: {waive:?}");
    };
    assert_eq!(reason, None);
}
