//! The read-only design-rule check of the board in view (#2222), or of the
//! open board `run_drc document=..` names (#4123).
//!
//! The check is `signex_drc::run`; it runs in `spawn_blocking` on a copy of
//! the board, so a large board never holds the UI thread, and its report is
//! applied only if no newer run has begun. Nothing here edits the board.

use std::sync::Arc;

use iced::Task;
use signex_drc::{DrcRules, ViolationKind, findings, notes};
use signex_i18n::RenderTranslatable;
#[cfg(test)]
use signex_types::project::DrcRuleSet;

use crate::app::state::{DrcAsker, DrcStart};
use crate::app::{DrcRunResult, Message, PcbMsg, Signex};
use crate::panels::DrcCategory;

/// Violations written to the Messages log after the summary line; the panel
/// lists them all (up to its own cap), the log is for a headless run.
const LOGGED_VIOLATIONS: usize = 20;

impl Signex {
    /// Start a check of the active board. With no PCB in view it only says so.
    pub(crate) fn handle_pcb_drc_requested(&mut self) -> Task<Message> {
        handle_pcb_drc_requested(self)
    }

    /// Start a check of the open board at `path`, in view or not
    /// (`run_drc document=..`, #4123); refused when the board is not open
    /// or a Run DRC of it is already in flight (a `check_drc` in flight is
    /// superseded, #4093).
    pub(crate) fn run_drc_on(&mut self, path: std::path::PathBuf) -> Result<Task<Message>, String> {
        run_drc_on(self, path)
    }

    /// Whether a Run DRC of the board at `path` is in flight (a `check_drc`
    /// in flight is superseded, #4093); said in Messages, since a run asked
    /// for now starts nothing. The DRC panel's and the Rules tab's Run DRC
    /// buttons wait on the same answer.
    pub(crate) fn pcb_drc_running(&self, path: &std::path::Path) -> bool {
        pcb_drc_running(self, path)
    }

    /// Check `board`, the board at `path`, whether or not its tab is in
    /// view (the Rules tab runs its project's board, #2398).
    pub(crate) fn start_pcb_drc(
        &mut self,
        path: std::path::PathBuf,
        board: signex_types::pcb::PcbBoard,
    ) -> Task<Message> {
        start_pcb_drc(self, path, board)
    }

    /// The rules a check of `board` (the board at `path`) applies, and its
    /// project's net classes: what Interactive Routing keeps (#2389).
    pub(crate) fn board_design_rules(
        &self,
        path: &std::path::Path,
        board: &signex_types::pcb::PcbBoard,
    ) -> Result<(DrcRules, Vec<signex_types::net_class::NetClass>), String> {
        board_design_rules(self, path, board)
    }

    /// The board-edge clearance each pour of `board` (the board at `path`)
    /// keeps when it fills (#4299): the gaps of the rules a check applies,
    /// so the check finds no edge breach in the copper drawn. None when the
    /// rules cannot be compiled; a check refuses to run then.
    pub(crate) fn board_pour_edge_gaps(
        &self,
        path: &std::path::Path,
        board: &signex_types::pcb::PcbBoard,
    ) -> pcb_geom::EdgeGaps {
        board_pour_edge_gaps(self, path, board)
    }

    /// [`Self::board_pour_edge_gaps`] for an output written from `board`
    /// (the fabrication files, Export Job, Board Print): when the rules do
    /// not compile, or some rule text or rules are not applied, one Messages
    /// line says the pours keep less board-edge gap than the text asks, so
    /// the copper is never written gapless unsaid (#4389).
    pub(crate) fn output_pour_edge_gaps(
        &self,
        path: &std::path::Path,
        board: &signex_types::pcb::PcbBoard,
    ) -> pcb_geom::EdgeGaps {
        output_pour_edge_gaps(self, path, board)
    }

    /// Apply a finished run, unless a newer one superseded it. A `loose`
    /// board's run says first that it was in no open project. The report
    /// is moved out of the message, copied only if something else holds it.
    pub(crate) fn handle_pcb_drc_finished(
        &mut self,
        generation: u64,
        loose: bool,
        result: Arc<DrcRunResult>,
    ) {
        handle_pcb_drc_finished(self, generation, loose, result)
    }

    /// One Messages line when the last run found waivers whose objects
    /// changed since they were waived (#2307): those findings are back.
    fn log_lapsed_drc_waivers(&self) {
        log_lapsed_drc_waivers(self)
    }

    /// What the Messages panel and the DRC results panel (#2399) show of the
    /// active board's check; `None` with no PCB in view.
    pub(crate) fn pcb_drc_panel(&self) -> Option<crate::panels::DrcPanel> {
        pcb_drc_panel(self)
    }

    /// [`Self::pcb_drc_panel`] of the open board at `path`, wherever it is
    /// shown: the DRC popover of an undocked board window reads it (#2460).
    pub(crate) fn pcb_drc_panel_for(
        &self,
        path: &std::path::Path,
        pcb: &signex_types::pcb::PcbBoard,
    ) -> crate::panels::DrcPanel {
        pcb_drc_panel_for(self, path, pcb)
    }

    /// [`Self::pcb_drc_panel`] with every finding as a row, for an answer
    /// to a command: the panel lists a capped number, an answer does not.
    /// Only tests read the board in view this way since #4119.
    #[cfg(test)]
    pub(crate) fn pcb_drc_panel_all(&self) -> Option<crate::panels::DrcPanel> {
        pcb_drc_panel_all(self)
    }

    /// [`Self::pcb_drc_panel_all`] of the open board at `path`, in view or
    /// not: a command names the board whose results it reads (#4119).
    pub(crate) fn pcb_drc_panel_all_for(
        &self,
        path: &std::path::Path,
        pcb: &signex_types::pcb::PcbBoard,
    ) -> crate::panels::DrcPanel {
        pcb_drc_panel_all_for(self, path, pcb)
    }

    /// [`Self::pcb_drc_panel_for`] listing at most `max_rows` findings.
    fn pcb_drc_panel_limited(
        &self,
        path: &std::path::Path,
        pcb: &signex_types::pcb::PcbBoard,
        max_rows: usize,
    ) -> crate::panels::DrcPanel {
        pcb_drc_panel_limited(self, path, pcb, max_rows)
    }

    /// A violation row was clicked: select its items on the canvas.
    pub(crate) fn handle_pcb_drc_violation_picked(&mut self, index: usize) {
        handle_pcb_drc_violation_picked(self, index)
    }
}

fn handle_pcb_drc_requested(app: &mut Signex) -> Task<Message> {
    let Some(path) = app.active_tab_path() else {
        crate::diagnostics::log_info("DRC: no PCB is open");
        return Task::none();
    };
    let Some(board) = app.active_pcb() else {
        crate::diagnostics::log_info("DRC: the active document is not a PCB");
        return Task::none();
    };
    // Asked before the board is copied for the run.
    if app.pcb_drc_running(&path) {
        return Task::none();
    }
    let board = board.clone();
    app.start_pcb_drc(path, board)
}

fn run_drc_on(app: &mut Signex, path: std::path::PathBuf) -> Result<Task<Message>, String> {
    let Some(board) = app.document_state.pcb_board(&path) else {
        return Err(format!("{} is not open; open it first", path.display()));
    };
    if app.document_state.pcb_drc.is_run_drc_running_for(&path) {
        return Err(format!(
            "a DRC run of {} is already running; its result is the one kept",
            path.display()
        ));
    }
    let board = board.clone();
    Ok(app.start_pcb_drc(path, board))
}

fn pcb_drc_running(app: &Signex, path: &std::path::Path) -> bool {
    // One Run DRC per board at a time; a check in flight is superseded
    // instead (#4093), its result refused when it lands.
    let running = app.document_state.pcb_drc.is_run_drc_running_for(path);
    if running {
        crate::diagnostics::log_info("DRC: a Run DRC of this board is already running");
    }
    running
}

fn start_pcb_drc(
    app: &mut Signex,
    path: std::path::PathBuf,
    board: signex_types::pcb::PcbBoard,
) -> Task<Message> {
    if app.pcb_drc_running(&path) {
        return Task::none();
    }
    let DrcStart { generation, setup } =
        app.document_state.start_drc(&path, None, DrcAsker::RunDrc);
    let loose = setup.is_loose;
    app.refresh_panel_ctx();
    let libraries = app.session_library_roots();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                run_check_with(&board, &setup.net_classes, &setup.layers, &libraries)
            })
            .await
            .unwrap_or_else(|e| Err(format!("DRC worker failed: {e}")))
        },
        move |result| {
            Message::Pcb(PcbMsg::DrcFinished {
                generation,
                loose,
                result: Arc::new(result),
            })
        },
    )
}

fn board_design_rules(
    app: &Signex,
    path: &std::path::Path,
    board: &signex_types::pcb::PcbBoard,
) -> Result<(DrcRules, Vec<signex_types::net_class::NetClass>), String> {
    app.document_state.board_design_rules(path, board)
}

fn board_pour_edge_gaps(
    app: &Signex,
    path: &std::path::Path,
    board: &signex_types::pcb::PcbBoard,
) -> pcb_geom::EdgeGaps {
    app.document_state.board_pour_edge_gaps(path, board)
}

fn output_pour_edge_gaps(
    app: &Signex,
    path: &std::path::Path,
    board: &signex_types::pcb::PcbBoard,
) -> pcb_geom::EdgeGaps {
    let compiled = board_design_rules(app, path, board);
    let (gaps, short) = signex_output::fab::pour_edge_gaps(
        board,
        compiled
            .as_ref()
            .map(|(rules, _)| rules)
            .map_err(String::as_str),
        signex_output::fab::GaplessPours::Written,
    );
    if let Some(line) = short {
        let name = path.file_name().unwrap_or(path.as_os_str());
        crate::diagnostics::log_warning(format!("{}: {line}", name.to_string_lossy()));
    }
    gaps
}

/// The rules a check of `board` in `project` applies (#4332): as
/// [`Signex::board_design_rules`], in the project the target was named
/// through rather than the board's first.
pub(crate) fn board_design_rules_in(
    app: &Signex,
    project: Option<&crate::app::state::LoadedProject>,
    board: &signex_types::pcb::PcbBoard,
) -> Result<DrcRules, String> {
    let setup = app.document_state.drc_setup(project);
    compile_rules(board, &setup.net_classes, &setup.layers)
}

/// Run `generation` landed with what it `found` (`None`: no report), from
/// Run DRC or `check_drc`. False when a newer run superseded it.
pub(super) fn land_drc(
    app: &mut Signex,
    generation: u64,
    found: Option<super::DrcRunOutput>,
) -> bool {
    // The clock is read here, once: the status bar and its DRC popover say
    // how long ago this was (#2460). Read through the app's clock port, so
    // this handler does no IO (ADR-0006).
    let now = std::time::SystemTime::from(app.ui_state.io.clock.now());
    let has_report = found.is_some();
    let is_current = app.document_state.land_pcb_drc(generation, found, now);
    if is_current && has_report {
        app.ui_state.board_status.now = Some(now);
    }
    is_current
}

fn handle_pcb_drc_finished(
    app: &mut Signex,
    generation: u64,
    loose: bool,
    result: Arc<DrcRunResult>,
) {
    match Arc::unwrap_or_clone(result) {
        Err(reason) => {
            if land_drc(app, generation, None) {
                crate::diagnostics::log_warning(format!("DRC could not run: {reason}"));
            }
        }
        Ok(found) => {
            if land_drc(app, generation, Some(found)) {
                if loose {
                    // As `check_drc` words it in its report's warnings.
                    crate::diagnostics::log_warning(super::LOOSE_BOARD_WARNING);
                }
                // The board names a room finding's part and room (#3058).
                if let Some(done) = app.document_state.pcb_drc.last() {
                    let board = app.document_state.pcb_board(&done.path);
                    log_report(&done.report, board, &done.net_names);
                }
                app.log_lapsed_drc_waivers();
            }
        }
    }
    app.refresh_panel_ctx();
}

fn log_lapsed_drc_waivers(app: &Signex) {
    let Some(done) = app.document_state.pcb_drc.last() else {
        return;
    };
    let Some(board) = app.document_state.pcb_board(&done.path) else {
        return;
    };
    if app.document_state.is_drc_stale(done) {
        // Edited during the run: the report is not of the geometry now.
        return;
    }
    let waivers = &board.options.drc_waivers;
    if waivers.is_empty() {
        return;
    }
    let lapsed = done
        .report
        .violations
        .iter()
        .filter(|v| {
            matches!(
                signex_drc::waiver_state(waivers, v, board),
                signex_drc::WaiverState::Lapsed(_)
            )
        })
        .count();
    if lapsed > 0 {
        crate::diagnostics::log_warning(format!(
            "DRC: {lapsed} waived finding(s) are back: their objects changed since they were waived"
        ));
    }
}

fn pcb_drc_panel(app: &Signex) -> Option<crate::panels::DrcPanel> {
    let path = app.active_tab_path()?;
    let pcb = app.active_pcb()?;
    Some(app.pcb_drc_panel_for(&path, pcb))
}

fn pcb_drc_panel_for(
    app: &Signex,
    path: &std::path::Path,
    pcb: &signex_types::pcb::PcbBoard,
) -> crate::panels::DrcPanel {
    app.pcb_drc_panel_limited(path, pcb, crate::panels::DRC_MAX_ROWS)
}

#[cfg(test)]
fn pcb_drc_panel_all(app: &Signex) -> Option<crate::panels::DrcPanel> {
    let path = app.active_tab_path()?;
    let pcb = app.active_pcb()?;
    Some(app.pcb_drc_panel_limited(&path, pcb, usize::MAX))
}

fn pcb_drc_panel_all_for(
    app: &Signex,
    path: &std::path::Path,
    pcb: &signex_types::pcb::PcbBoard,
) -> crate::panels::DrcPanel {
    app.pcb_drc_panel_limited(path, pcb, usize::MAX)
}

fn pcb_drc_panel_limited(
    app: &Signex,
    path: &std::path::Path,
    pcb: &signex_types::pcb::PcbBoard,
    max_rows: usize,
) -> crate::panels::DrcPanel {
    let path = path.to_path_buf();
    let waivers = &pcb.options.drc_waivers;
    let drc = &app.document_state.pcb_drc;
    let mut panel = crate::panels::DrcPanel {
        running: drc.is_running_for(&path),
        by_check: drc.is_running_for(&path) && !drc.is_run_drc_running_for(&path),
        filter: app.interaction_state.pcb_drc_filter.clone(),
        view: app.ui_state.validation_panels.drc.clone(),
        waive_draft: app.interaction_state.pcb_drc_waive_draft.clone(),
        copper: pcb.copper_order(),
        ..Default::default()
    };
    let Some(run) = app.drc_run_for(&path) else {
        app.fill_drc_idle(&mut panel, pcb);
        return panel;
    };
    let done = run.done;
    let report = &done.report;
    panel.ran = true;
    panel.last_run = Some(crate::panels::messages_row::clock_time(
        done.finished_at.into(),
    ));
    panel.stale = run.stale;
    if report.rules.from_default {
        panel.default_clearance_mm =
            Some(format!("{:.1}", pcb_geom::nm_to_mm(report.rules.clearance)));
    }
    panel.checked_clearance_mm = Some(findings::mm(report.rules.clearance).to_string());
    panel.written_clearance = report.rules.sets_written_clearance();
    panel.rules_not_applied = report.rules.rules_not_applied;
    panel.rule_text_unparsed = report.rules.texts_not_applied > 0;
    panel.rule_notes_not_checked = findings::rule_notes_not_checked(&report.rules);
    panel.clearance = report.count(ViolationKind::Clearance);
    panel.short = report.count(ViolationKind::Short);
    panel.unconnected = report.count(ViolationKind::Unconnected);
    panel.keepout = report.count(ViolationKind::Keepout);
    panel.other = report
        .violations
        .iter()
        .filter(|v| DrcCategory::of(v.kind) == DrcCategory::Other)
        .count();
    panel.skipped = report.items_not_checked();
    panel.skipped_keepouts = report.skipped_keepouts.len();
    panel.edge_unchecked = report.edge_unchecked.is_some();
    panel.stale_stock_lands = report.stale_stock_lands.clone();
    panel.hidden = report.violations.len().saturating_sub(max_rows);
    // Net 0 is no net: left empty for the panel to word.
    let name = |net: u32| match net {
        0 => String::new(),
        _ => done
            .net_names
            .get(&net)
            .cloned()
            .unwrap_or_else(|| format!("#{net}")),
    };
    let mm = |nm: i64| format!("{:.3}", pcb_geom::nm_to_mm(nm));
    panel.rows = report
        .violations
        .iter()
        .enumerate()
        .take(max_rows)
        .map(|(index, v)| {
            let layers = pcb_geom::copper_layers(v.layers);
            // Location reads as the status bar does: the edit frame (#4104).
            let (x, y) = findings::edit_frame_nm(v.at, pcb.options.origin);
            crate::panels::DrcRow {
                index,
                kind: v.kind,
                a: name(v.nets.0),
                b: name(v.nets.1),
                measured_mm: mm(v.measured_nm),
                required_mm: mm(v.required_nm),
                // A kind with a maximum broke it when over the limit.
                over_maximum: v.kind.limits().iter().any(|k| k.is_maximum())
                    && v.measured_nm > v.required_nm,
                x_mm: mm(x),
                y_mm: mm(y),
                layer: layers.first().copied(),
                layers,
                key: signex_drc::waiver_key(v),
                rule: signex_drc::rule_id(v).to_string(),
                severity: report.severity_of(v),
                objects: v.items.len(),
                // A lapsed waiver leaves the row open (#2307).
                waiver: match signex_drc::waiver_state(waivers, v, pcb) {
                    signex_drc::WaiverState::Waived(w) => Some(w.note.clone()),
                    _ => None,
                },
                courtyard: courtyard_parts(pcb, v, &mm),
            }
        })
        .collect();
    panel
}

/// A courtyard finding's two parts and overlap for its row (#4116), as
/// signex-drc measures them for Messages and `check_drc`; `None` for any
/// other finding, or one that does not name two parts on `pcb`. The depth
/// is read from `pcb` as it is now, so on a stale report (flagged as such)
/// it can differ from the Messages line logged at the run.
fn courtyard_parts(
    pcb: &signex_types::pcb::PcbBoard,
    v: &signex_drc::Violation,
    mm: impl Fn(i64) -> String,
) -> Option<crate::panels::CourtyardParts> {
    let pair = signex_drc::courtyard_pair(pcb, v)?;
    let [a, b] = pair.parts.as_slice() else {
        return None;
    };
    // Under 1 µm, three decimals read 0: give the depth as Messages does.
    let overlap_mm = if (1..1000).contains(&pair.overlap_nm) {
        signex_drc::findings::mm(pair.overlap_nm).to_string()
    } else {
        mm(pair.overlap_nm)
    };
    Some(crate::panels::CourtyardParts {
        a: a.clone(),
        b: b.clone(),
        overlap_mm,
        overlaps: pair.overlap_nm > 0,
    })
}

fn handle_pcb_drc_violation_picked(app: &mut Signex, index: usize) {
    let Some(path) = app.active_tab_path() else {
        return;
    };
    let Some(items) = app
        .document_state
        .pcb_drc
        .done_for(&path)
        .and_then(|d| d.report.violations.get(index))
        .map(|v| v.items.clone())
    else {
        return;
    };
    app.select_pcb_items(&items);
}

/// The built-in rule severities of the layers `drc_layers` picks.
#[cfg(test)]
pub(crate) fn drc_severities(
    project: Option<&signex_types::project::ProjectRules>,
    machine: &DrcRuleSet,
) -> signex_drc::DrcSeverities {
    let (profile, project) = signex_drc_dsl::hermetic::drc_layers(project, machine);
    signex_drc::resolve_severities(profile, project)
}

// The layer choice, rule compile and run are shared with headless runs
// (#3646); the app passes its machine layer and its library-built bodies.
pub(crate) use signex_drc_dsl::hermetic::{Layers, compile_rules};

/// The run itself, off the UI thread: the rule text is compiled here too.
/// No library model is read: a part's 3D body is its stored height.
#[cfg(test)]
pub(super) fn run_check(
    board: &signex_types::pcb::PcbBoard,
    classes: &[signex_types::net_class::NetClass],
    layers: &Layers,
) -> DrcRunResult {
    run_check_with(board, classes, layers, &Default::default())
}

/// [`run_check`], the parts' 3D bodies read from the open `libraries` when
/// a rule measures them (#2939); a model that cannot be read is a note,
/// and that part's stored height is used. The run `signex-batch`'s
/// Validate makes too (`hermetic::run_reading_bodies`, #3663).
pub(super) fn run_check_with(
    board: &signex_types::pcb::PcbBoard,
    classes: &[signex_types::net_class::NetClass],
    layers: &Layers,
    libraries: &super::pcb_drc_bodies::DrcLibraries,
) -> DrcRunResult {
    let rules = compile_rules(board, classes, layers)?;
    let read = |board: &_| super::pcb_drc_bodies::body_models(board, libraries);
    let workers = crate::io_ports::cores::checks();
    signex_drc_dsl::hermetic::run_reading_bodies(board, rules, read, workers)
}

/// The summary line. Its wording changes only when the run has written
/// rules, so a run without rule text logs what it always did.
pub(super) fn summary_line(report: &signex_drc::DrcReport) -> String {
    let count = |k| report.count(k);
    let rules = &report.rules;
    let board_mm = findings::mm(rules.clearance);
    let clearance = if rules.sets_written_clearance() {
        format!("minimum clearance {board_mm} mm where no written rule applies")
    } else {
        format!("minimum clearance {board_mm} mm")
    };
    let mut tail = String::new();
    if !report.skipped_keepouts.is_empty() {
        let n = report.skipped_keepouts.len();
        tail.push_str(&format!("; {n} keepout(s) could not be checked"));
    }
    let n = report.items_not_checked();
    if n > 0 {
        tail.push_str(&format!("; {n} item(s) could not be checked"));
    }
    if report.edge_unchecked.is_some() {
        tail.push_str(&notes::summary_edge_not_checked().render_en_us());
    }
    // Counted among the items above too; this names which kind they are.
    if !report.unmeasured_lengths.is_empty() {
        let note = notes::summary_lengths_not_measured(report.unmeasured_lengths.len());
        tail.push_str(&note.render_en_us());
    }
    format!(
        "DRC: {} clearance, {} short, {} unconnected, {} keepout ({clearance}){tail}",
        count(ViolationKind::Clearance),
        count(ViolationKind::Short),
        count(ViolationKind::Unconnected),
        count(ViolationKind::Keepout),
    )
}

/// What the run made of the rule text, before the summary. What was not
/// applied gets its own short lines, so the Messages length cap never cuts
/// it off a long summary.
fn log_rule_text(report: &signex_drc::DrcReport) {
    for note in &report.rules.notes {
        crate::diagnostics::log_warning(note.render_en_us());
    }
    for remark in &report.rules.remarks {
        crate::diagnostics::log_info(remark.render_en_us());
    }
    if report.rules.texts_not_applied > 0 {
        crate::diagnostics::log_warning(notes::rule_text_not_applied().render_en_us());
    }
    if report.rules.rules_not_applied > 0 {
        let note = notes::rules_not_applied(report.rules.rules_not_applied);
        crate::diagnostics::log_warning(note.render_en_us());
    }
    let written = report.rules.user_rules().count();
    if written > 0 {
        crate::diagnostics::log_info(format!("DRC DSL: applying {written} rule(s)"));
    }
    let sizes = [
        ViolationKind::TrackWidth,
        ViolationKind::ViaDiameter,
        ViolationKind::ViaDrill,
    ]
    .map(|k| report.count(k));
    if sizes.iter().any(|&n| n > 0) {
        crate::diagnostics::log_warning(format!(
            "DRC: {} track width, {} via diameter, {} via drill",
            sizes[0], sizes[1], sizes[2]
        ));
    }
    // The other base rules (#2435): only the kinds with findings.
    let others: Vec<String> = ViolationKind::ALL
        .into_iter()
        .filter(|&k| k > ViolationKind::ViaDrill)
        .filter_map(|k| {
            let n = report.count(k);
            let name = k
                .rule_id()
                .trim_start_matches("builtin::")
                .replace('_', " ");
            (n > 0).then(|| format!("{n} {name}"))
        })
        .collect();
    if !others.is_empty() {
        crate::diagnostics::log_warning(format!("DRC: {}", others.join(", ")));
    }
}

/// The run's Messages lines. A finding is worded by `signex_drc::findings`,
/// as `check_drc` words it (#2334), from `board`, the board checked.
fn log_report(
    report: &signex_drc::DrcReport,
    board: Option<&signex_types::pcb::PcbBoard>,
    names: &std::collections::BTreeMap<u32, String>,
) {
    let summary = summary_line(report);
    for entry in &report.rules.severities.unrecognised {
        crate::diagnostics::log_info(notes::unrecognised_entry(entry).render_en_us());
    }
    log_rule_text(report);
    if let Some(note) = findings::default_clearance_note(&report.rules) {
        crate::diagnostics::log_info(note.render_en_us());
    }
    // A caution (#4244): said on a clean run too, kept whole past the
    // Messages length cap so its advice is not cut off.
    for stale in &report.stale_stock_lands {
        crate::diagnostics::log_worded_warning(
            findings::stale_stock_land_caution(stale).render_en_us(),
        );
    }
    for pour in &report.source_fills {
        crate::diagnostics::log_worded_info(findings::source_fill_caution(pour).render_en_us());
    }
    // Rules not applied, and what else the rules ask that was not checked
    // (#4303), make the summary a warning, as Validate fails such a run.
    let unapplied = findings::rule_gaps(&report.rules) > 0;
    if report.is_clean() && !unapplied {
        crate::diagnostics::log_info(summary);
        return;
    }
    crate::diagnostics::log_warning(summary);
    for skipped in &report.skipped_keepouts {
        crate::diagnostics::log_warning(findings::skipped_keepout_warning(skipped).render_en_us());
    }
    for skipped in &report.skipped {
        crate::diagnostics::log_warning(findings::skipped_warning(skipped).render_en_us());
    }
    for skipped in &report.skipped_drawings {
        crate::diagnostics::log_warning(
            signex_drc::skipped_drawing_warning(skipped).render_en_us(),
        );
    }
    if let Some(error) = &report.edge_unchecked {
        crate::diagnostics::log_warning(findings::edge_skipped_warning(error).render_en_us());
    }
    for failed in &report.failed_fills {
        crate::diagnostics::log_warning(findings::failed_fill_warning(failed).render_en_us());
    }
    for pad in &report.unbuildable_pads {
        crate::diagnostics::log_warning(findings::unbuildable_pad_warning(pad).render_en_us());
    }
    for opening in &report.unbuildable_openings {
        let line = findings::unbuildable_opening_warning(opening).render_en_us();
        crate::diagnostics::log_warning(line);
    }
    for note in signex_drc::unknown_layer_notes(&report.unknown_layers) {
        crate::diagnostics::log_warning(note.render_en_us());
    }
    for member in &report.unmeasured_lengths {
        crate::diagnostics::log_warning(
            signex_drc::unmeasured_member_warning(member).render_en_us(),
        );
    }
    if let Some(note) = findings::pending_strings_warning(report) {
        crate::diagnostics::log_warning(note.render_en_us());
    }
    for string in &report.mask_strings {
        crate::diagnostics::log_warning(signex_drc::mask_string_warning(string).render_en_us());
    }
    for v in report.violations.iter().take(LOGGED_VIOLATIONS) {
        crate::diagnostics::log_warning(findings::messages_line(v, board, names));
    }
}
