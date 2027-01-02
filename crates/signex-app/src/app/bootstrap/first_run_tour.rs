//! Whether the boot opens the first-run tour card.

use crate::app::Message;

/// Whether this launch shows the first-run tour card, and the write that
/// makes it the only launch that does: the card is shown once, so the pref is
/// set as soon as it opens, even if the user never closes it (#1994).
pub(in crate::app) fn first_run_tour_boot(
    prefs: Option<&serde_json::Value>,
) -> (bool, iced::Task<Message>) {
    if crate::fonts::read_first_run_tour_dismissed_from(prefs) {
        return (false, iced::Task::none());
    }
    // Built when the runtime runs the task, not here: the write takes a slot
    // of the in-flight preference-write count when it is made, and a boot that
    // only builds the app must not leave that count raised.
    (
        true,
        // `Task::done` reports zero units in the fork; `future` reports one.
        iced::Task::future(std::future::ready(()))
            .then(|()| crate::app::dispatch::dismiss_first_run_tour_task()),
    )
}
