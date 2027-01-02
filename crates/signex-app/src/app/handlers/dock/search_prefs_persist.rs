//! Debounced, off-thread persistence of the search boxes (#859).
//!
//! The decisions live in `crate::persist::SearchPrefsSync`; this file only
//! turns them into `Task`s and reports failures to the Messages panel,
//! mirroring `layout_persist.rs` for the dock layout.

use iced::Task;

use crate::app::{Message, Signex};
use crate::dock::DockLayoutMsg;
use crate::persist::{SEARCH_PREFS_SAVE_DEBOUNCE, SearchPrefsMsg, SearchPrefsWrite};

/// A quit-path write may be the last thing the process does, and `update`
/// may never see its `Saved` message once the app exits, so a failure is
/// logged here as the message streams by (#1932). `update` then gets
/// `SaveFailedLogged`: the retry bookkeeping without a second log line.
pub(super) fn log_failure_at_quit(task: Task<Message>) -> Task<Message> {
    task.map(|message| match message {
        Message::DockLayout(DockLayoutMsg::Saved(Err(reason))) => {
            crate::diagnostics::log_error(
                "Dock layout was not saved, it will be lost at the next launch",
                &anyhow::anyhow!(reason),
            );
            Message::DockLayout(DockLayoutMsg::SaveFailedLogged)
        }
        Message::SearchPrefs(SearchPrefsMsg::Saved(Err(reason))) => {
            crate::diagnostics::log_error(
                "Search box contents were not saved",
                &anyhow::anyhow!(reason),
            );
            Message::SearchPrefs(SearchPrefsMsg::SaveFailedLogged)
        }
        other => other,
    })
}

impl Signex {
    /// A Library Browser search box changed: record it and arm the debounce.
    pub(crate) fn persist_library_search_soon(
        &mut self,
        library: &std::path::Path,
        query: &str,
    ) -> Task<Message> {
        persist_library_search_soon(self, library, query)
    }

    pub(crate) fn dispatch_search_prefs_message(&mut self, msg: SearchPrefsMsg) -> Task<Message> {
        dispatch_search_prefs_message(self, msg)
    }

    /// End a headless session (#1932) the way the quit path ends the GUI:
    /// the same pre-quit steps, then the running exports end, every pending
    /// and in-flight write is flushed and the app exits. While a rename or
    /// delete runs the session does not end (reported; call again once it finished). Unsaved
    /// documents and library rows are not saved, as there is nobody to ask;
    /// each is reported, and so is each typed timing source its sheet
    /// refused (`unwritten_timing_draft_lines`, #3579).
    pub fn end_headless_session(&mut self) -> Task<Message> {
        end_headless_session(self)
    }

    /// Quit path: flush every debounced preference write (dock layout, then
    /// search boxes, then in-flight document saves, then in-flight autosave
    /// writes), wait for the ones in flight, then run `next`.
    pub(crate) fn flush_quit_writes_then(&mut self, next: Task<Message>) -> Task<Message> {
        flush_quit_writes_then(self, next)
    }

    /// Write any pending search prefs now and wait for a write that is
    /// already running, then run `next` (the quit path).
    fn flush_search_prefs_then(&mut self, next: Task<Message>) -> Task<Message> {
        flush_search_prefs_then(self, next)
    }
}

fn persist_library_search_soon(
    app: &mut Signex,
    library: &std::path::Path,
    query: &str,
) -> Task<Message> {
    let armed = app
        .document_view
        .search_prefs
        .set_library_search(library, query);
    search_prefs_timer(armed)
}

fn dispatch_search_prefs_message(app: &mut Signex, msg: SearchPrefsMsg) -> Task<Message> {
    match msg {
        SearchPrefsMsg::SaveDebounceElapsed(generation) => {
            match app.document_view.search_prefs.take_if_current(generation) {
                Some(write) => write_search_prefs_task(write),
                None => Task::none(),
            }
        }
        SearchPrefsMsg::Saved(Ok(())) => Task::none(),
        msg @ (SearchPrefsMsg::Saved(Err(_)) | SearchPrefsMsg::SaveFailedLogged) => {
            app.document_view.search_prefs.write_failed();
            if let SearchPrefsMsg::Saved(Err(reason)) = msg {
                crate::diagnostics::log_error(
                    "Search box contents were not saved; retrying on the next edit or at quit",
                    &anyhow::anyhow!(reason),
                );
            }
            app.sync_diagnostics_panel_ctx();
            Task::none()
        }
    }
}

fn end_headless_session(app: &mut Signex) -> Task<Message> {
    // The end says each unwritten draft once, below (#3579).
    app.hush_timing_refusals();
    if !app.prepare_quit() {
        return Task::none();
    }
    app.say_unwritten_timing_drafts();
    for row in app.library.dirty_editors(&app.document_state.row_drafts) {
        crate::diagnostics::log_warning(format!(
            "Headless session ended with unsaved changes in library row {} of {} in {}",
            row.row_id,
            row.table,
            row.library_path.display()
        ));
    }
    let mut unsaved: Vec<_> = app
        .document_state
        .dirty_document_paths()
        .into_iter()
        .collect();
    unsaved.sort();
    for path in unsaved {
        crate::diagnostics::log_warning(format!(
            "Headless session ended with unsaved changes in {}",
            path.display()
        ));
    }
    app.exit_once_exports_ended()
}

fn flush_quit_writes_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    // A quit with the window open said it before its last wait.
    if !app.ui_state.quit_end.is_final() {
        app.warn_owed_cascades_at_quit();
    }
    // A library converter must not outlive the app.
    app.stop_library_import_at_quit();
    // The agent socket, token and registry entries go just before `next`.
    let next = app.agent_cleanup_then(next);
    // Agent journal lines queued or being written are on disk before the
    // process goes (#2253).
    let next = app.wait_for_journal_then(next);
    // A pricing walk must not write into a library after quit, and an
    // in-flight save + commit is waited for.
    let next = app.wait_for_pricing_then(next);
    // Edit locks of rows open from a library server are given up once the
    // writes below are done (best-effort; an unreleased lock expires).
    let next = app.release_row_locks_then(next);
    // As must a library edit a worker is still writing (#893).
    let next = app.wait_for_library_writes_then(next);
    // The Import Library dialog's staged preview or dry-run folder
    // (#3171), once the import's worker below has finished with it.
    let next = app.discard_import_preview_then(next);
    // A stopped import's worker, an update's restore included (#3123).
    let next = app.wait_for_library_import_then(next);
    // Every `background_pref_write` started so far (Save Preferences,
    // recent projects, filter presets, toggles) must land before exit
    // (#1351).
    let next = wait_for_pref_writes_then(next);
    // The keyboard shortcuts write a Preferences Save started, which
    // runs in a task of its own (#3340).
    let next = app.wait_for_keymap_write_then(next);
    // Profile edits still queued (the machine's rules, a profile edited in
    // Preferences) are written before the process goes.
    let next = app.wait_for_profile_writes_then(next);
    flush_document_writes_then(app, next)
}

/// The writes a quit waits for while the main window is still open (#4567):
/// those of the documents, the preferences and the libraries. The app may
/// stay open after them. The shortcuts and rule profile writes have waits of
/// their own before this one, which ask about a write that failed.
pub(super) fn wait_for_quit_writes_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    let next = app.wait_for_library_writes_then(next);
    let next = wait_for_pref_writes_then(next);
    flush_document_writes_then(app, next)
}

/// The writes of the open documents and what goes with them, in this order:
/// the dock layout, the document saves, their recovery copies, the search
/// boxes and the board views. Nothing here is given up or let go, so the app
/// may stay open afterwards.
fn flush_document_writes_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    // The board views changed in the last quiet period (#2480).
    let next = app.flush_pcb_layer_views_then(next);
    let search = app.flush_search_prefs_then(next);
    // After the document saves: a save supersedes its recovery copy, and
    // the removal that follows must finish before the process exits.
    let autosave = app.wait_for_autosave_then(search);
    let documents = app.wait_for_document_saves_then(autosave);
    app.flush_dock_layout_then(documents)
}

fn flush_search_prefs_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    let prefs = &mut app.document_view.search_prefs;
    let barrier = prefs.barrier();
    let pending = prefs.flush().map(write_search_prefs_task);
    let drained = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || barrier.wait())
                .await
                .map_err(|join_error| {
                    format!("waiting for the search prefs write failed: {join_error}")
                })
        },
        |result| Message::SearchPrefs(SearchPrefsMsg::Saved(result)),
    );
    let flushed = match pending {
        Some(write) => write.chain(drained),
        None => drained,
    };
    log_failure_at_quit(flushed).chain(next)
}

/// Wait (bounded) for every in-flight ordered preference write, then `next`.
fn wait_for_pref_writes_then(next: Task<Message>) -> Task<Message> {
    #[cfg(test)]
    let probe = crate::fonts::take_wait_probe();
    #[cfg(test)]
    let limit = pref_write_quit_limit(probe.is_some());
    #[cfg(not(test))]
    let limit = pref_write_quit_limit(false);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                #[cfg(test)]
                if let Some(probe) = &probe {
                    probe.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                if !crate::fonts::wait_for_pref_writes(limit) {
                    crate::diagnostics::log_error(
                        "Preferences were not fully saved before exit",
                        &anyhow::anyhow!(
                            "a preference write was still running after {} s",
                            limit.as_secs()
                        ),
                    );
                }
            })
            .await
            .ok();
        },
        |()| Message::noop(),
    )
    .chain(next)
}

/// How long quit waits for preference writes before giving up.
const PREF_WRITE_QUIT_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

/// The bound a test watching the wait gets instead. One Save is about two
/// dozen fsynced rewrites of `prefs.json`, near 10 s on a Windows CI runner,
/// so the product bound would end the wait before the writes land (#2323).
const WATCHED_PREF_WRITE_QUIT_LIMIT: std::time::Duration = std::time::Duration::from_secs(120);

/// The quit bound: the product one, or a test's when a wait probe watches it.
fn pref_write_quit_limit(is_watched: bool) -> std::time::Duration {
    if cfg!(test) && is_watched {
        return WATCHED_PREF_WRITE_QUIT_LIMIT;
    }
    PREF_WRITE_QUIT_LIMIT
}

fn search_prefs_timer(armed: Option<u64>) -> Task<Message> {
    let Some(generation) = armed else {
        return Task::none();
    };
    Task::perform(
        crate::io_ports::sleep(SEARCH_PREFS_SAVE_DEBOUNCE),
        move |()| Message::SearchPrefs(SearchPrefsMsg::SaveDebounceElapsed(generation)),
    )
}

fn write_search_prefs_task(write: SearchPrefsWrite) -> Task<Message> {
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || write.run())
                .await
                .map_err(|join_error| format!("the write task failed: {join_error}"))
                .and_then(|result| result)
        },
        |result| Message::SearchPrefs(SearchPrefsMsg::Saved(result)),
    )
}

#[cfg(test)]
mod quit_limit_tests {
    use super::*;

    /// #2323: a watched quit test waits past a slow runner's Save, while the
    /// product keeps its short bound.
    #[test]
    fn only_a_watched_quit_wait_gets_the_long_bound() {
        assert_eq!(pref_write_quit_limit(false), PREF_WRITE_QUIT_LIMIT);
        assert_eq!(pref_write_quit_limit(true), WATCHED_PREF_WRITE_QUIT_LIMIT);
        assert!(pref_write_quit_limit(true) > pref_write_quit_limit(false) * 10);
    }
}
