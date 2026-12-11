//! Paths as the sandbox reads them. A path is decided by its text first,
//! with no filesystem call: a device or verbatim form that is not a drive
//! or a share, and anything outside every folder of the policy, is
//! outside. Only a path already inside a folder is looked up, through a
//! [`FileProbe`], to resolve its links (M1 of the 2026-11-27 security
//! review: a UNC path is never opened to be judged).

/// What a path argument the runtime cannot read exactly is taken as: a
/// path outside every folder, so the policy refuses it.
pub const UNREADABLE: &str = "/<a path the sandbox cannot read>";

/// The filesystem as the sandbox may ask it, about paths already inside a
/// folder of the policy. The worker's probe is `std::fs`; a test's is a
/// table, so the boundary is pinned without a filesystem.
pub trait FileProbe {
    /// `path` with every link resolved, when it is there.
    fn canonical(&self, path: &str) -> Option<String>;
    /// Whether `path`, resolved, is a folder.
    fn is_folder(&self, path: &str) -> bool;
}

/// The Windows device names, which open a device in any folder.
const DEVICE_NAMES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// `path` as its folder names, with `.` and `..` applied, a Windows drive
/// letter kept in lower case, `\` read as `/` and the verbatim prefixes
/// (`\\?\C:\`, `\\?\UNC\server\share`) read as the plain form. A relative
/// path is taken from `base`. `None` for a form that is outside every
/// folder: a device or verbatim path that is not a drive or a share
/// (`\\.\pipe\x`, `\\?\GLOBALROOT\x`, `\??\x`), a drive-relative path
/// (`C:x`), a NUL, and on Windows a device name (`notebook\COM1`).
///
/// The first part of an absolute path (a drive, or `//server/share`) is
/// never taken off by `..`, as Windows does not.
pub(super) fn components(path: &str, base: &[String]) -> Option<Vec<String>> {
    if path.contains('\0') {
        return None;
    }
    let slashed = path.replace('\\', "/");
    let (prefix, rest) = split_prefix(&slashed)?;
    let mut parts: Vec<String> = match &prefix {
        Some(prefix) => vec![prefix.clone()],
        None if slashed.starts_with('/') => Vec::new(),
        None => base.to_vec(),
    };
    let floor = if prefix.is_some() || base.is_empty() || slashed.starts_with('/') {
        usize::from(prefix.is_some())
    } else {
        usize::from(base.first().is_some_and(|first| is_prefix_part(first)))
    };
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.len() > floor {
                    parts.pop();
                }
            }
            other if is_device_name(other) => return None,
            other => parts.push(other.to_string()),
        }
    }
    Some(parts)
}

/// The drive (`c:`) or share (`//server/share`) an absolute Windows path
/// starts with, and the rest; `None` when the form is outside every
/// folder.
fn split_prefix(path: &str) -> Option<(Option<String>, &str)> {
    if path.starts_with("/??/") {
        return None;
    }
    let verbatim = path
        .strip_prefix("//?/")
        .or_else(|| path.strip_prefix("//./"));
    if let Some(rest) = verbatim {
        if rest
            .get(..4)
            .is_some_and(|unc| unc.eq_ignore_ascii_case("unc/"))
        {
            return share(&rest[4..]);
        }
        // A drive, or nothing: a pipe, a volume, GLOBALROOT is outside.
        return drive(rest);
    }
    if let Some(rest) = path.strip_prefix("//") {
        return share(rest);
    }
    if has_drive(path) {
        return drive(path);
    }
    Some((None, path))
}

/// `c:/rest` as its drive and the rest; a drive-relative `c:rest` is
/// outside.
fn drive(path: &str) -> Option<(Option<String>, &str)> {
    if !has_drive(path) {
        return None;
    }
    let rest = &path[2..];
    if !rest.is_empty() && !rest.starts_with('/') {
        return None;
    }
    Some((Some(path[..2].to_ascii_lowercase()), rest))
}

/// `server/share/rest` as `//server/share` and the rest; a share with no
/// server or share name is outside.
fn share(path: &str) -> Option<(Option<String>, &str)> {
    let mut names = path.splitn(3, '/');
    let server = names.next().filter(|name| valid_share_name(name))?;
    let share = names.next().filter(|name| valid_share_name(name))?;
    let rest = names.next().unwrap_or("");
    Some((Some(format!("//{server}/{share}")), rest))
}

fn valid_share_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && name != "?"
}

fn is_prefix_part(part: &str) -> bool {
    part.starts_with("//") || has_drive(part)
}

fn has_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Whether `part` names a Windows device (`CON`, `NUL.txt`, `COM1`) and
/// this is Windows, where such a name opens the device in any folder.
fn is_device_name(part: &str) -> bool {
    cfg!(windows) && names_device(part)
}

/// Whether `part` is a Windows device name, on any platform.
pub(super) fn names_device(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or(part)
        .trim_end_matches(' ')
        .to_ascii_lowercase();
    if DEVICE_NAMES.contains(&stem.as_str()) {
        return true;
    }
    let numbered = |name: &str| {
        stem.strip_prefix(name)
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit() && n != "0")
    };
    numbered("com") || numbered("lpt")
}

pub(super) fn inside(path: &[String], root: &[String]) -> bool {
    !root.is_empty() && path.starts_with(root)
}

/// Whether `parts` (a path's parts inside the project) name a Signex
/// document or lie inside one: any part whose extension starts with `snx`,
/// in any case, so a file inside a `*.snxlib/` folder is one too (review 4,
/// major 3). Trailing dots and spaces are dropped first, as Windows drops
/// them when it opens the file, and an NTFS stream (`x.snxsch:s`) still
/// names the file.
pub(super) fn is_signex_document(parts: &[String], prefix: &str) -> bool {
    parts.iter().any(|name| names_document(name, prefix))
}

pub(super) fn names_document(name: &str, prefix: &str) -> bool {
    let name = name.trim_end_matches(['.', ' ']);
    let name = name.split(':').next().unwrap_or(name);
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| extension.to_ascii_lowercase().starts_with(prefix))
}

/// `path` (text) with its last part split off: the folder and the name.
/// `None` when there is no name to split (`/`, `x/..`).
pub(super) fn split_name(path: &str) -> Option<(&str, &str)> {
    let at = path.rfind(['/', '\\'])?;
    let (folder, name) = (&path[..at], &path[at + 1..]);
    let named = !name.is_empty() && name != "." && name != "..";
    named.then_some((if folder.is_empty() { "/" } else { folder }, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_device_names_are_known_on_every_platform() {
        for name in ["CON", "nul.txt", "Aux", "COM1", "lpt9.log", "prn "] {
            assert!(names_device(name), "{name}");
        }
        for name in ["console", "COM0", "COM10", "notes.txt", "null"] {
            assert!(!names_device(name), "{name}");
        }
    }

    #[test]
    fn the_first_part_of_an_absolute_path_is_never_taken_off() {
        let parts = |path: &str| components(path, &[]);
        assert_eq!(
            parts("C:\\..\\..\\Work"),
            Some(vec!["c:".to_string(), "Work".to_string()])
        );
        assert_eq!(
            parts("\\\\server\\share\\..\\..\\x"),
            Some(vec!["//server/share".to_string(), "x".to_string()])
        );
        assert_eq!(parts("C:x.csv"), None, "drive-relative");
        assert_eq!(parts("\\\\.\\pipe\\x"), None, "a named pipe");
        assert_eq!(parts("\\\\?\\GLOBALROOT\\Device\\x"), None);
        assert_eq!(parts("\\\\?\\Volume{1234}\\x"), None);
        assert_eq!(parts("\\??\\C:\\x"), None);
        assert_eq!(parts("\\\\server"), None, "no share");
        assert_eq!(parts("notebook/a\0b"), None, "a NUL");
    }
}
