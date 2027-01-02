//! The agent channel's document gate (#1924): a command that is not a query
//! names an open project's document, never the person's active one, and a
//! close never moves the person's tab. A writer's `path` is checked here by
//! its text (`write_target`, #2470); an open's `path` is resolved as a
//! `document` is and replaced by that document's path (#4147). See
//! `docs/AGENT_SOCKET.md`.

use std::path::{Path, PathBuf};

use signex_commands::DocumentTarget;
use signex_i18n::RenderTranslatable;

use super::allow;
use crate::app::command::{CommandArgs, OperandValue};
use crate::app::document_ids::DocumentKind;
use crate::app::{DocumentKey, Signex};
use crate::keymap::AppCommandId;

impl Signex {
    /// A command that is not a query acts on the document it names, one of an
    /// open project's, and never on the person's active one. Closing it must
    /// not move the person's tab either.
    pub(super) fn check_agent_document(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> Result<(), String> {
        check_agent_document(self, command, args)
    }
}

fn check_agent_document(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Result<(), String> {
    let id = command.as_str();
    // An open was gated by `open_by_resolved_path` before this, and its
    // `path` is the resolved document's own, which a project may list with
    // a `..` (a sibling folder): it is not resolved or gated again.
    if allow::opens_in_project(id) {
        return Ok(());
    }
    app.reconcile_document_ids();
    let target = match args.operand("document") {
        Some(OperandValue::Document(target)) => target,
        None if app.commands.is_query(id) => return Ok(()),
        _ => {
            return Err(format!(
                "`{id}` needs an explicit `document`: an agent never acts on the person's active one"
            ));
        }
    };
    if let Some(why) = app.footprint_refusal(target) {
        return Err(why);
    }
    let entry = app.resolve_document_target(target)?;
    // `query_provenance` may name an open project file itself (#3067):
    // a project's General, rule and net-class steps have no sheet.
    let own_project = matches!(entry.key, Some(DocumentKey::Project(_)))
        && allow::NAMES_PROJECT_FILE.contains(&id);
    if entry.project.is_none() && !own_project {
        return Err(format!(
            "{} is not part of a project open in this app",
            entry.name
        ));
    }
    if allow::writes_in_project(id)
        && let Some(why) = super::write_target::path_refusal(args)
    {
        return Err(why);
    }
    if id == "close_active_document" {
        let active = app
            .document_state
            .tabs
            .get(app.document_state.active_tab)
            .and_then(DocumentKey::of);
        if entry.key.is_some() && entry.key == active {
            return Err(format!(
                "{} is the person's active document; closing it would move their tab",
                entry.name
            ));
        }
        if entry.open_in_window {
            return Err(format!(
                "{} is open in a window of its own; closing it would close that window",
                entry.name
            ));
        }
        // Closing drops a sheet's drafts of every kind (title block,
        // paper edge): the person's unconfirmed typing is not the agent's
        // to finish or lose.
        if entry
            .path
            .as_ref()
            .is_some_and(|path| app.document_view.drafts.has_sheet(path))
        {
            return Err(
                "the person is editing this sheet's title block or page settings".to_string(),
            );
        }
        // So is a typed timing source, pending or refused (#3578).
        if let Some(path) = entry.path.as_ref()
            && app.timing_draft_sheets().contains(path)
        {
            return Err(format!(
                "{} holds the person's pending timing source draft; it stays open until they commit or drop it",
                entry.name
            ));
        }
    }
    Ok(())
}

/// The operands `texts` of an open (#4147) with `path` replaced by the
/// path of the document it resolves to ([`open_target`]), so the open
/// reads the file the gate admitted, never another one the client's
/// spelling reaches. The client's text may hold no `.` or `..` segment: the
/// key a path is matched under folds one away, while the disk follows a
/// link before it (as for a diagram named by path, `unopened_block_diagram`).
/// The resolved path is the project's own and is not held to that rule.
pub(super) fn open_by_resolved_path(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    texts: &[String],
) -> Result<CommandArgs, String> {
    let Some(OperandValue::Path(text)) = args.operand("path") else {
        return Err("`open_document` needs the operand `path`".to_string());
    };
    if text
        .split(['/', '\\'])
        .any(|segment| segment == "." || segment == "..")
    {
        return Err(format!(
            "`path` {text} holds a `.` or `..` segment: name the file by its plain path"
        ));
    }
    // The headless run's rule and text for a library (#4062).
    if let Some(why) = crate::app::command::library_open_refusal(Path::new(text)) {
        return Err(why.render_en_us());
    }
    let resolved = open_target(app, text)?;
    let Some(resolved) = resolved.to_str() else {
        return Err(format!("{} is not a UTF-8 path", resolved.display()));
    };
    let path = format!("path={resolved}");
    let texts: Vec<&str> = texts
        .iter()
        .map(|text| {
            if text.starts_with("path=") {
                path.as_str()
            } else {
                text.as_str()
            }
        })
        .collect();
    app.parse_operands(command, &texts)
        .map_err(|error| error.render_en_us())
}

/// The file an open on the channel opens (#4147): the client's `text`
/// resolved as a `document` is (#2172), to a sheet or a board an open
/// project lists or holds, and answered as that document's own path, never
/// the client's spelling. A path outside every open project, a loose sheet
/// and any other kind are refused.
fn open_target(app: &mut Signex, text: &str) -> Result<PathBuf, String> {
    app.reconcile_document_ids();
    let target = match DocumentTarget::parse(text) {
        Ok(target @ DocumentTarget::Path(_)) => target,
        _ => return Err(format!("`path` {text} is not an absolute file path")),
    };
    let entry = app.resolve_document_target(&target)?;
    if entry.project.is_none() {
        return Err(format!(
            "{} is not part of a project open in this app",
            entry.name
        ));
    }
    if !matches!(entry.kind, DocumentKind::Schematic | DocumentKind::Pcb) {
        return Err(format!(
            "{} is not a sheet or a board: a command client opens only those",
            entry.name
        ));
    }
    entry
        .path
        .ok_or_else(|| format!("{} has no file to open", entry.name))
}
