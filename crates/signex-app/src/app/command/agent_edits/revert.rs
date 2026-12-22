//! `revert document=.. group=N [documents=[..]]` (#2178): take back an agent's
//! step, only while it is the newest step of that document; with
//! `allow_older=true` an older one nothing later depends on is taken back as
//! a new step (#3895, `revert_older.rs`), and a list of groups is taken
//! back together (#3918, `revert_several.rs`). The agent has no
//! undo or redo, so a person's step is never one it can move. A step that
//! spans documents (a cross-sheet `apply_edits`, a board command that also
//! changed sheets) is taken back on all of them or on none, and only when the
//! call names every one of them. Boards are documents of a step too (#4075);
//! the older-step and chosen-edit forms stay on sheets. A project file is
//! one when the group holds its net-class or rules steps (#4078,
//! `revert_projects.rs`).

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_engine::UndoGroupId;

use super::apply::file_name;
use super::revert_projects;
use super::wire::parse_documents;
use crate::app::Signex;
use crate::app::command::document_operands::named;
use crate::app::document::DocumentKey;
use crate::app::document_ids::DocumentTarget;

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

/// The loaded sheet, board (#4075) or project file (#4078: a group's
/// net-class and rules steps) a `document` value names.
fn document_path(
    app: &Signex,
    entry: crate::app::document_ids::DocumentEntry,
) -> Result<PathBuf, String> {
    match entry.key {
        Some(DocumentKey::Schematic(path) | DocumentKey::Pcb(path)) => Ok(path),
        Some(DocumentKey::Project(id)) => (app.document_state.project_by_id(id))
            .map(|project| project.path.clone())
            .ok_or_else(|| format!("{} is not loaded", entry.name)),
        Some(_) => Err(format!(
            "`revert` acts on a sheet, a board or a project, and {} is a {}",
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
    document_path(app, named(app, args)?)
}

/// Whether `path` is a board's (#4075).
pub(super) fn is_board(app: &Signex, path: &Path) -> bool {
    app.document_state.board_engine(path).is_some()
}

/// The documents of `group`: the sheets and boards its record holds, else
/// `path` alone.
pub(super) fn members_of(app: &Signex, group: UndoGroupId, path: &Path) -> Vec<PathBuf> {
    (app.document_state.recorded_group_documents(group)).unwrap_or_else(|| vec![path.to_path_buf()])
}

/// Why `group` cannot be taken back on the sheet at `path` right now, or
/// `None` when it can: it must be that sheet's newest step, with nothing the
/// person undid to redo and nothing the person is in the middle of.
fn blocked_on(app: &Signex, path: &Path, group: UndoGroupId) -> Option<String> {
    if is_board(app, path) {
        return board_blocked_on(app, path, group);
    }
    // #4078: the project file of the group's net-class and rules steps.
    if revert_projects::project_at(app, path).is_some() {
        return revert_projects::project_blocked_on(app, path, group);
    }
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
    app.person_busy_refusal(path)
}

/// [`blocked_on`] for the board at `path` (#4075): the same checks, with
/// the person's work on a board (`board_busy_refusal`, as `restore_revisions` reads
/// it).
fn board_blocked_on(app: &Signex, path: &Path, group: UndoGroupId) -> Option<String> {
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
    app.board_busy_refusal(path, &name)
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
    if let Some(board) = app.document_state.board_engine(path) {
        return board.next_undo_group() != Some(group) && board.has_undo_group(group);
    }
    (app.document_state.engines.get(path)).is_some_and(|engine| {
        engine.next_undo_group() != Some(group) && engine.has_undo_group(group)
    })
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
                .and_then(|entry| document_path(app, entry))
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
    let missing: Vec<&PathBuf> = members.iter().filter(|m| !named.contains(m)).collect();
    let stray = named.iter().filter(|n| !members.contains(n)).count();
    // #4078: a group that also changed a project's net classes or rules
    // names what is missing by path (its answer named them all in
    // `group_documents`); any other group only counts it.
    let by_path = match app.document_state.undo_groups.get(&group) {
        Some(record) if record.has_project_members() && !missing.is_empty() => {
            let paths: Vec<String> = (missing.iter())
                .map(|m| format!("`{}`", m.display()))
                .collect();
            format!("; not named: {}", paths.join(", "))
        }
        _ => String::new(),
    };
    let missing = missing.len();
    (missing + stray > 0).then(|| {
        format!(
            "group {} does not cover exactly the sheets named: name every sheet and board of the group in `documents` ({missing} not named, {stray} named that are not in it){by_path}; nothing was changed",
            group.get()
        )
    })
}

/// A document of the group taken back, no step of the group left in its
/// history: its path and the revision it is at.
type Taken = (PathBuf, u64);

/// What [`take_back`] did (#4176): the documents taken back, every sheet
/// whose revision moved with the patch to settle it (taken back or not; a
/// board settles itself), and why it stopped, if it did.
#[derive(Default)]
struct TakeBack {
    taken: Vec<Taken>,
    moved: Vec<(PathBuf, signex_engine::DocumentPatch)>,
    failure: Option<String>,
}

pub(in crate::app::command) fn revert(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match named_document(app, args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let groups = match args.operand("group") {
        Some(OperandValue::Text(text)) => parse_groups(text),
        _ => return refused("the operand `group` is needed"),
    };
    // #4166: a group the undo depth took older steps of cannot go back
    // whole, in any form of revert.
    if let Ok(list) = &groups
        && let Some(reason) = trimmed_refusal(app, list, &path)
    {
        let code = signex_commands::catalog::join_codes::GROUP_TRIMMED;
        app.document_state.note_refusal_code(code);
        return refused(reason);
    }
    let on_board = is_board(app, &path);
    // #4132: chosen edits of one call, taken back as a new step.
    if let Some(OperandValue::Text(list)) = args.operand("edits") {
        if on_board {
            return refused(sheets_only("`edits`", &path));
        }
        return match groups {
            Ok(groups) => match project_steps_refusal(app, &groups, "`edits`") {
                Some(reason) => refused(reason),
                None => super::revert_edits::revert_edits(app, args, &path, &groups, list),
            },
            Err(reason) => refused(reason),
        };
    }
    let group = match groups.as_deref() {
        Ok([group]) => *group,
        // #3918: a change and its dependents, taken back together.
        Ok(several) => {
            return match project_steps_refusal(app, several, "a list of groups") {
                Some(reason) => refused(reason),
                None => super::revert_several::revert_several(app, args, &path, several),
            };
        }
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
        if let Some(board) = members.iter().find(|member| is_board(app, member)) {
            return refused(sheets_only("`allow_older=true`", board));
        }
        if let Some(reason) = project_steps_refusal(app, &[group], "`allow_older=true`") {
            return refused(reason);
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
    // #4078: a sheet whose pick marker goes back with the group's class
    // step is asked as a member sheet is: the person's work on it here,
    // its lease with the documents' below.
    let picks = revert_projects::pick_sheets_outside(app, group, &members);
    if let Some(reason) = (picks.iter()).find_map(|sheet| app.person_busy_refusal(sheet)) {
        return refused(reason);
    }
    // A revert is an undo of the command client's step: each document's
    // lease is asked.
    let asked: Vec<PathBuf> = members.iter().chain(&picks).cloned().collect();
    if let Some(reason) = app.refuse_if_any_leased(&asked, crate::extension::EditKind::Undo) {
        return refused(reason);
    }
    let record = app.document_state.undo_groups.get(&group).cloned();
    let TakeBack {
        taken,
        moved,
        failure,
    } = take_back(app, &members, group);
    if let Some(reason) = failure.as_ref()
        && taken.is_empty()
    {
        // #4176: nothing was taken back, but a sheet that moved follows it.
        settle_moved(app, &moved);
        return refused(reason.clone());
    }
    // #4078: the project parts last, and only when every document went
    // back; they cannot fail once checked.
    let picked = match (&record, &failure) {
        (Some(record), None) => revert_projects::take_back_projects(app, group, record),
        _ => Vec::new(),
    };
    if let Some(reason) = failure.as_ref() {
        // A stop after some documents went back. A value being typed lands
        // only after the group's last step on its sheet (#4176), so the
        // checks above leave no product path known to reach here; a test
        // plants one with `Engine::fail_next_discard`. Documents already
        // taken back stay so: the state below follows them.
        crate::diagnostics::log_error(
            "A command client's revert stopped after some documents of the group were already taken back",
            &anyhow::anyhow!(reason.clone()),
        );
    }
    // #4176: the label and the record stay while any history
    // still holds the group (its project steps after a failure), without
    // the documents taken back.
    let paths: Vec<PathBuf> = taken.iter().map(|(member, _)| member.clone()).collect();
    let stored = app.document_state.undo_groups.remove(&group);
    (app.document_state).settle_taken_group(group, stored, &paths);
    // Undo can bring back an older embedded library symbol.
    app.library.drift.check_pending = true;
    settle_moved(app, &moved);
    // A pick marker's sheet shows the net class colours the table gives.
    for sheet in &picked {
        app.after_sheet_change(sheet, signex_engine::DocumentPatch::NET_COLORS);
    }
    if let Some(reason) = failure {
        // A reason that is whole sentences (#4176) takes the count as one.
        let joint = if reason.ends_with('.') { " " } else { "; " };
        return refused(format!(
            "{reason}{joint}{} document(s) of the group were already taken back",
            taken.len()
        ));
    }
    let left = record
        .map(|record| record.left_in_place)
        .unwrap_or_default();
    answer(&label, group, &path, &members, (&taken, &left))
}

/// Why `what`, a form that takes steps back as a new step, is refused for
/// `groups`: one of them holds a project's net-class or rules step (#4078,
/// until those forms take them back).
fn project_steps_refusal(app: &Signex, groups: &[UndoGroupId], what: &str) -> Option<String> {
    (groups.iter()).find_map(|group| revert_projects::older_form_refusal(app, *group, what))
}

/// Why a revert of `groups` is refused when one of them lost older steps to
/// the undo depth on a document of it (#4166), or `None`.
fn trimmed_refusal(app: &Signex, groups: &[UndoGroupId], path: &Path) -> Option<String> {
    groups.iter().find_map(|group| {
        let members = members_of(app, *group, path);
        let trimmed = members.iter().find(|member| {
            let docs = &app.document_state;
            (docs.board_engine(member)).is_some_and(|e| e.is_group_trimmed(*group))
                || (docs.engines.get(*member)).is_some_and(|e| e.is_group_trimmed(*group))
        })?;
        Some(format!(
            "group {} lost its older steps to the undo depth on {}, so it cannot be taken back whole; nothing was changed",
            group.get(),
            file_name(trimmed)
        ))
    })
}

/// Why `what` is refused on the board at `board`: it takes back sheet
/// steps only (#4075).
fn sheets_only(what: &str, board: &Path) -> String {
    format!(
        "{what} takes back steps on sheets only, and {} is a board: revert the board's step while it is the newest; nothing was changed",
        file_name(board)
    )
}

/// Settle each sheet of `moved`, whose revision moved: its unsaved mark,
/// views and caches follow the engine (#4176).
fn settle_moved(app: &mut Signex, moved: &[(PathBuf, signex_engine::DocumentPatch)]) {
    if !moved.is_empty() {
        // Undo can bring back an older embedded library symbol.
        app.library.drift.check_pending = true;
    }
    for (member, patch) in moved {
        app.after_sheet_change(member, *patch);
    }
}

/// Take back every step of `group` on top of each of `members`, sheets and
/// boards: what was taken back, what moved, and why it stopped, if it did.
/// A sheet counts as taken back only once no step of the group is left in
/// its history; one whose revision moved is settled either way (#4176).
fn take_back(app: &mut Signex, members: &[PathBuf], group: UndoGroupId) -> TakeBack {
    let mut back = TakeBack::default();
    for member in members {
        if is_board(app, member) {
            match app.discard_board_group(member, group) {
                Ok(true) => {
                    let revision =
                        (app.document_state.board_engine(member)).map_or(0, |e| e.revision());
                    back.taken.push((member.clone(), revision));
                }
                Ok(false) => {
                    back.failure = Some(if back.taken.is_empty() {
                        "nothing was changed".to_string()
                    } else {
                        part_way_refusal(member)
                    });
                    return back;
                }
                Err(error) => {
                    back.failure = Some(error.to_string());
                    return back;
                }
            }
            continue;
        }
        // Every step of the call on this sheet goes back (#4075).
        let Some(discard) = app.document_state.discard_sheet_group_top(member, group) else {
            continue;
        };
        // A discard can leave a notice (a typed drawing value dropped).
        crate::app::projector::log_notices(&app.ui_state.i18n, &discard.notices);
        if let Some(patch) = discard.settle_patch() {
            back.moved.push((member.clone(), patch));
        }
        if discard.taken {
            let revision = (app.document_state.engines.get(member)).map_or(0, |e| e.revision());
            back.taken.push((member.clone(), revision));
        }
        // A sheet that moved and keeps a step of the group, or a stop after
        // documents went, is part of the group taken back (#4176).
        let part_way = !discard.taken && (discard.moved || !back.taken.is_empty());
        if part_way {
            if let Some(error) = &discard.error {
                crate::diagnostics::log_error(
                    &format!("revert: a discard on '{}' failed", member.display()),
                    &anyhow::anyhow!(error.to_string()),
                );
            }
            back.failure = Some(part_way_refusal(member));
            return back;
        }
        if let Some(error) = discard.error {
            back.failure = Some(error.to_string());
            return back;
        }
        if !discard.taken {
            back.failure = Some("nothing was changed".to_string());
            return back;
        }
    }
    back
}

/// Why a revert stopped with part of the group taken back on the sheet at
/// `member` and the rest still in its history (#4176).
fn part_way_refusal(member: &Path) -> String {
    format!(
        "{}: part of this group was taken back. A later step on this file now sits above the rest, so the rest stays.",
        file_name(member)
    )
}

/// The answer of a revert that took back `taken`, and its Messages line.
fn answer(
    label: &str,
    group: UndoGroupId,
    path: &Path,
    members: &[PathBuf],
    (taken, left): (&[Taken], &[crate::app::core::undo_groups::LeftInPlace]),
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
        .find(|(member, _)| member == path)
        .map_or(0, |(_, revision)| *revision);
    let mut answer = json!({"reverted": true, "group": group.get(), "revision": revision});
    if taken.len() > 1
        && let Some(object) = answer.as_object_mut()
    {
        let sheets: Vec<Value> = taken
            .iter()
            .map(|(member, revision)| {
                json!({"document": file_name(member), "path": member.display().to_string(), "revision": revision})
            })
            .collect();
        object.insert("sheets".to_string(), Value::Array(sheets));
    }
    // #4078: what the command changed that the revert leaves, as its own
    // answer named it; absent when nothing.
    if !left.is_empty()
        && let Some(object) = answer.as_object_mut()
    {
        object.insert("left_in_place".to_string(), json!(left));
    }
    (CommandOutcome::Answered(answer), Task::none())
}
