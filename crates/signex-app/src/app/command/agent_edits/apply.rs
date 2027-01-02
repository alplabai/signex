//! `apply_edits document=.. expect_revision=N edits=[..] [summary=..]
//! [expect_revisions={..}]` (#2178): an agent's list of edit commands, applied
//! as one labelled undo step, all or nothing. The list acts on the call's
//! sheet, or on other sheets of the same project that its edits name, and is
//! then one group on all of them (`group_run.rs`). See `docs/AGENT_EDITS.md`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_commands::admission::{Decision, Subject};
use signex_commands::agent::{EditSpec, parse_edit_list, parse_expect_revisions};
use signex_commands::permission::PermissionVerdict;

use super::group_run::run_group;
use super::wire::{board_step_refusal, edit_refusal};
use crate::app::Signex;
use crate::app::agent::peer_of;
use crate::app::command::document_operands::named_sheet;
use crate::app::command::operand_handlers::{AppRoute, operand_route};
use crate::app::command::request::admission_reason;
use crate::app::core::ports::admission::{RunRight, decision_of};
use crate::app::document::DocumentKey;
use crate::app::document_ids::{DocumentKind, DocumentTarget};
use crate::keymap::AppCommandId;

use super::super::{CommandArgs, OperandValue};

pub(super) use super::super::Ran;

/// The longest summary the undo label keeps.
const LABEL_CHARS: usize = 80;

pub(super) use super::super::operand_handlers::refused;

/// The sheet a list was called on, as the call names it, and the file of its
/// project.
pub(super) struct ListCall {
    pub(super) document: String,
    pub(super) path: PathBuf,
    pub(super) project: Option<PathBuf>,
}

/// The edits of a list, each with the right it runs on beside it.
type Admitted = (Vec<Prepared>, Vec<RunRight>);

/// One edit, checked and ready to run on `path`.
pub(super) struct Prepared {
    pub(super) id: AppCommandId,
    pub(super) args: CommandArgs,
    pub(super) handler: AppRoute,
    pub(super) path: PathBuf,
}

pub(super) fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text),
        _ => None,
    }
}

/// The file name of `path`, for a message: an answer carries no folder.
pub(super) fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// The loaded sheet `value` (an id or a path) names, and the project file it
/// belongs to.
pub(super) fn sheet_named(app: &Signex, value: &str) -> Result<(PathBuf, Option<PathBuf>), String> {
    let target = DocumentTarget::parse(value).map_err(|e| e.to_string())?;
    let entry = app.resolve_document_target(&target)?;
    match entry.key {
        Some(DocumentKey::Schematic(path)) => Ok((path, entry.project.map(|p| p.path))),
        Some(_) => Err(format!(
            "{} is a {}, not a sheet",
            entry.name,
            entry.kind.as_str()
        )),
        None => Err(format!(
            "{} is referenced by a project but not loaded; open it first",
            entry.name
        )),
    }
}

/// Whether `value` (an id or a path) names a board, loaded or only referenced
/// by a project: decided by the entry's kind, so an unloaded board gets the
/// board reason rather than "open it first".
fn names_board(app: &Signex, value: &str) -> bool {
    DocumentTarget::parse(value)
        .ok()
        .and_then(|target| app.resolve_document_target(&target).ok())
        .is_some_and(|entry| entry.kind == DocumentKind::Pcb)
}

/// Every edit parsed against its descriptor, before any of them runs, so a
/// typo in the last one changes nothing. An edit acts on the call's document,
/// which is filled in where the command takes one, or on the sheet its own
/// `document` names: one of the same project as the call's, never another.
/// `admit` is asked about each edit once its command is known and before its
/// operands are read, so of two wrong edits the first is named.
pub(super) fn prepare(
    app: &Signex,
    specs: &[EditSpec],
    call: &ListCall,
    mut admit: impl FnMut(&AppCommandId) -> Result<(), String>,
) -> Result<Vec<Prepared>, String> {
    (specs.iter().enumerate())
        .map(|(index, spec)| {
            edit_id(app, spec)
                .and_then(|id| admit(&id).and_then(|()| parse_edit(app, spec, id, call)))
                .map_err(|why| format!("edit {} (`{}`): {why}", index + 1, spec.id))
        })
        .collect()
}

/// The command of `spec`, when a list may carry it.
fn edit_id(app: &Signex, spec: &EditSpec) -> Result<AppCommandId, String> {
    let id = AppCommandId::new(spec.id.as_str()).map_err(|e| e.to_string())?;
    match edit_refusal(app, &id) {
        Some(reason) => Err(reason),
        None => Ok(id),
    }
}

/// The right of `subject` to run the edit `id`: each edit is admitted as a
/// command of its own (ADR-0008 D7, D13), so a session-wide edit needs the
/// flag in a list too, and again when the list runs as owed work (D9).
fn right_of_edit(app: &Signex, id: &AppCommandId, subject: &Subject) -> Result<RunRight, Decision> {
    let admission = &app.document_state.admission;
    admission.admit_run(subject, app.command_metadata(id), None)
}

/// The edit `spec` of the command `id`, with its operands and its sheet.
fn parse_edit(
    app: &Signex,
    spec: &EditSpec,
    id: AppCommandId,
    call: &ListCall,
) -> Result<Prepared, String> {
    let named = spec
        .operands
        .iter()
        .find(|(name, _)| name == "document")
        .map(|(_, value)| value.as_str());
    let (path, document) = match named {
        None => (call.path.clone(), call.document.as_str()),
        Some(value) => {
            if let Some(reason) = board_step_refusal(&id).filter(|_| names_board(app, value)) {
                return Err(reason);
            }
            let (path, project) = sheet_named(app, value)?;
            if path != call.path && (project.is_none() || project != call.project) {
                return Err(
                    "names a sheet of another project than the list's document; \
                     one call edits one project"
                        .into(),
                );
            }
            (path, value)
        }
    };
    let takes_document = (app.commands.row(id.as_str()))
        .is_some_and(|meta| meta.operands.iter().any(|op| op.name == "document"));
    let mut texts: Vec<String> = spec
        .operands
        .iter()
        .filter(|(name, _)| name != "document")
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    if takes_document {
        texts.push(format!("document={document}"));
    }
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let args = app
        .parse_operands(&id, &refs)
        .map_err(|e| e.render_en_us())?;
    let handler = operand_route(&app.commands, &id).ok_or("has no operand form")?;
    Ok(Prepared {
        id,
        args,
        handler,
        path,
    })
}

/// The project file of the call's document, if it is in a project.
pub(super) fn project_of(app: &Signex, target: &DocumentTarget) -> Option<PathBuf> {
    app.resolve_document_target(target)
        .ok()
        .and_then(|entry| entry.project)
        .map(|project| project.path)
}

/// The edits of an `apply_edits` call, parsed as the call parses them, each
/// with the sheet it acts on, for planning their reads (#2199); `None` when
/// the call is refused anyway (it then runs at once and says why).
pub(in crate::app::command) fn listed_edits(
    app: &Signex,
    args: &CommandArgs,
) -> Option<Vec<(AppCommandId, CommandArgs, PathBuf)>> {
    let path = named_sheet(app, args, "`apply_edits`").ok()?;
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return None;
    };
    let specs = parse_edit_list(text(args, "edits").unwrap_or_default()).ok()?;
    let call = ListCall {
        document: target.to_string(),
        project: project_of(app, target),
        path,
    };
    // Planning only: whether the list would be refused. Its edits get their
    // rights, and its decisions are journaled, when it runs.
    let subject = app.command_subject();
    let edits = prepare(app, &specs, &call, |id| {
        let decision = app.row_decision(id, &subject);
        if decision.verdict == PermissionVerdict::Allow {
            Ok(())
        } else {
            Err(admission_reason(id, decision.rule))
        }
    })
    .ok()?;
    Some(edits.into_iter().map(|e| (e.id, e.args, e.path)).collect())
}

/// The undo label: "Command client: " and the summary, or the ids of the
/// edits.
fn label_for(summary: Option<&str>, specs: &[EditSpec]) -> String {
    let summary = summary.map_or_else(
        || {
            let ids: Vec<&str> = specs.iter().map(|spec| spec.id.as_str()).collect();
            ids.join(", ")
        },
        str::to_string,
    );
    let short: String = summary.chars().take(LABEL_CHARS).collect();
    super::step_label::summary(&short)
}

/// The revision each sheet of the call must be at: `expect_revision` for the
/// call's own sheet, `expect_revisions` for the others. Every sheet the edits
/// touch needs one, and none may name a sheet no edit touches (a typo would
/// otherwise go unnoticed).
fn expected_revisions(
    app: &Signex,
    args: &CommandArgs,
    call_path: &Path,
    call_revision: u64,
    sheets: &[PathBuf],
) -> Result<HashMap<PathBuf, u64>, String> {
    let mut expected = HashMap::from([(call_path.to_path_buf(), call_revision)]);
    if let Some(list) = text(args, "expect_revisions") {
        for (document, revision) in parse_expect_revisions(list)? {
            let (path, _) = sheet_named(app, &document)
                .map_err(|why| format!("`expect_revisions` key `{document}`: {why}"))?;
            if path == call_path {
                return Err(format!(
                    "`expect_revisions` names {}, the call's own document: its revision is `expect_revision`",
                    file_name(&path)
                ));
            }
            if !sheets.contains(&path) {
                return Err(format!(
                    "`expect_revisions` names {}, which no edit touches",
                    file_name(&path)
                ));
            }
            if expected.insert(path.clone(), revision).is_some() {
                return Err(format!(
                    "`expect_revisions` names {} twice",
                    file_name(&path)
                ));
            }
        }
    }
    if let Some(missing) = sheets.iter().find(|path| !expected.contains_key(*path)) {
        return Err(format!(
            "an edit names {}: `expect_revisions` must hold the revision `read_document` reports for it",
            file_name(missing)
        ));
    }
    Ok(expected)
}

pub(in crate::app::command) fn apply_edits(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match named_sheet(app, args, "`apply_edits`") {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return refused("the operand `document` is needed");
    };
    let expected = match text(args, "expect_revision").map(str::parse::<u64>) {
        Some(Ok(revision)) => revision,
        _ => {
            return refused(
                "`expect_revision` must be the whole number `read_document` reports as `revision`",
            );
        }
    };
    let specs = match parse_edit_list(text(args, "edits").unwrap_or_default()) {
        Ok(specs) => specs,
        Err(reason) => return refused(reason),
    };
    let call = ListCall {
        document: target.to_string(),
        project: project_of(app, target),
        path: path.clone(),
    };
    let (edits, rights) = match admitted_edits(app, args, &specs, &call) {
        Ok(admitted) => admitted,
        Err(reason) => return refused(reason),
    };
    // The sheets the edits touch, in order of first use; an empty list touches
    // the call's own.
    let mut sheets: Vec<PathBuf> = Vec::new();
    for edit in &edits {
        if !sheets.contains(&edit.path) {
            sheets.push(edit.path.clone());
        }
    }
    if sheets.is_empty() {
        sheets.push(path.clone());
    }
    let expected = match expected_revisions(app, args, &path, expected, &sheets) {
        Ok(expected) => expected,
        Err(reason) => return refused(reason),
    };
    let label = label_for(text(args, "summary"), &specs);
    run_group(app, &path, &sheets, &expected, (&edits, &rights), label)
}

/// The edits of the call `args`, parsed and admitted for the caller of the
/// running list, and every decision made journaled with its connection.
fn admitted_edits(
    app: &mut Signex,
    args: &CommandArgs,
    specs: &[EditSpec],
    call: &ListCall,
) -> Result<Admitted, String> {
    let (subject, peer) = (app.command_subject(), peer_of(&app.agent.origin));
    let (mut rights, mut decided) = (Vec::new(), Vec::new());
    let asked = &*app;
    let prepared = prepare(asked, specs, call, |id| {
        let admitted = right_of_edit(asked, id, &subject);
        decided.push((id.clone(), decision_of(&admitted)));
        rights.push(admitted.map_err(|decision| admission_reason(id, decision.rule))?);
        Ok(())
    });
    for (id, decision) in decided {
        app.journal_decision(&subject, &peer, (id.as_str(), Some(args)), decision);
    }
    Ok((prepared?, rights))
}
