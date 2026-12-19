//! Tests only: an `icacls <file>` listing read as the access it grants, so a
//! Windows test can compare two files' DACLs without tripping on what grants
//! nothing on a file. Plain text, so it is tested on every platform.

use std::collections::{BTreeMap, BTreeSet};

/// The entries of an `icacls <path>` listing of a file, as icacls prints it:
/// the explicit ones in order, and the inherited ones (`(I)`) sorted, each
/// with the inheritance tokens `(OI)`, `(CI)` and `(NP)` left out, which
/// grant nothing on a file. Only inherited lines lose them; an explicit
/// line is kept exactly. The path before the first entry is left out
/// (`entry_lines`), so two files compare by their entries alone.
pub(crate) fn file_entries(listing: &str) -> (Vec<String>, Vec<String>) {
    let mut explicit = Vec::new();
    let mut inherited = Vec::new();
    for (who, tokens) in entry_lines(listing).into_iter().filter_map(entry) {
        if tokens.contains(&"I") {
            let kept: Vec<&str> = tokens
                .into_iter()
                .filter(|token| !matches!(*token, "OI" | "CI" | "NP"))
                .collect();
            inherited.push(format!("{who}:({})", kept.join(")(")));
        } else {
            explicit.push(format!("{who}:({})", tokens.join(")(")));
        }
    }
    inherited.sort();
    (explicit, inherited)
}

/// The access an `icacls <path>` listing of a file grants: per principal,
/// its rights, whether an entry is explicit or inherited. The tokens that
/// grant nothing on a file (`I`, `OI`, `CI`, `NP`) are left out, and an
/// inherit-only entry (`IO`) applies to children only, so it is left out
/// whole. Only allow entries are read: a test that needs a deny compares
/// `file_entries` instead.
pub(crate) fn file_access(listing: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut access: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (who, tokens) in entry_lines(listing).into_iter().filter_map(entry) {
        if tokens.contains(&"IO") {
            continue;
        }
        let rights = tokens
            .into_iter()
            .filter(|token| !matches!(*token, "I" | "OI" | "CI" | "NP"))
            .map(str::to_owned);
        access.entry(who.to_owned()).or_default().extend(rights);
    }
    access
}

/// `who:(T1)(T2)..` read as the principal and its tokens; `None` for a line
/// that is not an entry (the summary line).
fn entry(line: &str) -> Option<(&str, Vec<&str>)> {
    let (who, rights) = line.rsplit_once(':')?;
    if !rights.starts_with('(') {
        return None;
    }
    let tokens = rights
        .split(')')
        .map(|token| token.trim_start_matches('('))
        .filter(|token| !token.is_empty())
        .collect();
    Some((who.trim(), tokens))
}

/// One entry per line, trimmed. icacls prints `<path> <first entry>` and pads
/// every further entry line to start in the same column, so the first line
/// is cut at that column.
fn entry_lines(listing: &str) -> Vec<&str> {
    let mut lines = listing.lines().filter(|line| !line.trim().is_empty());
    let Some(first) = lines.next() else {
        return Vec::new();
    };
    let rest: Vec<&str> = lines.collect();
    let column = rest
        .first()
        .filter(|next| next.starts_with(' '))
        .map(|next| next.len() - next.trim_start().len());
    // shortcut: a one-entry listing has no padded line, so its path is cut at
    // the first space; a path holding a space would be misread. The tests'
    // temporary paths hold none; pass a relative name if that changes.
    let entry = match column {
        Some(column) => first.get(column..).unwrap_or(first),
        None => first.split_once(' ').map_or(first, |(_, entry)| entry),
    };
    std::iter::once(entry).chain(rest).map(str::trim).collect()
}

#[cfg(test)]
mod tests {
    use super::{file_access, file_entries};

    const FILE: &str = "C:\\Users\\RUNNER~1\\AppData\\Local\\Temp\\.tmpAb12\\a.snxsch";
    const OTHER: &str = "C:\\Users\\RUNNER~1\\AppData\\Local\\Temp\\.tmpAb12\\shared\\plain.snxsch";

    /// `entries` as `icacls <path>` lists them: the path before the first
    /// one, the rest padded to its column, then the summary line.
    fn listing(path: &str, entries: &[&str]) -> String {
        let pad = " ".repeat(path.chars().count() + 1);
        let mut out = format!("{path} {}\n", entries[0]);
        for entry in &entries[1..] {
            out.push_str(&format!("{pad}{entry}\n"));
        }
        out.push_str("\nSuccessfully processed 1 files; Failed processing 0 files\n");
        out
    }

    const BEFORE: [&str; 4] = [
        "Everyone:(R)",
        "NT AUTHORITY\\SYSTEM:(I)(OI)(CI)(F)",
        "BUILTIN\\Administrators:(I)(OI)(CI)(F)",
        "runneradmin:(I)(OI)(CI)(F)",
    ];
    const AFTER: [&str; 4] = [
        "Everyone:(R)",
        "runneradmin:(I)(F)",
        "NT AUTHORITY\\SYSTEM:(I)(F)",
        "BUILTIN\\Administrators:(I)(F)",
    ];

    /// What Windows CI listed for `a_replace_keeps_the_dacl`: only the
    /// inheritance tokens of inherited lines differ, which is the same.
    #[test]
    fn inheritance_tokens_on_inherited_lines_are_left_out() {
        let before = file_entries(&listing(FILE, &BEFORE));
        assert_eq!(before, file_entries(&listing(FILE, &AFTER)));
        assert_eq!(before.0, ["Everyone:(R)"]);
    }

    /// Two files with the same entries compare the same, whatever their
    /// paths: the path icacls prints before the first entry is left out
    /// (it was not, and every two files differed).
    #[test]
    fn the_path_before_the_first_entry_is_left_out() {
        let shared = [
            "NT AUTHORITY\\SYSTEM:(I)(F)",
            "BUILTIN\\Administrators:(I)(F)",
            "runneradmin:(I)(F)",
        ];
        let file = file_entries(&listing(FILE, &shared));
        assert_eq!(file, file_entries(&listing(OTHER, &shared)));
        assert_eq!(file.1.len(), 3, "{file:?}");
        let one = file_entries(&listing(FILE, &["runneradmin:(I)(F)"]));
        assert_eq!(one, file_entries(&listing(OTHER, &["runneradmin:(I)(F)"])));
        assert_eq!(one.1, ["runneradmin:(I)(F)"]);
    }

    /// Anything else differs: an explicit entry's tokens or place, a right,
    /// an inherited entry more or less.
    #[test]
    fn any_other_difference_is_kept() {
        let before = file_entries(&listing(FILE, &BEFORE));
        let mut explicit_tokens = BEFORE;
        explicit_tokens[0] = "Everyone:(OI)(R)";
        assert_ne!(before, file_entries(&listing(FILE, &explicit_tokens)));
        let mut more_rights = AFTER;
        more_rights[1] = "runneradmin:(I)(M)";
        assert_ne!(before, file_entries(&listing(FILE, &more_rights)));
        let one_more = [AFTER.as_slice(), &["BUILTIN\\Users:(I)(RX)"]].concat();
        assert_ne!(before, file_entries(&listing(OTHER, &one_more)));
        assert_ne!(
            file_entries(&listing(FILE, &["B:(W)", "A:(R)"])),
            file_entries(&listing(FILE, &["A:(R)", "B:(W)"]))
        );
    }

    /// Windows CI's listings for the refusal test: the shared folder's
    /// explicit entries and a file's inherited ones grant the same access;
    /// a file granting only the user grants less, one SID missing.
    #[test]
    fn access_ignores_the_explicit_or_inherited_form() {
        let explicit = [
            "NT AUTHORITY\\SYSTEM:(F)",
            "BUILTIN\\Administrators:(F)",
            "fv-az1\\runneradmin:(F)",
        ];
        let inherited = [
            "fv-az1\\runneradmin:(I)(OI)(CI)(F)",
            "NT AUTHORITY\\SYSTEM:(I)(F)",
            "BUILTIN\\Administrators:(I)(F)",
            "CREATOR OWNER:(I)(OI)(CI)(IO)(F)",
        ];
        let made_here = file_access(&listing(OTHER, &explicit));
        assert_eq!(made_here, file_access(&listing(FILE, &inherited)));
        assert_eq!(made_here.len(), 3, "{made_here:?}");
        let private = file_access(&listing(FILE, &["fv-az1\\runneradmin:(I)(F)"]));
        assert!(private.keys().all(|who| made_here.contains_key(who)));
        assert!(private.len() < made_here.len());
        let mut more = explicit;
        more[0] = "NT AUTHORITY\\SYSTEM:(M)";
        assert_ne!(made_here, file_access(&listing(OTHER, &more)));
    }
}
