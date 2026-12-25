//! Library Browser table-admin handlers — the inline "+ Add Table",
//! rename-table and delete-table flows fired from the browser tab's
//! category strip.
//!
//! A table rename moves the open rows of that table to the new name and is
//! refused while a row of the library is being saved (#3260).

use super::*;
use crate::library::refresh::RefreshFollowUp;
use crate::library::writes::{WriteFailure, WriteKind, write_task};

impl Signex {
    /// Flip the browser into add-table mode.
    pub(in crate::app::dispatch::library) fn handle_browser_begin_add_table(
        &mut self,
        library_path: std::path::PathBuf,
    ) -> Task<Message> {
        handle_browser_begin_add_table(self, library_path)
    }

    /// Live-edit of the `+ Add Table` name buffer.
    pub(in crate::app::dispatch::library) fn handle_browser_set_new_table_name(
        &mut self,
        library_path: std::path::PathBuf,
        value: String,
    ) -> Task<Message> {
        handle_browser_set_new_table_name(self, library_path, value)
    }

    /// Cancel the inline `+ Add Table` form without writing.
    pub(in crate::app::dispatch::library) fn handle_browser_cancel_add_table(
        &mut self,
        library_path: std::path::PathBuf,
    ) -> Task<Message> {
        handle_browser_cancel_add_table(self, library_path)
    }

    /// Delete an empty table from the strip's per-tab `×` button.
    pub(in crate::app::dispatch::library) fn handle_browser_delete_table(
        &mut self,
        library_path: std::path::PathBuf,
        table: String,
    ) -> Task<Message> {
        handle_browser_delete_table(self, library_path, table)
    }

    /// The table delete finished.
    pub(in crate::app::dispatch::library) fn table_deleted(
        &mut self,
        library_path: std::path::PathBuf,
        table: String,
        outcome: Result<Option<u64>, WriteFailure>,
    ) -> Task<Message> {
        table_deleted(self, library_path, table, outcome)
    }

    /// Open or close the right-click menu of a sidebar table row.
    pub(in crate::app::dispatch::library) fn handle_browser_table_menu_toggled(
        &mut self,
        library_path: std::path::PathBuf,
        table: String,
    ) -> Task<Message> {
        handle_browser_table_menu_toggled(self, library_path, table)
    }

    /// Dismiss the inline delete-table error message.
    pub(in crate::app::dispatch::library) fn handle_browser_dismiss_delete_error(
        &mut self,
        library_path: std::path::PathBuf,
    ) -> Task<Message> {
        handle_browser_dismiss_delete_error(self, library_path)
    }

    /// Flip a table row into inline rename mode.
    pub(in crate::app::dispatch::library) fn handle_browser_begin_rename_table(
        &mut self,
        library_path: std::path::PathBuf,
        table: String,
    ) -> Task<Message> {
        handle_browser_begin_rename_table(self, library_path, table)
    }

    /// Live-edit of the inline rename buffer.
    pub(in crate::app::dispatch::library) fn handle_browser_set_rename_name(
        &mut self,
        library_path: std::path::PathBuf,
        value: String,
    ) -> Task<Message> {
        handle_browser_set_rename_name(self, library_path, value)
    }

    /// Cancel the inline rename without writing.
    pub(in crate::app::dispatch::library) fn handle_browser_cancel_rename_table(
        &mut self,
        library_path: std::path::PathBuf,
    ) -> Task<Message> {
        handle_browser_cancel_rename_table(self, library_path)
    }

    /// Confirm — calls `rename_table` on the adapter; its result
    /// (`table_renamed`) moves every open row of the table to the new name.
    /// Refused while a row of the library is being saved (#3260).
    pub(in crate::app::dispatch::library) fn handle_browser_confirm_rename_table(
        &mut self,
        library_path: std::path::PathBuf,
    ) -> Task<Message> {
        handle_browser_confirm_rename_table(self, library_path)
    }

    /// The table rename finished.
    pub(in crate::app::dispatch::library) fn table_renamed(
        &mut self,
        library_path: std::path::PathBuf,
        old_name: String,
        new_name: String,
        outcome: Result<Option<u64>, WriteFailure>,
    ) -> Task<Message> {
        table_renamed(self, library_path, old_name, new_name, outcome)
    }

    /// Why the table `table` of the library at `library_path` cannot be
    /// renamed now, or `None` (#3260). A row save writes into its table by
    /// name on a worker, and its result settles the draft by its address:
    /// a rename meanwhile strands both. Other library writes (a table
    /// created just before, say) queue in order on the library's write
    /// turn, so they do not hold the rename (Caner (2026-11-29): only a row
    /// being saved does).
    fn table_rename_refusal(&self, library_path: &std::path::Path, table: &str) -> Option<String> {
        table_rename_refusal(self, library_path, table)
    }

    /// Refuse a row save while the row's table is being renamed (#3260):
    /// the write would name the old table, and its result would land after
    /// the rename moved the draft, with nothing left to settle. The draft
    /// keeps its edit and stays dirty.
    pub(in crate::app::dispatch::library) fn refuse_while_table_renames(
        &self,
        address: &crate::library::state::EditorAddress,
    ) -> anyhow::Result<()> {
        refuse_while_table_renames(self, address)
    }

    /// [`Self::refuse_while_table_renames`] with the reason `message` (it
    /// takes `$table`), for a refusal that is not a row save.
    fn refuse_while_table_renames_saying(
        &self,
        address: &crate::library::state::EditorAddress,
        message: signex_i18n::MessageId,
    ) -> anyhow::Result<()> {
        refuse_while_table_renames_saying(self, address, message)
    }

    /// [`Self::refuse_while_table_renames`] for a write that starts at once
    /// (a bind, a cell edit, the modal's Save): the reason is said in
    /// Messages, and returned for the caller to show where the user is. The
    /// write is not started, so nothing is left to settle. #3351.
    pub(in crate::app::dispatch::library) fn say_table_renaming(
        &mut self,
        address: &crate::library::state::EditorAddress,
    ) -> Option<String> {
        say_table_renaming(self, address)
    }

    /// [`Self::say_table_renaming`] for a symbol or footprint bind, which
    /// binds nothing rather than saves nothing (#3351).
    pub(in crate::app::dispatch::library) fn say_bind_table_renaming(
        &mut self,
        address: &crate::library::state::EditorAddress,
    ) -> Option<String> {
        say_bind_table_renaming(self, address)
    }

    fn say_refusal(&mut self, reason: String) -> Option<String> {
        say_refusal(self, reason)
    }

    /// The rows in `moved` changed table (#3260): what is keyed by a row's
    /// tab path moves to its new one. That is the tab (its path and its
    /// address), the active path, a stored dirty mark, an undocked window
    /// and the row's recovery copy, so a crash after the rename restores the
    /// edit under the new name instead of where nothing looks for it.
    fn retable_row_documents(
        &mut self,
        moved: &[(
            crate::library::state::EditorAddress,
            crate::library::state::EditorAddress,
        )],
    ) {
        retable_row_documents(self, moved)
    }

    /// Confirm `+ Add Table` — calls `create_empty_table` on the
    /// adapter, refreshes the browser cache, switches the active
    /// tab to the new table.
    pub(in crate::app::dispatch::library) fn handle_browser_confirm_add_table(
        &mut self,
        library_path: std::path::PathBuf,
    ) -> Task<Message> {
        handle_browser_confirm_add_table(self, library_path)
    }

    /// The table create finished.
    pub(in crate::app::dispatch::library) fn table_created(
        &mut self,
        library_path: std::path::PathBuf,
        name: String,
        outcome: Result<Option<u64>, WriteFailure>,
    ) -> Task<Message> {
        table_created(self, library_path, name, outcome)
    }
}

fn handle_browser_begin_add_table(
    app: &mut Signex,
    library_path: std::path::PathBuf,
) -> Task<Message> {
    if app.refuse_read_only_write(&library_path) {
        return Task::none();
    }
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.adding_table = Some(crate::library::state::NewTableDraft::default());
    }
    Task::none()
}

fn handle_browser_set_new_table_name(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    value: String,
) -> Task<Message> {
    if let Some(state) = app.library.library_browsers.get_mut(&library_path)
        && let Some(draft) = state.adding_table.as_mut()
    {
        draft.name = value;
        draft.error = None;
    }
    Task::none()
}

fn handle_browser_cancel_add_table(
    app: &mut Signex,
    library_path: std::path::PathBuf,
) -> Task<Message> {
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.adding_table = None;
    }
    Task::none()
}

fn handle_browser_delete_table(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    table: String,
) -> Task<Message> {
    if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
        s.table_menu = None;
    }
    if app.refuse_read_only_write(&library_path) {
        return Task::none();
    }
    let permit = match app.permit_library_write(&library_path) {
        Ok(permit) => permit,
        Err(refusal) => {
            if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
                s.delete_error = Some(refusal);
            }
            return Task::none();
        }
    };
    let name = table.clone();
    write_task(
        &mut app.library,
        &library_path,
        permit,
        WriteKind::TableDeleted {
            name: table.clone(),
        },
        move |adapter| {
            adapter
                .delete_empty_table(&name, &format!("delete empty table {name}"))
                .map(|()| None)
        },
    )
}

fn table_deleted(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    table: String,
    outcome: Result<Option<u64>, WriteFailure>,
) -> Task<Message> {
    if let Err(failure) = outcome {
        tracing::error!(
            target: "signex::library",
            path = %library_path.display(),
            error = %failure.reason,
            "delete table failed; library left unchanged"
        );
        if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
            s.delete_error = Some(failure.reason);
        }
        return Task::none();
    }
    let refresh = app.refresh_library_task(&library_path, RefreshFollowUp::Nothing);
    if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
        s.delete_error = None;
        if s.active_table.as_deref() == Some(table.as_str()) {
            s.active_table = None;
        }
    }
    refresh
}

fn handle_browser_table_menu_toggled(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    table: String,
) -> Task<Message> {
    if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
        let open = s.table_menu.as_deref() == Some(table.as_str());
        s.table_menu = (!open).then_some(table);
    }
    Task::none()
}

fn handle_browser_dismiss_delete_error(
    app: &mut Signex,
    library_path: std::path::PathBuf,
) -> Task<Message> {
    if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
        s.delete_error = None;
    }
    Task::none()
}

fn handle_browser_begin_rename_table(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    table: String,
) -> Task<Message> {
    if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
        s.table_menu = None;
    }
    if app.refuse_read_only_write(&library_path) {
        return Task::none();
    }
    // A rename already running keeps its table: a row save of that
    // table is refused by it (`refuse_while_table_renames`).
    if let Some(s) = app.library.library_browsers.get_mut(&library_path)
        && !s.rename_saving
    {
        s.renaming_table = Some((table.clone(), table));
        s.rename_error = None;
    }
    Task::none()
}

fn handle_browser_set_rename_name(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    value: String,
) -> Task<Message> {
    if let Some(s) = app.library.library_browsers.get_mut(&library_path)
        && let Some((_, buf)) = s.renaming_table.as_mut()
    {
        *buf = value;
        s.rename_error = None;
    }
    Task::none()
}

fn handle_browser_cancel_rename_table(
    app: &mut Signex,
    library_path: std::path::PathBuf,
) -> Task<Message> {
    // A rename already written cannot be called back; its table stays
    // named until the result lands.
    if let Some(s) = app.library.library_browsers.get_mut(&library_path)
        && !s.rename_saving
    {
        s.renaming_table = None;
        s.rename_error = None;
    }
    Task::none()
}

fn handle_browser_confirm_rename_table(
    app: &mut Signex,
    library_path: std::path::PathBuf,
) -> Task<Message> {
    if app.refuse_read_only_write(&library_path) {
        return Task::none();
    }
    let Some(state) = app.library.library_browsers.get(&library_path).cloned() else {
        return Task::none();
    };
    let Some((old_name, new_buf)) = state.renaming_table.clone() else {
        return Task::none();
    };
    let new_trimmed = new_buf.trim().to_string();
    if new_trimmed == old_name {
        if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
            s.renaming_table = None;
        }
        return Task::none();
    }
    if state.rename_saving {
        return Task::none();
    }
    if let Some(refusal) = app.table_rename_refusal(&library_path, &old_name) {
        crate::diagnostics::log_warning(&refusal);
        if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
            s.rename_error = Some(refusal);
        }
        return Task::none();
    }
    start_table_rename(app, library_path, old_name, new_trimmed)
}

fn start_table_rename(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    old_name: String,
    new_trimmed: String,
) -> Task<Message> {
    let permit = app.permit_library_write(&library_path);
    if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
        s.rename_saving = permit.is_ok();
        s.rename_error = permit.as_ref().err().cloned();
    }
    let Ok(permit) = permit else {
        return Task::none();
    };
    let (old, new) = (old_name.clone(), new_trimmed.clone());
    write_task(
        &mut app.library,
        &library_path,
        permit,
        WriteKind::TableRenamed {
            old: old_name,
            new: new_trimmed,
        },
        move |adapter| {
            adapter
                .rename_table(&old, &new, &format!("rename table {old} → {new}"))
                .map(|()| None)
        },
    )
}

fn table_renamed(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    old_name: String,
    new_name: String,
    outcome: Result<Option<u64>, WriteFailure>,
) -> Task<Message> {
    if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
        s.rename_saving = false;
    }
    if let Err(failure) = outcome {
        tracing::error!(
            target: "signex::library",
            path = %library_path.display(),
            error = %failure.reason,
            "rename table failed; library left unchanged"
        );
        if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
            s.rename_error = Some(failure.reason);
        }
        return Task::none();
    }
    // Every open row of the table moves to the new name, so its edit can
    // still be saved (#3260).
    let moved =
        app.document_state
            .retable_rows(&mut app.library, &library_path, &old_name, &new_name);
    app.retable_row_documents(&moved);
    let refresh = app.refresh_library_task(&library_path, RefreshFollowUp::Nothing);
    if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
        s.renaming_table = None;
        s.rename_error = None;
        if s.active_table.as_deref() == Some(old_name.as_str()) {
            s.active_table = Some(new_name);
        }
    }
    Task::batch([refresh, app.autosave_flush_moves()])
}

fn table_rename_refusal(
    app: &Signex,
    library_path: &std::path::Path,
    table: &str,
) -> Option<String> {
    let row_saving = app
        .document_state
        .row_drafts
        .iter()
        .any(|(address, draft)| {
            address.library_path == library_path
                && (draft.saving_row.is_some() || draft.binding_primitive)
        });
    if !row_saving {
        return None;
    }
    Some(app.ui_state.i18n.message_plain(
        signex_i18n::ids::LIBRARY_TABLE_RENAME_WHILE_SAVING,
        &[("table", table.into())],
    ))
}

fn refuse_while_table_renames(
    app: &Signex,
    address: &crate::library::state::EditorAddress,
) -> anyhow::Result<()> {
    app.refuse_while_table_renames_saying(
        address,
        signex_i18n::ids::LIBRARY_ROW_SAVE_WHILE_TABLE_RENAMING,
    )
}

fn refuse_while_table_renames_saying(
    app: &Signex,
    address: &crate::library::state::EditorAddress,
    message: signex_i18n::MessageId,
) -> anyhow::Result<()> {
    let renaming = app
        .library
        .library_browsers
        .get(&address.library_path)
        .is_some_and(|browser| {
            browser.rename_saving
                && browser
                    .renaming_table
                    .as_ref()
                    .is_some_and(|(old, _)| *old == address.table)
        });
    if renaming {
        anyhow::bail!(
            "{}",
            app.ui_state
                .i18n
                .message_plain(message, &[("table", address.table.as_str().into())])
        );
    }
    Ok(())
}

fn say_table_renaming(
    app: &mut Signex,
    address: &crate::library::state::EditorAddress,
) -> Option<String> {
    let reason = app.refuse_while_table_renames(address).err()?.to_string();
    app.say_refusal(reason)
}

fn say_bind_table_renaming(
    app: &mut Signex,
    address: &crate::library::state::EditorAddress,
) -> Option<String> {
    let reason = app
        .refuse_while_table_renames_saying(
            address,
            signex_i18n::ids::LIBRARY_BIND_WHILE_TABLE_RENAMING,
        )
        .err()?
        .to_string();
    app.say_refusal(reason)
}

fn say_refusal(app: &mut Signex, reason: String) -> Option<String> {
    crate::diagnostics::log_warning(&reason);
    app.sync_diagnostics_panel_ctx();
    Some(reason)
}

fn retable_row_documents(
    app: &mut Signex,
    moved: &[(
        crate::library::state::EditorAddress,
        crate::library::state::EditorAddress,
    )],
) {
    for (from, to) in moved {
        let (old_path, new_path) = (from.synthetic_tab_path(), to.synthetic_tab_path());
        for tab in app.document_state.tabs.iter_mut() {
            if tab.path != old_path {
                continue;
            }
            tab.path = new_path.clone();
            if let crate::app::TabKind::ComponentEditor(editor) = &mut tab.kind {
                editor.table = to.table.clone();
            }
        }
        // The tab moved above keeps its row title; `rekey_document` finds
        // no tab left at the old path and moves the active path, the
        // dirty mark, an undocked window and the recovery copy.
        app.rekey_document(&old_path, &new_path);
    }
}

fn handle_browser_confirm_add_table(
    app: &mut Signex,
    library_path: std::path::PathBuf,
) -> Task<Message> {
    if app.refuse_read_only_write(&library_path) {
        return Task::none();
    }
    let Some(state) = app.library.library_browsers.get(&library_path).cloned() else {
        return Task::none();
    };
    let Some(draft) = state.adding_table.as_ref().cloned() else {
        return Task::none();
    };
    let trimmed = draft.name.trim().to_string();
    if trimmed.is_empty() {
        if let Some(s) = app.library.library_browsers.get_mut(&library_path)
            && let Some(d) = s.adding_table.as_mut()
        {
            d.error = Some("Table name cannot be empty.".into());
        }
        return Task::none();
    }
    if draft.saving {
        return Task::none();
    }
    let permit = app.permit_library_write(&library_path);
    if let Some(s) = app.library.library_browsers.get_mut(&library_path)
        && let Some(d) = s.adding_table.as_mut()
    {
        d.saving = permit.is_ok();
        d.error = permit.as_ref().err().cloned();
    }
    let Ok(permit) = permit else {
        return Task::none();
    };
    let name = trimmed.clone();
    write_task(
        &mut app.library,
        &library_path,
        permit,
        WriteKind::TableCreated { name: trimmed },
        move |adapter| {
            adapter
                .create_empty_table(&name, &format!("create empty table {name}"))
                .map(|()| None)
        },
    )
}

fn table_created(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    name: String,
    outcome: Result<Option<u64>, WriteFailure>,
) -> Task<Message> {
    if let Err(failure) = outcome {
        tracing::error!(
            target: "signex::library",
            path = %library_path.display(),
            error = %failure.reason,
            "create table failed; library left unchanged"
        );
        if let Some(s) = app.library.library_browsers.get_mut(&library_path)
            && let Some(d) = s.adding_table.as_mut()
        {
            d.saving = false;
            d.error = Some(failure.reason);
        }
        return Task::none();
    }
    let refresh = app.refresh_library_task(&library_path, RefreshFollowUp::Nothing);
    if let Some(s) = app.library.library_browsers.get_mut(&library_path) {
        s.adding_table = None;
        s.active_table = Some(name);
    }
    refresh
}
