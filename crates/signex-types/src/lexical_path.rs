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

/// The file a declared library path names: `declared` as stored, joined to
/// the folder `dir` of the file that lists it as the OS joins it (an
/// absolute one stands alone), then normalized. Any kind, never the
/// process's working folder (#4217). `ProjectData::resolve_library_path`,
/// the global library list, `document_info`'s answer and the CLI's
/// attached-run scrub all read a declared library through here.
pub fn resolve_declared(dir: &Path, declared: &Path) -> PathBuf {
    lexically_normalize(&dir.join(declared))
}

/// Whether `path` starts with a Windows drive (`C:\`, `C:/`) or share
/// (`\\server`) and this host is not Windows. [`resolve_declared`] still
/// joins it, as the OS would: it becomes one file name in the folder. A
/// caller that must not read it as that file (the agent gate's library
/// folders, a Save As rewrite) asks here. Always `false` on Windows, where
/// such a path names its own file.
pub fn windows_rooted_on_another_host(path: &Path) -> bool {
    if cfg!(windows) {
        return false;
    }
    let text = path.to_string_lossy();
    let drive = matches!(
        text.as_bytes(),
        [letter, b':', b'\\' | b'/', ..] if letter.is_ascii_alphabetic()
    );
    drive || text.starts_with("\\\\")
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

    /// #4217: a declared path is joined to the folder as the OS opens it. A
    /// relative one lands in the folder, `..` popped; an absolute one stands
    /// alone. On Windows a root with no drive (`\Libs\…`) takes the folder's
    /// drive; on macOS and Linux `C:\Libs\…` is one file name in the folder.
    #[test]
    fn a_declared_path_is_joined_as_the_os_opens_it() {
        let temp = std::env::temp_dir();
        let dir = temp.join("P");
        assert_eq!(
            resolve_declared(&dir, Path::new("libs/L.snxlib")),
            dir.join("libs").join("L.snxlib")
        );
        assert_eq!(
            resolve_declared(&dir, Path::new("../common/L.snxlib")),
            temp.join("common").join("L.snxlib")
        );
        let absolute = temp.join("elsewhere").join("A.snxlib");
        assert_eq!(resolve_declared(&dir, &absolute), absolute);
        if cfg!(windows) {
            // The folder's drive, its root, then `Libs\L.snxlib`.
            let names = [std::path::MAIN_SEPARATOR_STR, "Libs", "L.snxlib"];
            let wanted: PathBuf = (dir.components().take(1))
                .map(|drive| drive.as_os_str())
                .chain(names.into_iter().map(std::ffi::OsStr::new))
                .collect();
            assert_eq!(
                resolve_declared(&dir, Path::new("\\Libs\\L.snxlib")),
                wanted
            );
        } else {
            assert_eq!(
                resolve_declared(&dir, Path::new("C:\\Libs\\L.snxlib")),
                dir.join("C:\\Libs\\L.snxlib")
            );
        }
    }

    /// A Windows drive or share start is rooted on another host only off
    /// Windows; a plain relative or a local absolute path never is.
    #[test]
    fn a_windows_root_is_another_hosts_only_off_windows() {
        for path in ["C:\\Libs\\L.snxlib", "c:/Libs/L.snxlib", "\\\\server\\L"] {
            assert_eq!(
                windows_rooted_on_another_host(Path::new(path)),
                !cfg!(windows),
                "{path}"
            );
        }
        assert!(!windows_rooted_on_another_host(Path::new("libs/L.snxlib")));
        assert!(!windows_rooted_on_another_host(&std::env::temp_dir()));
    }
}
