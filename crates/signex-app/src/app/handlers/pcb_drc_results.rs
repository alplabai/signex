//! The DRC results panel's actions (#2399), one path for the panel, the
//! command palette, the CLI and the agent socket: show a violation (select
//! its objects, centre the view), filter the list, and waive or unwaive a
//! violation. A waiver is board data (`BoardOptions::drc_waivers`), set as
//! one `SetBoardOptions` undo step; the filter is view state.

use std::path::Path;

use iced::Task;
use serde_json::{Value, json};
use signex_drc_dsl::table::catalog::Domain;
use signex_engine::pcb::{BoardPatch, BoardPatchKind};
use signex_i18n::{ids, t};
use signex_types::format::pcb_layer_token;
use signex_types::pcb::Zone;
use signex_types::pcb_layer::PcbLayer;
use signex_types::pcb_options::BoardOptions;

use crate::app::state::commands::board_waivers::DrcWaiverText;
use crate::app::state::pcb_edit::CheckedStep;
use crate::app::{Message, Signex};
use crate::panels::{DrcFilter, DrcFilterChoice, DrcPanelMsg, DrcRow, DrcWaiveDraft, UserIdentity};

impl Signex {
    /// A DRC panel event, on the board in view.
    pub(crate) fn handle_drc_panel(&mut self, msg: DrcPanelMsg) -> Task<Message> {
        handle_drc_panel(self, msg)
    }

    /// Open the Reason form for `key`, its row selected; the author is the
    /// cached git identity (asked for once). Waive on the row whose form is
    /// already open keeps what was typed.
    fn start_drc_waiver(&mut self, key: String) -> Task<Message> {
        start_drc_waiver(self, key)
    }

    /// Store the form's waiver; the reason is required (mockup row 88).
    /// The form stays open until the waiver is stored.
    fn confirm_drc_waiver(&mut self, path: &Path) -> Option<String> {
        confirm_drc_waiver(self, path)
    }

    /// Open the Rules tab of the board's project on `domain`, with `rule`
    /// (a written rule's name) selected.
    pub(crate) fn open_rules_at(&mut self, domain: Domain, rule: Option<String>) -> Task<Message> {
        open_rules_at(self, domain, rule)
    }

    /// [`Self::open_rules_at`] for a known project. One closed meanwhile
    /// opens nothing.
    pub(crate) fn open_rules_on(
        &mut self,
        project_id: crate::app::state::ProjectId,
        domain: Domain,
        rule: Option<String>,
    ) -> Task<Message> {
        open_rules_on(self, project_id, domain, rule)
    }

    /// A group's Rule link: the domain of what its rows break, and the rule
    /// itself selected when it is a written one.
    fn open_drc_rule(&mut self, rule: &str) -> Task<Message> {
        open_drc_rule(self, rule)
    }

    /// Before the first run: which base rules the project's rule text
    /// writes, and the clearance the run will use (#87): the board's own,
    /// read as a run reads it, else the default.
    pub(crate) fn fill_drc_idle(
        &self,
        panel: &mut crate::panels::DrcPanel,
        pcb: &signex_types::pcb::PcbBoard,
    ) {
        fill_drc_idle(self, panel, pcb)
    }

    /// Why `board` cannot be acted on from the DRC results: it must be the
    /// board in view, whose last run the panel lists.
    fn drc_results_board(&self, board: &Path) -> Result<(), String> {
        drc_results_board(self, board)
    }

    /// Select the objects of the last run's violation `key` on `board` and
    /// centre the view on it. The answer names what was selected.
    pub(crate) fn show_drc_violation(&mut self, board: &Path, key: &str) -> Result<Value, String> {
        show_drc_violation(self, board, key)
    }

    /// Waive the last run's violation `key` on `board`, or take its waiver
    /// back (`None`), from the panel: one board undo step, planned as the
    /// commands plan it (`DocumentState::drc_waiver_edit`).
    pub(crate) fn set_drc_waiver(
        &mut self,
        board: &Path,
        key: &str,
        waiver: Option<DrcWaiverText>,
    ) -> Result<(), String> {
        set_drc_waiver(self, board, key, waiver)
    }

    /// What [`Self::carry_drc_over_waiver_step`] and
    /// [`Self::keep_drc_over_run`] need from before a step of `board`: its
    /// revision, options and pours.
    pub(crate) fn drc_waiver_step_start(&self, board: &Path) -> Option<DrcStepStart> {
        drc_waiver_step_start(self, board)
    }

    /// [`Self::drc_waiver_step_start`] for an undo or redo, which makes no
    /// patches: it keeps the pours too, for
    /// [`Self::carry_drc_over_waiver_step`].
    pub(crate) fn drc_history_step_start(&self, board: &Path) -> Option<DrcStepStart> {
        drc_history_step_start(self, board)
    }

    /// A run on `board` that made `patches` and changed at most its waivers or
    /// its layout plan keeps the DRC results current, since the check reads
    /// neither. A waiver stored again as it was does too. A run that changed
    /// a pour never does (#4575).
    pub(crate) fn keep_drc_over_run(
        &mut self,
        board: &Path,
        before: Option<DrcStepStart>,
        patches: &[BoardPatch],
    ) {
        keep_drc_over_run(self, board, before, patches)
    }

    /// An undo or redo of `board` that changed its waivers or its layout
    /// plan (#2942) and nothing else of its options keeps the DRC results
    /// current, as the waiver and plan steps themselves do, unless it changed
    /// a pour (#4575). Each such step holds that one options command alone.
    pub(crate) fn carry_drc_over_waiver_step(
        &mut self,
        board: &Path,
        before: Option<DrcStepStart>,
    ) {
        carry_drc_over_waiver_step(self, board, before)
    }

    /// The rows of `board`'s DRC results that `filter` passes, with the
    /// total; `board` is an open board, in view or not. The DRC panel's own
    /// filter is left as it is (#4119).
    pub(crate) fn filter_drc_results(
        &self,
        board: &Path,
        filter: DrcFilter,
    ) -> Result<Value, String> {
        filter_drc_results(self, board, filter)
    }

    /// The board in view's DRC results, filtered. Every finding of the run
    /// is counted and filtered, not only the rows the panel lists. Only
    /// tests read it since #4119 (a command names its board).
    #[cfg(test)]
    pub(crate) fn drc_results_json(&self) -> Value {
        drc_results_json(self)
    }
}

fn handle_drc_panel(app: &mut Signex, msg: DrcPanelMsg) -> Task<Message> {
    let Some(path) = app.active_tab_path() else {
        return Task::none();
    };
    let mut follow = Task::none();
    let refused = match msg {
        DrcPanelMsg::RowPicked(key) => {
            app.ui_state.validation_panels.drc.selected = Some(key.clone());
            if let Err(why) = app.show_drc_violation(&path, &key) {
                let line = t!(app.ui_state.i18n, ids::DRC_PANEL_SHOW_REFUSED, "why" => why);
                crate::diagnostics::log_warning(line.into_string());
            }
            None
        }
        DrcPanelMsg::FilterPicked(choice) => {
            let filter = &mut app.interaction_state.pcb_drc_filter;
            match choice {
                DrcFilterChoice::Rule(rule) => filter.rule = rule,
                DrcFilterChoice::Layer(layer) => filter.layer = layer,
                DrcFilterChoice::Severity(severity) => filter.severity = severity,
            }
            None
        }
        DrcPanelMsg::WaivedShownToggled(on) => {
            app.interaction_state.pcb_drc_filter.show_waived = on;
            None
        }
        DrcPanelMsg::RuleOpened(rule) => {
            follow = app.open_drc_rule(&rule);
            None
        }
        DrcPanelMsg::BaseRuleOpened(rule) => {
            follow = app.open_rules_at(rule.domain(), None);
            None
        }
        DrcPanelMsg::MessagesShown => {
            follow = app.show_panel(crate::panels::PanelKind::Messages);
            None
        }
        DrcPanelMsg::WaiveStarted(key) => {
            follow = app.start_drc_waiver(key);
            None
        }
        DrcPanelMsg::ReasonActed(action) => {
            if let Some(draft) = app.interaction_state.pcb_drc_waive_draft.as_mut() {
                draft.blank &= !action.is_edit();
                draft.reason.perform(action);
            }
            None
        }
        DrcPanelMsg::WaiveConfirmed => app.confirm_drc_waiver(&path),
        DrcPanelMsg::WaiveCancelled => {
            app.interaction_state.pcb_drc_waive_draft = None;
            None
        }
        DrcPanelMsg::Unwaived(key) => app.set_drc_waiver(&path, &key, None).err(),
        view_event @ (DrcPanelMsg::TileToggled(_)
        | DrcPanelMsg::TileCleared
        | DrcPanelMsg::GroupToggled(_)
        | DrcPanelMsg::BaseRulesToggled
        | DrcPanelMsg::RowEntered(_)
        | DrcPanelMsg::RowLeft(_)) => {
            apply_drc_view(&mut app.ui_state.validation_panels.drc, view_event);
            None
        }
    };
    if let Some(why) = refused {
        let line = t!(app.ui_state.i18n, ids::DRC_PANEL_REFUSED, "why" => why);
        crate::diagnostics::log_warning(line.into_string());
    }
    app.refresh_panel_ctx();
    follow
}

fn start_drc_waiver(app: &mut Signex, key: String) -> Task<Message> {
    app.ui_state.validation_panels.drc.selected = Some(key.clone());
    let drafts = &app.interaction_state.pcb_drc_waive_draft;
    if drafts.as_ref().is_some_and(|d| d.key == key) {
        return Task::none();
    }
    let ask = app.ask_user_identity();
    let identity = &app.ui_state.validation_panels.identity;
    app.interaction_state.pcb_drc_waive_draft = Some(DrcWaiveDraft {
        key,
        author: identity.author(),
        awaits_identity: matches!(identity, UserIdentity::Asking),
        ..DrcWaiveDraft::default()
    });
    ask
}

fn confirm_drc_waiver(app: &mut Signex, path: &Path) -> Option<String> {
    let draft = app.interaction_state.pcb_drc_waive_draft.clone()?;
    if draft.awaits_identity {
        return None;
    }
    if draft.reason.is_empty() {
        if let Some(open) = app.interaction_state.pcb_drc_waive_draft.as_mut() {
            open.blank = true;
        }
        return None;
    }
    let text = DrcWaiverText {
        note: draft.reason.text(),
        author: draft.author.clone(),
    };
    let refused = app.set_drc_waiver(path, &draft.key, Some(text)).err();
    if refused.is_none() {
        app.interaction_state.pcb_drc_waive_draft = None;
    }
    refused
}

fn open_rules_at(app: &mut Signex, domain: Domain, rule: Option<String>) -> Task<Message> {
    let Some(project_id) = app.rules_project_for(None) else {
        crate::diagnostics::log_info("Rules: no project is open");
        return Task::none();
    };
    // A window cannot open a tab inside its swap: its board named the
    // project, and the tab opens on the main window.
    if app.interaction_state.acting_window.is_some() {
        let open = crate::app::RulesTabMsg::OpenedAt {
            project_id,
            domain,
            rule,
        };
        return Task::done(Message::Project(crate::app::ProjectMsg::Rules(open)));
    }
    app.open_rules_on(project_id, domain, rule)
}

fn open_rules_on(
    app: &mut Signex,
    project_id: crate::app::state::ProjectId,
    domain: Domain,
    rule: Option<String>,
) -> Task<Message> {
    if app.document_state.project_by_id(project_id).is_none() {
        crate::diagnostics::log_info("Rules: that project is no longer open");
        return Task::none();
    }
    app.open_rules_tab(project_id);
    let task = app
        .dispatch_rules_tab_message(crate::app::RulesTabMsg::DomainPicked { project_id, domain });
    match rule {
        Some(rule) => Task::batch([task, app.select_rules_rule(project_id, rule)]),
        None => task,
    }
}

fn open_drc_rule(app: &mut Signex, rule: &str) -> Task<Message> {
    let kind = app
        .pcb_drc_panel()
        .and_then(|panel| panel.rows.into_iter().find(|row| row.rule == rule))
        .map(|row| row.kind);
    let domain = kind.map_or(Domain::Clearance, rules_domain_of);
    let name = rule
        .strip_prefix(signex_drc_dsl::table::RULE_ID_PREFIX)
        .map(str::to_string);
    app.open_rules_at(domain, name)
}

fn fill_drc_idle(
    app: &Signex,
    panel: &mut crate::panels::DrcPanel,
    pcb: &signex_types::pcb::PcbBoard,
) {
    panel.checked_clearance_mm = signex_drc::DrcRules::for_board(pcb, &[])
        .ok()
        .map(|rules| signex_drc::findings::mm(rules.clearance).to_string());
    if let Some((text, _)) = app
        .rules_project_for(None)
        .and_then(|id| app.rules_text_of(id))
    {
        let table = signex_drc_dsl::table::table(&text);
        panel.written_base_rules = crate::panels::BaseRule::ALL
            .into_iter()
            .filter(|rule| rule.is_written_in(&table))
            .collect();
    }
    let set = pcb.setup.as_ref().map_or(0.0, |setup| setup.clearance);
    if !set.is_finite() || set <= 0.0 {
        panel.default_clearance_mm = Some(format!("{:.1}", signex_drc::DEFAULT_CLEARANCE_MM));
        panel.written_clearance = panel
            .written_base_rules
            .contains(&crate::panels::BaseRule::Clearance);
    }
}

fn drc_results_board(app: &Signex, board: &Path) -> Result<(), String> {
    if app.active_tab_path().as_deref() == Some(board) && app.active_pcb().is_some() {
        Ok(())
    } else {
        Err(format!(
            "{} is not the board in view; the DRC results are the board in view's",
            board.display()
        ))
    }
}

fn show_drc_violation(app: &mut Signex, board: &Path, key: &str) -> Result<Value, String> {
    app.drc_results_board(board)?;
    let done = app
        .document_state
        .pcb_drc
        .done_for(board)
        .ok_or("the board has no DRC run yet; run `check_drc` or `run_drc` first")?;
    let violation = done
        .report
        .violations
        .iter()
        .find(|v| signex_drc::waiver_key(v) == key)
        .ok_or_else(|| format!("the last DRC run has no violation `{key}`"))?;
    let items = violation.items.clone();
    let rule = signex_drc::rule_id(violation).to_string();
    let (x, y) = (
        pcb_geom::nm_to_mm(violation.at.x),
        pcb_geom::nm_to_mm(violation.at.y),
    );
    // The answer's place is in the edit frame; the view centres on the
    // stored point.
    let origin = app.active_pcb().map(|pcb| pcb.options.origin);
    let at = origin.map(|origin| signex_drc::findings::edit_frame_mm(violation.at, origin));
    app.select_pcb_items(&items);
    let canvas = &mut app.interaction_state.pcb_canvas;
    // A queued fit would land afterwards and undo the centring.
    canvas.pending_fit.set(None);
    canvas.center_on_world(x as f32, y as f32);
    canvas.clear_bg_cache();
    canvas.clear_content_cache();
    Ok(json!({
        "board": board.display().to_string(),
        "id": key,
        "rule": rule,
        "items": items.iter().map(signex_drc::findings::item_id).collect::<Vec<_>>(),
        "at_mm": at,
    }))
}

fn set_drc_waiver(
    app: &mut Signex,
    board: &Path,
    key: &str,
    waiver: Option<DrcWaiverText>,
) -> Result<(), String> {
    let edit = app.document_state.drc_waiver_edit(board, key, waiver)?;
    let engine = (app.document_state.board_engine(board)).ok_or("the board is not open")?;
    let label = t!(app.ui_state.i18n, edit.label).into_string();
    let step = CheckedStep {
        label: &label,
        expected_revision: engine.revision(),
    };
    let before = app.drc_waiver_step_start(board);
    let patches = app
        .execute_board_commands(board, vec![edit.command], Some(step))
        .map_err(|e| e.to_string())?;
    app.keep_drc_over_run(board, before, &patches);
    Ok(())
}

/// A board before a step, for the DRC carry: the revision its results are
/// of and its options. An undo or redo, which makes no patches, keeps its
/// pours too: a step that changed a pour (its stored fill included)
/// changed copper the check reads (#4575).
pub(crate) struct DrcStepStart {
    from: u64,
    options: BoardOptions,
    zones: Option<Vec<Zone>>,
}

fn drc_waiver_step_start(app: &Signex, board: &Path) -> Option<DrcStepStart> {
    let from = app.document_state.pcb_revisions.get(board).copied()?;
    let now = app.document_state.board_engine(board)?.board();
    Some(DrcStepStart {
        from,
        options: now.options.clone(),
        zones: None,
    })
}

fn drc_history_step_start(app: &Signex, board: &Path) -> Option<DrcStepStart> {
    let start = drc_waiver_step_start(app, board)?;
    let now = app.document_state.board_engine(board)?.board();
    let zones = now.zones.clone();
    Some(DrcStepStart {
        zones: Some(zones),
        ..start
    })
}

fn carry_drc_over_waiver_step(app: &mut Signex, board: &Path, before: Option<DrcStepStart>) {
    let Some(start) = before else {
        return;
    };
    let Some(now) = app.document_state.pcb_board(board) else {
        return;
    };
    let same_pours = (start.zones).is_some_and(|zones| zones == now.zones);
    let options = start.options;
    if same_pours && now.options != options && checks_alike(options, &now.options) {
        carry_drc_from(app, board, start.from);
    }
}

fn keep_drc_over_run(
    app: &mut Signex,
    board: &Path,
    before: Option<DrcStepStart>,
    patches: &[BoardPatch],
) {
    let Some(DrcStepStart { from, options, .. }) = before else {
        return;
    };
    let Some(now) = app.document_state.pcb_board(board).map(|b| &b.options) else {
        return;
    };
    // A run that also changed an item (a pour's stored fill among them)
    // changed what the check reads (#4575).
    let options_only = (patches.iter()).all(|p| p.kind == BoardPatchKind::OptionsChanged);
    let is_same_plan = now.layout_plan == options.layout_plan;
    let is_kept = options_only
        && if *now == options {
            !patches.is_empty()
        } else {
            checks_alike(options, now)
        };
    if !is_kept {
        return;
    }
    carry_drc_from(app, board, from);
    // The edit made the panels say the results are stale. A step of the
    // layout plan leaves them to their next refresh.
    if is_same_plan {
        app.refresh_panel_ctx();
    }
}

/// Whether the check reads the same of `before` as of `now`: they differ at
/// most in the waivers and the layout plan.
fn checks_alike(before: BoardOptions, now: &BoardOptions) -> bool {
    BoardOptions {
        drc_waivers: now.drc_waivers.clone(),
        layout_plan: now.layout_plan.clone(),
        ..before
    } == *now
}

/// The DRC results of `board` at revision `from` are those of the board now.
fn carry_drc_from(app: &mut Signex, board: &Path, from: u64) {
    if let Some(to) = app.document_state.pcb_revisions.get(board).copied() {
        app.document_state.carry_pcb_drc_revision(board, from, to);
    }
}

/// Why the DRC results of `board` cannot be filtered: it is not open, or
/// it has no results yet. In view or not does not matter (#4119).
fn drc_results_of_open_board(app: &Signex, board: &Path) -> Result<(), String> {
    if app.document_state.pcb_board(board).is_none() {
        return Err(format!("{} is not open; open it first", board.display()));
    }
    if app.document_state.pcb_drc.done_for(board).is_none() {
        return Err(format!(
            "{} has no DRC results yet; run `run_drc` on it, or read its findings with `check_drc`",
            board.display()
        ));
    }
    Ok(())
}

/// A query: `filter` is the call's own, so the panel's filter, the view and
/// the selection stay as the person left them (#4119, ADR-0006 H4).
fn filter_drc_results(app: &Signex, board: &Path, filter: DrcFilter) -> Result<Value, String> {
    drc_results_of_open_board(app, board)?;
    let pcb = (app.document_state.pcb_board(board)).ok_or("the board is not open")?;
    let mut panel = app.pcb_drc_panel_all_for(board, pcb);
    panel.filter = filter;
    Ok(results_json(app, board, &panel))
}

#[cfg(test)]
fn drc_results_json(app: &Signex) -> Value {
    match (app.active_tab_path(), app.pcb_drc_panel_all()) {
        (Some(path), Some(panel)) => results_json(app, &path, &panel),
        _ => json!({ "ran": false }),
    }
}

/// `panel`'s rows for `board`, filtered; every finding counted, not only
/// the rows the panel lists.
fn results_json(app: &Signex, board: &Path, panel: &crate::panels::DrcPanel) -> Value {
    let rows: Vec<Value> = panel
        .rows
        .iter()
        .filter(|row| panel.filter.shows(row))
        .map(|row| row_json(row, row_at(app, board, row)))
        .collect();
    json!({
        "ran": panel.ran,
        "running": panel.running,
        "stale": panel.stale,
        "violations": panel.rows.len(),
        "waived": panel.rows.iter().filter(|r| r.waiver.is_some()).count(),
        "rows": rows,
    })
}

/// A tile, group heading, base-rule heading or row hover of the DRC panel:
/// view state only (#88).
fn apply_drc_view(view: &mut crate::panels::DrcView, msg: DrcPanelMsg) {
    match msg {
        DrcPanelMsg::TileToggled(category) => {
            view.category = (view.category != Some(category)).then_some(category);
        }
        DrcPanelMsg::TileCleared => view.category = None,
        DrcPanelMsg::GroupToggled(rule) => {
            if !view.collapsed.remove(&rule) {
                view.collapsed.insert(rule);
            }
        }
        DrcPanelMsg::BaseRulesToggled => view.base_rules_closed = !view.base_rules_closed,
        DrcPanelMsg::RowEntered(key) => view.hovered = Some(key),
        DrcPanelMsg::RowLeft(key) => {
            if view.hovered.as_deref() == Some(key.as_str()) {
                view.hovered = None;
            }
        }
        // Not view state: `handle_drc_panel` routes these itself.
        DrcPanelMsg::RowPicked(_)
        | DrcPanelMsg::FilterPicked(_)
        | DrcPanelMsg::WaivedShownToggled(_)
        | DrcPanelMsg::RuleOpened(_)
        | DrcPanelMsg::BaseRuleOpened(_)
        | DrcPanelMsg::MessagesShown
        | DrcPanelMsg::WaiveStarted(_)
        | DrcPanelMsg::ReasonActed(_)
        | DrcPanelMsg::WaiveConfirmed
        | DrcPanelMsg::WaiveCancelled
        | DrcPanelMsg::Unwaived(_) => {}
    }
}

/// The Rules tab domain that holds the rule a violation kind breaks: the
/// catalog domain holding most of the limits it checks (ties to the
/// first's); Clearance for a kind no written limit sets (an unconnected
/// link, a keepout). A part outside its room opens Placement: its rule is
/// set on the room, not in the Rules tab (#2457; Caner, 2026-11-21). A
/// length finding opens High Speed, where the matched length rules are
/// (#4365).
pub(crate) fn rules_domain_of(kind: signex_drc::ViolationKind) -> Domain {
    use signex_drc::ViolationKind as K;
    match kind {
        K::PartOutsideRoom => return Domain::Placement,
        K::MatchedLength | K::MatchedLengthSkew | K::MatchedLengthUnrouted => {
            return Domain::HighSpeed;
        }
        _ => {}
    }
    signex_drc_dsl::table::catalog::domain_of_limits(kind.limits()).unwrap_or(Domain::Clearance)
}

/// Where `row`'s finding is, `[x, y]` mm text as the panel words it, in the
/// edit frame of `board` (`docs/CLI.md`, "Board coordinates"); the row
/// itself keeps the stored point the canvas zooms to.
fn row_at(app: &Signex, board: &Path, row: &DrcRow) -> Value {
    row_at_mm(app, board, row).map_or(Value::Null, |[x, y]| {
        json!([format!("{x:.3}"), format!("{y:.3}")])
    })
}

/// [`row_at`] as numbers; `None` when the board or its run is gone.
fn row_at_mm(app: &Signex, board: &Path, row: &DrcRow) -> Option<[f64; 2]> {
    let pcb = app.document_state.pcb_board(board)?;
    let done = app.document_state.pcb_drc.done_for(board)?;
    let v = done.report.violations.get(row.index)?;
    Some(signex_drc::findings::edit_frame_mm(
        v.at,
        pcb.options.origin,
    ))
}

/// One shown row: its key, rule, severity, nets, place `at`, layers and
/// waiver.
fn row_json(row: &DrcRow, at: Value) -> Value {
    let layers: Vec<String> = row
        .layers
        .iter()
        .map(|layer| pcb_layer_token(PcbLayer::Copper(*layer)))
        .collect();
    json!({
        "id": row.key,
        "rule": row.rule,
        "severity": row.severity,
        "nets": [row.a, row.b],
        "measured_mm": row.measured_mm,
        "required_mm": row.required_mm,
        "at_mm": at,
        "layers": layers,
        "objects": row.objects,
        "waiver": row.waiver,
    })
}

#[cfg(test)]
mod domain_tests {
    use super::rules_domain_of;
    use signex_drc::ViolationKind;
    use signex_drc_dsl::table::catalog::Domain;

    /// Keep parts inside is set on the room, not in the Rules tab, so its
    /// finding opens the Rules tab at Placement, where courtyard overlap is,
    /// and not the Clearance fallback (Caner, 2026-11-21).
    #[test]
    fn a_part_outside_its_room_opens_the_rules_at_placement() {
        assert_eq!(
            rules_domain_of(ViolationKind::PartOutsideRoom),
            Domain::Placement
        );
        assert_ne!(
            signex_drc_dsl::table::catalog::domain_of_limits(
                ViolationKind::PartOutsideRoom.limits()
            ),
            Some(Domain::Placement),
            "the special case is needed: no Rules-tab limit leads there"
        );
    }
}
