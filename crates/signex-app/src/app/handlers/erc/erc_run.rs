//! ERC run + diagnostics handlers. Split from `handlers/erc.rs`.

use iced::Task;

use super::super::super::*;
use crate::app::handlers::canvas::sheet_start_refusal;
use crate::app::sheet_in_view::project_of_sheet_in_view;

type RuleOverrides = std::collections::HashMap<signex_erc::RuleKind, signex_erc::Severity>;
type PinMatrixOverrides = std::collections::HashMap<(u8, u8), signex_erc::Severity>;

/// Said when a Run ERC result is dropped because its project closed or
/// another project came into view while it ran. A failed run's line goes on
/// with the run's own error.
pub(super) const ERC_RUN_DROPPED_NOTE: &str =
    "ERC results were dropped: the project changed while ERC ran; run ERC again.";

/// Said for a project rule entry this build does not know.
pub(super) fn unrecognised_rule_note(entry: impl std::fmt::Display) -> String {
    format!("Project ERC rules: ignoring unrecognised entry ({entry})")
}

impl Signex {
    /// The rule settings an ERC run of `project` uses (#1085): its stored
    /// rule set when it has one, never the machine's preferences, so the same
    /// project gives the same result everywhere. A project without a stored
    /// set falls back to this machine's preferences (the pre-#1085 behaviour)
    /// and says so once per project open in the Messages panel.
    fn erc_rule_settings(
        &mut self,
        project: Option<ProjectId>,
    ) -> (RuleOverrides, PinMatrixOverrides) {
        erc_rule_settings(self, project)
    }

    /// What [`Self::erc_rule_settings`] says in the Messages panel about the
    /// rule set it uses.
    fn say_erc_rule_settings(&mut self, project: Option<ProjectId>) {
        say_erc_rule_settings(self, project)
    }

    /// Record that `id` has been told about the preferences fallback; true
    /// only the first time, so the note appears once per project open.
    pub(super) fn note_erc_fallback(&mut self, id: ProjectId) -> bool {
        note_erc_fallback(self, id)
    }

    /// Run ERC pressed in the dialog: close it and bring the ERC panel to
    /// the front, so the run and then its results are in view (mockup row
    /// 84). Nothing when the run came from elsewhere with the dialog shut.
    pub(crate) fn close_erc_dialog_for_run(&mut self) -> Task<Message> {
        close_erc_dialog_for_run(self)
    }

    /// Start an ERC run. The disk reads and the rule pass run in
    /// `spawn_blocking`; [`Self::handle_erc_run_finished`] applies the result
    /// if no newer run superseded it (#111).
    pub(crate) fn handle_run_erc(&mut self) -> Task<Message> {
        handle_run_erc(self)
    }

    /// Run ERC to completion on the calling thread - tests only.
    #[cfg(test)]
    pub(crate) fn run_erc_blocking(&mut self) {
        let (generation, inputs) = self.begin_erc_run();
        let outcome = Ok(super::erc_job::run_erc_job(inputs));
        self.apply_erc_run_result(generation, &outcome);
    }

    /// The open tab sheets Run ERC would read now - tests only (#2448).
    #[cfg(test)]
    pub(crate) fn erc_run_sheets(
        &self,
    ) -> std::collections::HashMap<std::path::PathBuf, signex_types::schematic::SchematicSheet>
    {
        let project = project_of_sheet_in_view(self);
        let sheet = self.sheet_in_view().map(std::path::Path::to_path_buf);
        let open = crate::app::project_sheets::open_sheets_snapshot(&self.document_state);
        let rules = rule_settings_of(self, project);
        let inputs = self.erc_run_inputs_of(project, sheet, rules, open);
        super::erc_job::open_tab_sheets(&inputs)
    }

    /// Capture the run's inputs from live state (memory only, no IO), claim a
    /// new generation and flag the run as in flight.
    pub(super) fn begin_erc_run(&mut self) -> (u64, super::erc_job::ErcRunInputs) {
        begin_erc_run(self)
    }

    /// What an ERC run of `project` (`None`: a loose sheet) reads, from live
    /// state (memory only, no IO), rooted from `source`, with the rule
    /// settings `rules`; Run ERC and a live check share it, the check owed to
    /// an edit of a project no longer in view too (#4363). Every sheet comes
    /// from its engine, never from a canvas render snapshot (#2448). `open`
    /// is the snapshot of the open sheets it reads: a live check takes one
    /// for all its per-project runs (#4370).
    pub(super) fn erc_run_inputs_of(
        &self,
        project: Option<&crate::app::state::LoadedProject>,
        source: Option<std::path::PathBuf>,
        rules: (RuleOverrides, PinMatrixOverrides),
        open: crate::app::project_sheets::OpenSheets,
    ) -> super::erc_job::ErcRunInputs {
        erc_run_inputs_of(self, project, source, rules, open)
    }

    /// A finished ERC run: apply it, then surface the ERC panel.
    pub(crate) fn handle_erc_run_finished(
        &mut self,
        generation: u64,
        result: &Result<crate::app::core::checks::erc::ErcRunOutcome, String>,
    ) -> Task<Message> {
        handle_erc_run_finished(self, generation, result)
    }

    /// Apply a finished run's result - unless a newer run has started since.
    /// Returns whether violations were applied.
    pub(super) fn apply_erc_run_result(
        &mut self,
        generation: u64,
        result: &Result<crate::app::core::checks::erc::ErcRunOutcome, String>,
    ) -> bool {
        apply_erc_run_result(self, generation, result)
    }

    /// Rebuild the active canvas's ERC markers from the findings the core
    /// holds for `active_path` ([`Self::erc_findings_shown_on`]). None when
    /// the sheet has never had ERC run.
    pub(crate) fn refresh_active_erc_from_cache(
        &mut self,
        active_path: Option<&std::path::PathBuf>,
    ) {
        refresh_active_erc_from_cache(self, active_path)
    }

    /// Before the project `project` closes: drop the findings of the sheets
    /// `gone` that close with it (a Run ERC still out will not file them
    /// either), a live check still out, which read them, and, when the
    /// kept results are of this project, their rule set, waiver facts and
    /// checked counts. A Run ERC of this project still out is refused when
    /// it lands ([`crate::app::state::DocumentState::erc_run_lands_here`]).
    pub(crate) fn forget_erc_of_closing_project(
        &mut self,
        project: ProjectId,
        gone: &[std::path::PathBuf],
    ) {
        forget_erc_of_closing_project(self, project, gone)
    }

    /// The Y an ERC finding's location shows: from the page origin of the
    /// sheet it is in, when the point is that sheet's own (#2034). An open
    /// sheet reads its live settings; a closed one the frame its run read.
    fn erc_shown_y(&self, path: &std::path::Path, v: &signex_erc::Violation) -> f64 {
        erc_shown_y(self, path, v)
    }

    pub(crate) fn build_erc_diagnostic_entries(&self) -> Vec<crate::panels::ErcDiagnosticEntry> {
        build_erc_diagnostic_entries(self)
    }

    /// Quick Fix dispatch from the Messages-panel chip.
    /// `UnusedPin` places a `NoConnect` at the violation's world
    /// coords and re-runs ERC so the row disappears immediately;
    /// every other rule falls back to the row-click "zoom + select"
    /// path, which is exactly the affordance the user wants 90% of
    /// the time even without a mutating fix.
    pub(crate) fn handle_erc_quick_fix(&mut self, index: usize) -> Task<Message> {
        handle_erc_quick_fix(self, index)
    }

    /// The row whose finding sits at `index` in the cache; `None` when an edit
    /// has hidden it.
    fn entry_by_global_index(
        entries: &[crate::panels::ErcDiagnosticEntry],
        index: usize,
    ) -> Option<crate::panels::ErcDiagnosticEntry> {
        entry_by_global_index(entries, index)
    }

    pub(crate) fn handle_focus_erc_diagnostic_index(&mut self, index: usize) -> Task<Message> {
        handle_focus_erc_diagnostic_index(self, index)
    }

    /// Open `path` if needed and make it the active sheet. Returns `true`
    /// when it is open and active afterwards; every `false` has already
    /// logged its reason to the Messages panel.
    pub(crate) fn ensure_sheet_open_and_active(&mut self, path: &std::path::Path) -> bool {
        ensure_sheet_open_and_active(self, path)
    }

    /// Move the viewport to center on a world-space point and optionally
    /// replace the current selection. Used by the ERC panel's
    /// click-to-zoom and by future Find/Replace result navigation.
    pub(crate) fn handle_focus_at(
        &mut self,
        world_x: f64,
        world_y: f64,
        select: Option<signex_types::schematic::SelectedItem>,
    ) -> Task<Message> {
        handle_focus_at(self, world_x, world_y, select)
    }

    /// Select `select` (when given) and stage a fit around `(world_x,
    /// world_y)`, for callers that return no task.
    pub(crate) fn focus_world_point(
        &mut self,
        world_x: f64,
        world_y: f64,
        select: Option<signex_types::schematic::SelectedItem>,
    ) {
        focus_world_point(self, world_x, world_y, select)
    }

    pub(crate) fn handle_toggle_auto_focus(&mut self) -> Task<Message> {
        handle_toggle_auto_focus(self)
    }
}

fn erc_rule_settings(
    app: &mut Signex,
    project: Option<ProjectId>,
) -> (RuleOverrides, PinMatrixOverrides) {
    app.say_erc_rule_settings(project);
    rule_settings_of(
        app,
        project.and_then(|id| app.document_state.project_by_id(id)),
    )
}

/// The rule settings of `project`, without the notes about them.
fn rule_settings_of(
    app: &Signex,
    project: Option<&crate::app::state::LoadedProject>,
) -> (RuleOverrides, PinMatrixOverrides) {
    let (overrides, pin_matrix, _notes) = app.erc_rule_settings_quiet(project);
    (overrides, pin_matrix)
}

fn say_erc_rule_settings(app: &mut Signex, project: Option<ProjectId>) {
    let project = project.and_then(|id| app.document_state.project_by_id(id));
    let Some(rules) = project.and_then(|p| p.data.rules.as_ref()) else {
        let unreadable = project.is_some_and(|p| p.data.has_unreadable_rules());
        if let Some(id) = project.map(|p| p.id)
            && app.note_erc_fallback(id)
        {
            if unreadable {
                // Kept for re-save, never applied (#1180); the note names
                // the rules that run instead, as `check_erc` says (#3625).
                crate::diagnostics::log_warning(app.unreadable_rules_note());
            } else {
                crate::diagnostics::log_info(
                    "This project has no saved rule set; using this machine's ERC rules (the User Default profile).",
                );
            }
        }
        return;
    };
    let resolved = signex_erc::project_rules::resolve(&rules.erc);
    for entry in &resolved.unrecognised {
        crate::diagnostics::log_warning(unrecognised_rule_note(entry));
    }
    if !resolved.missing.is_empty() {
        let names: Vec<_> = resolved.missing.iter().map(|r| r.key()).collect();
        crate::diagnostics::log_info(format!(
            "Project ERC rules do not list {}; using the built-in default for them.",
            names.join(", ")
        ));
    }
}

fn note_erc_fallback(app: &mut Signex, id: ProjectId) -> bool {
    app.document_state.erc_fallback_noted.insert(id)
}

fn close_erc_dialog_for_run(app: &mut Signex) -> Task<Message> {
    if !app.ui_state.erc_dialog_open {
        return Task::none();
    }
    let closed = app.handle_close_erc_dialog();
    let shown = app.show_panel(crate::panels::PanelKind::Erc);
    Task::batch([closed, shown])
}

fn handle_run_erc(app: &mut Signex) -> Task<Message> {
    let (generation, inputs) = app.begin_erc_run();
    let drift = app.check_profile_drift_task();
    let run = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || super::erc_job::run_erc_job(inputs))
                .await
                .map_err(|e| format!("ERC worker failed: {e}"))
        },
        move |result| {
            Message::Erc(ErcMsg::RunFinished {
                generation,
                result: std::sync::Arc::new(result),
            })
        },
    );
    Task::batch([run, drift])
}

fn begin_erc_run(app: &mut Signex) -> (u64, super::erc_job::ErcRunInputs) {
    // Read once: the run is of this project and this sheet throughout.
    let project = project_of_sheet_in_view(app).map(|p| p.id);
    let sheet = app.sheet_in_view().map(std::path::Path::to_path_buf);
    let rules = app.erc_rule_settings(project);
    let owner = project.and_then(|id| app.document_state.project_by_id(id));
    let open = crate::app::project_sheets::open_sheets_snapshot(&app.document_state);
    let inputs = app.erc_run_inputs_of(owner, sheet, rules, open);

    // This run reads the sheets as they are now; an edit from here on
    // leaves its results stale. The cached results keep their own epoch
    // until this run's are applied.
    let main_view = main_window_project(app, project);
    let generation = app.document_state.begin_erc_run(project, main_view);
    // This run replaces every finding: a live check still out is dropped.
    app.ui_state.live_erc.supersede();
    app.refresh_panel_ctx();
    (generation, inputs)
}

/// The project the main window shows: `in_view`, except while an undocked
/// window acts, whose own sheet is the one in view then.
fn main_window_project(app: &Signex, in_view: Option<ProjectId>) -> Option<ProjectId> {
    if app.interaction_state.acting_window.is_some() {
        return app.interaction_state.main_window_project;
    }
    in_view
}

fn erc_run_inputs_of(
    app: &Signex,
    project: Option<&crate::app::state::LoadedProject>,
    source: Option<std::path::PathBuf>,
    (overrides, pin_matrix_overrides): (RuleOverrides, PinMatrixOverrides),
    open: crate::app::project_sheets::OpenSheets,
) -> super::erc_job::ErcRunInputs {
    let rule_set = app.rule_set_identity_of(project);
    let ds = &app.document_state;
    // `replace_engine_at`'s Err arm and an install failing after
    // `register_schematic_tab` leave a tab without an engine; this relies
    // on engine construction being infallible (`load_seam_tests.rs`).
    debug_assert!(
        (ds.tabs.iter())
            .filter(|t| matches!(t.kind, crate::app::TabKind::Schematic))
            .all(|t| ds.engines.contains_key(&t.path)),
        "every schematic tab has an engine, so ERC reads every open sheet"
    );
    let tab_paths = ds
        .tabs
        .iter()
        .filter(|t| ds.engines.contains_key(&t.path))
        .map(|t| t.path.clone())
        .collect();
    // The project's root sheet, else `source` (`resolve_netlist_root`).
    let root = source.map(|source| {
        project
            .and_then(crate::app::project_sheets::project_root_sheet_path)
            .unwrap_or(source)
    });
    let stored = project.and_then(|p| p.data.rules.as_ref());
    super::erc_job::ErcRunInputs {
        open,
        tab_paths,
        pages: crate::app::project_sheets::project_pages(project),
        root,
        project_dir: project.map(|p| p.dir().to_path_buf()),
        overrides,
        rule_set,
        config: signex_erc::project_rules::config_for(
            project.map(|p| &p.data),
            &pin_matrix_overrides,
        ),
        net_waivers: (stored.map(|r| r.erc_net_waivers.clone())).unwrap_or_default(),
        violation_waivers: (stored.map(|r| r.erc_waivers.clone())).unwrap_or_default(),
        channel_naming: project
            .map(|p| crate::app::saved_channel_naming::SavedChannelNaming::of(&p.data))
            .unwrap_or_default(),
        fold: crate::app::state::project_case::fold_of(project),
        images: app.erc_images(),
        templates: app.ui_state.sheet_templates.set().clone(),
    }
}

fn handle_erc_run_finished(
    app: &mut Signex,
    generation: u64,
    result: &Result<crate::app::core::checks::erc::ErcRunOutcome, String>,
) -> Task<Message> {
    if !app.apply_erc_run_result(generation, result) {
        return Task::none();
    }
    // Surface the ERC panel so the user can see the results.
    // `add_panel` could not do that: with ERC already docked it
    // returned early, leaving the results behind whatever tab was
    // active. `show_panel` makes it the active tab (#641).
    app.show_panel(crate::panels::PanelKind::Erc)
}

fn apply_erc_run_result(
    app: &mut Signex,
    generation: u64,
    result: &Result<crate::app::core::checks::erc::ErcRunOutcome, String>,
) -> bool {
    if !app.document_state.end_erc_run(generation) {
        return false;
    }
    // The run's project closed, or another came into view: what it found
    // belongs to sheets no longer in view, so nothing is kept.
    let docs = &app.document_state;
    let in_view = project_of_sheet_in_view(app).map(|p| p.id);
    if !docs.erc_run_lands_here(in_view) {
        match result {
            Ok(_) => crate::diagnostics::log_info(ERC_RUN_DROPPED_NOTE),
            // A failed run's own error stays in the line, kept whole.
            Err(why) => {
                crate::diagnostics::log_worded_warning(format!("{ERC_RUN_DROPPED_NOTE} {why}"))
            }
        }
        app.refresh_panel_ctx();
        return false;
    }
    let outcome = match result {
        Ok(outcome) => outcome,
        Err(why) => {
            crate::diagnostics::log_warning(why);
            app.refresh_panel_ctx();
            return false;
        }
    };
    let [sheets, symbols, nets] = outcome.checked;
    app.ui_state.validation_panels.erc_checked = Some(crate::panels::ErcChecked {
        sheets,
        symbols,
        nets,
        at: chrono::Utc::now(),
    });
    for warning in &outcome.warnings {
        crate::diagnostics::log_warning(warning);
    }
    for info in &outcome.infos {
        crate::diagnostics::log_info(info);
    }

    // The rows now kept were produced under the run's rule set, and the
    // results date from the epoch the run read.
    app.document_state.keep_erc_outcome(outcome);
    // A new run renumbers its findings: no row stays selected.
    app.ui_state.erc_focus_global_index = None;
    // Each canvas shows its own sheet's entry; a tab switch repoints the
    // main one (`sync_active_tab`).
    app.refresh_erc_views();
    app.refresh_panel_ctx();
    true
}

fn refresh_active_erc_from_cache(app: &mut Signex, active_path: Option<&std::path::PathBuf>) {
    let markers = active_path
        .map(|p| app.erc_markers_on(p))
        .unwrap_or_default();
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.erc_markers = markers;
    canvas.clear_overlay_cache();
}

fn forget_erc_of_closing_project(
    app: &mut Signex,
    project: ProjectId,
    gone: &[std::path::PathBuf],
) {
    // A wait or a check out read the closing sheets; the edit is still owed
    // a check of the sheets left open.
    app.ui_state.live_erc.restart_owed();
    if app.document_state.forget_erc_sheets(gone) {
        // The cache shrank: no row stays selected under another finding.
        app.ui_state.erc_focus_global_index = None;
    }
    if app.document_state.forget_kept_erc_run_of(project) {
        // The clean-run banner must not show the closed project's counts,
        // and no row stays selected in the emptied cache.
        app.ui_state.validation_panels.erc_checked = None;
        app.ui_state.erc_focus_global_index = None;
    }
    app.refresh_erc_views();
}

fn erc_shown_y(app: &Signex, path: &std::path::Path, v: &signex_erc::Violation) -> f64 {
    signex_erc::report_facts::shown_y(v, |y| {
        if let Some(engine) = app.document_state.engines.get(path) {
            return Some(engine.document().page_y(y));
        }
        let (origin, height) = app.document_state.erc.page_frames.get(path)?;
        Some(origin.map_y(y, *height))
    })
}

fn build_erc_diagnostic_entries(app: &Signex) -> Vec<crate::panels::ErcDiagnosticEntry> {
    let mut paths: Vec<_> = app
        .document_state
        .erc
        .violations_by_path
        .keys()
        .cloned()
        .collect();
    paths.sort();

    let mut out = Vec::new();
    // `global_index` is the finding's place in the whole cache, so it keeps
    // naming the same finding while an edit hides the rows before it.
    let mut cache_index = 0;
    for path in paths {
        let sheet_name = signex_erc::report_facts::sheet_label(&path);
        if let Some(list) = app.document_state.erc.violations_by_path.get(&path) {
            let present = app.findings_present_in(&path, list);
            for (v, present) in list.iter().zip(present) {
                let global_index = cache_index;
                cache_index += 1;
                if !present {
                    continue;
                }
                out.push(crate::panels::ErcDiagnosticEntry {
                    global_index,
                    sheet_name: sheet_name.clone(),
                    sheet_path: path.clone(),
                    severity: crate::panels::ErcSeverityLite::of_severity(v.severity),
                    rule_label: v.display_name(),
                    rule_kind: v.builtin_kind(),
                    message: v.message.clone(),
                    world_x: v.location.x,
                    world_y: v.location.y,
                    shown_y: app.erc_shown_y(&path, v),
                    select: v.primary,
                    locatable: signex_erc::report_facts::is_sheet_space(v),
                    net: v.net.clone(),
                    rule_id: v.rule_id.to_string(),
                    waiver_key: v.waiver_key.clone(),
                });
            }
        }
    }

    out
}

fn handle_erc_quick_fix(app: &mut Signex, index: usize) -> Task<Message> {
    let entries = app.build_erc_diagnostic_entries();
    if entries.is_empty() {
        return Task::none();
    }
    // A finding an edit has hidden is not acted on.
    let Some(target) = Signex::entry_by_global_index(&entries, index) else {
        return Task::none();
    };
    let clamped = target.global_index;

    // Open + activate the violation's sheet first, regardless of
    // rule kind — the engine command path operates on the active
    // engine, and even the non-mutating rules want the canvas to
    // scroll to the offending point.
    if !target.locatable {
        // No point on any open sheet to go to: report, don't pan.
        app.ui_state.erc_focus_global_index = Some(clamped);
        return Task::none();
    }
    if !app.ensure_sheet_open_and_active(&target.sheet_path) {
        // The fix would land on whatever sheet is active instead (#1367).
        app.ui_state.erc_focus_global_index = Some(clamped);
        crate::diagnostics::log_warning(format!(
            "ERC quick fix not applied: sheet did not open ({})",
            target.sheet_path.display()
        ));
        return Task::none();
    }

    match target.rule_kind {
        Some(signex_erc::RuleKind::UnusedPin) => {
            let nc = signex_types::schematic::NoConnect {
                uuid: uuid::Uuid::now_v7(),
                position: signex_types::schematic::Point::new(target.world_x, target.world_y),
            };
            crate::app::handlers::editing_commands::run_one_edit(
                app,
                crate::app::command::RunShown::PLACED,
                signex_engine::Command::PlaceNoConnect { no_connect: nc },
            );
            // Re-run ERC so the cleared violation drops out of the
            // panel without forcing the user to press F8, then focus
            // the cleared point so the new NoConnect marker is visible.
            // The run is asynchronous; the two tasks are independent.
            Task::batch([
                app.handle_run_erc(),
                app.handle_focus_at(target.world_x, target.world_y, None),
            ])
        }
        _ => {
            app.ui_state.erc_focus_global_index = Some(clamped);
            app.focus_erc_entry(&target)
        }
    }
}

fn entry_by_global_index(
    entries: &[crate::panels::ErcDiagnosticEntry],
    index: usize,
) -> Option<crate::panels::ErcDiagnosticEntry> {
    entries.iter().find(|e| e.global_index == index).cloned()
}

fn handle_focus_erc_diagnostic_index(app: &mut Signex, index: usize) -> Task<Message> {
    let entries = app.build_erc_diagnostic_entries();
    if entries.is_empty() {
        app.ui_state.erc_focus_global_index = None;
        return Task::none();
    }
    // Navigation may clamp: a hidden finding falls back to the last row.
    let Some(target) =
        Signex::entry_by_global_index(&entries, index).or_else(|| entries.last().cloned())
    else {
        return Task::none();
    };
    let clamped = target.global_index;

    if !target.locatable {
        app.ui_state.erc_focus_global_index = Some(clamped);
        return Task::none();
    }

    // Ensure the target sheet is open and active before focusing its point.
    // Navigation only; the reason is already logged.
    app.ensure_sheet_open_and_active(&target.sheet_path);

    app.ui_state.erc_focus_global_index = Some(clamped);
    // The point is not looked for on whichever sheet is in view instead.
    let is_shown = app
        .active_tab_path()
        .is_some_and(|active| active == app.resolve_held_spelling(target.sheet_path.clone()));
    if !is_shown {
        return Task::none();
    }
    app.focus_erc_entry(&target)
}

fn ensure_sheet_open_and_active(app: &mut Signex, path: &std::path::Path) -> bool {
    if app.sheet_switch_refused_in_window(crate::app::state::DocumentSwitch::ErcSheet) {
        return false;
    }
    let path = &app.resolve_held_spelling_now(path.to_path_buf());
    if let Some(index) = app
        .document_state
        .tabs
        .iter()
        .position(|tab| &tab.path == path)
    {
        if index != app.document_state.active_tab {
            app.park_active_schematic_session();
            app.document_state.active_tab = index;
            app.sync_active_tab();
        }
        return true;
    }

    let is_schematic = crate::app::file_extension::has_extension(path, "snxsch");
    if !is_schematic {
        crate::diagnostics::log_warning(format!(
            "Not a schematic sheet, cannot open: {}",
            path.display()
        ));
        return false;
    }

    let title = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "sheet".to_string());
    // A dirty engine parked without a tab holds unsaved edits: reattach
    // it rather than replace it with the on-disk sheet (#1135).
    if app.document_state.is_path_owned(path) {
        app.attach_parked_schematic_tab(path.clone(), title);
        app.sync_active_tab();
        return true;
    }
    if let Some(why) = sheet_start_refusal(app, path) {
        crate::diagnostics::log_warning(why);
        return false;
    }

    let Ok(text) = std::fs::read_to_string(path) else {
        crate::diagnostics::log_warning(format!(
            "Sheet could not be read, ERC navigation skipped: {}",
            path.display()
        ));
        return false;
    };
    let Ok(mut sheet) = signex_types::format::SnxSchematic::parse(&text).map(|snx| snx.sheet)
    else {
        crate::diagnostics::log_warning(format!(
            "Sheet could not be parsed, ERC navigation skipped: {}",
            path.display()
        ));
        return false;
    };
    // A 1.6 sheet takes its bodies from its open project, from memory
    // (#2212); without them it opens read-only and Messages says why.
    if !app.hydrate_from_project_of(&mut sheet, path) {
        let line = signex_i18n::t!(
            app.ui_state.i18n,
            signex_i18n::ids::PROJECT_BODIES_NOT_HELD,
            "path" => path.display().to_string()
        )
        .into_string();
        // Whole: the reason follows the full path (#3491).
        crate::diagnostics::log_worded_warning(line);
    }
    let disk = crate::persist::DiskRead::of(path, &text);
    if app.focus_alias_if_open(path, &disk) {
        app.sync_active_tab();
        return true;
    }
    app.open_schematic_tab(path.clone(), title, sheet);
    app.record_disk_read(path, disk);
    app.sync_active_tab();
    true
}

fn handle_focus_at(
    app: &mut Signex,
    world_x: f64,
    world_y: f64,
    select: Option<signex_types::schematic::SelectedItem>,
) -> Task<Message> {
    app.focus_world_point(world_x, world_y, select);
    Task::none()
}

fn focus_world_point(
    app: &mut Signex,
    world_x: f64,
    world_y: f64,
    select: Option<signex_types::schematic::SelectedItem>,
) {
    if let Some(item) = select {
        app.interaction_state.active_canvas_mut().selected = vec![item];
        app.update_selection_info();
        app.interaction_state
            .active_canvas_mut()
            .clear_overlay_cache();
    }
    // Stage a tighter fit target around the target point so
    // navigation jumps both center and zoom in to the issue: the
    // smallest fit box, the framing an extension's reveal shares (#3896).
    let target = crate::app::fit_rect([world_x, world_y, world_x, world_y]);
    app.interaction_state.canvas.pending_fit.set(Some(target));
}

fn handle_toggle_auto_focus(app: &mut Signex) -> Task<Message> {
    app.ui_state.auto_focus = !app.ui_state.auto_focus;
    // Mirror the flag onto the canvas so the renderer can compute
    // the focus uuid set locally without reaching into app state.
    app.interaction_state
        .active_canvas_mut()
        .clear_content_cache();
    app.interaction_state
        .active_canvas_mut()
        .clear_overlay_cache();
    Task::none()
}

#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod tests;
