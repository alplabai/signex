//! #3743 app-project-tab-8: a section switch and an undo or redo both show
//! the stored values again, so both forget the same typed text. Font
//! license drafts are among them: a Fonts edit is a General undo step.

use signex_types::project::{SchematicDefaultField, VariantProblem};

use super::VariantRenameDraft;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, ProjectSection, ProjectTabMsg, Signex};

fn app() -> (Signex, ProjectId) {
    let dir = std::env::temp_dir().join(format!("signex-prj-drafts-{}", uuid::Uuid::now_v7()));
    let mut app = app_workspace(&dir.to_string_lossy(), &["a_root.snxsch"]);
    app.open_project_tab(0);
    let id = app.document_state.projects[0].id;
    (app, id)
}

/// Type into every box that a section switch and a step both reset.
fn type_drafts(app: &mut Signex, id: ProjectId) {
    let tab = app.document_view.project_tabs.get_mut(&id).expect("tab");
    tab.default_drafts
        .insert(SchematicDefaultField::WireWidth, "0.3".into());
    tab.journal_lines_draft = Some("12".into());
    tab.variant_rename = Some(VariantRenameDraft {
        from: "A".into(),
        text: "B".into(),
    });
    tab.variant_problem = Some(VariantProblem::Empty);
    tab.parameter_rename = Some(("x".into(), "y".into()));
    tab.parameter_rename_refused = true;
    tab.fonts
        .license_drafts
        .insert("roboto".into(), "OFL-1.1".into());
}

/// The boxes that still hold typed text, by field name.
fn left_over(app: &Signex, id: ProjectId) -> Vec<&'static str> {
    let tab = &app.document_view.project_tabs[&id];
    let held = [
        ("default_drafts", !tab.default_drafts.is_empty()),
        ("setup_draft", tab.setup_draft.is_some()),
        ("journal_lines_draft", tab.journal_lines_draft.is_some()),
        ("variant_rename", tab.variant_rename.is_some()),
        ("variant_problem", tab.variant_problem.is_some()),
        ("parameter_rename", tab.parameter_rename.is_some()),
        ("parameter_rename_refused", tab.parameter_rename_refused),
        ("license_drafts", !tab.fonts.license_drafts.is_empty()),
    ];
    held.into_iter()
        .filter_map(|(name, held)| held.then_some(name))
        .collect()
}

#[test]
fn a_section_switch_forgets_every_typed_box() {
    let (mut app, id) = app();
    type_drafts(&mut app, id);
    let _ = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::SectionSelected {
            project_id: id,
            section: ProjectSection::Fonts,
        },
    )));
    assert_eq!(left_over(&app, id), Vec::<&str>::new());
}

#[test]
fn an_undo_and_a_redo_forget_the_same_typed_boxes_as_a_section_switch() {
    let (mut app, id) = app();
    let _ = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::DescriptionEdited {
            project_id: id,
            text: "edited".into(),
        },
    )));
    type_drafts(&mut app, id);
    assert!(app.step_project_tab_history(id, true), "the edit is undone");
    assert_eq!(left_over(&app, id), Vec::<&str>::new(), "after undo");

    type_drafts(&mut app, id);
    assert!(
        app.step_project_tab_history(id, false),
        "the edit is redone"
    );
    assert_eq!(left_over(&app, id), Vec::<&str>::new(), "after redo");
}
