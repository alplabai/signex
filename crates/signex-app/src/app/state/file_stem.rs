//! Which names may become the stem of a file: a project's, a sheet's or a
//! board's.

/// Characters such a name cannot hold: they are separators or reserved on
/// some platform's file systems.
const FORBIDDEN: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// Device names Windows refuses as a file name, whatever the extension.
const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Why a name is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NameProblem {
    Empty,
    Invalid,
}

/// Check a name as it would become a file stem.
pub(crate) fn check_name(name: &str) -> Result<&str, NameProblem> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NameProblem::Empty);
    }
    let stem = name.split('.').next().unwrap_or(name);
    if name
        .chars()
        .any(|c| c.is_control() || FORBIDDEN.contains(&c))
        || name.ends_with('.')
        || RESERVED.iter().any(|r| r.eq_ignore_ascii_case(stem))
    {
        return Err(NameProblem::Invalid);
    }
    Ok(name)
}
