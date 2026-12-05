//! ERC run + diagnostics handlers. Split from `handlers/erc.rs`.

use iced::Task;

use super::super::super::*;

type RuleOverrides = std::collections::HashMap<signex_erc::RuleKind, signex_erc::Severity>;
type PinMatrixOverrides = std::collections::HashMap<(u8, u8), signex_erc::Severity>;

/// Said when a project's stored rule set cannot be read and this machine's
/// rules are used instead (#1180).
pub(super) const UNREADABLE_RULES_NOTE: &str = "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and this machine's ERC rules (the User Default profile) are used.";

/// Said for a project rule entry this build does not know.
pub(super) fn unrecognised_rule_note(entry: impl std::fmt::Display) -> String {
    format!("Project ERC rules: ignoring unrecognised entry ({entry})")
}

impl Signex {
    /// The rule settings an ERC run uses (#1085): the active project's stored
    /// rule set when it has one, never the machine's preferences, so the same
    /// project gives the same result everywhere. A project without a stored
    /// set falls back to this machine's preferences (the pre-#1085 behaviour)
    /// and says so once per project open in the Messages panel.
    fn erc_rule_settings(&mut self) -> (RuleOverrides, PinMatrixOverrides) {
        self.say_erc_rule_settings();
        self.active_erc_rule_settings()
    }

    /// [`Self::erc_rule_settings`] saying nothing, for a live check (#1288):
    /// the active document's project's, as `check_erc` reads them.
    pub(super) fn active_erc_rule_settings(&self) -> (RuleOverrides, PinMatrixOverrides) {
        let project = self.document_state.active_document_project();
        let (overrides, pin_matrix, _notes) = self.erc_rule_settings_quiet(project);
        (overrides, pin_matrix)
    }

    /// What [`Self::erc_rule_settings`] says in the Messages panel about the
    /// rule set it uses.
    fn say_erc_rule_settings(&mut self) {
        let project = self.document_state.active_document_project();
        let Some(rules) = project.and_then(|p| p.data.rules.as_ref()) else {
            let unreadable = project.is_some_and(|p| p.data.has_unreadable_rules());
            if let Some(id) = project.map(|p| p.id)
                && self.note_erc_fallback(id)
            {
                if unreadable {
                    // Kept for re-save, never applied (#1180).
                    crate::diagnostics::log_warning(UNREADABLE_RULES_NOTE);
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

    /// Record that `id` has been told about the preferences fallback; true
    /// only the first time, so the note appears once per project open.
    pub(super) fn note_erc_fallback(&mut self, id: ProjectId) -> bool {
        self.document_state.erc_fallback_noted.insert(id)
    }

    /// Run ERC pressed in the dialog: close it and bring the ERC panel to
    /// the front, so the run and then its results are in view (mockup row
    /// 84). Nothing when the run came from elsewhere with the dialog shut.
    pub(crate) fn close_erc_dialog_for_run(&mut self) -> Task<Message> {
        if !self.ui_state.erc_dialog_open {
            return Task::none();
        }
        let closed = self.handle_close_erc_dialog();
        let shown = self.show_panel(crate::panels::PanelKind::Erc);
        Task::batch([closed, shown])
    }

    /// Start an ERC run. The disk reads and the rule pass run in
    /// `spawn_blocking`; [`Self::handle_erc_run_finished`] applies the result
    /// if no newer run superseded it (#111).
    pub(crate) fn handle_run_erc(&mut self) -> Task<Message> {
        let (generation, inputs) = self.begin_erc_run();
        let drift = self.check_profile_drift_task();
        let run = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || super::erc_job::run_erc_job(inputs))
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

    /// Run ERC to completion on the calling thread - tests only.
    #[cfg(test)]
    pub(crate) fn run_erc_blocking(&mut self) {
        let (generation, inputs) = self.begin_erc_run();
        let outcome = Ok(super::erc_job::run_erc_job(inputs));
        self.apply_erc_run_result(generation, &outcome);
    }

    /// Run ERC's job twice: on the inputs as built now (the active tab paired
    /// with the render snapshot) and with the active sheet read from its
    /// engine instead; each run's active pair and outcome - tests only (#2448).
    #[cfg(test)]
    pub(crate) fn erc_runs_render_and_engine(
        &self,
    ) -> [(
        Option<(std::path::PathBuf, signex_types::schematic::SchematicSheet)>,
        crate::app::core::checks::erc::ErcRunOutcome,
    ); 2] {
        let render = self.erc_run_inputs(self.active_erc_rule_settings());
        let ds = &self.document_state;
        let active = ds.tabs.get(ds.active_tab).and_then(|tab| {
            let engine = ds.engines.get(&tab.path)?;
            Some((tab.path.clone(), engine.document().clone()))
        });
        let engine = super::erc_job::ErcRunInputs {
            active,
            ..self.erc_run_inputs(self.active_erc_rule_settings())
        };
        [render, engine].map(|inputs| {
            let active = inputs.active.clone();
            (active, super::erc_job::run_erc_job(inputs))
        })
    }

    /// Capture the run's inputs from live state (memory only, no IO), claim a
    /// new generation and flag the run as in flight.
    pub(super) fn begin_erc_run(&mut self) -> (u64, super::erc_job::ErcRunInputs) {
        let rules = self.erc_rule_settings();
        let inputs = self.erc_run_inputs(rules);

        // This run reads the sheets as they are now; an edit from here on
        // leaves its results stale. The cached results keep their own epoch
        // until this run's are applied.
        self.ui_state.erc_run_epoch = self.document_state.sheet_edit_epoch;
        self.ui_state.erc_run_generation += 1;
        self.ui_state.erc_running = true;
        // This run replaces every finding: a live check still out is dropped.
        self.ui_state.live_erc.supersede();
        self.refresh_panel_ctx();
        (self.ui_state.erc_run_generation, inputs)
    }

    /// What an ERC run reads, from live state (memory only, no IO), with the
    /// rule settings `rules`; Run ERC and a live check share it.
    pub(super) fn erc_run_inputs(
        &self,
        (overrides, pin_matrix_overrides): (RuleOverrides, PinMatrixOverrides),
    ) -> super::erc_job::ErcRunInputs {
        let rule_set = self.current_rule_set_identity();
        let ds = &self.document_state;
        let tab_paths = ds
            .tabs
            .iter()
            .filter(|t| ds.engines.contains_key(&t.path))
            .map(|t| t.path.clone())
            .collect();
        let active = ds
            .tabs
            .get(ds.active_tab)
            .zip(self.active_render_snapshot())
            .map(|(tab, snapshot)| (tab.path.clone(), snapshot.clone()));
        let pages = crate::app::project_sheets::declared_pages(ds);
        let root = ds
            .active_path
            .clone()
            .map(|active| crate::app::project_sheets::resolve_netlist_root(ds).unwrap_or(active));
        super::erc_job::ErcRunInputs {
            open: crate::app::project_sheets::open_sheets_snapshot(ds),
            tab_paths,
            active,
            pages,
            root,
            project_dir: ds.active_document_project().map(|p| p.dir().to_path_buf()),
            overrides,
            rule_set,
            config: signex_erc::ErcConfig::with_pin_matrix_overrides(&pin_matrix_overrides)
                .with_harness_definitions(
                    ds.active_document_project()
                        .map(|p| p.data.schematic_design.harness_definitions.as_slice())
                        .unwrap_or_default(),
                ),
            net_waivers: ds
                .active_document_project()
                .and_then(|p| p.data.rules.as_ref())
                .map(|r| r.erc_net_waivers.clone())
                .unwrap_or_default(),
            violation_waivers: ds
                .active_document_project()
                .and_then(|p| p.data.rules.as_ref())
                .map(|r| r.erc_waivers.clone())
                .unwrap_or_default(),
            channel_naming: ds
                .active_document_project()
                .map(|p| crate::app::saved_channel_naming::SavedChannelNaming::of(&p.data))
                .unwrap_or_default(),
            fold: crate::app::state::project_case::fold_of(ds.active_document_project()),
            images: self.erc_images(),
        }
    }

    /// A finished ERC run: apply it, then surface the ERC panel.
    pub(crate) fn handle_erc_run_finished(
        &mut self,
        generation: u64,
        result: &Result<crate::app::core::checks::erc::ErcRunOutcome, String>,
    ) -> Task<Message> {
        if !self.apply_erc_run_result(generation, result) {
            return Task::none();
        }
        // Surface the ERC panel so the user can see the results.
        // `add_panel` could not do that: with ERC already docked it
        // returned early, leaving the results behind whatever tab was
        // active. `show_panel` makes it the active tab (#641).
        self.show_panel(crate::panels::PanelKind::Erc)
    }

    /// Apply a finished run's result - unless a newer run has started since.
    /// Returns whether violations were applied.
    pub(super) fn apply_erc_run_result(
        &mut self,
        generation: u64,
        result: &Result<crate::app::core::checks::erc::ErcRunOutcome, String>,
    ) -> bool {
        if generation != self.ui_state.erc_run_generation {
            return false;
        }
        self.ui_state.erc_running = false;
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(why) => {
                crate::diagnostics::log_warning(why);
                self.refresh_panel_ctx();
                return false;
            }
        };
        // The rows now in the cache were produced under this rule set; only a
        // successful, current run may name it in the report header.
        self.ui_state.erc_run_rule_set = Some(outcome.rule_set.clone());
        let [sheets, symbols, nets] = outcome.checked;
        self.ui_state.validation_panels.erc_checked = Some(crate::panels::ErcChecked {
            sheets,
            symbols,
            nets,
            at: chrono::Utc::now(),
        });
        self.ui_state.erc_epoch = self.ui_state.erc_run_epoch;
        for warning in &outcome.warnings {
            crate::diagnostics::log_warning(warning);
        }
        for info in &outcome.infos {
            crate::diagnostics::log_info(info);
        }

        // Repoint the visible list + canvas markers at the active
        // sheet's entry. Updates on tab switch via `sync_active_tab`.
        let active_path = self
            .document_state
            .tabs
            .get(self.document_state.active_tab)
            .map(|t| t.path.clone());
        self.ui_state.erc_violations_by_path = outcome.by_path.clone();
        self.ui_state.erc_waived_hidden = outcome.waived_hidden.clone();
        self.ui_state.erc_waived_findings = outcome.waived_findings.clone();
        self.ui_state.erc_lapsed_waivers = outcome.lapsed_waivers.clone();
        self.ui_state.erc_page_frames = outcome.page_frames.clone();
        // A new run renumbers its findings: no row stays selected.
        self.ui_state.erc_focus_global_index = None;
        self.refresh_active_erc_from_cache(active_path.as_ref());
        self.refresh_panel_ctx();
        true
    }

    /// Repoint `erc_violations` + canvas markers at whatever the
    /// per-sheet cache holds for `active_path`. Empty vec when the
    /// sheet has never had ERC run, which is the right behaviour
    /// pre-Run-ERC.
    pub(crate) fn refresh_active_erc_from_cache(
        &mut self,
        active_path: Option<&std::path::PathBuf>,
    ) {
        let violations: Vec<signex_erc::Violation> = active_path
            .and_then(|p| {
                let cached = self.ui_state.erc_violations_by_path.get(p)?;
                let present = self.findings_present_in(p, cached);
                Some(
                    cached
                        .iter()
                        .zip(present)
                        .filter(|(_, present)| *present)
                        .map(|(v, _)| v.clone())
                        .collect(),
                )
            })
            .unwrap_or_default();
        // Only a point in THIS sheet's own coordinates may be drawn here; a
        // child-space or unplaced one would land on empty canvas (#956).
        // A net-level finding is drawn at its net's representative pin with the
        // distinct net marker; a No-ERC directive never reaches it.
        let markers: Vec<crate::canvas::ErcMarker> = violations
            .iter()
            .filter(|v| {
                matches!(
                    v.location_space,
                    signex_erc::LocationSpace::ThisSheet | signex_erc::LocationSpace::Net
                )
            })
            .map(|v| crate::canvas::ErcMarker {
                x: v.location.x,
                y: v.location.y,
                net_level: v.location_space == signex_erc::LocationSpace::Net,
                severity: match v.severity {
                    signex_erc::Severity::Error => crate::canvas::ErcMarkerSeverity::Error,
                    signex_erc::Severity::Warning => crate::canvas::ErcMarkerSeverity::Warning,
                    _ => crate::canvas::ErcMarkerSeverity::Info,
                },
                caption: self.erc_marker_caption(v),
                harness_entry: Self::erc_marker_harness_entry(v),
                sheet_entry: Self::erc_marker_sheet_entry(v),
            })
            .collect();
        let canvas = self.interaction_state.active_canvas_mut();
        canvas.erc_markers = markers;
        canvas.clear_overlay_cache();
        self.ui_state.erc_violations = violations;
    }

    /// The Y an ERC finding's location shows: from the page origin of the
    /// sheet it is in, when the point is that sheet's own (#2034). An open
    /// sheet reads its live settings; a closed one the frame its run read.
    fn erc_shown_y(&self, path: &std::path::Path, v: &signex_erc::Violation) -> f64 {
        let y = v.location.y;
        let own = matches!(
            v.location_space,
            signex_erc::LocationSpace::ThisSheet | signex_erc::LocationSpace::Net
        );
        if !own {
            return y;
        }
        if let Some(engine) = self.document_state.engines.get(path) {
            return engine.document().page_y(y);
        }
        self.ui_state
            .erc_page_frames
            .get(path)
            .map_or(y, |(origin, height)| origin.map_y(y, *height))
    }

    pub(crate) fn build_erc_diagnostic_entries(&self) -> Vec<crate::panels::ErcDiagnosticEntry> {
        let mut paths: Vec<_> = self
            .ui_state
            .erc_violations_by_path
            .keys()
            .cloned()
            .collect();
        paths.sort();

        let mut out = Vec::new();
        // `global_index` is the finding's place in the whole cache, so it keeps
        // naming the same finding while an edit hides the rows before it.
        let mut cache_index = 0;
        for path in paths {
            let sheet_name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            if let Some(list) = self.ui_state.erc_violations_by_path.get(&path) {
                let present = self.findings_present_in(&path, list);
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
                        severity: match v.severity {
                            signex_erc::Severity::Error => crate::panels::ErcSeverityLite::Error,
                            signex_erc::Severity::Warning => {
                                crate::panels::ErcSeverityLite::Warning
                            }
                            _ => crate::panels::ErcSeverityLite::Info,
                        },
                        rule_label: v.display_name(),
                        rule_kind: v.builtin_kind(),
                        message: v.message.clone(),
                        world_x: v.location.x,
                        world_y: v.location.y,
                        shown_y: self.erc_shown_y(&path, v),
                        select: v.primary,
                        locatable: matches!(
                            v.location_space,
                            signex_erc::LocationSpace::ThisSheet | signex_erc::LocationSpace::Net
                        ),
                        net: v.net.clone(),
                        rule_id: v.rule_id.to_string(),
                        waiver_key: v.waiver_key.clone(),
                    });
                }
            }
        }

        out
    }

    /// Quick Fix dispatch from the Messages-panel chip.
    /// `UnusedPin` places a `NoConnect` at the violation's world
    /// coords and re-runs ERC so the row disappears immediately;
    /// every other rule falls back to the row-click "zoom + select"
    /// path, which is exactly the affordance the user wants 90% of
    /// the time even without a mutating fix.
    pub(crate) fn handle_erc_quick_fix(&mut self, index: usize) -> Task<Message> {
        let entries = self.build_erc_diagnostic_entries();
        if entries.is_empty() {
            return Task::none();
        }
        // A finding an edit has hidden is not acted on.
        let Some(target) = Self::entry_by_global_index(&entries, index) else {
            return Task::none();
        };
        let clamped = target.global_index;

        // Open + activate the violation's sheet first, regardless of
        // rule kind — the engine command path operates on the active
        // engine, and even the non-mutating rules want the canvas to
        // scroll to the offending point.
        if !target.locatable {
            // No point on any open sheet to go to: report, don't pan.
            self.ui_state.erc_focus_global_index = Some(clamped);
            return Task::none();
        }
        if !self.ensure_sheet_open_and_active(&target.sheet_path) {
            // The fix would land on whatever sheet is active instead (#1367).
            self.ui_state.erc_focus_global_index = Some(clamped);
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
                self.apply_engine_command(
                    signex_engine::Command::PlaceNoConnect { no_connect: nc },
                    false,
                    false,
                );
                // Re-run ERC so the cleared violation drops out of the
                // panel without forcing the user to press F8, then focus
                // the cleared point so the new NoConnect marker is visible.
                // The run is asynchronous; the two tasks are independent.
                Task::batch([
                    self.handle_run_erc(),
                    self.handle_focus_at(target.world_x, target.world_y, None),
                ])
            }
            _ => {
                self.ui_state.erc_focus_global_index = Some(clamped);
                self.focus_erc_entry(&target)
            }
        }
    }

    /// The row whose finding sits at `index` in the cache; `None` when an edit
    /// has hidden it.
    fn entry_by_global_index(
        entries: &[crate::panels::ErcDiagnosticEntry],
        index: usize,
    ) -> Option<crate::panels::ErcDiagnosticEntry> {
        entries.iter().find(|e| e.global_index == index).cloned()
    }

    pub(crate) fn handle_focus_erc_diagnostic_index(&mut self, index: usize) -> Task<Message> {
        let entries = self.build_erc_diagnostic_entries();
        if entries.is_empty() {
            self.ui_state.erc_focus_global_index = None;
            return Task::none();
        }
        // Navigation may clamp: a hidden finding falls back to the last row.
        let Some(target) =
            Self::entry_by_global_index(&entries, index).or_else(|| entries.last().cloned())
        else {
            return Task::none();
        };
        let clamped = target.global_index;

        if !target.locatable {
            self.ui_state.erc_focus_global_index = Some(clamped);
            return Task::none();
        }

        // Ensure the target sheet is open and active before focusing its point.
        // Navigation only; the reason is already logged.
        self.ensure_sheet_open_and_active(&target.sheet_path);

        self.ui_state.erc_focus_global_index = Some(clamped);
        self.focus_erc_entry(&target)
    }

    /// Open `path` if needed and make it the active sheet. Returns `true`
    /// when it is open and active afterwards; every `false` has already
    /// logged its reason to the Messages panel.
    pub(crate) fn ensure_sheet_open_and_active(&mut self, path: &std::path::Path) -> bool {
        if self.sheet_switch_refused_in_window("Showing a sheet") {
            return false;
        }
        let path = &self.resolve_held_spelling_now(path.to_path_buf());
        if let Some(index) = self
            .document_state
            .tabs
            .iter()
            .position(|tab| &tab.path == path)
        {
            if index != self.document_state.active_tab {
                self.park_active_schematic_session();
                self.document_state.active_tab = index;
                self.sync_active_tab();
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
        if self.path_is_owned_by_open_document(path) {
            self.attach_parked_schematic_tab(path.clone(), title);
            self.sync_active_tab();
            return true;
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
        if !self.hydrate_from_project_of(&mut sheet, path) {
            let line = signex_i18n::t!(
                self.ui_state.i18n,
                signex_i18n::ids::PROJECT_BODIES_NOT_HELD,
                "path" => path.display().to_string()
            )
            .into_string();
            // Whole: the reason follows the full path (#3491).
            crate::diagnostics::log_worded_warning(line);
        }
        let disk = crate::persist::DiskRead::of(path, &text);
        if self.focus_alias_if_open(path, &disk) {
            self.sync_active_tab();
            return true;
        }
        self.open_schematic_tab(path.clone(), title, sheet);
        self.record_disk_read(path, disk);
        self.sync_active_tab();
        true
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
        self.focus_world_point(world_x, world_y, select);
        Task::none()
    }

    /// Select `select` (when given) and stage a fit around `(world_x,
    /// world_y)`, for callers that return no task.
    pub(crate) fn focus_world_point(
        &mut self,
        world_x: f64,
        world_y: f64,
        select: Option<signex_types::schematic::SelectedItem>,
    ) {
        if let Some(item) = select {
            self.interaction_state.active_canvas_mut().selected = vec![item];
            self.update_selection_info();
            self.interaction_state
                .active_canvas_mut()
                .clear_overlay_cache();
        }
        // Stage a tighter fit target around the target point so
        // navigation jumps both center and zoom in to the issue.
        let half = 8.0_f32;
        self.interaction_state
            .canvas
            .pending_fit
            .set(Some(iced::Rectangle {
                x: world_x as f32 - half,
                y: world_y as f32 - half,
                width: half * 2.0,
                height: half * 2.0,
            }));
    }

    pub(crate) fn handle_toggle_auto_focus(&mut self) -> Task<Message> {
        self.ui_state.auto_focus = !self.ui_state.auto_focus;
        // Mirror the flag onto the canvas so the renderer can compute
        // the focus uuid set locally without reaching into app state.
        self.interaction_state
            .active_canvas_mut()
            .clear_content_cache();
        self.interaction_state
            .active_canvas_mut()
            .clear_overlay_cache();
        Task::none()
    }
}

#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod tests;
