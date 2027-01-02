//! The agent channel's document gate (#1924): a command that is not a query
//! names an open project's document, never the person's active one, and a
//! close never moves the person's tab. A writer's `path` is checked here by
//! its text (`write_target`, #2470); an open's `path` is resolved as a
//! `document` is and replaced by that document's path (#4147). Which document
//! a client may act on, close and open is decided in
//! `state/client_document.rs`. See `docs/AGENT_SOCKET.md`.

use std::path::Path;

use signex_i18n::RenderTranslatable;

use super::allow;
use crate::app::command::{CommandArgs, OperandValue};
use crate::app::state::{
    PersonHolds, check_client_close, check_plain_path, check_unnamed_document,
};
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
        unnamed => {
            let may_leave_out = unnamed.is_none() && app.commands.is_query(id);
            return check_unnamed_document(id, may_leave_out);
        }
    };
    if let Some(why) = app.footprint_refusal(target) {
        return Err(why);
    }
    // `query_provenance` may name an open project file itself (#3067):
    // a project's General, rule and net-class steps have no sheet.
    let may_name_project_file = allow::NAMES_PROJECT_FILE.contains(&id);
    let entry = app.document_state.document_for_client(
        &app.call_context(()),
        target,
        may_name_project_file,
    )?;
    if allow::writes_in_project(id)
        && let Some(why) = super::write_target::path_refusal(args)
    {
        return Err(why);
    }
    if id == "close_active_document" {
        let docs = &app.document_state;
        let front = docs.tabs.get(docs.active_tab).and_then(DocumentKey::of);
        let path = entry.path.as_ref();
        let person = PersonHolds {
            front: front.as_ref(),
            has_page_drafts: path.is_some_and(|path| app.document_view.drafts.has_sheet(path)),
            has_timing_draft: path.is_some_and(|path| app.timing_draft_sheets().contains(path)),
        };
        return check_client_close(&entry, &person);
    }
    Ok(())
}

/// The operands `texts` of an open (#4147) with `path` replaced by the
/// path of the document it resolves to (`DocumentState::client_open_path`),
/// so the open reads the file the gate admitted, never another one the
/// client's spelling reaches.
pub(super) fn open_by_resolved_path(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    texts: &[String],
) -> Result<CommandArgs, String> {
    let Some(OperandValue::Path(text)) = args.operand("path") else {
        return Err("`open_document` needs the operand `path`".to_string());
    };
    check_plain_path(text)?;
    // The headless run's rule and text for a library (#4062).
    if let Some(why) = crate::app::command::library_open_refusal(Path::new(text)) {
        return Err(why.render_en_us());
    }
    app.reconcile_document_ids();
    let resolved = (app.document_state).client_open_path(&app.call_context(()), text)?;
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
