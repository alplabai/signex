//! What the checklist edit commands plan, asked of the core alone: the day
//! and the person are the call's, never read from a clock.

use signex_types::project::EditStamp;

use super::super::CORE_COMMANDS;
use super::*;
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::OperandValue;
use crate::app::document_ids::DocumentTarget;
use crate::app::handlers::menu::export::tests::app_workspace;

fn stamp() -> EditStamp {
    EditStamp::new(Some("2026-01-15"), Some("j.berg"))
}

/// The edit `id` plans from `texts`, and whether its answer names a new item.
fn planned(id: &str, texts: &[(&str, &str)]) -> (ProjectChecklistCommand, bool) {
    let app = app_workspace("/p", &["a.snxsch"]);
    let project = &app.document_state.projects[0];
    let document = DocumentTarget::Path(project.path.display().to_string());
    let call = CallContext {
        stamp: stamp(),
        ..app.call_context(app.resolve_document_target(&document))
    };
    let mut operands: OperandValues = (texts.iter())
        .map(|(name, text)| ((*name).to_string(), OperandValue::Text((*text).to_string())))
        .collect();
    operands.insert("document".to_string(), OperandValue::Document(document));
    let (_, plan) = (CORE_COMMANDS.iter())
        .find(|(command, _)| *command == id)
        .expect("a command of the core");

    match plan(&app.document_state, &call, &operands) {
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
