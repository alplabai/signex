//! The answer guard (#3320, decided by Caner 2026-12-06): for a short time a
//! question's answers take no click, so a click meant for something else
//! (the second click of a double-click) does not answer it. The agent
//! approval line arms it after each answer; the "Allow agent connections?"
//! confirm an extension asks for arms it when it opens (#4039).

use std::time::Duration;

use iced::Subscription;

use crate::io_ports::Clock;

/// How long a guard stays on.
pub(crate) const ANSWER_GUARD: Duration = Duration::from_millis(400);

/// A guard that is on or off. Each arming takes a new number, so the end of
/// an older guard leaves a newer one on.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AnswerGuard {
    /// The number of the guard that is on, if one is.
    on: Option<u64>,
    /// The number the last arming took.
    taken: u64,
}

impl AnswerGuard {
    /// Turn a new guard on and return its number.
    pub(crate) fn arm(&mut self) -> u64 {
        self.taken += 1;
        self.on = Some(self.taken);
        self.taken
    }

    /// The number of the guard that is on, if one is.
    pub(crate) fn on(&self) -> Option<u64> {
        self.on
    }

    /// Whether a guard is on: the answers take no click.
    pub(crate) fn is_on(&self) -> bool {
        self.on.is_some()
    }

    /// The guard `guard` ran its time; an older guard's end leaves a newer
    /// one on.
    pub(crate) fn end(&mut self, guard: u64) {
        if self.on == Some(guard) {
            self.on = None;
        }
    }

    /// The end of the guard that is on, after [`ANSWER_GUARD`] by `clock`
    /// (a fixed clock ends it at once, #3619); none while it is off. `name`
    /// keeps two owners' timers apart. The caller maps the number to its
    /// own message.
    pub(crate) fn ended(&self, name: &'static str, clock: Clock) -> Subscription<u64> {
        let Some(guard) = self.on else {
            return Subscription::none();
        };
        Subscription::run_with((name, guard, clock), |(_, guard, clock)| {
            let (guard, clock) = (*guard, *clock);
            iced::futures::stream::once(async move {
                clock.sleep(ANSWER_GUARD).await;
                guard
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_guards_end_leaves_a_newer_one_on() {
        let mut guard = AnswerGuard::default();
        assert!(!guard.is_on());
        let first = guard.arm();
        let second = guard.arm();
        assert_ne!(first, second);
        guard.end(first);
        assert_eq!(guard.on(), Some(second), "the newer guard stays on");
        guard.end(second);
        assert!(!guard.is_on());
    }
}
