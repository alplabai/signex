//! Text values: lane names, data labels, group names and captions.
//! Strings and numbers are read as text; rich text (JsonML `tspan`
//! arrays) is flattened to its characters until it is drawn as rich text.

use crate::error::{Error, ErrorKind, Span, ValueType, Warning, WarningKind};
use crate::json5::{Node, Value};

/// A number as JavaScript writes it: integers without a decimal point.
pub(crate) fn js_number(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return format!("{}", value as i64);
    }
    format!("{value}")
}

/// A string read as a number the way JavaScript's `Number()` does: blank is
/// 0, `0x…` is hexadecimal, anything else not a number is NaN.
pub(crate) fn js_to_number(text: &str) -> f64 {
    let text = text.trim();
    if text.is_empty() {
        return 0.0;
    }
    let (sign, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    if unsigned == "Infinity" {
        return sign * f64::INFINITY;
    }
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return u64::from_str_radix(hex, 16).map_or(f64::NAN, |value| value as f64);
    }
    let is_decimal = unsigned
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'));
    if !is_decimal {
        return f64::NAN;
    }
    unsigned
        .parse::<f64>()
        .map_or(f64::NAN, |value| sign * value)
}

/// The text of `node`, or `None` for `null` (no text). An object is a
/// type error.
pub(crate) fn plain_text(
    node: &Node,
    key: &str,
    warnings: &mut Vec<Warning>,
) -> Result<Option<String>, Error> {
    match &node.value {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.clone())),
        Value::Number(number) => Ok(Some(js_number(*number))),
        Value::Bool(flag) => Ok(Some(flag.to_string())),
        Value::Array(items) => {
            warnings.push(Warning {
                kind: WarningKind::UnsupportedFeature("rich text".to_string()),
                span: node.span,
            });
            let mut text = String::new();
            flatten(items, &mut text);
            Ok(Some(text))
        }
        Value::Object(_) => Err(wrong_type(key, ValueType::Text, node.span)),
    }
}

/// Appends the text leaves of a JsonML array: the first string of an array
/// is its tag name and attribute objects carry no text.
fn flatten(items: &[Node], text: &mut String) {
    let skip_tag = items.first().is_some_and(|first| first.as_str().is_some());
    for item in items.iter().skip(usize::from(skip_tag)) {
        match &item.value {
            Value::String(leaf) => text.push_str(leaf),
            Value::Number(number) => text.push_str(&js_number(*number)),
            Value::Array(children) => flatten(children, text),
            _ => {}
        }
    }
}

pub(crate) fn wrong_type(key: &str, expected: ValueType, span: Span) -> Error {
    Error::new(
        ErrorKind::WrongType {
            key: key.to_string(),
            expected,
        },
        span,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_as_javascript_writes_them() {
        assert_eq!(js_number(3.0), "3");
        assert_eq!(js_number(-0.0), "0");
        assert_eq!(js_number(0.5), "0.5");
        assert_eq!(js_number(f64::NAN), "NaN");
    }

    #[test]
    fn strings_read_as_javascript_numbers() {
        assert_eq!(js_to_number(" 2.5 "), 2.5);
        assert_eq!(js_to_number(""), 0.0);
        assert_eq!(js_to_number("-3"), -3.0);
        assert_eq!(js_to_number("0x10"), 16.0);
        assert!(js_to_number("abc").is_nan());
        assert!(js_to_number("inf").is_nan());
    }

    #[test]
    fn rich_text_is_flattened_with_a_warning() {
        let mut warnings = Vec::new();
        let node = crate::json5::parse(
            "['tspan', {class: 'h1'}, 'A', ['tspan', 'B'], 1]",
            &mut warnings,
        );
        let text = node
            .ok()
            .and_then(|node| plain_text(&node, "text", &mut warnings).ok().flatten());
        assert_eq!(text.as_deref(), Some("AB1"));
        assert_eq!(warnings.len(), 1);
    }
}
