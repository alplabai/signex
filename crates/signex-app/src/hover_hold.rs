//! A fast mouse over a canvas builds no queue (#3946): the hover place goes
//! out once a frame, and every report the app reads at once is on time.
//!
//! - The first hover move since a frame or a release goes out at once.
//! - Later moves before the next frame only keep their place; the first move
//!   after that frame reports the newest one.
//! - Held moves go out every one: a drag, a pan or a lasso needs each point.
//! - A pointer that stopped is reported by the frame after the next one.
//! - A press or a key that sends nothing of its own sends a place still
//!   waiting, so what it opens or does reads the newest place. One that
//!   sends a message goes out as it is; its message carries its own place.
//! - Leaving sends a place still waiting first, and that the pointer left at
//!   the next frame, unless it came back before.

use iced::event::Status;
use iced::widget::canvas::Action;
use iced::window::RedrawRequest;

/// The hold-back of one canvas: `P` is the place it reports, `M` its
/// messages.
#[derive(Debug)]
pub(crate) struct HoverHold<P, M> {
    /// A hover went out and its frame has not come yet.
    reported: bool,
    /// The newest place of the moves since.
    waits: Option<P>,
    /// A frame passed with a place waiting and no move after it.
    stopped: bool,
    /// The left button went down on the canvas and is not up yet.
    pressed: bool,
    /// That the pointer left, sent at the next frame after its last place.
    left: Option<M>,
}

impl<P, M> Default for HoverHold<P, M> {
    fn default() -> Self {
        Self {
            reported: false,
            waits: None,
            stopped: false,
            pressed: false,
            left: None,
        }
    }
}

/// What an event is to the hold-back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seen {
    /// A frame is being drawn.
    Frame,
    /// A button went up.
    Released,
    /// A press or a key: what it does may read the place.
    Reads,
    /// The pointer left the canvas.
    Leaves,
    /// A move with a button held or a pan: a place waiting is older.
    HeldMove,
    /// Anything else.
    Other,
}

impl<P: Copy, M> HoverHold<P, M> {
    /// The left button went down on the canvas (`true`) or came up.
    pub(crate) fn set_pressed(&mut self, pressed: bool) {
        self.pressed = pressed;
    }

    /// Whether the left button is down on the canvas.
    pub(crate) fn is_pressed(&self) -> bool {
        self.pressed
    }

    /// Before the canvas handles an event: a frame or a release lets the
    /// next hover move out at once.
    pub(crate) fn begin(&mut self, seen: Seen) {
        match seen {
            Seen::Frame | Seen::Released => self.reported = false,
            Seen::HeldMove => {
                self.waits = None;
                self.stopped = false;
            }
            _ => {}
        }
    }

    /// A move of the pointer to `at`. `held` when every move counts (a
    /// button held, a pan, a lasso): then it goes out and older places are
    /// dropped, being older than it. `Some` when this move is reported now.
    pub(crate) fn moved(&mut self, at: P, held: bool) -> Option<P> {
        self.stopped = false;
        // Back on the canvas before the frame: it did not leave after all.
        self.left = None;
        if held {
            self.waits = None;
            return Some(at);
        }
        if self.reported {
            self.waits = Some(at);
            return None;
        }
        self.reported = true;
        self.waits = None;
        Some(at)
    }

    /// After the canvas handled an event that gave `action`: a place still
    /// waiting goes out where it must. `report` turns a place into the
    /// canvas's message; `is_leave` tells the canvas's own message that the
    /// pointer left, which waits for the last place.
    pub(crate) fn finish(
        &mut self,
        seen: Seen,
        action: Option<Action<M>>,
        report: impl FnOnce(P) -> M,
        is_leave: impl FnOnce(&M) -> bool,
    ) -> Option<Action<M>> {
        let given = action.is_some();
        let (message, redraw, status) = match action {
            Some(action) => action.into_inner(),
            None => (None, RedrawRequest::Wait, Status::Ignored),
        };
        let captured = status == Status::Captured;
        let publish = |message| Some(capture(Action::publish(message), captured));
        if let Some(message) = message {
            // A leave sends the last place first, then that it left. Any
            // other message of a leave (a fit it resolved) goes at once.
            if seen == Seen::Leaves
                && is_leave(&message)
                && let Some(place) = self.waits.take()
            {
                self.stopped = false;
                self.left = Some(message);
                return publish(report(place));
            }
            return publish(message);
        }
        if matches!(seen, Seen::Reads | Seen::Leaves)
            && let Some(place) = self.waits.take()
        {
            self.stopped = false;
            return publish(report(place));
        }
        if seen == Seen::Frame {
            if let Some(left) = self.left.take() {
                return publish(left);
            }
            if let Some(place) = self.waits {
                if !std::mem::replace(&mut self.stopped, true) {
                    // The first frame without a move: one more, and it was
                    // a stop.
                    return Some(capture(Action::request_redraw(), captured));
                }
                self.waits = None;
                self.stopped = false;
                return publish(report(place));
            }
        }
        given.then(|| rebuilt(redraw, status))
    }
}

fn capture<M>(action: Action<M>, captured: bool) -> Action<M> {
    if captured {
        action.and_capture()
    } else {
        action
    }
}

/// An action without a message, as the canvas gave it.
fn rebuilt<M>(redraw: RedrawRequest, status: Status) -> Action<M> {
    let action = match redraw {
        RedrawRequest::NextFrame => Action::request_redraw(),
        RedrawRequest::At(at) => Action::request_redraw_at(at),
        RedrawRequest::Wait => Action::none(),
    };
    capture(action, status == Status::Captured)
}

#[cfg(test)]
#[path = "hover_hold_tests.rs"]
mod tests;
