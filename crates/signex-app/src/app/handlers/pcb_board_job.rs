//! The board job of the board in view (#3971): its pour fills, ratsnest
//! and connection counts are worked out off the update loop. The end of
//! every `update` starts the job the board in view owes
//! ([`Signex::sync_board_work`]); its message lands it
//! ([`Signex::handle_board_work_done`]). Until then the canvas draws the
//! board with the copper last held for it, the status bar says the pours
//! are updating, and a Repour's report and a route's ratsnest split wait.

use std::path::Path;
use std::sync::Arc;

use iced::Task;
use pcb_geom::EdgeGaps;
use signex_i18n::{ids, t};
use signex_types::pcb::PcbBoard;

use crate::app::state::{BoardWorked, Landed, RatsnestKey};
use crate::app::{Message, PcbMsg, Signex, TabKind};

impl Signex {
    /// The board revision the board job works for, and the key the canvas
    /// draws the board in view by: the active tab's, when that is a board
    /// or its Polygon Manager and the board is loaded.
    pub(crate) fn active_board_work_key(&self) -> Option<RatsnestKey> {
        active_board_work_key(self)
    }

    /// Whether the fills of the board at `path` are owed by the job of the
    /// board in view.
    pub(crate) fn board_work_pending_on(&self, path: &Path) -> bool {
        board_work_pending_on(self, path)
    }

    /// Whether the job of the board at `path`, the board in view, failed:
    /// its fills are unavailable until a Repour (#3971).
    pub(crate) fn board_work_failed_on(&self, path: &Path) -> bool {
        board_work_failed_on(self, path)
    }

    /// Whether the fills of the board in view are owed by its job.
    pub(crate) fn active_board_work_pending(&self) -> bool {
        active_board_work_pending(self)
    }

    /// [`Self::active_board_work_pending`] for the panels of the window
    /// being refreshed: an undocked window's board is owed only while a
    /// job for its revision runs, since jobs run for the main window's.
    pub(crate) fn panel_board_work_pending(&self) -> bool {
        panel_board_work_pending(self)
    }

    /// Start the job the board in view owes, if none for that board is in
    /// flight; nothing where the work runs inline.
    pub(crate) fn sync_board_work(&mut self) -> Task<Message> {
        sync_board_work(self, None)
    }

    /// The edge gaps the board of `key` keeps now (#4299), worked out again
    /// only when its revision or rules moved; what is held of that revision
    /// with other gaps is dropped, so a rule edit refills it (#4389). `None`
    /// for a board that is not open.
    pub(crate) fn follow_edge_gaps(&mut self, key: &RatsnestKey) -> Option<Arc<EdgeGaps>> {
        follow_edge_gaps(self, key)
    }

    /// The edge gaps `board`, the open board at `path`, keeps now: those
    /// held for it when they were worked out from its current revision and
    /// rules, else worked out here without keeping them. A query reads
    /// this, so it compiles the rules only when nothing current is held.
    pub(crate) fn pour_edge_gaps_now(&self, path: &Path, board: &PcbBoard) -> Arc<EdgeGaps> {
        pour_edge_gaps_now(self, path, board)
    }

    /// Start the job of `key` (a board and its revision, in view or not),
    /// if none for that board is in flight: a query waits for its counts.
    pub(crate) fn start_board_work_for(&mut self, key: RatsnestKey) -> Task<Message> {
        start_board_work_for(self, key)
    }

    /// Land job `job` of `key`: installed and drawn when that revision is
    /// still in view, else only its counts kept. A failed job says so once
    /// in Messages and keeps the last fills; Repour tries again. The
    /// queries waiting on the board are answered or wait on.
    pub(crate) fn handle_board_work_done(
        &mut self,
        key: RatsnestKey,
        job: u64,
        result: Result<Arc<BoardWorked>, String>,
    ) -> Task<Message> {
        handle_board_work_done(self, key, job, result)
    }

    /// The board in view after its job landed: drawn again with the copper
    /// held, its route split, nets and pours read again.
    fn after_board_work_landed(&mut self) {
        after_board_work_landed(self)
    }

    /// The status bar's note while the job of the board `window` shows is
    /// owed.
    pub(crate) fn board_work_status(&self, window: iced::window::Id) -> Option<String> {
        board_work_status(self, window)
    }
}

fn active_board_work_key(app: &Signex) -> Option<RatsnestKey> {
    let docs = &app.document_state;
    let tab = docs.tabs.get(docs.active_tab)?;
    if !matches!(tab.kind, TabKind::Pcb | TabKind::PolygonManager) {
        return None;
    }
    docs.pcb_board(&tab.path)?;
    let revision = *docs.pcb_revisions.get(&tab.path)?;
    Some((tab.path.clone(), revision))
}

fn board_work_pending_on(app: &Signex, path: &Path) -> bool {
    app.active_board_work_key()
        .filter(|key| key.0 == path)
        .is_some_and(|key| app.interaction_state.pcb_ratsnest.is_pending(&key))
}

fn board_work_failed_on(app: &Signex, path: &Path) -> bool {
    app.active_board_work_key()
        .filter(|key| key.0 == path)
        .is_some_and(|key| app.interaction_state.pcb_ratsnest.job_failed(&key))
}

fn active_board_work_pending(app: &Signex) -> bool {
    app.active_board_work_key()
        .is_some_and(|key| app.interaction_state.pcb_ratsnest.is_pending(&key))
}

fn panel_board_work_pending(app: &Signex) -> bool {
    if app.interaction_state.acting_window.is_none() {
        return app.active_board_work_pending();
    }
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    app.active_board_work_key()
        .is_some_and(|key| ratsnest.is_pending(&key) && ratsnest.job_runs_for(&key))
}

fn start_board_work_for(app: &mut Signex, key: RatsnestKey) -> Task<Message> {
    sync_board_work(app, Some(key))
}

fn pour_edge_gaps_now(app: &Signex, path: &Path, board: &PcbBoard) -> Arc<EdgeGaps> {
    let docs = &app.document_state;
    let revision = app.board_revision(path);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    ratsnest
        .gaps_now(path, |inputs| docs.gap_inputs_are(path, revision, inputs))
        .unwrap_or_else(|| Arc::new(docs.board_pour_edge_gaps(path, board)))
}

fn follow_edge_gaps(app: &mut Signex, key: &RatsnestKey) -> Option<Arc<EdgeGaps>> {
    let docs = &app.document_state;
    let ratsnest = &mut app.interaction_state.pcb_ratsnest;
    let held = ratsnest.gaps_now(&key.0, |inputs| docs.gap_inputs_are(&key.0, key.1, inputs));
    let gaps = match held {
        Some(gaps) => gaps,
        None => {
            let board = docs.pcb_board(&key.0)?;
            let gaps = Arc::new(docs.board_pour_edge_gaps(&key.0, board));
            let inputs = docs.gap_inputs(&key.0, key.1);
            ratsnest.keep_gaps_now(key.0.clone(), inputs, Arc::clone(&gaps));
            gaps
        }
    };
    ratsnest.follow_gaps(key, &gaps);
    Some(gaps)
}

fn sync_board_work(app: &mut Signex, wanted: Option<RatsnestKey>) -> Task<Message> {
    let Some(key) = wanted.or_else(|| app.active_board_work_key()) else {
        return Task::none();
    };
    if app.interaction_state.pcb_ratsnest.runs_inline() {
        return Task::none();
    }
    // The rules are compiled again only when the board or its rules moved.
    let Some(gaps) = app.follow_edge_gaps(&key) else {
        return Task::none();
    };
    let ratsnest = &mut app.interaction_state.pcb_ratsnest;
    let Some(board) = app.document_state.pcb_board(&key.0) else {
        return Task::none();
    };
    let Some(job) = ratsnest.start_job(&key, board) else {
        return Task::none();
    };
    let job = job.keeping_edges((*gaps).clone());
    let id = job.id();
    // Held by the task, then its message: a task dropped unlanded (a
    // driver past its time budget) frees the board's slot.
    let Some(ticket) = (app.interaction_state.pcb_ratsnest).job_ticket(&key.0) else {
        return Task::none();
    };
    Task::perform(
        async move {
            let result = crate::io_ports::worker::run_pure(move || job.run()).await;
            (result.map(Arc::new), ticket)
        },
        move |(result, ticket)| {
            Message::Pcb(PcbMsg::BoardWorkDone {
                key,
                job: id,
                result,
                ticket,
            })
        },
    )
}

fn handle_board_work_done(
    app: &mut Signex,
    key: RatsnestKey,
    job: u64,
    result: Result<Arc<BoardWorked>, String>,
) -> Task<Message> {
    let active = app.active_board_work_key();
    let ratsnest = &mut app.interaction_state.pcb_ratsnest;
    let landed = ratsnest.land_job(active.as_ref(), key.clone(), job, result);
    let failure = match &landed {
        Landed::Failed(reason) => Some(reason.as_str()),
        Landed::Installed | Landed::Dropped => None,
    };
    let answered = app.answer_unrouted_queries(&key, failure);
    match landed {
        Landed::Dropped => {}
        Landed::Installed => {
            app.after_board_work_landed();
            if let Some(only) = (app.interaction_state.pcb_ratsnest).take_owed_report(&key.0) {
                app.report_pours(&key.0, only.as_ref());
            }
        }
        Landed::Failed(reason) => {
            if active.as_ref() != Some(&key) {
                // A revision no longer in view: the job of the one in
                // view runs next, and a report owed waits for it.
                return answered;
            }
            // A report owed for this board: its fills are unavailable.
            let owed = (app.interaction_state.pcb_ratsnest).take_owed_report(&key.0);
            let board = key.0.display().to_string();
            let line = t!(
                app.ui_state.i18n,
                ids::BOARD_STATUS_UPDATE_FAILED,
                "board" => board,
                "reason" => reason
            );
            crate::diagnostics::log_worded_warning(line.into_string());
            app.after_board_work_landed();
            if let Some(only) = owed {
                app.report_pours(&key.0, only.as_ref());
            }
        }
    }
    answered
}

fn after_board_work_landed(app: &mut Signex) {
    if app.has_active_pcb() {
        // The board is as the job saw it: a carry keeps its preview.
        app.sync_pcb_canvas_keeping_drag();
    }
    app.sync_route_ratsnest();
    app.document_view.panel_ctx.pcb_nets = app.pcb_nets_summary();
    app.refresh_polygon_facts();
}

fn board_work_status(app: &Signex, window: iced::window::Id) -> Option<String> {
    let (path, _) = app.status_board_target(window)?;
    app.board_work_pending_on(&path)
        .then(|| t!(app.ui_state.i18n, ids::BOARD_STATUS_UPDATING).into_string())
}
