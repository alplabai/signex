//! Refresh prices in the BOM Studio tab (#2793): the distributors are asked,
//! off the update thread, for the parts the tab's lines use; the library's
//! atomic price write keeps what was fetched, and the tab builds again so
//! the lines, the caption time and the footer read the new cache.
//!
//! A Fixed pick is never touched here: the refresh only writes the price
//! cache, and a pick names its cell by MPN and distributor. A cell that went
//! out of stock shows as a line issue on the next build.

mod job;
mod lines;
mod plan;
mod view;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use iced::Task;
use signex_i18n::{ids, t};
use signex_library::ports::RowsToRefresh;

use job::ReadyLibrary;
pub use job::RefreshOutcome;
pub(super) use job::run_plan;
pub use lines::message_lines;
#[cfg(test)]
pub use plan::LibraryTarget;
#[cfg(test)]
pub(crate) use plan::PLANS_BUILT;
pub use plan::RefreshPlan;
pub(super) use view::button;

use super::msg::BomStudioMsg;
use super::state::BomStudioTab;
use crate::app::distributor_port::price_refresh;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::library::bom_refresh_run::BomRefreshRun;
use crate::library::pricing::{LineLevel, SetOnDrop};
use crate::library::refresh::RefreshFollowUp;
use crate::persist::SaveClaim;

/// What happened in a refresh.
#[derive(Debug, Clone)]
pub enum RefreshMsg {
    /// Refresh prices was pressed in `ProjectId`'s tab.
    Pressed(ProjectId),
    /// The job off the update thread finished.
    Finished {
        project_id: ProjectId,
        outcome: Arc<Result<RefreshOutcome, String>>,
    },
    /// The libraries that took new prices were read again.
    Reloaded(ProjectId),
}

impl From<RefreshMsg> for Message {
    fn from(msg: RefreshMsg) -> Self {
        Message::from(BomStudioMsg::Refresh(msg))
    }
}

/// Whether a press starts a refresh: there are lines to refresh, and none
/// is running.
pub fn can_start(tab: &BomStudioTab) -> bool {
    !tab.refreshing && tab.built.is_some()
}

impl Signex {
    pub(crate) fn dispatch_bom_refresh(&mut self, msg: RefreshMsg) -> Task<Message> {
        dispatch_bom_refresh(self, msg)
    }

    fn bom_refresh_pressed(&mut self, id: ProjectId) -> Task<Message> {
        bom_refresh_pressed(self, id)
    }

    /// The job is over: say what happened, then read the libraries that took
    /// prices and build the tab again. A run that wrote nothing leaves the
    /// cache, and so the tab, as it was.
    fn bom_refresh_finished(
        &mut self,
        id: ProjectId,
        outcome: &Arc<Result<RefreshOutcome, String>>,
    ) -> Task<Message> {
        bom_refresh_finished(self, id, outcome)
    }

    fn log_bom_refresh(&mut self, level: LineLevel, line: String) {
        log_bom_refresh(self, level, line)
    }
}

fn dispatch_bom_refresh(app: &mut Signex, msg: RefreshMsg) -> Task<Message> {
    match msg {
        RefreshMsg::Pressed(id) => app.bom_refresh_pressed(id),
        RefreshMsg::Finished {
            project_id,
            outcome,
        } => app.bom_refresh_finished(project_id, &outcome),
        RefreshMsg::Reloaded(id) => {
            if let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) {
                tab.refreshing = false;
            }
            app.request_bom_studio_build(id)
        }
    }
}

fn bom_refresh_pressed(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(tab) = app.document_view.bom_studio_tabs.get(&id) else {
        return Task::none();
    };
    // A second press while one runs is ignored.
    if !can_start(tab) {
        return Task::none();
    }
    // Refused before the plan is built: a busy press reads nothing.
    if app.library.pricing_refresh.is_some() || app.library.bom_refresh.is_some() {
        app.log_bom_refresh(
            LineLevel::Warning,
            t!(app.ui_state.i18n, ids::BOM_STUDIO_REFRESH_BUSY).into_string(),
        );
        return Task::none();
    }
    let Some(tab) = app.document_view.bom_studio_tabs.get(&id) else {
        return Task::none();
    };
    let source = app.document_state.bom_source(id);
    let alternates = source
        .map(|source| app.bom_alternates_of(&source))
        .unwrap_or_default();
    let lines = tab.model().map(|model| model.lines.as_slice());
    let mut plan = RefreshPlan::of(lines.unwrap_or_default(), &alternates, &app.library);
    // The port opens the library itself, bypassing the mount's read-only
    // wrapper, so a library that refuses writes is left out (said in
    // Messages by the refusal).
    plan.libraries
        .retain(|target| !app.refuse_read_only_write(&target.path));
    if plan.is_empty() {
        let line = t!(app.ui_state.i18n, ids::BOM_STUDIO_REFRESH_NOTHING).into_string();
        app.log_bom_refresh(LineLevel::Info, line);
        return Task::none();
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let (libraries, claims) = admit_libraries(app, plan, &cancel);
    // Every library was refused, and each refusal was said.
    if libraries.is_empty() {
        return Task::none();
    }
    if let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) {
        tab.refreshing = true;
    }
    // Registered for quit and library close, as Refresh All Pricing is.
    let finished = Arc::new(AtomicBool::new(false));
    app.library.bom_refresh = Some(BomRefreshRun {
        libraries: libraries.iter().map(|l| l.path.clone()).collect(),
        cancel,
        finished: Arc::clone(&finished),
        claims,
    });
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _done = SetOnDrop(finished);
                run_plan(libraries)
            })
            .await
        },
        move |result| {
            Message::from(RefreshMsg::Finished {
                project_id: id,
                outcome: Arc::new(result),
            })
        },
    )
}

/// Admit each library of `plan` for the window: its refresh, stopped by
/// `cancel`, and the claims of those inside an open project. A refused one
/// is left out and named in Messages.
pub(super) fn admit_libraries(
    app: &mut Signex,
    plan: RefreshPlan,
    cancel: &Arc<AtomicBool>,
) -> (Vec<ReadyLibrary>, Vec<SaveClaim>) {
    let mut ready = Vec::new();
    let mut claims = Vec::new();
    for target in plan.libraries {
        let why = match app.permit_library_write(&target.path) {
            Ok(permit) => {
                let rows = RowsToRefresh::Only(target.rows.into_iter().collect());
                ready.push(ReadyLibrary {
                    refresh: price_refresh(app, &target.path, &permit, rows, cancel),
                    name: target.name,
                    path: target.path,
                });
                claims.extend(permit.claim);
                continue;
            }
            Err(why) => why,
        };
        let line = t!(
            app.ui_state.i18n,
            ids::BOM_STUDIO_REFRESH_LIBRARY_FAILED,
            "library" => target.name.clone(),
            "why" => why
        )
        .into_string();
        app.log_bom_refresh(LineLevel::Warning, line);
    }
    (ready, claims)
}

fn bom_refresh_finished(
    app: &mut Signex,
    id: ProjectId,
    outcome: &Arc<Result<RefreshOutcome, String>>,
) -> Task<Message> {
    app.library.bom_refresh = None;
    for (level, line) in message_lines(&app.ui_state.i18n, outcome) {
        app.log_bom_refresh(level, line);
    }
    let changed = lines::reload_paths(outcome);
    if changed.is_empty() {
        if let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) {
            tab.refreshing = false;
        }
        return Task::none();
    }
    let reloads: Vec<Task<Message>> = changed
        .iter()
        .map(|path| app.refresh_library_task(path, RefreshFollowUp::PricingSaved))
        .collect();
    Task::batch(reloads).chain(Task::done(Message::from(RefreshMsg::Reloaded(id))))
}

fn log_bom_refresh(app: &mut Signex, level: LineLevel, line: String) {
    match level {
        LineLevel::Info => crate::diagnostics::log_info(line),
        LineLevel::Warning => crate::diagnostics::log_warning(line),
    }
    app.sync_diagnostics_panel_ctx();
}
