//! Edit locks of the Component rows open from a library server (#3425): the
//! `update` side of `library/edit_locks`. Network IO is in its tasks; this
//! only moves their results into the model.

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_library::ComponentRow;

use crate::app::state::{RowHolder, refuse_held_row};
use crate::app::{Message, Signex};
use crate::library::access::{LibraryAsker, asker_of, library_parts};
use crate::library::edit_locks::open::{RowOpen, open_task};
use crate::library::edit_locks::{
    Block, Held, OpenLock, OpenedRow, RowLockMsg, TakerAccess, TickOutcome, marks, release, tick,
};
use crate::library::state::{ComponentPreviewState, EditorAddress};

impl Signex {
    pub(super) fn handle_row_lock(&mut self, msg: RowLockMsg) -> Task<Message> {
        handle_row_lock(self, msg)
    }

    /// After a refresh of the library at `path` landed: when it is one from a
    /// library server, list its live row locks (one request, on the pool) for
    /// the browser's lock icons (#3437). No task for a local library.
    pub(super) fn list_row_locks_after_refresh(&mut self, path: &std::path::Path) -> Task<Message> {
        list_row_locks_after_refresh(self, path)
    }

    /// Take the lock of the row at `address` and read it on the pool; its tab
    /// opens when that lands. No task while an open of it is running.
    pub(in crate::app::dispatch::library) fn open_locked_row(
        &mut self,
        address: EditorAddress,
    ) -> Task<Message> {
        open_locked_row(self, address)
    }

    /// The way to the lock `held`, as the subject that took it.
    pub(in crate::app::dispatch::library) fn as_taker(&self, held: Held) -> TakerAccess {
        as_taker(self, held)
    }

    /// The lock and the row of a library-server row came back: keep the
    /// lock, say who blocks it, and open the tab.
    fn row_opened(&mut self, opened: OpenedRow) -> Task<Message> {
        row_opened(self, opened)
    }

    fn row_lock_renewed(&mut self, address: &EditorAddress, outcome: &TickOutcome) {
        row_lock_renewed(self, address, outcome)
    }

    /// Open the tab of the row just read (the part of an open that follows
    /// the read, for a local library at once and for a library server once
    /// its lock is taken).
    pub(in crate::app::dispatch::library) fn finish_open_component_row(
        &mut self,
        address: EditorAddress,
        row: ComponentRow,
    ) -> Task<Message> {
        finish_open_component_row(self, address, row)
    }

    /// The locks whose editor tab is gone (closed, cancelled, its library
    /// closed) are given up. Run after every update, so each way of closing a
    /// row is covered without each one returning the release.
    pub(crate) fn sync_row_edit_locks(&mut self) -> Task<Message> {
        sync_row_edit_locks(self)
    }

    /// Quit: give every lock up before `next`, best-effort.
    pub(crate) fn release_row_locks_then(&mut self, next: Task<Message>) -> Task<Message> {
        release_row_locks_then(self, next)
    }

    /// Why the row at `address` may not be saved, if it may not.
    pub(super) fn refuse_row_while_blocked(&self, address: &EditorAddress) -> anyhow::Result<()> {
        refuse_row_while_blocked(self, address)
    }

    /// Whether the row opened read-only because another user holds it.
    pub(super) fn row_is_read_only_for_lock(&self, address: &EditorAddress) -> bool {
        row_is_read_only_for_lock(self, address)
    }

    /// The row's final save (Save & Close) starts: the server releases the
    /// lock with it. Only once the save really started.
    pub(super) fn note_final_save(&mut self, address: &EditorAddress) {
        note_final_save(self, address)
    }

    /// The save that ends the row's lock starts. A request that is refused is
    /// logged: renewing goes on, and closing the editor gives the lock up.
    pub(in crate::app::dispatch::library) fn begin_final_save(&mut self, address: &EditorAddress) {
        begin_final_save(self, address)
    }
}

fn handle_row_lock(app: &mut Signex, msg: RowLockMsg) -> Task<Message> {
    match msg {
        RowLockMsg::Opened(opened) => app.row_opened(*opened),
        RowLockMsg::Ticked => {
            let due = app.library.database.locks.due().into_iter();
            let due = due.map(|(address, held)| (address, app.as_taker(held)));
            tick::renew_task(due.collect())
        }
        RowLockMsg::Renewed { address, outcome } => {
            app.row_lock_renewed(&address, &outcome);
            Task::none()
        }
        RowLockMsg::Listed {
            path,
            generation,
            result,
        } => {
            if let Err(why) = app.library.database.locks.listed(&path, generation, result) {
                tracing::warn!(
                    target: "signex::library",
                    "could not list the row locks, no lock icons shown: {why}"
                );
            }
            Task::none()
        }
        RowLockMsg::Released { held, result } => {
            if let Err(why) = result {
                crate::diagnostics::log_warning(format!(
                    "Could not release the edit lock on {} ({why}); it ends when it expires.",
                    held.label()
                ));
                app.sync_diagnostics_panel_ctx();
            }
            let (library, _, asker) = library_parts(app);
            library.mounts.let_go(held.at(), &asker);
            Task::none()
        }
    }
}

fn as_taker(app: &Signex, held: Held) -> TakerAccess {
    let docs = &app.document_state;
    let taker = LibraryAsker::new(&docs.admission, &docs.projects, held.taken_by().clone());
    let library = held.at().locks(&taker);
    TakerAccess { held, library }
}

fn open_locked_row(app: &mut Signex, address: EditorAddress) -> Task<Message> {
    let open = app.library.library_at(&address.library_path);
    let Some(library_id) = open.map(|lib| lib.library_id) else {
        return Task::none();
    };
    let mounts = &app.library.mounts;
    let library = mounts.access(library_id, &asker_of(app));
    let (Some(library), Some(at)) = (library, mounts.open_at(library_id)) else {
        return Task::none();
    };
    if !app.library.database.locks.begin_open(&address) {
        return Task::none();
    }
    app.library.mounts.keep_open(&at);
    let held = Held::new(at, &address, app.command_subject());
    let turn = app.library.database.locks.next_turn(&held);
    let is_draft_held = app.row_has_unsaved_edits(&address);
    open_task(RowOpen {
        address,
        taker: app.as_taker(held),
        is_draft_held,
        library,
        turn,
    })
}

/// Give each lock up on the pool, once the jobs before it on its row are over.
fn release_all(app: &mut Signex, released: Vec<Held>) -> Task<Message> {
    let released = released.into_iter().map(|held| {
        let turn = app.library.database.locks.next_turn(&held);
        (app.as_taker(held), turn)
    });
    release::release_task(released.collect())
}

fn list_row_locks_after_refresh(app: &mut Signex, path: &std::path::Path) -> Task<Message> {
    let Some(library_id) = app.library.library_at(path).map(|lib| lib.library_id) else {
        return Task::none();
    };
    if !app.library.mounts.is_on_server(library_id) {
        return Task::none();
    }
    let Some(library) = (app.library.mounts).access(library_id, &asker_of(app)) else {
        return Task::none();
    };
    let generation = app.library.database.locks.begin_list(path);
    marks::list_task(library, path.to_path_buf(), generation)
}

fn row_opened(app: &mut Signex, opened: OpenedRow) -> Task<Message> {
    let OpenedRow {
        address,
        at,
        row,
        lock,
    } = opened;
    app.library.database.locks.end_open(&address);
    let task = keep_or_give_up(app, address, row, lock);
    let (library, _, asker) = library_parts(app);
    library.mounts.let_go(&at, &asker);
    task
}

/// Release the lock of a row no editor opened for.
fn give_up(app: &mut Signex, lock: OpenLock) -> Task<Message> {
    let OpenLock::Held(held) = lock else {
        return Task::none();
    };
    app.library.mounts.keep_open(held.at());
    release_all(app, vec![held])
}

fn keep_or_give_up(
    app: &mut Signex,
    address: EditorAddress,
    row: Result<Box<ComponentRow>, String>,
    lock: OpenLock,
) -> Task<Message> {
    let is_library_open = app.library.library_at(&address.library_path).is_some();
    let (title, row) = match row {
        Ok(_) if !(app.document_state).is_row_still_to_open(&address, is_library_open) => {
            return give_up(app, lock);
        }
        Ok(row) => (row.internal_pn.as_str().to_string(), Some(*row)),
        Err(why) => match unread_row_draft(app, &address, &why) {
            Some(title) => (title, None),
            None => {
                crate::diagnostics::log_warning(format!(
                    "Could not open a row of {}: {why}",
                    address.table
                ));
                app.sync_diagnostics_panel_ctx();
                return give_up(app, lock);
            }
        },
    };

    match lock {
        OpenLock::Held(held) => app.library.database.locks.hold(address.clone(), held),
        OpenLock::Refused { holder } => {
            crate::diagnostics::log_info(format!("{title} is being edited by {holder}"));
            app.library
                .database
                .locks
                .block(address.clone(), Block::Refused { holder });
            app.sync_diagnostics_panel_ctx();
        }
        OpenLock::Unavailable(why) => {
            crate::diagnostics::log_warning(format!(
                "Could not take the edit lock on {title} ({why}); it opens without it."
            ));
            app.sync_diagnostics_panel_ctx();
        }
    }
    match row {
        Some(row) => app.finish_open_component_row(address, row),
        None => show_row_tab(app, &address, title),
    }
}

fn row_lock_renewed(app: &mut Signex, address: &EditorAddress, outcome: &TickOutcome) {
    if let Some(holder) = app.library.database.locks.renewed(address, outcome) {
        let title = app.row_editor(address).map_or_else(
            || address.table.clone(),
            |s| s.draft.row.internal_pn.to_string(),
        );
        crate::diagnostics::log_warning(format!(
            "The edit lock on {title} was lost: {holder} is editing it now. \
                 Your edits are kept; Save is off."
        ));
        app.sync_diagnostics_panel_ctx();
    } else if let TickOutcome::Failed(why) = outcome {
        tracing::warn!(
            target: "signex::library",
            table = %address.table,
            "could not renew an edit lock, trying again: {why}"
        );
    }
}

fn finish_open_component_row(
    app: &mut Signex,
    address: EditorAddress,
    row: ComponentRow,
) -> Task<Message> {
    let title = row.internal_pn.as_str().to_string();
    // A dirty draft parked by a tab close wins over the stored row; a
    // clean parked editor is stale and is replaced.
    if !app.row_has_unsaved_edits(&address) {
        let preview = ComponentPreviewState::from_row(row);
        app.open_row_editor(address.clone(), preview);
        // An earlier run's recovery copy of this row (#2141): hold
        // autosave back and let `update` start the check.
        let tab = address.synthetic_tab_path();
        app.document_state.autosave.begin_check(&tab);
        app.document_state.recovery_check_due.push(tab);
    }
    show_row_tab(app, &address, title)
}

/// A new tab for the row at `address`, whose draft is held, in front.
pub(super) fn show_row_tab(
    app: &mut Signex,
    address: &EditorAddress,
    title: String,
) -> Task<Message> {
    app.park_active_schematic_session();
    app.document_state.attach_row_tab(address, title);
    app.refresh_panel_ctx();
    app.resolve_open_preview_tab(address)
}

/// The title of the tab that shows the unsaved draft held for the row at
/// `address`, whose stored row could not be read (`why`); Messages then says
/// so. `None` when there is nothing to show.
pub(super) fn unread_row_draft(
    app: &mut Signex,
    address: &EditorAddress,
    why: &str,
) -> Option<String> {
    let is_library_open = app.library.library_at(&address.library_path).is_some();
    let is_unsaved = app.row_has_unsaved_edits(address);
    let title = (app.document_state).unread_row_draft(address, is_library_open, is_unsaved)?;
    let line = Translatable::new(ids::LIBRARY_ROW_UNREAD_DRAFT_SHOWN)
        .arg("part", title.clone())
        .arg("why", why.to_owned());
    crate::diagnostics::log_warning(line.render_en_us());
    app.sync_diagnostics_panel_ctx();
    Some(title)
}

fn sync_row_edit_locks(app: &mut Signex) -> Task<Message> {
    let locks = &app.library.database.locks;
    if locks.is_empty() {
        return Task::none();
    }
    let gone: Vec<EditorAddress> = locks
        .addresses()
        .into_iter()
        .filter(|address| {
            let tab = address.synthetic_tab_path();
            let open = app.document_state.tabs.iter().any(|t| t.path == tab);
            !open || app.library.library_at(&address.library_path).is_none()
        })
        .collect();
    app.library.give_up_locks(&gone);
    let released = app.library.database.locks.take_leaving();
    if released.is_empty() {
        return Task::none();
    }
    release_all(app, released)
}

fn release_row_locks_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    let released = app.library.database.locks.take_all();
    let released = released.into_iter().map(|held| app.as_taker(held));
    release::release_all_then(released.collect(), next)
}

fn refuse_row_while_blocked(app: &Signex, address: &EditorAddress) -> anyhow::Result<()> {
    let blocked = app.library.database.locks.blocked(address);
    refuse_held_row(blocked.map(|block| match block {
        Block::Refused { holder } => RowHolder::SinceTheOpen(holder),
        Block::Lost { holder } => RowHolder::SinceAnEdit(holder),
    }))
}

fn row_is_read_only_for_lock(app: &Signex, address: &EditorAddress) -> bool {
    matches!(
        app.library.database.locks.blocked(address),
        Some(Block::Refused { .. })
    )
}

fn note_final_save(app: &mut Signex, address: &EditorAddress) {
    if app
        .row_editor(address)
        .is_some_and(|state| state.draft.saving_row.is_some())
    {
        app.begin_final_save(address);
    }
}

fn begin_final_save(app: &mut Signex, address: &EditorAddress) {
    let Some(held) = app.library.database.locks.held(address).cloned() else {
        return;
    };
    match app.as_taker(held).release_with_next_save() {
        Ok(()) => app.library.database.locks.begin_final_save(address),
        Err(why) => tracing::warn!(
            target: "signex::library",
            table = %address.table,
            "could not ask to release an edit lock with the save: {why}"
        ),
    }
}
