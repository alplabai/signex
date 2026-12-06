//! Progress and Stop for the dialog's Generate (#2498): the STEP model is
//! the long part of a run, so its kernel progress reaches the footer, and
//! Stop ends the run at the kernel's next hole or face. A stopped run
//! writes nothing, so the files of an earlier run stay as they were.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::futures::channel::mpsc;
use signex_renderer::board3d::{BuildStage, BuildWatch};

use super::FabOutputsMsg;
use crate::app::Message;
use crate::app::board_output::overall_percent;
use crate::ignore::IgnoreResult as _;

/// Progress messages queued before one is dropped; progress is display
/// only, the outcome is never dropped.
pub(super) const PROGRESS_QUEUE: usize = 16;

/// Set by Stop; the run in flight reads it on its worker.
#[derive(Debug, Clone, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    /// Ask the run to stop.
    pub fn set(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Whether Stop was asked for.
    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Two flags are equal when they are the same run's.
impl PartialEq for StopFlag {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Hears the STEP model's progress on the worker: sends the model's percent
/// for run `generation` when it moves, and stops the kernel once Stop is
/// asked for.
pub(super) struct FabStepWatch {
    generation: u64,
    stop: StopFlag,
    progress: mpsc::Sender<Message>,
    last: Option<u8>,
}

impl FabStepWatch {
    pub(super) fn new(generation: u64, stop: StopFlag, progress: mpsc::Sender<Message>) -> Self {
        Self {
            generation,
            stop,
            progress,
            last: None,
        }
    }
}

impl BuildWatch for FabStepWatch {
    fn progressed(&mut self, stage: BuildStage, done: usize, total: usize) {
        let percent = overall_percent(stage, done, total);
        if self.last == Some(percent) {
            return;
        }
        self.last = Some(percent);
        self.progress
            .try_send(Message::from(FabOutputsMsg::Progressed {
                generation: self.generation,
                percent,
            }))
            .ignore("progress is display only; a full queue skips an update");
    }

    fn is_cancelled(&self) -> bool {
        self.stop.is_set()
    }
}
