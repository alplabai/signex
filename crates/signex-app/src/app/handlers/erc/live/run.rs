//! Live ERC in `update`: the wait after an edit, the background check, and
//! the merge of its findings into the per-sheet cache.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use iced::{Subscription, Task};
use signex_erc::live::edit_scope;

use super::super::erc_job::ErcRunInputs;
use super::job::{self, LiveErcInputs, LiveErcOutcome};
use super::{EditedIn, LiveErcMsg};
use crate::app::sheet_in_view::project_of_sheet_in_view;
use crate::app::state::{DocumentState, ProjectId};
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

    /// What the owed live check reads, one check per project (#4370): for
    /// each project an edit was made in (#4363) and each project of an open
    /// sheet that changed since the last check, that project's rules,
    /// waivers, pages and root and its own open tabs; a loose sheet is a
    /// check of its own. Never the project in view's for another project's
    /// sheet. With no edit noted, the document in view's check and each
    /// open sheet's. Empty when nothing open is owed one (the edits'
    /// projects and sheets closed).
    fn owed_live_erc_inputs(&self) -> Vec<ErcRunInputs> {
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
    let ds = &app.document_state;
    let changed = live.changed_sheets(
        (ds.engines.iter()).map(|(path, engine)| (path.clone(), engine.revision())),
    );
    if edited {
        // Each changed sheet's own project, not the one in view (#4370): an
        // undocked window's edit is no longer in view by now.
        for sheet in &changed {
            live.note_edited_in(EditedIn {
                project: ds.document_project(sheet).map(|p| p.id),
                sheet: Some(sheet.clone()),
            });
        }
        if changed.is_empty() {
            // A project edit, no sheet changed: the document in view's.
            let at = EditedIn {
                project: project_of_sheet_in_view(app).map(|p| p.id),
                sheet: app.sheet_in_view().map(Path::to_path_buf),
            };
            app.ui_state.live_erc.note_edited_in(at);
        }
    }
    let live = &mut app.ui_state.live_erc;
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
    let runs = app.owed_live_erc_inputs();
    if runs.is_empty() {
        app.ui_state.live_erc.drop_owed_edit();
        return None;
    }
    // One snapshot of the open sheets for every run; the worker gives each
    // run its copy.
    let open = crate::app::project_sheets::open_sheets_snapshot(&app.document_state);
    let live = &mut app.ui_state.live_erc;
    let generation = live.begin();
    let baselines = live.baselines.clone();
    Some((
        generation,
        LiveErcInputs {
            open,
            runs,
            baselines,
        },
    ))
}

/// One check of a live check: a project (`None`: a loose sheet) and the
/// sheet its root falls back to.
#[derive(Debug, Clone, PartialEq)]
struct CheckOf {
    project: Option<ProjectId>,
    source: Option<PathBuf>,
}

/// The check that judges the open sheet at `path`: its own project's, or
/// its own as a loose sheet.
fn check_of_sheet(ds: &DocumentState, path: &Path) -> CheckOf {
    CheckOf {
        project: ds.document_project(path).map(|p| p.id),
        source: Some(path.to_path_buf()),
    }
}

/// Whether `a` and `b` are the same check: the same project, or the same
/// loose sheet.
fn same_check(a: &CheckOf, b: &CheckOf) -> bool {
    match (a.project, b.project) {
        (Some(a), Some(b)) => a == b,
        (None, None) => a.source == b.source,
        _ => false,
    }
}

fn owed_live_erc_inputs(app: &Signex) -> Vec<ErcRunInputs> {
    let ds = &app.document_state;
    let mut checks: Vec<CheckOf> = Vec::new();
    let mut add = |check: CheckOf| {
        if !checks.iter().any(|c| same_check(c, &check)) {
            checks.push(check);
        }
    };
    // The noted edits whose project, or loose sheet, is still open: a
    // project edit changed no sheet, so it is only noted.
    for edit in app.ui_state.live_erc.edited_in() {
        let open = match edit.project {
            Some(id) => ds.project_by_id(id).is_some(),
            None => (edit.sheet.as_ref()).is_some_and(|s| ds.engines.contains_key(s)),
        };
        if open {
            add(CheckOf {
                project: edit.project,
                source: edit.sheet.clone(),
            });
        }
    }
    // Every open sheet that changed since the last check, by its own
    // project (#4370), also when its edit's note went with a closed one.
    for path in changed_open_sheets(app) {
        add(check_of_sheet(ds, &path));
    }
    // No edit noted (a check asked for with nothing owed, or an edit that
    // touched no connectivity while live ERC was off): the document in
    // view and every open sheet, each by its own project, as before #4370.
    if app.ui_state.live_erc.edited_in().is_empty() {
        add(CheckOf {
            project: project_of_sheet_in_view(app).map(|p| p.id),
            source: app.sheet_in_view().map(Path::to_path_buf),
        });
        let mut open: Vec<&PathBuf> = ds.engines.keys().collect();
        open.sort();
        for path in open {
            add(check_of_sheet(ds, path));
        }
    }
    (checks.iter())
        .map(|check| check_inputs(app, check))
        .collect()
}

/// What `check` reads: its project's rules, waivers, pages and root, and
/// only the open tabs it judges, so another project's sheet is not filed
/// by these rules. Its `open` is left empty: the job fills it from the
/// live check's one snapshot ([`LiveErcInputs::open`]).
fn check_inputs(app: &Signex, check: &CheckOf) -> ErcRunInputs {
    let ds = &app.document_state;
    let project = check.project.and_then(|id| ds.project_by_id(id));
    let (overrides, pin_matrix, _notes) = app.erc_rule_settings_quiet(project);
    let source = check.source.clone();
    let rules = (overrides, pin_matrix);
    let mut run = app.erc_run_inputs_of(project, source, rules, Default::default());
    run.tab_paths
        .retain(|path| same_check(&check_of_sheet(ds, path), check));
    run
}

/// The open sheets that differ from what the last applied check read of
/// them; a sheet with no baseline is new to live ERC and counts as changed.
fn changed_open_sheets(app: &Signex) -> Vec<PathBuf> {
    let baselines = &app.ui_state.live_erc.baselines;
    let mut changed: Vec<PathBuf> = (app.document_state.engines.iter())
        .filter(|(path, engine)| match baselines.get(*path) {
            Some(Some(before)) => !edit_scope(Some(&**before), engine.document()).is_empty(),
            _ => true,
        })
        .map(|(path, _)| path.clone())
        .collect();
    // A fixed order, so the checks run and merge the same way every time.
    changed.sort();
    changed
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
