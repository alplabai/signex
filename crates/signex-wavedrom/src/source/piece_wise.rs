// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-piece-wise.js, reading the wave array).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! A piece-wise analog wave: `wave: ["pw", {d: "m 0 0 l 1 1 …"}]`, SVG
//! path data in cycles across and lane heights up. `d` may also be an
//! array of commands and numbers.

use super::text::{js_number, wrong_type};
use crate::error::{Error, ErrorKind, Limit, ValueType, Warning, WarningKind};
use crate::json5::{Node, Value};
use crate::limits::MAX_PATH_NUMBERS_PER_LANE;
use crate::path_data::{Token, is_valid, tokens};
use crate::path_extent::extent;

/// Reads a wave array. Only `["pw", {d}]` draws; any other array is left
/// out with a warning, as upstream draws nothing for it.
pub(super) fn piece_wise(
    node: &Node,
    warnings: &mut Vec<Warning>,
) -> Result<Option<Vec<Token>>, Error> {
    let items = node.as_array().unwrap_or(&[]);
    let attributes = match items {
        [tag, attributes, ..] if tag.as_str() == Some("pw") && attributes.is_object() => attributes,
        _ => {
            warnings.push(Warning {
                kind: WarningKind::UnsupportedFeature(
                    "a wave array other than [\"pw\", {d: …}]".to_string(),
                ),
                span: node.span,
            });
            return Ok(None);
        }
    };
    let d = attributes
        .get("d")
        .ok_or_else(|| wrong_type("d", ValueType::Text, attributes.span))?;
    let text = path_text(d)?;
    let tokens = tokens(&text)
        .filter(|tokens| is_valid(tokens))
        .ok_or_else(|| Error::new(ErrorKind::InvalidPath, d.span))?;
    if tokens.len() > MAX_PATH_NUMBERS_PER_LANE {
        return Err(Error::new(
            ErrorKind::TooLarge {
                what: Limit::PathNumbersPerLane,
                limit: MAX_PATH_NUMBERS_PER_LANE,
            },
            d.span,
        ));
    }
    // Numbers are bounded, so the box is finite; a path whose box is not
    // is refused here rather than silently not drawn.
    let finite = extent(&tokens).is_some_and(|e| {
        [e.min_x, e.max_x, e.min_y, e.max_y]
            .iter()
            .all(|value| value.is_finite())
    });
    if !finite {
        return Err(Error::new(ErrorKind::InvalidPath, d.span));
    }
    Ok(Some(tokens))
}

/// `d` as path text: a string as written, an array's commands and numbers
/// joined by spaces.
fn path_text(d: &Node) -> Result<String, Error> {
    match &d.value {
        Value::String(text) => Ok(text.clone()),
        Value::Array(items) => {
            let mut parts = Vec::with_capacity(items.len());
            for item in items {
                match &item.value {
                    Value::String(text) => parts.push(text.clone()),
                    Value::Number(number) => parts.push(js_number(*number)),
                    _ => return Err(Error::new(ErrorKind::InvalidPath, item.span)),
                }
            }
            Ok(parts.join(" "))
        }
        _ => Err(wrong_type("d", ValueType::Text, d.span)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> (Result<Option<Vec<Token>>, ErrorKind>, Vec<Warning>) {
        let mut warnings = Vec::new();
        let result = crate::json5::parse(text, &mut warnings)
            .and_then(|node| piece_wise(&node, &mut warnings))
            .map_err(|error| error.kind);
        (result, warnings)
    }

    #[test]
    fn a_string_and_an_array_d_read_the_same() {
        let (string, _) = read("['pw', {d: 'm 0 0 l 1 0.5'}]");
        let (array, _) = read("['pw', {d: ['m', 0, 0, 'l', 1, 0.5]}]");
        assert_eq!(string, array);
        assert_eq!(string.ok().flatten().map(|tokens| tokens.len()), Some(6));
    }

    #[test]
    fn another_wave_array_warns_and_draws_nothing() {
        let (result, warnings) = read("['sin', {d: 'm 0 0'}]");
        assert_eq!(result, Ok(None));
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn a_bad_or_missing_d_is_an_error() {
        assert_eq!(read("['pw', {d: 'l 1 1'}]").0, Err(ErrorKind::InvalidPath));
        // A command without its numbers is not path data.
        assert_eq!(
            read("['pw', {d: 'm 0 0 q'}]").0,
            Err(ErrorKind::InvalidPath)
        );
        assert_eq!(
            read("['pw', {d: 'm 0 0 l 2e6 0'}]").0,
            Err(ErrorKind::InvalidPath)
        );
        assert_eq!(
            read("['pw', {d: 'm 0 0 ; 1'}]").0,
            Err(ErrorKind::InvalidPath)
        );
        assert!(matches!(
            read("['pw', {}]").0,
            Err(ErrorKind::WrongType { .. })
        ));
    }

    #[test]
    fn a_path_over_the_cap_is_too_large() {
        // `m` and `count` numbers (a whole number of pairs): count + 1 tokens.
        let numbers = |count: usize| format!("['pw', {{d: 'm {}'}}]", "0 ".repeat(count));
        assert!(read(&numbers(MAX_PATH_NUMBERS_PER_LANE - 2)).0.is_ok());
        assert_eq!(
            read(&numbers(MAX_PATH_NUMBERS_PER_LANE)).0,
            Err(ErrorKind::TooLarge {
                what: Limit::PathNumbersPerLane,
                limit: MAX_PATH_NUMBERS_PER_LANE,
            })
        );
    }
}
