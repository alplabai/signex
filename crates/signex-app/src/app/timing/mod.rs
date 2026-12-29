//! Timing diagrams on a schematic sheet (#3522, mockup #m231): their
//! drawings, made in tasks and kept by key, what the canvas shows for each
//! (a dashed placeholder until the first drawing lands, the last good one
//! greyed when the source stops reading), and the scale grip's drop. The
//! drawing and the lowering are `signex_output::timing`'s. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`.

mod draw;
pub(crate) mod export;
// #3623: the stored frame follows the source and the text size.
mod frames;
mod palette;
// #3748: the per-diagram key and caption kept between passes.
mod pass_memo;
mod scale;
mod state;
mod sync;
// #3522 W5: placing a diagram, its Properties and the Source draft.
mod draft;
mod edit;
// #3578, #3579: a refused draft asks before a close or a quit.
mod held;
mod panel;
pub(crate) mod place;
// #3522 W6: lane ↔ net links, the cross-probe and bindings; the query is
// the core's (`state/queries/timing.rs`).
mod bind;
// #3626: the closed project sheets' nets, read in a task; kept in
// `core/schematic/lane_nets.rs`.
mod closed_nets_sync;
mod lanes;
mod lanes_view;
mod probe;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cross_probe;
#[cfg(test)]
mod tests_draft;
#[cfg(test)]
mod tests_draft_agent;
#[cfg(test)]
mod tests_draft_answer;
#[cfg(test)]
mod tests_draft_cancel;
#[cfg(test)]
mod tests_draft_client;
#[cfg(test)]
mod tests_draft_close;
#[cfg(test)]
mod tests_draft_nits;
#[cfg(test)]
mod tests_draft_quit;
#[cfg(test)]
mod tests_draft_requeue;
#[cfg(test)]
mod tests_draft_review;
#[cfg(test)]
mod tests_draft_wait;
#[cfg(test)]
mod tests_frame;
#[cfg(test)]
mod tests_lanes;
#[cfg(test)]
mod tests_lanes_closed;
#[cfg(test)]
mod tests_lanes_scope;
#[cfg(test)]
mod tests_place;
#[cfg(test)]
mod tests_window;

pub(crate) use crate::app::state::queries::timing::not_checked;
pub use bind::TimingLaneMsg;
pub use held::{HeldDraftsWait, HeldTimingDraft};
pub use panel::TimingPanelMsg;
pub use probe::{LaneMarks, LaneProbe};

use std::sync::Arc;

use iced::Task;

pub use state::{
    SheetTimings, ShownTiming, TimingDiagrams, TimingKey, TimingOutcome, TimingRenders,
};

use crate::app::branch_checkout::DuringCheckout;
use crate::app::core::schematic::lane_nets::{ChangedSheet, LandedSheet};
use crate::app::{EditMsg, Message, Signex};

/// What happened to the sheets' timing diagrams. Namespaced under
/// `Message::Edit`.
#[derive(Debug, Clone)]
pub enum TimingMsg {
    /// Drawings of the open sheets' diagrams landed, by key.
    Drawn {
        outcomes: Arc<Vec<(TimingKey, Arc<TimingOutcome>)>>,
    },
    /// The scale grip of the diagram `id` was dropped at `scale_percent`.
    ScaleDropped { id: uuid::Uuid, scale_percent: u16 },
    /// Place ▸ Timing Diagram: the skeleton goes on the cursor (#3522 W5).
    PlaceRequested,
    /// Closed sheets of the lane scope were read, each with the token its
    /// read started with (#3626).
    ClosedNetsRead { reads: Arc<Vec<LandedSheet>> },
    /// The disk poll of the closed sheets read ticked.
    ClosedNetsPollTicked,
    /// The poll's stat landed: the read sheets whose file changed.
    ClosedNetsChanged { changed: Arc<Vec<ChangedSheet>> },
}

impl TimingMsg {
    /// While a branch switch's checkout runs: a task's result and the
    /// disk poll's tick are held, a person's action is refused (#3626).
    pub(crate) fn during_checkout(&self) -> DuringCheckout {
        match self {
            TimingMsg::Drawn { .. }
            | TimingMsg::ClosedNetsRead { .. }
            | TimingMsg::ClosedNetsPollTicked
            | TimingMsg::ClosedNetsChanged { .. } => DuringCheckout::Hold,
            TimingMsg::ScaleDropped { .. } | TimingMsg::PlaceRequested => DuringCheckout::Refuse,
        }
    }
}

impl From<TimingMsg> for Message {
    fn from(msg: TimingMsg) -> Self {
        Message::Edit(EditMsg::Timing(msg))
    }
}

/// What the canvas shows for `source` drawn in `palette`, as a landed task
/// leaves it; `failed` shows it as the last good drawing of a source that
/// no longer reads. For the canvas tests.
#[cfg(test)]
pub(crate) fn shown_for_test(
    source: &str,
    palette: signex_output::timing::TimingPalette,
    failed: bool,
) -> ShownTiming {
    let job = draw::TimingJob::new(source, palette, signex_types::schematic::SCHEMATIC_TEXT_MM);
    let drawn = job.run().drawn.expect("the source draws");
    ShownTiming {
        key: job.key,
        drawn: Some(drawn),
        failed,
        last_good_source: Some(Arc::from(source)),
    }
}

impl Signex {
    /// The router: every message to its handler.
    pub(crate) fn dispatch_timing(&mut self, msg: TimingMsg) -> Task<Message> {
        dispatch_timing(self, msg)
    }
}

fn dispatch_timing(app: &mut Signex, msg: TimingMsg) -> Task<Message> {
    match msg {
        TimingMsg::Drawn { outcomes } => app.timing_drawn(&outcomes),
        TimingMsg::ScaleDropped { id, scale_percent } => {
            app.timing_scale_dropped(id, scale_percent);
            app.finish_update()
        }
        TimingMsg::PlaceRequested => {
            app.timing_place_requested();
            app.finish_update()
        }
        TimingMsg::ClosedNetsRead { reads } => {
            app.closed_nets_read(&reads);
            app.finish_update()
        }
        TimingMsg::ClosedNetsPollTicked => app.closed_nets_poll_ticked(),
        TimingMsg::ClosedNetsChanged { changed } => {
            if app.closed_nets_changed(&changed) {
                app.finish_update()
            } else {
                Task::none()
            }
        }
    }
}
