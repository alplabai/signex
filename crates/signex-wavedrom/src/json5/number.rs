//! JSON5 numbers: an optional sign, then `Infinity`, `NaN`, a hexadecimal
//! `0x…` integer, or a decimal with optional leading or trailing point and
//! exponent.

use super::cursor::Cursor;
use crate::error::{Error, ErrorKind, Expected, Span};

/// Reads a number at the cursor (which sits on a sign, digit, `.`, `I` or
/// `N`).
pub(super) fn read(cursor: &mut Cursor) -> Result<f64, Error> {
    let start = cursor.position();
    let mut sign = 1.0;
    if let Some(c @ ('+' | '-')) = cursor.peek() {
        cursor.bump();
        if c == '-' {
            sign = -1.0;
        }
    }
    let magnitude = if cursor.starts_with("Infinity") {
        bump_n(cursor, "Infinity".len());
        f64::INFINITY
    } else if cursor.starts_with("NaN") {
        bump_n(cursor, "NaN".len());
        f64::NAN
    } else if cursor.starts_with("0x") || cursor.starts_with("0X") {
        bump_n(cursor, 2);
        hex(cursor)?
    } else {
        decimal(cursor, start)?
    };
    if cursor
        .peek()
        .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$')
    {
        return Err(Error::new(
            ErrorKind::InvalidNumber,
            Span::new(start, cursor.char_span().end),
        ));
    }
    Ok(sign * magnitude)
}

fn bump_n(cursor: &mut Cursor, count: usize) {
    for _ in 0..count {
        cursor.bump();
    }
}

fn hex(cursor: &mut Cursor) -> Result<f64, Error> {
    let mut value = 0.0_f64;
    let mut digits = 0;
    while let Some(digit) = cursor.peek().and_then(|c| c.to_digit(16)) {
        cursor.bump();
        value = value * 16.0 + f64::from(digit);
        digits += 1;
    }
    if digits == 0 {
        return Err(expected(cursor, Expected::HexDigit));
    }
    Ok(value)
}

fn expected(cursor: &Cursor, expected: Expected) -> Error {
    match cursor.peek() {
        Some(found) => Error::new(
            ErrorKind::UnexpectedChar { found, expected },
            cursor.char_span(),
        ),
        None => Error::new(ErrorKind::UnexpectedEnd { expected }, cursor.char_span()),
    }
}

fn take_digits(cursor: &mut Cursor, text: &mut String) -> usize {
    let mut count = 0;
    while let Some(c) = cursor.peek().filter(char::is_ascii_digit) {
        cursor.bump();
        text.push(c);
        count += 1;
    }
    count
}

fn decimal(cursor: &mut Cursor, start: crate::error::Position) -> Result<f64, Error> {
    let mut text = String::new();
    let integer_digits = take_digits(cursor, &mut text);
    if integer_digits > 1 && text.starts_with('0') {
        return Err(Error::new(
            ErrorKind::InvalidNumber,
            Span::new(start, cursor.position()),
        ));
    }
    let mut fraction_digits = 0;
    if cursor.peek() == Some('.') {
        cursor.bump();
        text.push('.');
        fraction_digits = take_digits(cursor, &mut text);
    }
    if integer_digits + fraction_digits == 0 {
        return Err(expected(cursor, Expected::Digit));
    }
    if let Some(e @ ('e' | 'E')) = cursor.peek() {
        cursor.bump();
        text.push(e);
        if let Some(sign @ ('+' | '-')) = cursor.peek() {
            cursor.bump();
            text.push(sign);
        }
        if take_digits(cursor, &mut text) == 0 {
            return Err(expected(cursor, Expected::Digit));
        }
    }
    text.parse::<f64>().map_err(|_| {
        Error::new(
            ErrorKind::InvalidNumber,
            Span::new(start, cursor.position()),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str) -> Result<f64, ErrorKind> {
        read(&mut Cursor::new(text)).map_err(|error| error.kind)
    }

    #[test]
    fn reads_decimal_forms() {
        assert_eq!(number("12"), Ok(12.0));
        assert_eq!(number("-1.5"), Ok(-1.5));
        assert_eq!(number("+.5"), Ok(0.5));
        assert_eq!(number("5."), Ok(5.0));
        assert_eq!(number("1e3"), Ok(1000.0));
        assert_eq!(number("2E-1"), Ok(0.2));
    }

    #[test]
    fn reads_hex_and_specials() {
        assert_eq!(number("0x07"), Ok(7.0));
        assert_eq!(number("-0XfF"), Ok(-255.0));
        assert_eq!(number("Infinity"), Ok(f64::INFINITY));
        assert!(number("NaN").is_ok_and(f64::is_nan));
    }

    #[test]
    fn rejects_malformed_numbers() {
        assert_eq!(number("01"), Err(ErrorKind::InvalidNumber));
        assert_eq!(number("12abc"), Err(ErrorKind::InvalidNumber));
        assert!(number("0x").is_err());
        assert!(number("1e").is_err());
        assert!(number("-").is_err());
        assert!(number(".").is_err());
    }
}
