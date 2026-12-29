//! Refresh All Pricing: start the background walk, refuse a second one, and
//! report the outcome in the Messages panel.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use iced::Task;

use signex_library::ports::RowsToRefresh;

use super::*;
use crate::app::distributor_port::price_refresh;
use crate::library::pricing::{LineLevel, PricingRefreshRun, QUIT_WAIT, SetOnDrop, report_lines};
use crate::library::refresh::RefreshFollowUp;

impl Signex {
    /// Menu entry point. `update` only validates and spawns; the network and
    /// the library write lock stay on the blocking thread.
    pub(crate) fn start_pricing_refresh(
        &mut self,
        row: crate::app::LibraryRowRef,
    ) -> Task<Message> {
        start_pricing_refresh(self, row)
    }

    /// The walk is over: free the slot, report, and re-read the library so
    /// the new prices show.
    pub(super) fn handle_pricing_refresh_finished(
        &mut self,
        library_path: PathBuf,
        outcome: Arc<Result<signex_library::PricingRefreshReport, String>>,
    ) -> Task<Message> {
        handle_pricing_refresh_finished(self, library_path, outcome)
    }

    /// Quit path: stop the pricing walk and the BOM Studio refresh, and wait
    /// (briefly) for their workers, so the app never exits between a library
    /// write and its commit, which would leave `.git/index.lock` behind. A
    /// walk that has not started writing stops at its next check; one that is
    /// writing finishes first.
    pub(crate) fn wait_for_pricing_then(&mut self, next: Task<Message>) -> Task<Message> {
        wait_for_pricing_then(self, next)
    }
}

fn start_pricing_refresh(app: &mut Signex, row: crate::app::LibraryRowRef) -> Task<Message> {
    // The port opens the library itself, bypassing the mount's read-only
    // wrapper, so the guard has to sit here.
    if app.refuse_read_only_write(&row.root) {
        return Task::none();
    }
    let Some(library) = app.library.library_at(&row.root) else {
        crate::diagnostics::log_warning(format!(
            "Refresh All Pricing: {} is not open; open it first.",
            row.root.display()
        ));
        return Task::none();
    };
    let name = library.display_name.clone();
    if let Some(running) = &app.library.pricing_refresh {
        let which = running
            .library_path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| running.library_path.display().to_string());
        crate::diagnostics::log_warning(format!(
            "Refresh All Pricing refused for {name}: a pricing refresh of {which} is still running."
        ));
        return Task::none();
    }
    // A refusal is said there.
    let Ok(permit) = app.permit_library_write(&row.root) else {
        return Task::none();
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let refresh = price_refresh(app, &row.root, &permit, RowsToRefresh::All, &cancel);
    app.library.pricing_refresh = Some(PricingRefreshRun {
        library_path: row.root.clone(),
        cancel,
        finished: Arc::clone(&finished),
        claim: permit.claim,
    });
    crate::diagnostics::log_info(format!("Refresh All Pricing started for {name}."));
    let path = row.root;
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _done = SetOnDrop(finished);
                refresh.refreshed(&name)
            })
            .await
            .unwrap_or_else(|e| Err(format!("pricing worker panicked: {e}")))
        },
        move |outcome| {
            Message::Library(LibraryMessage::PricingRefreshFinished {
                library_path: path.clone(),
                outcome: Arc::new(outcome),
            })
        },
    )
}

fn handle_pricing_refresh_finished(
    app: &mut Signex,
    library_path: PathBuf,
    outcome: Arc<Result<signex_library::PricingRefreshReport, String>>,
) -> Task<Message> {
    app.library.pricing_refresh = None;
    let name = app
        .library
        .library_at(&library_path)
        .map(|l| l.display_name.clone())
        .unwrap_or_else(|| library_path.display().to_string());
    match outcome.as_ref() {
        Ok(report) => {
            for (level, line) in report_lines(&name, report) {
                match level {
                    LineLevel::Info => crate::diagnostics::log_info(line),
                    LineLevel::Warning => crate::diagnostics::log_warning(line),
                }
            }
        }
        Err(reason) => crate::diagnostics::log_warning(format!(
            "Refresh All Pricing failed for {name}: {reason}"
        )),
    }
    if app.library.library_at(&library_path).is_some() {
        return app.refresh_library_task(&library_path, RefreshFollowUp::PricingSaved);
    }
    Task::none()
}

fn wait_for_pricing_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    app.library.cancel_pricing_refresh();
    let finished = app.library.refresh_finished_flags();
    if finished.is_empty() {
        return next;
    }
    Task::perform(
        async move {
            let joined = crate::io_ports::worker::run_job(move || {
                PricingRefreshRun::wait_finished(&finished, QUIT_WAIT)
            })
            .await;
            crate::app::worker_join::wait_finished("Quit: price refresh wait", joined)
        },
        |finished| {
            if !finished {
                crate::diagnostics::log_warning(format!(
                    "Quit: a price refresh was still saving after {} s; exiting anyway.",
                    QUIT_WAIT.as_secs()
                ));
            }
            Message::noop()
        },
    )
    .chain(next)
}
