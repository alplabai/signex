//! Drawing timing diagrams off the UI thread (#3522). A job is an owned
//! copy of what one drawing reads; it renders the WaveJSON and lowers it
//! (`signex_output::timing::draw_timing`), plain and greyed, so a later
//! source that does not read can show this one greyed at once.

use std::sync::Arc;

use iced::Task;
use signex_output::timing::{TimingDrawError, TimingPalette, draw_timing};

use super::TimingMsg;
use super::state::{TimingDrawn, TimingKey, TimingOutcome, timing_key};
use crate::app::Message;

/// What one drawing reads.
#[derive(Debug, Clone, PartialEq)]
pub struct TimingJob {
    pub key: TimingKey,
    pub source: String,
    pub palette: TimingPalette,
    pub text_mm: f64,
}

impl TimingJob {
    /// The job of `source` drawn in `palette`, its text em `text_mm`.
    #[must_use]
    pub fn new(source: &str, palette: TimingPalette, text_mm: f64) -> Self {
        Self {
            key: timing_key(source, &palette, text_mm),
            source: source.to_string(),
            palette,
            text_mm,
        }
    }

    /// Draw it. Blocking: run it on a worker.
    #[must_use]
    pub fn run(&self) -> TimingOutcome {
        TimingOutcome {
            drawn: self
                .draw_both()
                .map(Arc::new)
                .map_err(|error| error.to_string()),
        }
    }

    /// The drawing, plain and greyed.
    fn draw_both(&self) -> Result<TimingDrawn, TimingDrawError> {
        let draw = |greyed| draw_timing(&self.source, &self.palette, greyed, self.text_mm);
        Ok(TimingDrawn {
            plain: draw(false)?,
            greyed: draw(true)?,
        })
    }
}

/// Draw `jobs` in order. Blocking.
#[must_use]
pub fn run_jobs(jobs: &[TimingJob]) -> Vec<(TimingKey, Arc<TimingOutcome>)> {
    jobs.iter()
        .map(|job| (job.key, Arc::new(job.run())))
        .collect()
}

/// Run `jobs` through the shell's effect runner; the outcomes land as one
/// message.
pub(super) fn draw_task(jobs: Vec<TimingJob>) -> Task<Message> {
    let keys: Vec<TimingKey> = jobs.iter().map(|job| job.key).collect();
    Task::perform(
        crate::io_ports::worker::run_pure(move || run_jobs(&jobs)),
        move |result| {
            let outcomes = result.unwrap_or_else(|error| {
                let failed = Arc::new(TimingOutcome { drawn: Err(error) });
                keys.iter().map(|key| (*key, Arc::clone(&failed))).collect()
            });
            Message::from(TimingMsg::Drawn {
                outcomes: Arc::new(outcomes),
            })
        },
    )
}
