//! JSON5 strings: single or double quotes, the JSON escapes plus `\v`,
//! `\0`, `\xHH`, `\'` and line continuations. A raw line break inside a
//! string is an error, as in JSON5.

use super::cursor::Cursor;
use crate::error::{Error, ErrorKind, Span};

/// Reads a string at the cursor, which sits on its opening quote.
pub(super) fn read(cursor: &mut Cursor) -> Result<String, Error> {
    let start = cursor.position();
    let quote = cursor.bump();
    let mut text = String::new();
    loop {
        let Some(c) = cursor.peek() else {
            return Err(unterminated(start, cursor));
        };
        if Some(c) == quote {
            cursor.bump();
            return Ok(text);
        }
        if matches!(c, '\n' | '\r') {
            return Err(unterminated(start, cursor));
        }
        if c == '\\' {
            escape(cursor, &mut text)?;
        } else {
            cursor.bump();
            text.push(c);
        }
    }
}

fn unterminated(start: crate::error::Position, cursor: &Cursor) -> Error {
    Error::new(
        ErrorKind::UnterminatedString,
        Span::new(start, cursor.position()),
    )
}

fn invalid_escape(start: crate::error::Position, cursor: &Cursor) -> Error {
    Error::new(
        ErrorKind::InvalidEscape,
        Span::new(start, cursor.position()),
    )
}

/// Reads one escape (the cursor sits on the backslash) into `text`.
fn escape(cursor: &mut Cursor, text: &mut String) -> Result<(), Error> {
    let start = cursor.position();
    cursor.bump();
    let Some(c) = cursor.bump() else {
        return Err(invalid_escape(start, cursor));
    };
    match c {
        'b' => text.push('\u{8}'),
        'f' => text.push('\u{c}'),
        'n' => text.push('\n'),
        'r' => text.push('\r'),
        '\r' => {
            // `\` CR LF is one line continuation.
            if cursor.peek() == Some('\n') {
                cursor.bump();
            }
        }
        't' => text.push('\t'),
        'v' => text.push('\u{b}'),
        '0' if !cursor.peek().is_some_and(|next| next.is_ascii_digit()) => text.push('\0'),
        '1'..='9' | '0' => return Err(invalid_escape(start, cursor)),
        'x' => text.push(hex_char(cursor, 2).ok_or_else(|| invalid_escape(start, cursor))?),
        'u' => text.push(unicode(cursor).ok_or_else(|| invalid_escape(start, cursor))?),
        '\n' | '\u{2028}' | '\u{2029}' => {}
        other => text.push(other),
    }
    Ok(())
}

fn hex_value(cursor: &mut Cursor, digits: usize) -> Option<u32> {
    let mut value = 0;
    for _ in 0..digits {
        let digit = cursor.peek()?.to_digit(16)?;
        cursor.bump();
        value = value * 16 + digit;
    }
    Some(value)
}

fn hex_char(cursor: &mut Cursor, digits: usize) -> Option<char> {
    char::from_u32(hex_value(cursor, digits)?)
}

/// `\uXXXX`, joining a surrogate pair written as two escapes. A lone
/// surrogate becomes U+FFFD, since Rust text cannot hold one.
fn unicode(cursor: &mut Cursor) -> Option<char> {
    let first = hex_value(cursor, 4)?;
    if !(0xD800..0xDC00).contains(&first) {
        return Some(char::from_u32(first).unwrap_or('\u{FFFD}'));
    }
    if !cursor.starts_with("\\u") {
        return Some('\u{FFFD}');
    }
    cursor.bump();
    cursor.bump();
    let second = hex_value(cursor, 4)?;
    if !(0xDC00..0xE000).contains(&second) {
        return Some('\u{FFFD}');
    }
    char::from_u32(0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(text: &str) -> Result<String, ErrorKind> {
        read(&mut Cursor::new(text)).map_err(|error| error.kind)
    }

    #[test]
    fn reads_both_quote_styles() {
        assert_eq!(string("'it\"s'"), Ok("it\"s".to_string()));
        assert_eq!(string("\"it's\""), Ok("it's".to_string()));
    }

    /// `'\u<hex>…'` built at run time, so the escape is in the test input.
    fn unicode_escapes(units: &[&str]) -> String {
        let backslash = char::from(92);
        let body: String = units
            .iter()
            .map(|unit| format!("{backslash}u{unit}"))
            .collect();
        format!("'{body}'")
    }

    #[test]
    fn decodes_escapes() {
        assert_eq!(string(r"'a\nb\t\x41\0'"), Ok("a\nb\tA\0".to_string()));
        assert_eq!(
            string(&unicode_escapes(&["00e9"])),
            Ok("\u{e9}".to_string())
        );
        assert_eq!(
            string(&unicode_escapes(&["d83d", "de00"])),
            Ok("\u{1F600}".to_string())
        );
        assert_eq!(string(r"'\q'"), Ok("q".to_string()));
    }

    #[test]
    fn a_line_continuation_joins_the_lines() {
        assert_eq!(string("'ab\\\ncd'"), Ok("abcd".to_string()));
        assert_eq!(string("'ab\\\r\ncd'"), Ok("abcd".to_string()));
    }

    #[test]
    fn a_lone_surrogate_is_a_replacement_char() {
        let text = unicode_escapes(&["d800"]).replace('\'', "");
        assert_eq!(string(&format!("'{text}x'")), Ok("\u{FFFD}x".to_string()));
    }

    #[test]
    fn rejects_bad_strings() {
        assert_eq!(string("'open"), Err(ErrorKind::UnterminatedString));
        assert_eq!(string("'a\nb'"), Err(ErrorKind::UnterminatedString));
        assert_eq!(string(r"'\1'"), Err(ErrorKind::InvalidEscape));
        assert_eq!(string(r"'\xZ1'"), Err(ErrorKind::InvalidEscape));
    }
}
