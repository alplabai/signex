//! Debounced, off-thread persistence of the dock layout (#692).
//!
//! The decisions (changed? still current? flush?) live in
//! `crate::dock::DockLayoutSync`; this file only turns them into `Task`s
//! and reports failures to the Messages panel.

use iced::Task;

use crate::dock::{DOCK_LAYOUT_SAVE_DEBOUNCE, DockLayoutMsg, DockLayoutSnapshot, DockLayoutWrite};

use crate::app::{Message, Signex};

impl Signex {
    /// Call after any change to `document_view.dock`. Starts the
    /// debounce timer when the persisted layout really changed; hover and
    /// other transient messages leave it unchanged and cost nothing.
    pub(crate) fn persist_dock_layout_soon(&mut self) -> Task<Message> {
        persist_dock_layout_soon(self)
    }

    pub(crate) fn dispatch_dock_layout_message(&mut self, msg: DockLayoutMsg) -> Task<Message> {
        dispatch_dock_layout_message(self, msg)
    }

    /// Write any pending layout now and wait for a write that is already
    /// running, then run `next` (the quit path).
    pub(crate) fn flush_dock_layout_then(&mut self, next: Task<Message>) -> Task<Message> {
        flush_dock_layout_then(self, next)
    }
}

fn persist_dock_layout_soon(app: &mut Signex) -> Task<Message> {
    let current = DockLayoutSnapshot::capture(&app.document_view.dock);
    let Some(generation) = app.document_view.dock_layout_sync.observe(current) else {
        return Task::none();
    };
    // The timer starts at the first poll, inside the runtime, as
    // `update` runs outside its context; with none (a hand-polled test,
    // #3992) it waits on a thread.
    Task::perform(
        crate::io_ports::sleep(DOCK_LAYOUT_SAVE_DEBOUNCE),
        move |()| Message::DockLayout(DockLayoutMsg::SaveDebounceElapsed(generation)),
    )
}

fn dispatch_dock_layout_message(app: &mut Signex, msg: DockLayoutMsg) -> Task<Message> {
    match msg {
        DockLayoutMsg::SaveDebounceElapsed(generation) => {
            match app
                .document_view
                .dock_layout_sync
                .take_if_current(generation)
            {
                Some(write) => write_dock_layout_task(write),
                None => Task::none(),
            }
        }
        DockLayoutMsg::Saved(Ok(())) => Task::none(),
        DockLayoutMsg::Workspace(msg) => app.dispatch_workspace_layout_message(msg),
        msg @ (DockLayoutMsg::Saved(Err(_)) | DockLayoutMsg::SaveFailedLogged) => {
            app.document_view.dock_layout_sync.write_failed();
            if let DockLayoutMsg::Saved(Err(reason)) = msg {
                crate::diagnostics::log_error(
                    "Dock layout was not saved, it will be lost at the next launch",
                    &anyhow::anyhow!(reason),
                );
            }
            app.sync_diagnostics_panel_ctx();
            Task::none()
        }
    }
}

fn flush_dock_layout_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    let sync = &mut app.document_view.dock_layout_sync;
    let barrier = sync.barrier();
    let pending = sync.flush().map(write_dock_layout_task);
    let drained = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || barrier.wait())
                .await
                .map_err(|join_error| format!("waiting for the dock write failed: {join_error}"))
        },
        |result| Message::DockLayout(DockLayoutMsg::Saved(result)),
    );
    let flushed = match pending {
        Some(write) => write.chain(drained),
        None => drained,
    };
    super::search_prefs_persist::log_failure_at_quit(flushed).chain(next)
}

fn write_dock_layout_task(write: DockLayoutWrite) -> Task<Message> {
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || write.run())
                .await
                .map_err(|join_error| format!("the write task failed: {join_error}"))
                .and_then(|result| result)
        },
        |result| Message::DockLayout(DockLayoutMsg::Saved(result)),
    )
}
