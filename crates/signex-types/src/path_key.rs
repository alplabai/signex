//! How a path is turned into a comparison key: which case rule and which
//! separator rule apply (#694), and the key itself.
//!
//! The two rules are independent facts. Whether `A` and `a` are one name is a
//! property of the VOLUME (probed by the app, see its `volume_case`); whether
//! `\` separates path components is a property of the HOST OS (a backslash is
//! an ordinary filename character on macOS and Linux, even on a volume that
//! folds case).
//!
//! Pure text, never the disk: the key runs on the UI thread. It lives here so
//! the app and a headless reader key a project's sheets the same way.

use std::path::Path;

/// The case and separator rules [`fold_key`] applies.
///
/// An injectable input rather than a `cfg!(windows)` read inside the key
/// function, so every combination runs on every host, including the
/// Linux-only `cargo test` CI job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CaseFold {
    /// `A.snxsch` and `a.snxsch` are one file on this volume.
    pub fold_case: bool,
    /// `\` separates path components (the Windows host rule).
    pub backslash_is_separator: bool,
    /// `é` as one code point (NFC) and as `e` + a combining accent (NFD) are
    /// one name on this volume (APFS). NTFS keeps them apart, so this is off
    /// on a Windows host and on a volume that preserves case.
    pub normalize_unicode: bool,
}

impl Default for CaseFold {
    /// The host default, for a project whose volume is not probed yet.
    fn default() -> Self {
        Self::host_default()
    }
}

impl CaseFold {
    /// The Windows-host rules: case folded, `\` is a separator.
    pub const FOLD: Self = Self {
        fold_case: true,
        backslash_is_separator: true,
        normalize_unicode: false,
    };
    /// The POSIX-host rules on a case-sensitive volume: the path verbatim.
    pub const PRESERVE: Self = Self {
        fold_case: false,
        backslash_is_separator: false,
        normalize_unicode: false,
    };

    /// What the host family implies when the volume has not been probed (or
    /// cannot be): `FOLD` on Windows, `PRESERVE`
    /// elsewhere.
    pub const fn host_default() -> Self {
        Self::from_probe(cfg!(windows))
    }

    /// The rules for a volume whose probe answered `ignores_case`. Only the
    /// case rule follows the probe; the separator rule stays host-derived.
    /// Unicode normalisation is enabled on a macOS host only, where the
    /// case-insensitive volume is APFS / HFS+ (both normalise); FAT / exFAT
    /// volumes (Linux, or mounted on macOS) keep NFC and NFD apart, and the
    /// probe cannot tell them from APFS, so the conservative answer is off.
    pub const fn from_probe(ignores_case: bool) -> Self {
        Self {
            fold_case: ignores_case,
            backslash_is_separator: cfg!(windows),
            normalize_unicode: ignores_case && cfg!(target_os = "macos"),
        }
    }

    /// Case folded, backslash an ordinary character: the APFS shape.
    pub const fn case_only() -> Self {
        Self {
            fold_case: true,
            backslash_is_separator: false,
            normalize_unicode: false,
        }
    }

    /// Case folded and Unicode-normalised, backslash ordinary: APFS as the
    /// probe reports it on a macOS host.
    pub const fn apfs() -> Self {
        Self {
            fold_case: true,
            backslash_is_separator: false,
            normalize_unicode: true,
        }
    }
}

/// `path` as a key under `fold`: Unicode-normalised (NFC) where the volume
/// ignores the NFC / NFD difference, case-folded where it ignores case,
/// separator-folded on a Windows host, with `.` and `a/..` resolved (#1149).
pub fn fold_key(path: &Path, fold: CaseFold) -> String {
    let mut key = fold_name(&path.to_string_lossy(), fold);
    if fold.backslash_is_separator {
        key = key.replace('\\', "/");
    }
    collapse_dot_segments(&key)
}

/// `text` (a file name, or a path kept whole) with the letter rules of
/// `fold` only: NFC where the volume ignores NFC / NFD, case-folded where it
/// ignores case. No separator or dot-segment rule: [`fold_key`] adds those.
/// The one case fold for comparing names "up to case" (#3819), so a final
/// sigma, a long s or a decomposed accent folds as the path key folds it.
pub fn fold_name(text: &str, fold: CaseFold) -> String {
    let mut name = text.to_owned();
    if fold.normalize_unicode {
        name = unicode_normalization::UnicodeNormalization::nfc(name.as_str()).collect();
    }
    if fold.fold_case {
        // Full Unicode case fold: NTFS and APFS both fold non-ASCII letters, not only A-Z.
        name = name.chars().map(fold_char).collect();
    }
    name
}

/// The key writes to `path` are ordered under (ADR-0006, "Effect ordering
/// and completion"): the canonical caseless form, `\` read as `/`.
///
/// Independent of any volume or host rule, so one spelling's key never
/// changes between two saves. It merges every pair any [`CaseFold`] makes one
/// file (the order key of a path equals the order key of each of its
/// [`fold_key`]s), and over-merges the rest, which is safe for ordering only.
/// NFD, then `fold_char`, then NFD again. `ι` is kept as U+0345, the
/// combining mark that folds to it, so canonical ordering sees both alike.
pub fn order_key(path: &Path) -> String {
    use unicode_normalization::UnicodeNormalization;

    let text = path.to_string_lossy();
    let folded: String = text
        .nfd()
        .map(fold_char)
        .map(|c| if c == '\u{3b9}' { '\u{345}' } else { c })
        .collect();
    let key: String = folded.nfd().collect();
    collapse_dot_segments(&key.replace('\\', "/"))
}

/// Simple case fold in the shape of the NTFS / APFS upcase table: a letter
/// and its other-case form share one result, but a character that only
/// lowercases INTO an ASCII letter (the Kelvin sign `U+212A`) stays itself, so
/// a look-alike never shares an identity with the real path.
fn fold_char(c: char) -> char {
    fn single(mut chars: impl Iterator<Item = char>) -> Option<char> {
        let first = chars.next()?;
        chars.next().is_none().then_some(first)
    }
    let Some(upper) = single(c.to_uppercase()) else {
        return c;
    };
    match single(upper.to_lowercase()) {
        Some(lower) if single(lower.to_uppercase()) == Some(upper) => lower,
        _ => upper,
    }
}

/// Resolve `.` and `a/..` segments textually, so `W/./Top.snxsch` and
/// `W/Sub/../Top.snxsch` key as `W/Top.snxsch`.
///
/// Lexical on purpose: the key runs on the UI thread and must never touch the
/// disk. The limit is symlinks: a link and its target are two keys, and a
/// `..` after a symlinked directory is resolved against the link's own
/// parent. Telling those apart needs a `stat` or `canonicalize`, which a
/// caller can do off-thread before it builds the path.
fn collapse_dot_segments(key: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for (index, segment) in key.split('/').enumerate() {
        match segment {
            // An empty first segment is the root; later empties are `//`.
            "" if index > 0 => {}
            "." => {}
            ".." => match out.last() {
                Some(&last) if is_anchor(last) => {}
                Some(&last) if last != ".." => {
                    out.pop();
                }
                _ => out.push(".."),
            },
            other => out.push(other),
        }
    }
    match out.as_slice() {
        // Only the root survived: `join` would yield "".
        [""] => "/".to_string(),
        _ => out.join("/"),
    }
}

/// The root (`""` before the first `/`) or a drive prefix (`C:`), which `..`
/// cannot climb out of.
fn is_anchor(segment: &str) -> bool {
    segment.is_empty() || (segment.len() == 2 && segment.ends_with(':'))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn case_fold_covers_non_ascii_letters() {
        assert_eq!(
            fold_key(Path::new("/w/\u{c4}pfel.snxsch"), CaseFold::case_only()),
            fold_key(Path::new("/w/\u{e4}pfel.snxsch"), CaseFold::case_only()),
        );
    }

    /// #3819: a name folds as the path key folds it. A final sigma and a
    /// long s fold with their other forms, which `str::to_lowercase` does
    /// not do; NFC and NFD are one name only where the volume normalises.
    #[test]
    fn a_name_folds_final_sigma_long_s_and_nfd_as_the_path_key_does() {
        let fold = CaseFold::case_only();
        assert_eq!(fold_name("ΟΔΟΣ", fold), fold_name("οδοσ", fold));
        assert_eq!(fold_name("οδος", fold), fold_name("οδοσ", fold));
        assert_eq!(fold_name("ſheet", fold), fold_name("SHEET", fold));
        assert_ne!("ΟΔΟΣ".to_lowercase(), "οδοσ", "the fold this replaces");

        let (nfc, nfd) = ("Caf\u{e9}", "Cafe\u{301}");
        assert_eq!(
            fold_name(nfc, CaseFold::apfs()),
            fold_name(nfd, CaseFold::apfs())
        );
        assert_ne!(
            fold_name(nfc, fold),
            fold_name(nfd, fold),
            "NTFS keeps them apart"
        );

        let path = Path::new("/w/ΟΔΟΣ.snxsch");
        assert_eq!(
            fold_key(path, fold),
            fold_name(&path.to_string_lossy(), fold),
            "fold_key is fold_name plus the separator and dot rules"
        );
    }

    #[test]
    fn dot_dot_after_a_symlinked_directory_collapses_lexically() {
        // Behaviour pin: the key never touches the disk, so `link/..` is
        // resolved against the link's own parent even when `link` is a
        // symlink to a directory elsewhere.
        assert_eq!(
            fold_key(Path::new("/w/link/../Top.snxsch"), CaseFold::PRESERVE),
            fold_key(Path::new("/w/Top.snxsch"), CaseFold::PRESERVE),
        );
    }
}
