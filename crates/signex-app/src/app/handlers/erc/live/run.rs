//! Live ERC in `update`: the wait after an edit, the background check, and
//! the merge of its findings into the per-sheet cache.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iced::{Subscription, Task};
use signex_erc::live::edit_scope;

use super::super::erc_job::ErcRunInputs;
use super::job::{self, LiveErcInputs, LiveErcOutcome};
use super::{EditedIn, LiveErcMsg};
use crate::app::{ErcMsg, Message, Signex};

impl Signex {
    /// After every update: a new sheet edit starts the wait, an open sheet
    /// gets a baseline the first time it is seen, a closed one loses its own.
    pub(crate) fn sync_live_erc(&mut self) {
        sync_live_erc(self)
    }

    /// The debounce timer: one tick `CoreSettings::live_erc_debounce` after
    /// the newest edit (#4202), none while nothing is owed. Each wait has its
    /// own identity, so a later edit restarts the timer.
    pub(crate) fn live_erc_subscription(&self) -> Subscription<Message> {
        live_erc_subscription(self)
    }

    pub(crate) fn dispatch_live_erc_message(&mut self, msg: LiveErcMsg) -> Task<Message> {
        dispatch_live_erc_message(self, msg)
    }

    /// Set the `live_erc` preference and save it; returns the write.
    pub(crate) fn set_live_erc(&mut self, enabled: bool) -> Task<Message> {
        set_live_erc(self, enabled)
    }

    /// The wait `token` ended: start a check unless a newer edit restarted
    /// the wait, live ERC is off, or a check or a Run ERC is in flight (then
    /// wait again).
    fn handle_live_erc_due(&mut self, token: u64) -> Task<Message> {
        handle_live_erc_due(self, token)
    }

    /// Capture a live check's inputs (memory only, no IO, no Messages line)
    /// and claim its token. The ERC panel does not show it as running.
    /// `None`, with the owed check dropped, when the project of its edit
    /// closed and no open sheet is owed one ([`Self::owed_live_erc_inputs`]).
    pub(super) fn begin_live_erc(&mut self) -> Option<(u64, LiveErcInputs)> {
        begin_live_erc(self)
    }

    /// What the check owed to the newest edit reads: the rules, waivers,
    /// pages and root of the project the edit was made in, not of the
    /// project in view (#4363). With no edit noted, the document in view's.
    /// When that project closed, or that loose sheet did, the document in
    /// view's if another open sheet still changed since the last check (an
    /// older edit), else `None`.
    fn owed_live_erc_inputs(&self) -> Option<ErcRunInputs> {
        owed_live_erc_inputs(self)
    }

    /// Run a live check to completion on the calling thread - tests only.
    #[cfg(test)]
    pub(crate) fn run_live_erc_blocking(&mut self) -> bool {
        let Some((generation, inputs)) = self.begin_live_erc() else {
            return false;
        };
        let outcome = Ok(job::run_live_erc_job(inputs));
        self.apply_live_erc_result(generation, &outcome)
    }

    /// Apply a finished live check, unless a newer check or a Run ERC started
    /// since: on each sheet, the findings on what the edit touched are
    /// replaced, the markers and the panel counts follow. Says nothing in
    /// Messages but a failed worker. Returns whether it applied.
    pub(crate) fn apply_live_erc_result(
        &mut self,
        generation: u64,
        result: &Result<LiveErcOutcome, String>,
    ) -> bool {
        apply_live_erc_result(self, generation, result)
    }
}

fn sync_live_erc(app: &mut Signex) {
    let epoch = app.document_state.sheet_edit_epoch;
    let live = &mut app.ui_state.live_erc;
    let edited = live.observe(epoch);
    if !live.is_active() {
        return;
    }
    if edited {
        let ds = &app.document_state;
        live.note_edited_in(EditedIn {
            project: ds.active_document_project().map(|p| p.id),
            sheet: ds.active_path.clone(),
        });
    }
    let engines = &app.document_state.engines;
    live.baselines.retain(|path, _| engines.contains_key(path));
    for (path, engine) in engines {
        // Seen first in the update that edited it: the edit is already
        // in the document, so the next check takes the whole sheet.
        live.baselines
            .entry(path.clone())
            .or_insert_with(|| (!edited).then(|| Arc::new(engine.document().clone())));
    }
}

fn live_erc_subscription(app: &Signex) -> Subscription<Message> {
    match app.ui_state.live_erc.pending() {
        Some(token) => live_erc_timer(token, app.document_state.settings.live_erc_debounce),
        None => Subscription::none(),
    }
}

/// The timer of the wait `token`: a tick every `debounce`, counted from the
/// newest edit, since a new token restarts it.
pub(super) fn live_erc_timer(token: u64, debounce: Duration) -> Subscription<Message> {
    iced::time::every(debounce)
        .with(token)
        .map(|(token, _)| Message::Erc(ErcMsg::Live(LiveErcMsg::DebounceElapsed(token))))
}

fn dispatch_live_erc_message(app: &mut Signex, msg: LiveErcMsg) -> Task<Message> {
    match msg {
        LiveErcMsg::DebounceElapsed(token) => app.handle_live_erc_due(token),
        LiveErcMsg::Finished { generation, result } => {
            app.apply_live_erc_result(generation, &result);
            Task::none()
        }
        LiveErcMsg::Toggled => {
            let enabled = !app.ui_state.live_erc.enabled;
            app.set_live_erc(enabled)
        }
    }
}

fn set_live_erc(app: &mut Signex, enabled: bool) -> Task<Message> {
    app.ui_state.live_erc.set_enabled(enabled);
    // Seed the baselines now, so the next edit is scoped against the
    // sheets as they are when the preference turned on.
    app.sync_live_erc();
    crate::fonts::background_pref_write(crate::fonts::LIVE_ERC_KEY, move || {
        crate::fonts::write_live_erc_pref(enabled)
    })
}

fn handle_live_erc_due(app: &mut Signex, token: u64) -> Task<Message> {
    let live = &mut app.ui_state.live_erc;
    if !live.take_elapsed(token) || !live.is_active() {
        return Task::none();
    }
    // One check at a time: after the one out, or the Run ERC, wait again.
    if app.document_state.erc.running || live.is_running() {
        live.rearm();
        return Task::none();
    }
    if app.document_state.engines.is_empty() {
        return Task::none();
    }
    let Some((generation, inputs)) = app.begin_live_erc() else {
        return Task::none();
    };
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || job::run_live_erc_job(inputs))
                .await
                .map_err(|e| format!("Live ERC worker failed: {e}"))
        },
        move |result| {
            Message::Erc(ErcMsg::Live(LiveErcMsg::Finished {
                generation,
                result: Arc::new(result),
            }))
        },
    )
}

fn begin_live_erc(app: &mut Signex) -> Option<(u64, LiveErcInputs)> {
    let Some(run) = app.owed_live_erc_inputs() else {
        app.ui_state.live_erc.drop_owed_edit();
        return None;
    };
    let live = &mut app.ui_state.live_erc;
    let generation = live.begin();
    let baselines = live.baselines.clone();
    Some((generation, LiveErcInputs { run, baselines }))
}

fn owed_live_erc_inputs(app: &Signex) -> Option<ErcRunInputs> {
    let Some(edit) = app.ui_state.live_erc.edited_in() else {
        return Some(app.erc_run_inputs(app.active_erc_rule_settings()));
    };
    let ds = &app.document_state;
    let project = edit.project.and_then(|id| ds.project_by_id(id));
    let closed = match edit.project {
        Some(_) => project.is_none(),
        None => (edit.sheet.as_ref()).is_some_and(|s| !ds.engines.contains_key(s)),
    };
    if closed {
        // An older edit of a sheet still open is owed a check of the sheets
        // left open; with none, nothing is owed.
        return open_sheet_changed(app).then(|| app.erc_run_inputs(app.active_erc_rule_settings()));
    }
    let (overrides, pin_matrix, _notes) = app.erc_rule_settings_quiet(project);
    Some(app.erc_run_inputs_of(project, edit.sheet.clone(), (overrides, pin_matrix)))
}

/// Whether an open sheet differs from what the last applied check read of
/// it; a sheet with no baseline is new to live ERC and counts as changed.
fn open_sheet_changed(app: &Signex) -> bool {
    let baselines = &app.ui_state.live_erc.baselines;
    (app.document_state.engines.iter()).any(|(path, engine)| match baselines.get(path) {
        Some(Some(before)) => !edit_scope(Some(&**before), engine.document()).is_empty(),
        _ => true,
    })
}

fn apply_live_erc_result(
    app: &mut Signex,
    generation: u64,
    result: &Result<LiveErcOutcome, String>,
) -> bool {
    if !app.ui_state.live_erc.finish(generation) {
        return false;
    }
    let outcome = match result {
        Ok(outcome) => outcome,
        Err(why) => {
            crate::diagnostics::log_warning(why);
            return false;
        }
    };
    let mut paths: BTreeSet<PathBuf> = outcome.by_path.keys().cloned().collect();
    paths.extend(app.document_state.erc.violations_by_path.keys().cloned());
    let mut changed = false;
    for path in paths {
        let scope = outcome.scope_of(&path);
        if scope.is_empty() {
            continue;
        }
        let cache = &app.document_state.erc.violations_by_path;
        let cached = cache.get(&path).map(Vec::as_slice).unwrap_or_default();
        let fresh = outcome
            .by_path
            .get(&path)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let merged = signex_erc::live::merge_live(cached, fresh, &scope);
        // A sheet nothing was ever found on gets no entry, so the panel
        // still reads "not run" until something is found.
        if merged.is_empty() && !cache.contains_key(&path) {
            continue;
        }
        app.document_state.file_erc_sheet(path, merged);
        changed = true;
    }
    app.document_state.add_erc_page_frames(&outcome.page_frames);
    let live = &mut app.ui_state.live_erc;
    for (path, sheet) in &outcome.read {
        live.baselines.insert(path.clone(), Some(sheet.clone()));
    }
    if changed {
        // The lists moved: no row stays selected under another finding.
        app.ui_state.erc_focus_global_index = None;
    }
    app.refresh_erc_views();
    app.refresh_panel_ctx();
    true
}
