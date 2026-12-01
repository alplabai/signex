//! The Messages lines for instances whose library row could not be used.

/// The Messages line for a library whose symbols could not be read.
pub(crate) fn unreadable_library_warning(library: &str, reason: &str) -> String {
    format!(
        "Library {library}: symbols could not be read ({reason}); placed parts keep their state."
    )
}

/// What happens to an instance whose row is re-bound: its version is not
/// stamped (whether the shared copy is refreshed is decided elsewhere).
pub(crate) const VERSION_NOT_STAMPED: &str = "version not stamped";

/// The Messages line for an instance whose library row now points at a
/// different symbol than the one it embeds. The outcome comes before the
/// long `lib_id` because the Messages panel cuts a line at 160 bytes.
pub(crate) fn rebound_row_warning(
    reference: &str,
    row_id: impl std::fmt::Display,
    lib_id: &str,
    outcome: &str,
) -> String {
    format!("{reference}: row {row_id} binds a different symbol; {outcome} ({lib_id}).")
}

/// The line for an instance whose row's library could not be opened.
pub(super) fn row_library_unreadable(
    reference: &str,
    row_id: impl std::fmt::Display,
    lib_id: &str,
    why: impl std::fmt::Display,
) -> String {
    let nothing = VERSION_NOT_STAMPED;
    format!("{reference}: {nothing}: the library of row {row_id} is unreadable ({why}) ({lib_id}).")
}

/// The line for an instance whose row is not in its library.
pub(super) fn row_missing(reference: &str, row_id: impl std::fmt::Display, lib_id: &str) -> String {
    let nothing = VERSION_NOT_STAMPED;
    format!("{reference}: {nothing}: row {row_id} is not in its library ({lib_id}).")
}

/// The line for an instance whose row could not be read.
pub(super) fn row_read_failed(
    reference: &str,
    row_id: impl std::fmt::Display,
    lib_id: &str,
    why: impl std::fmt::Display,
) -> String {
    let nothing = VERSION_NOT_STAMPED;
    format!("{reference}: {nothing}: row {row_id} could not be read ({why}) ({lib_id}).")
}

/// The one Messages line for a held-back `lib_id`: none of it was applied.
pub(super) fn held_back_summary(name: &str, moved: &[String], left: &[String]) -> String {
    let moved = moved.join(", ");
    if left.is_empty() {
        format!("{name}: not applied ({moved}).")
    } else {
        format!(
            "{name}: not applied ({moved}); {} left on the old copy.",
            left.join(", ")
        )
    }
}
