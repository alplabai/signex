//! `revert document=.. group=N [documents=[..]]` (#2178): take back an agent's
//! step, only while it is the newest step of that document; with
//! `allow_older=true` an older one nothing later depends on is taken back as
//! a new step (#3895, `revert_older.rs`), and a list of groups is taken
//! back together (#3918, `revert_several.rs`). The agent has no
//! undo or redo, so a person's step is never one it can move. A step that
//! spans sheets (a cross-sheet `apply_edits`) is taken back on all of them or
//! on none, and only when the call names every one of them.

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_engine::UndoGroupId;

use super::apply::{file_name, sheet_named};
use super::wire::parse_documents;
use crate::app::command::document_operands::named_sheet;
use crate::app::{Signex, UndoGroupKind};

use super::super::{CommandArgs, CommandOutcome, OperandValue};

use super::super::Ran;

use super::super::operand_handlers::refused;

/// The groups `group` names: the whole number `apply_edits` answered, or
/// (#3918) a JSON list of them, each once.
fn parse_groups(text: &str) -> Result<Vec<UndoGroupId>, String> {
    if let Ok(one) = text.parse::<u64>() {
        return Ok(vec![UndoGroupId::new(one)]);
    }
    if !text.trim_start().starts_with('[') {
        return Err("`group` must be the whole number `apply_edits` answered".to_string());
    }
    let numbers: Vec<u64> = serde_json::from_str(text).map_err(|_| {
        "`group` must be the whole number `apply_edits` answered, or a list of them".to_string()
    })?;
    let mut groups: Vec<UndoGroupId> = Vec::with_capacity(numbers.len());
    for number in numbers {
        let group = UndoGroupId::new(number);
        if groups.contains(&group) {
            return Err(format!("`group` names group {number} twice"));
        }
        groups.push(group);
    }
    if groups.is_empty() {
        return Err("`group` names no group".to_string());
    }
    Ok(groups)
}

/// The sheets of `group`: those its cross-sheet record holds, else `path` alone.
pub(super) fn members_of(app: &Signex, group: UndoGroupId, path: &Path) -> Vec<PathBuf> {
    match app.document_state.undo_groups.get(&group) {
        Some(record) if record.kind == UndoGroupKind::AgentEdit => record.live.clone(),
        _ => vec![path.to_path_buf()],
    }
}

/// Why `group` cannot be taken back on the sheet at `path` right now, or
/// `None` when it can: it must be that sheet's newest step, with nothing the
/// person undid to redo and nothing the person is in the middle of.
fn blocked_on(app: &Signex, path: &Path, group: UndoGroupId) -> Option<String> {
    let name = file_name(path);
    let Some(engine) = app.document_state.engines.get(path) else {
        return Some(format!("{name} is not loaded"));
    };
    if engine.next_undo_group() != Some(group) {
        return Some(if engine.has_undo_group(group) {
            format!(
                "group {} is not the newest step of {name}: a later step sits on top; nothing was changed",
                group.get()
            )
        } else {
            format!(
                "group {} is no longer in the history of {name} (reverted, undone or trimmed); nothing was changed",
                group.get()
            )
        });
    }
    // A step the person undid sits on the redo stack as a snapshot of the sheet
    // with this step in it: redoing it after the revert would bring it back.
    if engine.can_redo() {
        return Some(format!(
            "{name} has a step the person undid and can redo, which would bring group {} back; nothing was changed",
            group.get()
        ));
    }
    // What the person is drawing, typing into or moving is anchored to items
    // of the sheet as it is now.
    app.person_busy_on(path).map(str::to_string)
}

/// Whether `group` is on the sheet at `path`'s undo stack under a later step.
fn is_older(app: &Signex, path: &Path, group: UndoGroupId) -> bool {
    (app.document_state.engines.get(path)).is_some_and(|engine| {
        engine.next_undo_group() != Some(group) && engine.has_undo_group(group)
    })
}

/// The sheets the call names: `document`, and each of the `documents` list.
pub(super) fn named_sheets(
    app: &Signex,
    args: &CommandArgs,
    path: &Path,
) -> Result<Vec<PathBuf>, String> {
    let mut named = vec![path.to_path_buf()];
    if let Some(OperandValue::Text(list)) = args.operand("documents") {
        for document in parse_documents(list)? {
            let (sheet, _) = sheet_named(app, &document)
                .map_err(|why| format!("`documents` entry `{document}`: {why}"))?;
            if !named.contains(&sheet) {
                named.push(sheet);
            }
        }
    }
    Ok(named)
}

/// Why the sheets the call names are not exactly `members`, the sheets of
/// `group`, or `None`. The caller must name every sheet of the group itself,
/// so a revert never moves, nor names, a sheet the caller did not name (and
/// so did not have confined): a refusal says how many are missing, never
/// which.
pub(super) fn cover_refusal(
    app: &Signex,
    args: &CommandArgs,
    path: &Path,
    group: UndoGroupId,
    members: &[PathBuf],
) -> Option<String> {
    let named = match named_sheets(app, args, path) {
        Ok(named) => named,
        Err(reason) => return Some(reason),
    };
    let missing = members.iter().filter(|m| !named.contains(m)).count();
    let stray = named.iter().filter(|n| !members.contains(n)).count();
    (missing + stray > 0).then(|| {
        format!(
            "group {} does not cover exactly the sheets named: name every sheet of the group in `documents` ({missing} not named, {stray} named that are not in it); nothing was changed",
            group.get()
        )
    })
}

pub(in crate::app::command) fn revert(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match named_sheet(app, args, "`revert`") {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let groups = match args.operand("group") {
        Some(OperandValue::Text(text)) => parse_groups(text),
        _ => return refused("the operand `group` is needed"),
    };
    // #4132: chosen edits of one call, taken back as a new step.
    if let Some(OperandValue::Text(list)) = args.operand("edits") {
        return match groups {
            Ok(groups) => super::revert_edits::revert_edits(app, args, &path, &groups, list),
            Err(reason) => refused(reason),
        };
    }
    let group = match groups.as_deref() {
        Ok([group]) => *group,
        // #3918: a change and its dependents, taken back together.
        Ok(several) => return super::revert_several::revert_several(app, args, &path, several),
        Err(reason) => return refused(reason.clone()),
    };
    let Some(label) = app.document_state.agent_edits.labels.get(&group).cloned() else {
        return refused(format!(
            "group {} is not a step an agent made in this session; only those can be reverted",
            group.get()
        ));
    };
    let members = members_of(app, group, &path);
    if let Some(reason) = cover_refusal(app, args, &path, group, &members) {
        return refused(reason);
    }
    // #3895: with `allow_older`, a step no longer the newest on a sheet is
    // taken back as a new step when nothing later depends on it.
    let allow_older = matches!(args.operand("allow_older"), Some(OperandValue::Bool(true)));
    if allow_older && members.iter().any(|member| is_older(app, member, group)) {
        return super::revert_older::revert_older(app, &path, group, &members, &label);
    }
    // Every sheet is judged before any is touched: all of them or none.
    if let Some(reason) = members
        .iter()
        .find_map(|member| blocked_on(app, member, group))
    {
        return refused(reason);
    }
    // A revert is an undo of the agent's step: each sheet's lease is asked.
    if let Some(reason) = app.refuse_if_any_leased(&members, crate::extension::EditKind::Undo) {
        return refused(reason);
    }
    let mut taken: Vec<(PathBuf, u64, signex_engine::DocumentPatch)> = Vec::new();
    let mut failure: Option<String> = None;
    for member in &members {
        let Some(engine) = app.document_state.engines.get_mut(member) else {
            continue;
        };
        let discarded = engine.discard_undo_group_top(group);
        // A discard can leave a notice (typed drawing edit dropped).
        Signex::report_engine_warnings(engine, &app.ui_state.i18n);
        match discarded {
            Ok(Some(patch)) => taken.push((member.clone(), engine.revision(), patch.document)),
            Ok(None) => {
                failure = Some("nothing was changed".to_string());
                break;
            }
            Err(error) => {
                failure = Some(error.to_string());
                break;
            }
        }
    }
    if let Some(reason) = failure.as_ref()
        && taken.is_empty()
    {
        return refused(reason.clone());
    }
    if let Some(reason) = failure.as_ref() {
        // The checks above make this unreachable. Sheets already taken back
        // stay so: the state below follows them, never a stale group.
        crate::diagnostics::log_error(
            "Agent revert stopped after some sheets of the group were already taken back",
            &anyhow::anyhow!(reason.clone()),
        );
        debug_assert!(false, "a revert failed after the checks: {reason}");
    }
    app.document_state.agent_edits.forget_step(group);
    app.document_state.undo_groups.remove(&group);
    // Undo can bring back an older embedded library symbol.
    app.library.drift.check_pending = true;
    for (member, _, patch) in &taken {
        // An empty patch would settle nothing, the dirty mark included (#2645).
        debug_assert_ne!(
            *patch,
            signex_engine::DocumentPatch::NONE,
            "#2645: a revert with no patch"
        );
        app.after_sheet_change(member, *patch);
    }
    if let Some(reason) = failure {
        return refused(format!(
            "{reason}; {} sheet(s) of the group were already taken back",
            taken.len()
        ));
    }
    let names: Vec<String> = members.iter().map(|member| file_name(member)).collect();
    // A single command's label already says its document.
    let on = if label.ends_with(&format!(" on {}", names.join(", "))) {
        String::new()
    } else {
        format!(" on {}", names.join(", "))
    };
    crate::diagnostics::log_info(format!("Reverted {label}{on} (undo group {})", group.get()));
    let revision = taken
        .iter()
        .find(|(member, _, _)| *member == path)
        .map_or(0, |(_, revision, _)| *revision);
    let mut answer = json!({"reverted": true, "group": group.get(), "revision": revision});
    if taken.len() > 1
        && let Some(object) = answer.as_object_mut()
    {
        let sheets: Vec<Value> = taken
            .iter()
            .map(|(member, revision, _)| {
                json!({"document": file_name(member), "path": member.display().to_string(), "revision": revision})
            })
            .collect();
        object.insert("sheets".to_string(), Value::Array(sheets));
    }
    (CommandOutcome::Answered(answer), Task::none())
}
