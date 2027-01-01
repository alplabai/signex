//! `revert group=[N, M, ..] allow_older=true` (#3918): take back a change
//! together with the later steps that depend on it, as one new step on every
//! sheet of the groups. Each group is judged only against the later steps
//! left out of the list, so a list that leaves out a dependent is refused
//! naming it. See `docs/AGENT_EDITS.md`, "Reverting several steps together".

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_engine::UndoGroupId;

use super::revert::{gives_back_newest_only, members_of, named_sheets};
use super::revert_older::take_back_as_new_step;
use crate::app::Signex;

use super::super::operand_handlers::refused;
use super::super::{CommandArgs, OperandValue, Ran};

pub(super) fn revert_several(
    app: &mut Signex,
    args: &CommandArgs,
    path: &Path,
    groups: &[UndoGroupId],
) -> Ran {
    // Without `allow_older` only the newest step is taken back (#3895).
    if !matches!(args.operand("allow_older"), Some(OperandValue::Bool(true))) {
        return refused(
            "several groups are taken back together as one new step: call again with allow_older=true; nothing was changed",
        );
    }
    let mut labels: Vec<String> = Vec::with_capacity(groups.len());
    for group in groups {
        let Some(label) = app.document_state.agent_edits.labels.get(group) else {
            return refused(format!(
                "group {} is not a step a command client made in this session; only those can be reverted",
                group.get()
            ));
        };
        labels.push(label.clone());
    }
    // Each sheet with the groups on it; a group of one sheet is on `document`.
    let mut plan: Vec<(PathBuf, Vec<UndoGroupId>)> = Vec::new();
    for group in groups {
        for member in members_of(app, *group, path) {
            match plan.iter_mut().find(|(sheet, _)| *sheet == member) {
                Some((_, on)) => on.push(*group),
                None => plan.push((member, vec![*group])),
            }
        }
    }
    // As for one group: the call names every sheet of the groups and none
    // other, and a refusal counts them, never names them.
    let named = match named_sheets(app, args, path) {
        Ok(named) => named,
        Err(reason) => return refused(reason),
    };
    let missing = (plan.iter())
        .filter(|(member, _)| !named.contains(member))
        .count();
    let stray = (named.iter())
        .filter(|n| !plan.iter().any(|(member, _)| member == *n))
        .count();
    if missing + stray > 0 {
        return refused(format!(
            "the groups do not cover exactly the sheets named: name every sheet of the groups in `documents` ({missing} not named, {stray} named that are not in them); nothing was changed"
        ));
    }
    // #4075: several groups are taken back as one new step on sheets only.
    // Every document is named by now, so naming the board tells nothing new.
    let mut newest_only = (plan.iter())
        .filter_map(|(member, _)| Some((member, gives_back_newest_only(app, member)?)));
    if let Some((member, noun)) = newest_only.next() {
        return refused(format!(
            "a list of groups takes back steps on sheets only, and {} is a {noun}: revert each {noun} step while it is the newest; nothing was changed",
            super::apply::file_name(member)
        ));
    }
    let label = super::step_label::revert_of(&labels.join("; "));
    let numbers: Vec<u64> = groups.iter().map(|group| group.get()).collect();
    take_back_as_new_step(app, path, &plan, label, ("groups", json!(numbers)))
}
