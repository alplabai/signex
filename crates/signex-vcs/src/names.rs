//! What git takes as a branch name, a tag name and a commit author, written
//! as plain text rules, so a name can be checked while it is typed.
//! `signex-library` tests them against git itself.

use crate::view::Author;

/// Characters git refuses anywhere in a ref name, besides controls and the
/// space.
const NOT_IN_A_REF: &[char] = &['~', '^', ':', '\\', '?', '[', '*'];

/// Characters git trims from the ends of an author's name and email, besides
/// controls and the space.
const TRIMMED_FROM_AUTHORS: &str = ",:;<>\"\\'";

/// Whether `name` can name a new local branch.
pub fn is_valid_branch_name(name: &str) -> bool {
    !name.starts_with('-') && name != "HEAD" && is_valid_ref(name)
}

/// Whether `name` can name a new tag.
pub fn is_valid_tag_name(name: &str) -> bool {
    is_valid_ref(name)
}

/// Whether git takes `name` below `refs/heads/` or `refs/tags/`.
fn is_valid_ref(name: &str) -> bool {
    let is_refused = |c: char| c <= ' ' || c == '\u{7f}' || NOT_IN_A_REF.contains(&c);
    let is_valid_part =
        |part: &str| !part.is_empty() && !part.starts_with('.') && !part.ends_with(".lock");
    !name.contains(is_refused)
        && !name.contains("..")
        && !name.contains("@{")
        && !name.ends_with('.')
        && name.split('/').all(is_valid_part)
}

impl Author {
    /// Read `Name <email>`. `None` for any other shape, or a value git would
    /// refuse in a commit.
    pub fn parse(text: &str) -> Option<Self> {
        let (name, email) = text.trim().strip_suffix('>')?.rsplit_once('<')?;
        let (name, email) = (name.trim(), email.trim());
        let is_taken = |value: &str| {
            !value.contains(['<', '>', '\0'])
                && value.contains(|c| c > ' ' && !TRIMMED_FROM_AUTHORS.contains(c))
        };
        if !is_taken(name) || !is_taken(email) || email.contains(char::is_whitespace) {
            return None;
        }
        Some(Self {
            name: name.to_owned(),
            email: email.to_owned(),
        })
    }
}
