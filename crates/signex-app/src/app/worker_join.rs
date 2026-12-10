//! What a blocking worker's `JoinError` becomes: a line in Messages, never an
//! empty result or a "still running" claim.

use tokio::task::JoinError;

/// Say in Messages that the `what` worker failed.
pub(crate) fn log_worker_failure(what: &str, error: &JoinError) {
    crate::diagnostics::log_warning(format!("{what}: the worker failed: {error}"));
}

/// The worker's value, or a logged failure and `Default` when it panicked.
pub(crate) fn joined_or_default<T: Default>(what: &str, result: Result<T, JoinError>) -> T {
    result.unwrap_or_else(|error| {
        log_worker_failure(what, &error);
        T::default()
    })
}

/// A quit wait's answer: whether the waited-for work is done. A worker that
/// panicked is not waiting on anything, so it counts as done, after saying
/// why.
pub(crate) fn wait_finished(what: &str, result: Result<bool, JoinError>) -> bool {
    result.unwrap_or_else(|error| {
        log_worker_failure(what, &error);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn join_error_of(f: impl FnOnce() + Send + 'static) -> JoinError {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime");
        rt.block_on(async { tokio::task::spawn_blocking(f).await.unwrap_err() })
    }

    #[test]
    fn a_panicked_header_read_is_logged_as_a_worker_failure() {
        let error = join_error_of(|| panic!("header-read-boom-3734"));
        let before = crate::diagnostics::logged_count("header scan: the worker failed");
        let reads: Vec<u8> = joined_or_default("header scan", Err(error));
        assert!(reads.is_empty());
        assert_eq!(
            crate::diagnostics::logged_count("header scan: the worker failed"),
            before + 1
        );
    }

    #[test]
    fn a_panicked_quit_wait_is_logged_and_not_called_still_running() {
        let error = join_error_of(|| panic!("quit-wait-boom-3734"));
        let before = crate::diagnostics::logged_count("quit wait: the worker failed");
        assert!(wait_finished("quit wait", Err(error)));
        assert_eq!(
            crate::diagnostics::logged_count("quit wait: the worker failed"),
            before + 1
        );
    }
}
