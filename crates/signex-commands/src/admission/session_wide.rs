//! The session-wide commands (ADR-0008 D13), by id until the catalog carries
//! a flag: they need the ceiling's session-wide flag. Branch switch and
//! project move have no catalog command yet; they join when they get one.

/// Save All, the project's General settings and the commands that change the
/// project's design rules.
pub const SESSION_WIDE: &[&str] = &[
    "save_all",
    "project_set_annotate_undo",
    "project_set_annotate_numbering",
    "project_set_version_control",
    "rules_add",
    "rules_set",
    "rules_remove",
    "rules_enable",
    "rules_matrix_set",
    "rules_set_create",
    "rules_set_edit",
    "rules_set_apply",
    "rules_preset_apply",
];

pub fn is_session_wide(id: &str) -> bool {
    SESSION_WIDE.contains(&id)
}
