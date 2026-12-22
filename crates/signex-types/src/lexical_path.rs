//! Path arithmetic that never touches the filesystem, shared by the app
//! (sheet references, table links) and the exporters (a contents row's link
//! to its PDF page), so both resolve a relative sheet link the same way.

use std::path::{Component, Path, PathBuf};

/// Lexically normalize `path` — resolve `.` and `..` components without
/// touching the filesystem (unlike `std::fs::canonicalize`, which needs the
/// path to exist). A `..` with nothing left to pop is kept as a literal `..`
/// component, so a reference that escapes its root still fails the caller's
/// `starts_with(root)` check instead of silently collapsing onto the root.
pub fn lexically_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                _ => out.push(".."),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The project-local reading of a declared library path: `declared` as
/// stored, read against the project's folder `dir` (an absolute one stands
/// alone) and normalized, as `ProjectData::resolve_library_path` joins a
/// project-local entry (a shared or global one is used as stored). Shared by
/// `document_info`'s answer and the CLI's attached-run scrub.
pub fn resolve_declared(dir: &Path, declared: &Path) -> PathBuf {
    lexically_normalize(&dir.join(declared))
}

/// [`lexically_normalize`] that drops a `..` standing directly on a root or
/// drive prefix instead of keeping it, matching how the OS resolves `/..`.
/// A `..` at the head of a *relative* path is still kept: there is no root
/// to clamp against.
pub fn normalize_clamped(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => out.push(".."),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `path` with the host's separator, so an absolute literal reads as one
    /// on every host.
    fn native(path: &str) -> String {
        path.replace('/', std::path::MAIN_SEPARATOR_STR)
    }

    #[test]
    fn normalize_clamped_stops_at_the_root_but_keeps_a_relative_head() {
        assert_eq!(
            normalize_clamped(Path::new(&native("/../../x"))),
            PathBuf::from(native("/x"))
        );
        assert_eq!(normalize_clamped(Path::new("../x")), PathBuf::from("../x"));
    }

    #[test]
    fn dot_dot_pops_a_folder_and_dot_is_dropped() {
        assert_eq!(
            lexically_normalize(Path::new("/p/sheets/./../power/buck.snxsch")),
            PathBuf::from("/p/power/buck.snxsch")
        );
    }

    #[test]
    fn a_dot_dot_with_nothing_to_pop_is_kept() {
        assert_eq!(
            lexically_normalize(Path::new("../x.snxsch")),
            PathBuf::from("../x.snxsch")
        );
    }
}
