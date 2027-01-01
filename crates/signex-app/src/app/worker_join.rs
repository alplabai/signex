//! What a failed blocking worker becomes: a line in Messages, never an empty
//! result or a "still running" claim. The workers hand a panic back as text:
//! through `io_ports::worker::run_job`, or, for the two quit waits, as the
//! join error of their spawned task.

/// Say in Messages that the `what` worker failed.
pub(crate) fn log_worker_failure(what: &str, error: &str) {
    crate::diagnostics::log_warning(format!("{what}: the worker failed: {error}"));
}

/// The worker's value, or a logged failure and `Default` when it panicked.
pub(crate) fn joined_or_default<T: Default>(what: &str, result: Result<T, String>) -> T {
    result.unwrap_or_else(|error| {
        log_worker_failure(what, &error);
        T::default()
    })
}

/// A quit wait's answer: whether the waited-for work is done. A worker that
/// panicked is not waiting on anything, so it counts as done, after saying
/// why.
pub(crate) fn wait_finished(what: &str, result: Result<bool, String>) -> bool {
    result.unwrap_or_else(|error| {
        log_worker_failure(what, &error);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panicked_header_read_is_logged_as_a_worker_failure() {
        // A direct call, so the line is logged on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        let reads: Vec<u8> = joined_or_default("header scan", Err("header-read-boom-3734".into()));
        assert!(reads.is_empty());
        assert_eq!(caught.count("header scan: the worker failed"), 1);
    }

    #[test]
    fn a_panicked_quit_wait_is_logged_and_not_called_still_running() {
        // A direct call, so the line is logged on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        assert!(wait_finished(
            "quit wait",
            Err("quit-wait-boom-3734".into())
        ));
        assert_eq!(caught.count("quit wait: the worker failed"), 1);
    }
}
