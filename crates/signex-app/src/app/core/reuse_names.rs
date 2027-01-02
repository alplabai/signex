//! The words a caller names a snippet or a template by (#1283).

use signex_types::reuse::{NameRefusal, ReuseScope};

/// `name` trimmed, or why it cannot name a `what` (a snippet, a template).
pub(crate) fn checked_name(name: &str, what: &str) -> Result<String, String> {
    signex_types::reuse::checked_name(name).map_err(|refusal| {
        let name = name.trim();
        match refusal {
            NameRefusal::Empty => format!("a {what} needs a name"),
            NameRefusal::TooLong => format!(
                "a {what} name is at most {} characters",
                signex_types::reuse::MAX_NAME_CHARS
            ),
            NameRefusal::Characters => format!(
                "`{name}` cannot name a {what}: use letters, digits, spaces, `-`, `_` and `.` inside"
            ),
            NameRefusal::Reserved => format!("`{name}` is a name the system keeps for itself"),
        }
    })
}

/// The `scope` text as a scope: `project` when left out.
pub(crate) fn scope_of(token: Option<&str>) -> Result<ReuseScope, String> {
    match token {
        None => Ok(ReuseScope::Project),
        Some(token) => ReuseScope::from_token(token)
            .ok_or_else(|| format!("`scope` is `project` or `library`, not `{token}`")),
    }
}
