//! Rules text typed in a project's text view and not applied yet. Apply
//! stores it as the whole rule text of the project, so an edit of that text
//! made meanwhile would be lost. The text itself is the page's typed input
//! (ADR-0006, H7): the caller says whether it waits, and what waits for it
//! is decided here and in `project_steps.rs`.

/// Why an edit, an undo, a redo or a switch to the table waits: the text
/// view holds typed text not applied, which it would drop or lose to.
pub(crate) const TEXT_UNAPPLIED: &str =
    "the text view holds typed text that is not applied: Apply or Discard it first";

/// A constraint set redefined, applied or taken off a scope, and a preset
/// applied, wait while typed text does (`text_waits`).
pub(super) fn set_or_preset_may_change(text_waits: bool) -> Result<(), String> {
    if text_waits {
        return Err(TEXT_UNAPPLIED.to_string());
    }
    Ok(())
}
