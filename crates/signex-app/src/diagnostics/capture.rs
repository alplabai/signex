//! The Messages lines one piece of work logged (#3687): a [`Capture`]
//! collects every entry its own thread logs while it is open. Lines other
//! threads log, and lines logged before it began or after it finished, are
//! not in it, so an agent's reply never carries another request's, the
//! person's or a background job's lines. Captures nest: a line goes to every
//! capture open on its thread.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::marker::PhantomData;

use super::{DiagnosticEntry, MAX_DIAGNOSTIC_ENTRIES};
use crate::ignore::IgnoreResult;

thread_local! {
    static OPEN: RefCell<Vec<(u64, VecDeque<DiagnosticEntry>)>> = const { RefCell::new(Vec::new()) };
    static NEXT_CAPTURE: Cell<u64> = const { Cell::new(0) };
}

/// The lines this thread logs from [`Capture::begin`] until
/// [`Capture::finish`]. One dropped unfinished stops and drops its lines.
#[must_use = "a capture collects lines until it is finished"]
pub struct Capture {
    id: u64,
    /// Bound to the thread whose lines it collects.
    _thread: PhantomData<*const ()>,
}

impl Capture {
    /// Start collecting this thread's lines.
    pub fn begin() -> Self {
        let id = NEXT_CAPTURE.with(|next| {
            next.set(next.get() + 1);
            next.get()
        });
        OPEN.with(|open| open.borrow_mut().push((id, VecDeque::new())));
        Self {
            id,
            _thread: PhantomData,
        }
    }

    /// Stop collecting: the lines, oldest first. Like the ring, it keeps the
    /// newest [`MAX_DIAGNOSTIC_ENTRIES`].
    pub fn finish(self) -> Vec<DiagnosticEntry> {
        // `Drop` closes it again right after: a closed id is no longer open,
        // so that second close finds nothing and does nothing.
        close(self.id)
    }
}

#[cfg(test)]
impl Capture {
    /// The lines so far, oldest first, while it goes on collecting (#4130).
    pub(crate) fn lines(&self) -> Vec<DiagnosticEntry> {
        OPEN.with(|open| {
            (open.borrow().iter())
                .find(|(open_id, _)| *open_id == self.id)
                .map(|(_, lines)| lines.iter().cloned().collect())
                .unwrap_or_default()
        })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        close(self.id);
    }
}

/// Close the capture `id`, wherever it stands among the open ones, and take
/// its lines (none once it is closed).
fn close(id: u64) -> Vec<DiagnosticEntry> {
    OPEN.try_with(|open| {
        let mut open = open.borrow_mut();
        let at = open.iter().position(|(open_id, _)| *open_id == id);
        at.map(|at| Vec::from(open.remove(at).1))
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

/// Give `entry`, just logged on this thread, to every capture open here.
pub(super) fn record(entry: &DiagnosticEntry) {
    OPEN.try_with(|open| {
        for (_, lines) in open.borrow_mut().iter_mut() {
            if lines.len() == MAX_DIAGNOSTIC_ENTRIES {
                lines.pop_front();
            }
            lines.push_back(entry.clone());
        }
    })
    .ignore("the thread is exiting: no capture is open");
}

/// Run `log`, whose lines are the person's: they reach Messages and no
/// capture open on this thread.
pub(super) fn outside(log: impl FnOnce()) {
    let open = OPEN.take();
    log();
    OPEN.set(open);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line for the person logged during a request is in Messages, not in
    /// the request's lines; the request goes on collecting after it.
    #[test]
    fn a_line_for_the_person_reaches_messages_and_no_capture() {
        let _ = crate::diagnostics::init_logging();
        let capture = Capture::begin();
        crate::diagnostics::log_worded_warning_for_person("capture-2326 for the person");
        crate::diagnostics::log_warning("capture-2326 this request");

        assert_eq!(said(&capture.finish()), ["capture-2326 this request"]);
        let shown = crate::diagnostics::logged_count("capture-2326 for the person");
        assert_eq!(shown, 1);
    }

    fn said(lines: &[DiagnosticEntry]) -> Vec<&str> {
        lines.iter().map(|line| line.message.as_str()).collect()
    }

    /// #3687: two requests whose lines interleave on one thread (one waits
    /// across updates while the other runs) each keep only their own.
    #[test]
    fn interleaved_captures_each_keep_only_their_own_lines() {
        let _ = crate::diagnostics::init_logging();
        let first = Capture::begin();
        crate::diagnostics::log_warning("capture-3687 first, before");
        let first_before = first.finish();
        let second = Capture::begin();
        crate::diagnostics::log_warning("capture-3687 second");
        let second = second.finish();
        crate::diagnostics::log_warning("capture-3687 the person");
        let first = Capture::begin();
        crate::diagnostics::log_warning("capture-3687 first, after");
        let first_after = first.finish();

        assert_eq!(said(&first_before), ["capture-3687 first, before"]);
        assert_eq!(said(&second), ["capture-3687 second"]);
        assert_eq!(said(&first_after), ["capture-3687 first, after"]);
    }

    /// A line another thread logs while a capture is open is not its.
    #[test]
    fn a_line_another_thread_logs_is_not_captured() {
        let _ = crate::diagnostics::init_logging();
        let capture = Capture::begin();
        std::thread::spawn(|| crate::diagnostics::log_warning("capture-3687 a background job"))
            .join()
            .expect("the thread logged");
        crate::diagnostics::log_warning("capture-3687 this request");

        assert_eq!(said(&capture.finish()), ["capture-3687 this request"]);
    }

    /// A nested capture's lines are its own and the outer one's; a capture
    /// dropped unfinished takes nothing more.
    #[test]
    fn nested_captures_both_keep_the_inner_lines() {
        let _ = crate::diagnostics::init_logging();
        let outer = Capture::begin();
        let inner = Capture::begin();
        crate::diagnostics::log_warning("capture-3687 inner");
        let inner = inner.finish();
        let dropped = Capture::begin();
        drop(dropped);
        crate::diagnostics::log_warning("capture-3687 outer");

        assert_eq!(said(&inner), ["capture-3687 inner"]);
        assert_eq!(
            said(&outer.finish()),
            ["capture-3687 inner", "capture-3687 outer"]
        );
        OPEN.with(|open| assert!(open.borrow().is_empty()));
    }
}
