//! RFC 4180 CSV emitter for BOM export.
//!
//! Emits with UTF-8 BOM prefix and CRLF line endings for Windows compatibility.
//!
//! Spreadsheet formula injection (OWASP "CSV Injection"): [`write_csv_row`]
//! writes every cell, the header row too, through
//! [`signex_types::csv_cell::encode`], which neutralises a formula lead and
//! keeps signed values such as `-5V` as written (see that module's docs).

pub(crate) use signex_types::csv_cell::is_formula_lead;

use super::{BomColumn, BomError, BomTable};

/// Emit a BOM table as RFC 4180 CSV with UTF-8 BOM.
pub fn emit(table: &BomTable, columns: &[BomColumn]) -> Result<Vec<u8>, BomError> {
    let mut output = Vec::new();

    // Prepend UTF-8 BOM so Excel auto-detects encoding
    output.extend_from_slice(b"\xef\xbb\xbf");

    // Write header row
    let headers: Vec<&str> = columns.iter().map(|col| col.header()).collect();
    write_csv_row(&mut output, &headers)?;
    output.extend_from_slice(b"\r\n");

    // Write data rows
    for row in &table.rows {
        let mut fields: Vec<String> = Vec::new();

        for col in columns {
            fields.push(super::cell_text(row, col));
        }

        write_csv_row(&mut output, &fields)?;
        output.extend_from_slice(b"\r\n");
    }

    // One total line per currency under a priced BOM (#1023), after an
    // empty line so an importer reading parts stops before the totals.
    let totals = super::total_lines(table, columns);
    if !totals.is_empty() {
        output.extend_from_slice(b"\r\n");
    }
    for line in totals {
        let fields: Vec<String> = line.into_iter().map(|(text, _)| text).collect();
        write_csv_row(&mut output, &fields)?;
        output.extend_from_slice(b"\r\n");
    }

    Ok(output)
}

/// Write a single CSV row with proper quoting and escaping per RFC 4180.
pub(crate) fn write_csv_row(
    output: &mut Vec<u8>,
    fields: &[impl AsRef<str>],
) -> Result<(), BomError> {
    for (i, field) in fields.iter().enumerate() {
        output.extend_from_slice(signex_types::csv_cell::encode(field.as_ref()).as_bytes());
        // Add comma separator, except after last field
        if i < fields.len() - 1 {
            output.push(b',');
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_escapes_quotes_and_multibyte_text_byte_for_byte() {
        let mut out = Vec::new();
        write_csv_row(&mut out, &["a\"b\"\"", "é,\"日本\"", "plain", "\"", ""]).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "\"a\"\"b\"\"\"\"\",\"é,\"\"日本\"\"\",plain,\"\"\"\","
        );
    }

    fn row(fields: &[&str]) -> String {
        let mut out = Vec::new();
        write_csv_row(&mut out, fields).unwrap();
        String::from_utf8(out).unwrap()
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

    #[test]
    fn header_row_is_neutralised_too() {
        let table = BomTable::default();
        let out = emit(&table, &[BomColumn::Custom("=evil()".into())]).unwrap();
        assert!(String::from_utf8(out).unwrap().contains("\"'=evil()\""));
    }
}
