//! One cell of an exported CSV file, as every CSV writer that hands user
//! text to a spreadsheet writes it (#3250).
//!
//! RFC 4180 quoting: a cell holding a comma, a quote or a line break is
//! quoted and its quotes doubled. Separators, line endings and any byte
//! order mark stay with each writer.
//!
//! Spreadsheet formula injection (OWASP "CSV Injection"): a cell whose first
//! character is `=`, `+`, `-`, `@`, TAB or CR is run as a formula by Excel and
//! friends, and the cells hold user data. [`encode`] prefixes such a cell
//! with a single quote (`'`, which spreadsheets hide) and always quotes it.
//! A leading `+`/`-` stays untouched when what follows is a plain number with
//! an optional alphabetic unit (`-5V`, `+3.3V`, `-12`), because that cannot
//! form a formula and the quote would corrupt legitimate rail names.

/// Whether a spreadsheet would read `s` as a formula (see the module docs).
pub fn is_formula_lead(s: &str) -> bool {
    match s.chars().next() {
        Some('=' | '@' | '\t' | '\r') => true,
        Some('+' | '-') => !is_signed_number_with_unit(s),
        _ => false,
    }
}

/// `[+-]digits[.digits]` followed only by letters / `%` (`-5V`, `+3.3V`).
fn is_signed_number_with_unit(s: &str) -> bool {
    let body = s[1..].trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let digits = s.len() - 1 - body.len();
    digits > 0 && body.chars().all(|c| c.is_alphabetic() || c == '%')
}

/// `cell` as written to the file: a formula lead neutralised with `'` and
/// quoted, any other cell quoted when it holds a comma, a quote or a line
/// break.
pub fn encode(cell: &str) -> String {
    let neutralised = is_formula_lead(cell);
    let text = if neutralised {
        format!("'{cell}")
    } else {
        cell.to_string()
    };
    if neutralised || text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

/// A cell as it was before a writer neutralised it: `'` followed by a
/// formula lead, behind any further quotes (`'=x`, `''=x`), loses one `'`;
/// any other cell, `'abc` and `'-5V` too, stays as read. This undoes
/// [`encode`] only for a writer that also gives a cell typed as `'=x` one
/// more `'` (the schematic table export). A file that holds `'=x` or `''=x`
/// as written by hand reads back as `=x` or `'=x`.
pub fn decode_neutralised(cell: String) -> String {
    match cell.strip_prefix('\'') {
        Some(rest) if is_formula_lead(rest.trim_start_matches('\'')) => rest.to_string(),
        _ => cell,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoding_gives_back_a_neutralised_cell_and_keeps_the_rest() {
        for (read, cell) in [
            ("'=HYPERLINK(\"x\")", "=HYPERLINK(\"x\")"),
            ("'@SUM(A1)", "@SUM(A1)"),
            ("'+cmd", "+cmd"),
            ("'\tx", "\tx"),
            ("-5V", "-5V"),
            ("'abc", "'abc"),
            ("'-5V", "'-5V"),
            ("''=x", "'=x"),
            ("'''@a", "''@a"),
            ("''abc", "''abc"),
            ("'", "'"),
            ("", ""),
        ] {
            assert_eq!(decode_neutralised(read.to_string()), cell, "{read:?}");
        }
    }

    fn row(cells: &[&str]) -> String {
        cells
            .iter()
            .copied()
            .map(encode)
            .collect::<Vec<_>>()
            .join(",")
    }

    #[test]
    fn cells_escape_quotes_and_multibyte_text_byte_for_byte() {
        assert_eq!(
            row(&["a\"b\"\"", "é,\"日本\"", "plain", "\"", ""]),
            "\"a\"\"b\"\"\"\"\",\"é,\"\"日本\"\"\",plain,\"\"\"\","
        );
    }

    #[test]
    fn formula_leading_cells_are_quoted_and_neutralised() {
        assert_eq!(
            row(&[
                "=HYPERLINK(\"http://x\")",
                "@SUM(A1)",
                "+1+1",
                "-1+cmd|' /c calc'!A0"
            ]),
            "\"'=HYPERLINK(\"\"http://x\"\")\",\"'@SUM(A1)\",\"'+1+1\",\"'-1+cmd|' /c calc'!A0\""
        );
        assert_eq!(row(&["\tx"]), "\"'\tx\"");
        assert_eq!(row(&["\rx"]), "\"'\rx\"");
    }

    #[test]
    fn legitimate_values_stay_readable() {
        assert_eq!(
            row(&["-5V", "+3.3V", "-12", "10k", "a=b"]),
            "-5V,+3.3V,-12,10k,a=b"
        );
        // A sign alone, or a sign then an operator, is not a number.
        assert_eq!(row(&["-", "-V", "-5+2"]), "\"'-\",\"'-V\",\"'-5+2\"");
    }
}
