//! `revert document=.. group=N [documents=[..]]` (#2178): take back an agent's
//! step, only while it is the newest step of that document; with
//! `allow_older=true` an older one nothing later depends on is taken back as
//! a new step (#3895, `revert_older.rs`), and a list of groups is taken
//! back together (#3918, `revert_several.rs`). The agent has no
//! undo or redo, so a person's step is never one it can move. A step that
//! spans documents (a cross-sheet `apply_edits`, a board command that also
//! changed sheets) is taken back on all of them or on none, and only when the
//! call names every one of them. Boards are documents of a step too (#4075);
//! the older-step and chosen-edit forms stay on sheets.

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_commands::agent::parse_documents;
use signex_engine::UndoGroupId;

use super::apply::file_name;
use super::land::revision_now;
use crate::app::Signex;
use crate::app::agent::as_step_events;
use crate::app::command::document_operands::named;
use crate::app::document::DocumentKey;
use crate::app::document_ids::DocumentTarget;
use crate::app::projector::log_notices;
use crate::app::state::document_kinds::agent_steps_at;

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

/// The loaded sheet or board a `document` value names (#4075).
fn document_path(entry: crate::app::document_ids::DocumentEntry) -> Result<PathBuf, String> {
    match entry.key {
        Some(DocumentKey::Schematic(path) | DocumentKey::Pcb(path)) => Ok(path),
        Some(_) => Err(format!(
            "`revert` acts on a sheet or a board, and {} is a {}",
            entry.name,
            entry.kind.as_str()
        )),
        None => Err(format!(
            "{} is referenced by a project but not loaded; open it first",
            entry.name
        )),
    }
}

/// The loaded sheet or board the call's `document` names.
fn named_document(app: &Signex, args: &CommandArgs) -> Result<PathBuf, String> {
    document_path(named(app, args)?)
}

/// What the loaded document at `path` is called, when it gives back only its
/// newest step, as a board does (#4075); `None` when it gives back others.
pub(super) fn gives_back_newest_only(app: &Signex, path: &Path) -> Option<&'static str> {
    let steps = agent_steps_at(app, path)?;
    (!steps.takes_back_as_new_step()).then(|| steps.noun())
}

/// The documents of `group`: the sheets and boards its record holds, else
/// `path` alone.
pub(super) fn members_of(app: &Signex, group: UndoGroupId, path: &Path) -> Vec<PathBuf> {
    match app.document_state.undo_groups.get(&group) {
        Some(record) if !(record.live.is_empty() && record.boards.is_empty()) => {
            (record.live.iter())
                .chain(&record.boards)
                .cloned()
                .collect()
        }
        _ => vec![path.to_path_buf()],
    }
}

/// Why `group` cannot be taken back on the document at `path` right now, or
/// `None` when it can.
fn blocked_on(app: &Signex, path: &Path, group: UndoGroupId) -> Option<String> {
    match agent_steps_at(app, path) {
        Some(steps) => steps.refusal(app, path, group),
        None => Some(format!("{} is not loaded", file_name(path))),
    }
}

/// Why `group` cannot be taken back on the sheet at `path` right now, or
/// `None` when it can: it must be that sheet's newest step, with nothing the
/// person undid to redo and nothing the person is in the middle of.
pub(crate) fn sheet_step_refusal(app: &Signex, path: &Path, group: UndoGroupId) -> Option<String> {
    let name = file_name(path);
    let Some(engine) = app.document_state.engines.get(path) else {
        return Some(format!("{name} is not loaded"));
    };
    if engine.next_undo_group() != Some(group) {
        return Some(not_newest(engine.has_undo_group(group), group, &name));
    }
    // #4075: several steps of one call on a sheet go back all together, so
    // none may sit under a later step.
    if engine.undo_group_top_len(group) < engine.undo_group_len(group) {
        return Some(not_newest(true, group, &name));
    }
    // A step the person undid sits on the redo stack as a snapshot of the sheet
    // with this step in it: redoing it after the revert would bring it back.
    if engine.can_redo() {
        return Some(redo_refusal(group, &name));
    }
    // What the person is drawing, typing into or moving is anchored to items
    // of the sheet as it is now.
    app.person_busy_on(path).map(str::to_string)
}

/// [`sheet_step_refusal`] for the board at `path` (#4075): the same checks,
/// with the person's work on a board (`board_busy`, as `restore_revisions`
/// reads it).
pub(crate) fn board_step_refusal(app: &Signex, path: &Path, group: UndoGroupId) -> Option<String> {
    let name = file_name(path);
    // A parked board (its tab closed, kept for saving) takes no step.
    let engine =
        (app.document_state.board_engine(path)).filter(|_| app.document_state.has_pcb_tab(path));
    let Some(engine) = engine else {
        return Some(format!(
            "{name} is closed with unsaved edits kept for saving; reopen it to revert; nothing was changed"
        ));
    };
    if engine.next_undo_group() != Some(group) {
        return Some(not_newest(engine.has_undo_group(group), group, &name));
    }
    if engine.undo_group_top_len(group) < engine.undo_group_len(group) {
        return Some(not_newest(true, group, &name));
    }
    if engine.can_redo() {
        return Some(redo_refusal(group, &name));
    }
    super::restore_board::board_busy(app, path, &name)
}

fn not_newest(held: bool, group: UndoGroupId, name: &str) -> String {
    if held {
        format!(
            "group {} is not the newest step of {name}: a later step sits on top; nothing was changed",
            group.get()
        )
    } else {
        format!(
            "group {} is no longer in the history of {name} (reverted, undone or trimmed); nothing was changed",
            group.get()
        )
    }
}

fn redo_refusal(group: UndoGroupId, name: &str) -> String {
    format!(
        "{name} has a step the person undid and can redo, which would bring group {} back; nothing was changed",
        group.get()
    )
}

/// Whether `group` is on the undo stack of the document at `path` under a
/// later step.
fn is_older(app: &Signex, path: &Path, group: UndoGroupId) -> bool {
    agent_steps_at(app, path).is_some_and(|steps| steps.is_older(app, path, group))
}

/// The documents the call names: `document`, and each of the `documents`
/// list, sheets or boards.
pub(super) fn named_sheets(
    app: &Signex,
    args: &CommandArgs,
    path: &Path,
) -> Result<Vec<PathBuf>, String> {
    let mut named = vec![path.to_path_buf()];
    if let Some(OperandValue::Text(list)) = args.operand("documents") {
        for document in parse_documents(list)? {
            let entry = DocumentTarget::parse(&document)
                .map_err(|e| e.to_string())
                .and_then(|target| app.resolve_document_target(&target))
                .and_then(document_path)
                .map_err(|why| format!("`documents` entry `{document}`: {why}"))?;
            if !named.contains(&entry) {
                named.push(entry);
            }
        }
    }
    Ok(named)
}

/// Why the documents the call names are not exactly `members`, the
/// documents of `group`, or `None`. The caller must name every document of
/// the group itself, so a revert never moves, nor names, a document the
/// caller did not name (and so did not have confined): a refusal says how
/// many are missing, never which.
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
            "group {} does not cover exactly the sheets named: name every sheet and board of the group in `documents` ({missing} not named, {stray} named that are not in it); nothing was changed",
            group.get()
        )
    })
}

/// A document of the group taken back: its path, the revision it is at,
/// and for a sheet the patch to settle (a board settled itself).
pub(crate) type TakenBack = (PathBuf, u64, Option<signex_engine::DocumentPatch>);

pub(in crate::app::command) fn revert(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match named_document(app, args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let groups = match args.operand("group") {
        Some(OperandValue::Text(text)) => parse_groups(text),
        _ => return refused("the operand `group` is needed"),
    };
    // #4132: chosen edits of one call, taken back as a new step.
    if let Some(OperandValue::Text(list)) = args.operand("edits") {
        if let Some(noun) = gives_back_newest_only(app, &path) {
            return refused(sheets_only("`edits`", &path, noun));
        }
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
            "group {} is not a step a command client made in this session; only those can be reverted",
            group.get()
        ));
    };
    let members = members_of(app, group, &path);
    if let Some(reason) = cover_refusal(app, args, &path, group, &members) {
        return refused(reason);
    }
    // #3895: with `allow_older`, a step no longer the newest on a sheet is
    // taken back as a new step when nothing later depends on it. A board
    // step is taken back only while it is the newest (#4075).
    let allow_older = matches!(args.operand("allow_older"), Some(OperandValue::Bool(true)));
    if allow_older && members.iter().any(|member| is_older(app, member, group)) {
        let mut newest_only = (members.iter())
            .filter_map(|member| Some((member, gives_back_newest_only(app, member)?)));
        if let Some((member, noun)) = newest_only.next() {
            return refused(sheets_only("`allow_older=true`", member, noun));
        }
        return super::revert_older::revert_older(app, &path, group, &members, &label);
    }
    // Every document is judged before any is touched: all of them or none.
    if let Some(reason) = members
        .iter()
        .find_map(|member| blocked_on(app, member, group))
    {
        return refused(reason);
    }
    // A revert is an undo of the command client's step: each document's
    // lease is asked.
    if let Some(reason) = app.refuse_if_any_leased(&members, crate::extension::EditKind::Undo) {
        return refused(reason);
    }
    let (taken, failure) = take_back(app, &members, group);
    if let Some(reason) = failure.as_ref()
        && taken.is_empty()
    {
        return refused(reason.clone());
    }
    if let Some(reason) = failure.as_ref() {
        // The checks above do not cover a value the person is typing: it can
        // be refused once the step is back, say on a drawing that is locked
        // again. Documents already taken back stay so: the state below follows
        // them, never a stale group.
        crate::diagnostics::log_error(
            "A command client's revert stopped after some documents of the group were already taken back",
            &anyhow::anyhow!(reason.clone()),
        );
    }
    app.document_state.agent_edits.forget_step(group);
    app.document_state.take_undo_group_record(group);
    // Undo can bring back an older embedded library symbol.
    app.library.drift.check_pending = true;
    for (member, _, patch) in &taken {
        let Some(patch) = patch else {
            continue;
        };
        // An empty patch would settle nothing, the dirty mark included (#2645).
        debug_assert_ne!(
            *patch,
            signex_engine::DocumentPatch::NONE,
            "#2645: a revert with no patch"
        );
        as_step_events(app, |app| app.after_sheet_change(member, *patch));
    }
    if let Some(reason) = failure {
        return refused(format!(
            "{reason}; {} document(s) of the group were already taken back",
            taken.len()
        ));
    }
    answer(&label, group, &path, &members, &taken)
}

/// Why `what` is refused on the document at `path`, called a `noun`: it
/// takes back sheet steps only (#4075).
fn sheets_only(what: &str, path: &Path, noun: &str) -> String {
    format!(
        "{what} takes back steps on sheets only, and {} is a {noun}: revert the {noun}'s step while it is the newest; nothing was changed",
        file_name(path)
    )
}

/// Take back every step of `group` on top of each of `members`: what was
/// taken back, and why it stopped, if it did.
fn take_back(
    app: &mut Signex,
    members: &[PathBuf],
    group: UndoGroupId,
) -> (Vec<TakenBack>, Option<String>) {
    let mut taken: Vec<TakenBack> = Vec::new();
    for member in members {
        let Some(steps) = agent_steps_at(app, member) else {
            continue;
        };
        let (went_back, failure) = steps.take_back(app, member, group);
        taken.extend(went_back);
        if failure.is_some() {
            return (taken, failure);
        }
    }
    (taken, None)
}

/// Take back every step of `group` on top of the board at `path`.
pub(crate) fn take_back_on_board(
    app: &mut Signex,
    path: &Path,
    group: UndoGroupId,
) -> (Option<TakenBack>, Option<String>) {
    match app.discard_board_group(path, group) {
        Ok(true) => {
            let revision = (app.document_state.board_engine(path)).map_or(0, |e| e.revision());
            (Some((path.to_path_buf(), revision, None)), None)
        }
        Ok(false) => (None, Some("nothing was changed".to_string())),
        Err(error) => (None, Some(error.to_string())),
    }
}

/// Take back every step of `group` on top of the sheet at `path`.
pub(crate) fn take_back_on_sheet(
    app: &mut Signex,
    path: &Path,
    group: UndoGroupId,
) -> (Option<TakenBack>, Option<String>) {
    let before = revision_now(app, path);
    // Every step of the call on this sheet goes back (#4075).
    let Some(discard) = (app.document_state).discard_sheet_group_top(path, group) else {
        return (None, None);
    };
    // A discard can leave a notice (typed drawing edit dropped).
    log_notices(&app.ui_state.i18n, &discard.notices);
    let failure = discard.error.map(|error| error.to_string());
    let revision = revision_now(app, path);
    // A step taken back moves the revision, so one with an empty patch
    // still counts and reaches the check of the caller (#2645).
    let stopped = revision == before;
    if stopped {
        let why = failure.unwrap_or_else(|| "nothing was changed".to_string());
        return (None, Some(why));
    }
    // The engine does not say what the entry that failed had moved already.
    let patch = match failure {
        Some(_) => signex_engine::DocumentPatch::FULL,
        None => discard.patch,
    };
    (Some((path.to_path_buf(), revision, Some(patch))), failure)
}

/// The answer of a revert that took back `taken`, and its Messages line.
fn answer(
    label: &str,
    group: UndoGroupId,
    path: &Path,
    members: &[PathBuf],
    taken: &[TakenBack],
) -> Ran {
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
        .find(|(member, _, _)| member == path)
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
