//! `set_net_drawing_policy` (#3666), and the one path the shell takes to
//! edit a project's layout rules; the sheet rule commands are planned by the
//! core (`state/commands/layout_rules.rs`). An edit is one step of the
//! project's rule history (the Rules tab's and the ERC dialog's).

use serde_json::json;
use signex_i18n::{Translatable, ids};
use signex_types::project::{LayoutEditProblem, LayoutRules, NetPolicy, PolicyTarget};

use super::names::KnownNames;
use super::{Ran, declined, dry_run, edit_answer, named_project, refused_why, text};
use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::state::ProjectId;
use crate::app::state::queries::project_reads::policies_json;

/// Apply `edit` to the project's layout rules: one step of its rule
/// history unless `dry_run` or nothing changed. Answers whether it changed
/// and the rules as the edit leaves them. The GUI surfaces edit through it
/// too (`ui_edits`).
pub(super) fn commit_layout_rules(
    app: &mut Signex,
    id: ProjectId,
    dry_run: bool,
    edit: impl FnOnce(&mut LayoutRules) -> Result<(), LayoutEditProblem>,
) -> Result<(bool, LayoutRules), Ran> {
    let done = (app.document_state)
        .plan_layout_rules(id, dry_run, edit)
        .map_err(declined)?;
    if let Some(rules) = done.store {
        app.replace_rules_of(id, Some(rules), true)
            .map_err(refused_why)?;
    }
    Ok((done.changed, done.layout))
}

/// `set_net_drawing_policy {document, target, policy, dry_run?}`.
pub(crate) fn set_net_drawing_policy(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match named_project(app, args) {
        Ok(id) => id,
        Err(ran) => return ran,
    };
    let typed = text(args, "target");
    let Some(target) = PolicyTarget::parse(typed) else {
        let reason = Translatable::new(ids::LAYOUT_EDIT_BAD_TARGET).arg("value", typed.to_string());
        return declined(reason);
    };
    let typed = text(args, "policy");
    let Some(policy) = NetPolicy::from_word(typed) else {
        let reason = Translatable::new(ids::LAYOUT_EDIT_BAD_POLICY).arg("value", typed.to_string());
        return declined(reason);
    };
    let not_found = target_not_found(app, id, &target, policy);
    let dry_run = dry_run(args);
    match commit_layout_rules(app, id, dry_run, |rules| {
        rules.set_net_policy(&target, policy);
        Ok(())
    }) {
        Ok((changed, rules)) => edit_answer(
            changed,
            dry_run,
            json!({
                "net_policies": policies_json(&rules),
                "not_found_in_open_sheets": not_found,
            }),
        ),
        Err(ran) => ran,
    }
}

/// The net or class `target` names when the app holds no such name (the
/// open sheets, the project's classes, its last net index). It is set all
/// the same; taking out a row with `none` notes nothing.
fn target_not_found(
    app: &Signex,
    id: ProjectId,
    target: &PolicyTarget,
    policy: NetPolicy,
) -> Vec<String> {
    let has_row = app
        .document_state
        .project_by_id(id)
        .and_then(|project| project.data.rules.as_ref())
        .and_then(|rules| rules.layout.as_ref())
        .is_some_and(|layout| layout.has_policy_row(target));
    if policy == NetPolicy::None && has_row {
        return Vec::new();
    }
    let known = app.layout_known_names(id);
    match target {
        PolicyTarget::Default => Vec::new(),
        PolicyTarget::Class(name) => KnownNames::missing(&known.classes, [name]),
        PolicyTarget::Net(name) => KnownNames::missing(&known.nets, [name]),
    }
}
