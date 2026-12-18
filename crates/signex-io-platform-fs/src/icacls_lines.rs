//! Tests only: an `icacls <file>` listing read as the access it grants, so a
//! Windows test can compare two files' DACLs without tripping on what grants
//! nothing on a file. Plain text, so it is tested on every platform.

/// The entries of an `icacls` listing of a file (its path already removed):
/// the explicit ones in order, and the inherited ones (`(I)`) sorted, each
/// with the inheritance tokens `(OI)`, `(CI)` and `(NP)` left out, which
/// grant nothing on a file. Only inherited lines lose them; an explicit
/// line is kept exactly.
pub(crate) fn file_entries(listing: &str) -> (Vec<String>, Vec<String>) {
    let mut explicit = Vec::new();
    let mut inherited = Vec::new();
    for line in listing.lines().map(str::trim) {
        let Some((who, rights)) = line.rsplit_once(':') else {
            continue;
        };
        if !rights.starts_with('(') {
            continue;
        }
        let tokens: Vec<&str> = rights
            .split(')')
            .map(|token| token.trim_start_matches('('))
            .filter(|token| !token.is_empty())
            .collect();
        if tokens.contains(&"I") {
            let kept: Vec<&str> = tokens
                .into_iter()
                .filter(|token| !matches!(*token, "OI" | "CI" | "NP"))
                .collect();
            inherited.push(format!("{}:({})", who.trim(), kept.join(")(")));
        } else {
            explicit.push(format!("{}:{rights}", who.trim()));
        }
    }
    inherited.sort();
    (explicit, inherited)
}

#[cfg(test)]
mod tests {
    use super::file_entries;

    const BEFORE: &str = " Everyone:(R)
                 NT AUTHORITY\\SYSTEM:(I)(OI)(CI)(F)
                 BUILTIN\\Administrators:(I)(OI)(CI)(F)
                 runneradmin:(I)(OI)(CI)(F)

Successfully processed 1 files; Failed processing 0 files
";
    const AFTER: &str = " Everyone:(R)
                 runneradmin:(I)(F)
                 NT AUTHORITY\\SYSTEM:(I)(F)
                 BUILTIN\\Administrators:(I)(F)

Successfully processed 1 files; Failed processing 0 files
";

    /// What Windows CI listed for `a_replace_keeps_the_dacl`: only the
    /// inheritance tokens of inherited lines differ, which is the same.
    #[test]
    fn inheritance_tokens_on_inherited_lines_are_left_out() {
        assert_eq!(file_entries(BEFORE), file_entries(AFTER));
        assert_eq!(file_entries(BEFORE).0, ["Everyone:(R)"]);
    }

    /// Anything else differs: an explicit entry's tokens or place, a right,
    /// an inherited entry more or less.
    #[test]
    fn any_other_difference_is_kept() {
        let explicit_tokens = BEFORE.replace("Everyone:(R)", "Everyone:(OI)(R)");
        assert_ne!(file_entries(BEFORE), file_entries(&explicit_tokens));
        let more_rights = AFTER.replace("runneradmin:(I)(F)", "runneradmin:(I)(M)");
        assert_ne!(file_entries(BEFORE), file_entries(&more_rights));
        let one_more = AFTER.replace(
            " Everyone:(R)\n",
            " Everyone:(R)\n                 BUILTIN\\Users:(I)(RX)\n",
        );
        assert_ne!(file_entries(BEFORE), file_entries(&one_more));
        let reordered = " A:(R)\n B:(W)\n";
        assert_ne!(file_entries(" B:(W)\n A:(R)\n"), file_entries(reordered));
    }
}
