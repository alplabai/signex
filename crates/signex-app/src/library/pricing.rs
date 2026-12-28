//! Refresh All Pricing: the pieces that sit between the menu row and the
//! distributor service (`crate::app::distributor_port`), which blocks on the
//! network and the library write lock, so it runs on a worker.
//! [`report_lines`] turns the outcome into the Messages-panel text.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use signex_library::PricingRefreshReport;

use crate::persist::SaveClaim;

/// The refresh being run: one at a time, so a distributor's rate limit is
/// shared by exactly one walker.
#[derive(Debug, Clone)]
pub struct PricingRefreshRun {
    pub library_path: PathBuf,
    /// Set to stop the walk before its next row and before its save.
    pub cancel: Arc<AtomicBool>,
    /// Set by the worker thread when it is completely done (saved or not), so
    /// a quitting app can wait for an in-flight save and commit to finish
    /// instead of exiting in the middle of one.
    pub finished: Arc<AtomicBool>,
    /// Counts the walk as saving its library until its end was handled.
    pub claim: Option<SaveClaim>,
}

/// Sets the flag when dropped, including on a panic.
pub struct SetOnDrop(pub Arc<AtomicBool>);

impl Drop for SetOnDrop {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Longest a quit waits for a pricing worker to wind down.
pub const QUIT_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

impl PricingRefreshRun {
    /// Block until every worker in `finished` is done or `limit` passes; true
    /// if all are done.
    pub fn wait_finished(finished: &[Arc<AtomicBool>], limit: std::time::Duration) -> bool {
        let start = std::time::Instant::now();
        while !finished
            .iter()
            .all(|flag| flag.load(std::sync::atomic::Ordering::SeqCst))
        {
            if start.elapsed() >= limit {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        true
    }
}

/// How loud a Messages-panel line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineLevel {
    Info,
    Warning,
}

/// Failed rows named one per line, then "and N more". A library of
/// thousands of SKU-less rows must not flood the panel.
pub const MAX_ROW_LINES: usize = 100;

/// The Messages-panel lines for a finished refresh: one warning per failed
/// row (capped at [`MAX_ROW_LINES`]), then the summary.
pub fn report_lines(library_name: &str, report: &PricingRefreshReport) -> Vec<(LineLevel, String)> {
    let mut lines = Vec::new();
    for failure in report.failures.iter().take(MAX_ROW_LINES) {
        lines.push((
            LineLevel::Warning,
            format!("Pricing {library_name}: {}", failure.message()),
        ));
    }
    let hidden = report.failures.len().saturating_sub(MAX_ROW_LINES);
    if hidden > 0 {
        lines.push((
            LineLevel::Warning,
            format!("Pricing {library_name}: and {hidden} more failed rows"),
        ));
    }
    for dropped in &report.store.dropped {
        lines.push((
            LineLevel::Warning,
            format!(
                "Pricing {library_name}: {} / {} not stored: {}",
                dropped.table, dropped.distributor, dropped.reason
            ),
        ));
    }
    let level = if report.failures.is_empty() && report.store.dropped.is_empty() {
        LineLevel::Info
    } else {
        LineLevel::Warning
    };
    lines.push((level, format!("{library_name}: {}", report.summary())));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    use signex_library::{FailureKind, RowFailure};

    #[test]
    fn report_lines_name_each_failure_then_the_summary() {
        let report = PricingRefreshReport {
            rows_considered: 3,
            failures: vec![RowFailure {
                table: "R".into(),
                internal_pn: "R-2".into(),
                distributor: Some("Mouser".into()),
                kind: FailureKind::Network,
                detail: "Mouser network: timed out".into(),
            }],
            ..Default::default()
        };
        let lines = report_lines("Parts", &report);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].0, LineLevel::Warning);
        assert_eq!(
            lines[0].1,
            "Pricing Parts: R / R-2: Mouser network: timed out (Mouser)"
        );
        assert_eq!(
            lines[1].1,
            "Parts: Pricing refresh: 0 updated, 1 failed (3 rows)"
        );
    }

    #[test]
    fn report_lines_cap_the_per_row_flood() {
        let failures = (0..MAX_ROW_LINES + 7)
            .map(|i| RowFailure {
                table: "R".into(),
                internal_pn: format!("R-{i}"),
                distributor: None,
                kind: FailureKind::NoSku,
                detail: "no distributor SKU on this row".into(),
            })
            .collect();
        let report = PricingRefreshReport {
            failures,
            ..Default::default()
        };
        let lines = report_lines("Parts", &report);
        assert_eq!(
            lines.len(),
            MAX_ROW_LINES + 2,
            "rows + 'and N more' + summary"
        );
        assert!(lines[MAX_ROW_LINES].1.ends_with("and 7 more failed rows"));
    }

    #[test]
    fn the_quit_wait_blocks_until_the_worker_finishes_and_gives_up_at_the_limit() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let finished = Arc::new(AtomicBool::new(false));
        let flipper = {
            let finished = Arc::clone(&finished);
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(150));
                finished.store(true, Ordering::SeqCst);
            })
        };
        let start = std::time::Instant::now();
        assert!(PricingRefreshRun::wait_finished(
            std::slice::from_ref(&finished),
            std::time::Duration::from_secs(5)
        ));
        assert!(
            start.elapsed() >= std::time::Duration::from_millis(100),
            "returned before the worker finished"
        );
        flipper.join().unwrap();
        let never = Arc::new(AtomicBool::new(false));
        assert!(!PricingRefreshRun::wait_finished(
            std::slice::from_ref(&never),
            std::time::Duration::from_millis(60)
        ));
    }

    #[test]
    fn a_clean_run_reports_at_info() {
        let lines = report_lines("Parts", &PricingRefreshReport::default());
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].0, LineLevel::Info);
    }
}
