//! #4182: a command client's `undo` / `redo document=<project>`
//! asks only what the step it is about to move can disturb. A Project tab
//! step waits for text typed in the Project tab and not committed (what
//! `ProjectTabState::clear_drafts`, the Design Checklist's and the moved
//! Requirements entries' drafts would lose), and a fab tier step also for
//! the Rules tab; a rules step waits for the Rules tab. The refusal names
//! the project file and the place to act, and nothing moves. The person's
//! own Undo is not asked. Each refusal test fails on 0b42a9c50, where the
//! step runs (the rules text pin passes there too).

use signex_types::project::{
    ChecklistField, DrcRuleSet, FabTemplate, ProjectRules, RequirementField, SchematicDefaultField,
    write_project,
};

use super::VariantRenameDraft;
use super::requirements::{EntryKey, RequirementsMsg};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::ProjectId;
use crate::app::{Message, NewProjectMsg, ProjectMsg, ProjectTabMsg, Signex};
use crate::keymap::AppCommandId;

/// A Project tab open over `ProjectA.snxprj`; the folder lives as long as
/// the returned guard.
fn app() -> (Signex, ProjectId, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("the project file");
    app.open_project_tab(0);
    let id = app.document_state.projects[0].id;
    (app, id, dir)
}

fn tab_msg(app: &mut Signex, msg: ProjectTabMsg) {
    let _ = app.update(Message::Project(ProjectMsg::Tab(msg)));
}

/// One Project tab step: the description set to `text`.
fn describe(app: &mut Signex, id: ProjectId, text: &str) {
    let project_id = id;
    let text = text.to_string();
    tab_msg(app, ProjectTabMsg::DescriptionEdited { project_id, text });
    app.close_general_run(id);
}

fn description(app: &Signex) -> Option<String> {
    app.document_state.projects[0].data.description.clone()
}

fn general_position(app: &Signex, id: ProjectId) -> usize {
    let history = app.document_state.general_history.get(&id);
    history.map_or(0, |history| history.position())
}

fn tab(app: &mut Signex, id: ProjectId) -> &mut super::ProjectTabState {
    app.document_view.project_tabs.get_mut(&id).expect("tab")
}

/// `undo` (`undo`, else `redo`) `document=<project>` from a command client.
fn step(app: &mut Signex, undo: bool) -> CommandOutcome {
    let command = AppCommandId::new(if undo { "undo" } else { "redo" }).expect("a catalog id");
    let document = format!("document={}", app.document_state.projects[0].path.display());
    let args = CommandArgs::parse_operands(&command, &[document.as_str()]).expect("operands");
    app.run_operands_settled(&command, &args).0
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => {
            signex_i18n::RenderTranslatable::render_en_us(&reason)
        }
        other => panic!("not refused: {other:?}"),
    }
}

fn busy(words: &str) -> String {
    format!("{words} of ProjectA.snxprj; try again when done; nothing was changed")
}

#[test]
fn undo_by_document_waits_while_a_variant_rename_is_typed() {
    let (mut app, id, _dir) = app();
    describe(&mut app, id, "edited");
    let rename = VariantRenameDraft {
        from: "A".into(),
        text: "B".into(),
    };
    tab(&mut app, id).variant_rename = Some(rename.clone());
    let at = general_position(&app, id);

    assert_eq!(
        refusal(step(&mut app, true)),
        busy("the person is typing into the Project tab")
    );
    assert_eq!(
        description(&app).as_deref(),
        Some("edited"),
        "nothing moved"
    );
    assert_eq!(general_position(&app, id), at);
    assert_eq!(
        tab(&mut app, id).variant_rename,
        Some(rename),
        "the draft stays"
    );
}

#[test]
fn redo_by_document_waits_while_an_unparsed_journal_cap_is_typed() {
    let (mut app, id, _dir) = app();
    describe(&mut app, id, "edited");
    assert_eq!(step(&mut app, true), CommandOutcome::Ran, "undone");
    tab(&mut app, id).journal_lines_draft = Some("12x".into());

    assert_eq!(
        refusal(step(&mut app, false)),
        busy("the person is typing into the Project tab")
    );
    assert_eq!(description(&app), None, "nothing moved");
    let draft = tab(&mut app, id).journal_lines_draft.clone();
    assert_eq!(draft.as_deref(), Some("12x"), "the draft stays");
}

#[test]
fn undo_by_document_waits_while_a_checklist_field_is_typed() {
    let (mut app, id, _dir) = app();
    describe(&mut app, id, "edited");
    let key = ("item-1".to_string(), ChecklistField::Title);
    tab(&mut app, id)
        .checklist
        .drafts
        .insert(key.clone(), "typed".into());

    assert_eq!(
        refusal(step(&mut app, true)),
        busy("the person is typing into the Design Checklist")
    );
    assert_eq!(
        description(&app).as_deref(),
        Some("edited"),
        "nothing moved"
    );
    assert!(tab(&mut app, id).checklist.drafts.contains_key(&key));
}

fn add_requirement(app: &mut Signex, id: ProjectId) {
    let msg = RequirementsMsg::AddPicked { kind: "board_size" };
    tab_msg(
        app,
        ProjectTabMsg::Requirements {
            project_id: id,
            msg,
        },
    );
    assert_eq!(app.document_state.projects[0].data.requirements.len(), 1);
}

fn type_requirement(app: &mut Signex, id: ProjectId) -> (EntryKey, RequirementField) {
    let key = (EntryKey::first("board_size"), RequirementField::MaxWidthMm);
    let drafts = &mut tab(app, id).requirements.drafts;
    drafts.insert(key.clone(), "50".into());
    key
}

#[test]
fn undo_by_document_waits_while_the_entry_it_changes_has_a_typed_field() {
    let (mut app, id, _dir) = app();
    add_requirement(&mut app, id);
    let key = type_requirement(&mut app, id);

    assert_eq!(
        refusal(step(&mut app, true)),
        busy("the person is typing into a requirement")
    );
    assert_eq!(app.document_state.projects[0].data.requirements.len(), 1);
    assert!(tab(&mut app, id).requirements.drafts.contains_key(&key));
}

/// Narrow: a typed field of an entry the step leaves alone does not hold
/// the step, which keeps that draft, as the person's own Undo does.
#[test]
fn a_typed_field_of_an_entry_the_step_leaves_alone_does_not_hold_it() {
    let (mut app, id, _dir) = app();
    add_requirement(&mut app, id);
    app.close_general_run(id);
    describe(&mut app, id, "edited");
    let key = type_requirement(&mut app, id);

    assert_eq!(step(&mut app, true), CommandOutcome::Ran);
    assert_eq!(description(&app), None, "the description went back");
    assert!(tab(&mut app, id).requirements.drafts.contains_key(&key));
}

/// The person picks the Standard fab tier in Project setup: one Project
/// tab step that also writes the project's rules.
fn pick_fab_tier(app: &mut Signex, id: ProjectId) {
    let msg = NewProjectMsg::FabPicked(FabTemplate::Standard);
    tab_msg(
        app,
        ProjectTabMsg::SetupEdited {
            project_id: id,
            msg,
        },
    );
    assert!(
        app.document_state.projects[0].data.rules.is_some(),
        "rules written"
    );
}

fn rules(app: &Signex) -> Option<ProjectRules> {
    app.document_state.projects[0].data.rules.clone()
}

#[test]
fn undo_by_document_of_a_fab_tier_step_waits_for_the_rules_tab() {
    let (mut app, id, _dir) = app();
    pick_fab_tier(&mut app, id);
    assert_eq!(app.project_tab_typing(id, true), None, "the pick is stored");
    tab(&mut app, id).rules.pour_edit = Some("0.4".into());
    let (before, at) = (rules(&app), general_position(&app, id));

    assert_eq!(
        refusal(step(&mut app, true)),
        busy("the person is editing the design rules")
    );
    assert_eq!((rules(&app), general_position(&app, id)), (before, at));
    let pour = tab(&mut app, id).rules.pour_edit.clone();
    assert_eq!(pour.as_deref(), Some("0.4"), "the row stays typed");
}

/// Narrow: a Project tab step that does not move the rules runs while a
/// Rules tab row is typed in, and leaves the row as it is.
#[test]
fn a_project_tab_step_that_leaves_the_rules_does_not_wait_for_the_rules_tab() {
    let (mut app, id, _dir) = app();
    describe(&mut app, id, "edited");
    tab(&mut app, id).rules.pour_edit = Some("0.4".into());

    assert_eq!(step(&mut app, true), CommandOutcome::Ran);
    assert_eq!(description(&app), None);
    let pour = tab(&mut app, id).rules.pour_edit.clone();
    assert_eq!(pour.as_deref(), Some("0.4"));
}

/// One rules step of the project.
fn edit_rules(app: &mut Signex, id: ProjectId) -> Option<ProjectRules> {
    let rules = ProjectRules {
        drc: DrcRuleSet {
            dsl: Some("rule mine on clearance require clearance >= 0.3mm then error\n".into()),
            ..DrcRuleSet::default()
        },
        ..ProjectRules::default()
    };
    app.replace_rules_of(id, Some(rules.clone()), true)
        .expect("the rules change");
    assert!(
        app.project_step_is_rules(id, true),
        "the next step is a rules step"
    );
    Some(rules)
}

#[test]
fn undo_by_document_of_a_rules_step_waits_for_a_rules_tab_row() {
    let (mut app, id, _dir) = app();
    let edited = edit_rules(&mut app, id);
    tab(&mut app, id).rules.pour_edit = Some("0.4".into());

    assert_eq!(
        refusal(step(&mut app, true)),
        busy("the person is editing the design rules")
    );
    assert_eq!(rules(&app), edited, "nothing moved");
    let pour = tab(&mut app, id).rules.pour_edit.clone();
    assert_eq!(pour.as_deref(), Some("0.4"), "the row stays typed");
}

/// Pin: rules text not applied keeps the text view's words, named.
#[test]
fn undo_by_document_of_a_rules_step_keeps_the_text_view_words() {
    let (mut app, id, _dir) = app();
    let edited = edit_rules(&mut app, id);
    let mut text = crate::app::rules_tab::RulesText::new("rule x");
    text.edited = true;
    tab(&mut app, id).rules.text = Some(text);

    assert_eq!(
        refusal(step(&mut app, true)),
        "ProjectA.snxprj: the text view holds typed text that is not applied: Apply or Discard \
         it first"
    );
    assert_eq!(rules(&app), edited, "nothing moved");
}

/// Every box `clear_drafts` empties holds a command client's step on its
/// own: the list `typed.rs` reads is the list a step clears.
#[test]
fn every_box_a_step_clears_holds_a_command_clients_step() {
    type Typing = fn(&mut super::ProjectTabState);
    let boxes: [(&str, Typing); 6] = [
        ("default_drafts", |tab| {
            tab.default_drafts
                .insert(SchematicDefaultField::WireWidth, "0.3x".into());
        }),
        ("journal_lines_draft", |tab| {
            tab.journal_lines_draft = Some("0".into())
        }),
        ("variant_rename", |tab| {
            tab.variant_rename = Some(VariantRenameDraft {
                from: "A".into(),
                text: "B".into(),
            })
        }),
        ("parameter_rename", |tab| {
            tab.parameter_rename = Some(("x".into(), "y".into()))
        }),
        ("license_drafts", |tab| {
            tab.fonts
                .license_drafts
                .insert("roboto".into(), "OFL-1.1".into());
        }),
        ("setup_draft", |tab| {
            let mut draft = crate::app::NewProjectState::new(String::new());
            draft.drafts.clearance = "0.1x".into();
            tab.setup_draft = Some(draft);
        }),
    ];
    for (name, type_into) in boxes {
        let (mut app, id, _dir) = app();
        describe(&mut app, id, "edited");
        type_into(tab(&mut app, id));
        assert_eq!(
            app.project_tab_typing(id, true),
            Some(super::ProjectTabTyping::Section),
            "{name}"
        );
    }
}

/// (c) The person's own Undo of the Project tab is not asked: it clears
/// the typed rename, as on 0b42a9c50.
#[test]
fn the_persons_own_project_undo_still_clears_the_typed_rename() {
    let (mut app, id, _dir) = app();
    describe(&mut app, id, "edited");
    tab(&mut app, id).variant_rename = Some(VariantRenameDraft {
        from: "A".into(),
        text: "B".into(),
    });

    assert!(
        app.step_project_tab_history(id, true),
        "the person's Undo ran"
    );
    assert_eq!(description(&app), None);
    assert_eq!(tab(&mut app, id).variant_rename, None);
}
