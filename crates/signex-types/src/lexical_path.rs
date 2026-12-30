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

/// The reading of a declared library path: `declared` as stored, read
/// against the project's folder `dir` (an absolute one stands alone) and
/// normalized, as `ProjectData::resolve_library_path` joins an entry of any
/// kind (#4217). One [`rooted_elsewhere`] is kept as stored. Shared by
/// `document_info`'s answer and the CLI's attached-run scrub.
pub fn resolve_declared(dir: &Path, declared: &Path) -> PathBuf {
    if rooted_elsewhere(declared) {
        return declared.to_path_buf();
    }
    lexically_normalize(&dir.join(declared))
}

/// Whether `path` is rooted on another system but not here: a drive start
/// (`C:\`, `C:/`) or a share start (`\\server`) on macOS or Linux, a root
/// with no drive (`/home`) on Windows. It names no file here, so a reader
/// keeps it as stored rather than reading it against a folder (#4217).
pub fn rooted_elsewhere(path: &Path) -> bool {
    if path.is_absolute() {
        return false;
    }
    let text = path.to_string_lossy();
    let drive = matches!(
        text.as_bytes(),
        [letter, b':', b'\\' | b'/', ..] if letter.is_ascii_alphabetic()
    );
    path.has_root() || drive || text.starts_with("\\\\")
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

    /// #4217: a path rooted on another system is kept as stored; a plain
    /// relative one is read against the folder, and an absolute one here
    /// stands alone.
    #[test]
    fn a_path_rooted_on_another_system_is_kept_as_stored() {
        let foreign = if cfg!(windows) {
            "/home/a/L.snxlib"
        } else {
            "C:\\Libs\\L.snxlib"
        };
        assert!(rooted_elsewhere(Path::new(foreign)));
        let dir = std::env::temp_dir();
        assert_eq!(
            resolve_declared(&dir, Path::new(foreign)),
            PathBuf::from(foreign)
        );
        assert!(!rooted_elsewhere(Path::new("libs/L.snxlib")));
        assert!(!rooted_elsewhere(&dir));
        assert_eq!(
            resolve_declared(&dir, Path::new("libs/L.snxlib")),
            dir.join("libs").join("L.snxlib")
        );
    }
}
