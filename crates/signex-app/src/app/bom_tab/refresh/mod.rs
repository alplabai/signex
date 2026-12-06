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

use iced::Task;
use signex_i18n::{ids, t};

pub use job::{RefreshOutcome, run_plan};
pub use lines::message_lines;
#[cfg(test)]
pub use plan::LibraryTarget;
pub use plan::RefreshPlan;
pub(super) use view::button;

use super::msg::BomStudioMsg;
use super::state::BomStudioTab;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::library::bom_refresh_run::BomRefreshRun;
use crate::library::pricing::{LineLevel, PricingRefreshRun, QUIT_WAIT, SetOnDrop, resolve_client};
use crate::library::refresh::RefreshFollowUp;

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
        match msg {
            RefreshMsg::Pressed(id) => self.bom_refresh_pressed(id),
            RefreshMsg::Finished {
                project_id,
                outcome,
            } => self.bom_refresh_finished(project_id, &outcome),
            RefreshMsg::Reloaded(id) => {
                if let Some(tab) = self.document_view.bom_studio_tabs.get_mut(&id) {
                    tab.refreshing = false;
                }
                self.request_bom_studio_build(id)
            }
        }
    }

    fn bom_refresh_pressed(&mut self, id: ProjectId) -> Task<Message> {
        let Some(tab) = self.document_view.bom_studio_tabs.get(&id) else {
            return Task::none();
        };
        // A second press while one runs is ignored.
        if !can_start(tab) {
            return Task::none();
        }
        let source = self.project_bom_source(id);
        let alternates = source
            .map(|source| self.bom_alternates_of(&source))
            .unwrap_or_default();
        let lines = tab.model().map(|model| model.lines.as_slice());
        let mut plan = RefreshPlan::of(lines.unwrap_or_default(), &alternates, &self.library);
        if self.library.pricing_refresh.is_some() || self.library.bom_refresh.is_some() {
            self.log_bom_refresh(
                LineLevel::Warning,
                t!(self.ui_state.i18n, ids::BOM_STUDIO_REFRESH_BUSY).into_string(),
            );
            return Task::none();
        }
        // The job opens its own adapter, bypassing the mount's read-only
        // wrapper, so a library that refuses writes is left out (said in
        // Messages by the refusal).
        plan.libraries
            .retain(|target| !self.refuse_read_only_write(&target.path));
        if plan.is_empty() {
            let line = t!(self.ui_state.i18n, ids::BOM_STUDIO_REFRESH_NOTHING).into_string();
            self.log_bom_refresh(LineLevel::Info, line);
            return Task::none();
        }
        if let Some(tab) = self.document_view.bom_studio_tabs.get_mut(&id) {
            tab.refreshing = true;
        }
        // Registered for quit and library close, as Refresh All Pricing is.
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let finished = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.library.bom_refresh = Some(BomRefreshRun {
            libraries: plan.libraries.iter().map(|t| t.path.clone()).collect(),
            cancel: Arc::clone(&cancel),
            finished: Arc::clone(&finished),
        });
        let enabled = self.library.settings.preferred_order.clone();
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || {
                    let _done = SetOnDrop(finished);
                    run_plan(&plan, &mut |name| resolve_client(name, &enabled), &cancel)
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

    /// The job is over: say what happened, then read the libraries that took
    /// prices and build the tab again. A run that wrote nothing leaves the
    /// cache, and so the tab, as it was.
    fn bom_refresh_finished(
        &mut self,
        id: ProjectId,
        outcome: &Arc<Result<RefreshOutcome, String>>,
    ) -> Task<Message> {
        self.library.bom_refresh = None;
        for (level, line) in message_lines(&self.ui_state.i18n, outcome) {
            self.log_bom_refresh(level, line);
        }
        let changed = lines::reload_paths(outcome);
        if changed.is_empty() {
            if let Some(tab) = self.document_view.bom_studio_tabs.get_mut(&id) {
                tab.refreshing = false;
            }
            return Task::none();
        }
        let reloads: Vec<Task<Message>> = changed
            .iter()
            .map(|path| self.refresh_library_task(path, RefreshFollowUp::PricingSaved))
            .collect();
        Task::batch(reloads).chain(Task::done(Message::from(RefreshMsg::Reloaded(id))))
    }

    /// Quit path: wait (briefly) for the refresh worker, so the app never
    /// exits between its library write and its commit. The caller has
    /// already cancelled it, so a run that has not begun writing stops at its
    /// next check; one that is writing finishes first.
    pub(crate) fn wait_for_bom_refresh_then(&mut self, next: Task<Message>) -> Task<Message> {
        let Some(run) = &self.library.bom_refresh else {
            return next;
        };
        let finished = Arc::clone(&run.finished);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    PricingRefreshRun::wait_finished(&finished, QUIT_WAIT)
                })
                .await
                .unwrap_or(false)
            },
            |finished| {
                if !finished {
                    crate::diagnostics::log_warning(
                        "Quit: the BOM Studio price refresh was still saving after 5 s; exiting anyway.",
                    );
                }
                Message::noop()
            },
        )
        .chain(next)
    }

    fn log_bom_refresh(&mut self, level: LineLevel, line: String) {
        match level {
            LineLevel::Info => crate::diagnostics::log_info(line),
            LineLevel::Warning => crate::diagnostics::log_warning(line),
        }
        self.sync_diagnostics_panel_ctx();
    }
}
