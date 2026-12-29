//! The one place that knows an export is under way, so that a quit waits for
//! it (`handlers/dock/export_quit_wait.rs`). An export is made, written and
//! followed up in steps, each a job of its own; the hold it carries from its
//! admission on spans them all.

use std::sync::Arc;

/// Carried by an export until its last step ended. It is let go with the
/// export's task, so one that failed, panicked or was dropped holds nothing.
#[derive(Debug, Clone)]
pub(crate) struct ExportHold {
    _counted: Arc<()>,
}

/// How a quit goes on once no export runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuitStep {
    /// The main window is open: look for unsaved work again and close it.
    CloseWindow,
    /// No window is left to ask in, or a headless session ends.
    Exit,
}

#[derive(Default)]
pub(crate) struct RunningExports {
    /// Its count is one more than the holds alive.
    holds: Arc<()>,
    /// The step of the quit that waits for them.
    quit: Option<QuitStep>,
}

impl RunningExports {
    pub(crate) fn hold(&self) -> ExportHold {
        ExportHold {
            _counted: Arc::clone(&self.holds),
        }
    }

    pub(crate) fn is_any(&self) -> bool {
        Arc::strong_count(&self.holds) > 1
    }

    pub(crate) fn is_quit_waiting(&self) -> bool {
        self.quit.is_some()
    }

    /// The quit waits, and goes on with `step`: whether one waited already.
    pub(crate) fn start_quit_wait(&mut self, step: QuitStep) -> bool {
        self.quit.replace(step).is_some()
    }

    /// The wait is over: the step the quit goes on with, if one waited.
    pub(crate) fn end_quit_wait(&mut self) -> Option<QuitStep> {
        self.quit.take()
    }
}
