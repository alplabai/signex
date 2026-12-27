//! Sheets an edit brings into the agent step that is running (#2501): an
//! `apply_edits` list or an agent's one-step run. `sync_sheet_entries
//! direction=to_sheet` writes the child sheet, which the call did not name;
//! the child joins the step with a transaction of its own and commits under
//! the step's undo group, so one undo reverts the parent and the child. The
//! checks and the load are here, the rest in `state/sheet_change/`. See
//! `docs/AGENT_EDITS.md`, "Sheets an edit brings in".

use std::path::{Path, PathBuf};

use signex_types::schematic::SchematicSheet;

use crate::app::Signex;

impl Signex {
    /// Bring `path` into the running agent step, with the checks a grouped
    /// write makes (`sheet_write.rs`): a sheet no engine holds must not be
    /// being saved or moved and is loaded tabless from `loaded`, the copy the
    /// edit read; a read-only sheet is refused. A sheet the step already
    /// holds is left as it is. Nothing changes on a refusal. Answers the path
    /// the sheet is held under (an open sheet's own spelling).
    pub(crate) fn join_agent_step(
        &mut self,
        label: &str,
        listed: &Path,
        loaded: Option<&SchematicSheet>,
    ) -> Result<PathBuf, String> {
        join_agent_step(self, label, listed, loaded)
    }
}

fn join_agent_step(
    app: &mut Signex,
    label: &str,
    listed: &Path,
    loaded: Option<&SchematicSheet>,
) -> Result<PathBuf, String> {
    let resolved = app.resolve_held_spelling(listed.to_path_buf());
    let path = resolved.as_path();
    let edits = &app.document_state.agent_edits;
    let held = edits.target.as_deref() == Some(path)
        || edits.touched.iter().any(|sheet| sheet == path)
        || edits.joined.iter().any(|sheet| sheet.path == path);
    if held {
        return Ok(resolved);
    }
    let tabless = !app.document_state.engines.contains_key(path);
    if tabless
        && (app.document_state.document_saves.is_saving(path)
            || app.refuse_while_path_op(path, "synced").is_err())
    {
        return Err(format!("{} is being saved or moved", path.display()));
    }
    let read_only = match app.document_state.engines.get(path) {
        Some(engine) => engine.document().is_read_only(),
        None => loaded.is_some_and(SchematicSheet::is_read_only),
    };
    if read_only {
        return Err(format!("{} opens read-only", path.display()));
    }
    // The edit did not name this sheet, so the up-front lease check
    // (`apply.rs`) never saw it: ask here (#3076).
    if let Some(why) = app.refuse_if_leased(path, crate::extension::EditKind::Edit) {
        return Err(why);
    }
    if tabless && !app.install_tabless_engine(label, path, loaded) {
        return Err(format!("{} could not be loaded", path.display()));
    }
    app.document_state.join_sheet_to_step(path, tabless)?;
    Ok(resolved)
}
