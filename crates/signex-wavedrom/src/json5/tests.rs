use super::*;
use crate::error::{ErrorKind, Expected, WarningKind};

fn parsed(text: &str) -> Result<Node, crate::error::Error> {
    parse(text, &mut Vec::new())
}

#[test]
fn parses_plain_json() {
    let node = parsed(r#"{"signal": [{"name": "clk", "wave": "p..."}], "n": 1.5}"#);
    let node = node.ok();
    let signal = node.as_ref().and_then(|node| node.get("signal"));
    assert_eq!(signal.and_then(Node::as_array).map(<[Node]>::len), Some(1));
    assert_eq!(
        node.as_ref().and_then(|node| node.get("n")?.as_f64()),
        Some(1.5)
    );
}

#[test]
fn parses_unquoted_keys_single_quotes_trailing_commas() {
    let node = parsed("{ signal: [ { name: 'clk', wave: 'p.', }, ], }").ok();
    let name = node.as_ref().and_then(|node| {
        node.get("signal")?
            .as_array()?
            .first()?
            .get("name")?
            .as_str()
    });
    assert_eq!(name, Some("clk"));
}

#[test]
fn skips_comments_and_reads_hex() {
    let node = parsed("// head\n{ bits: 0x07 /* seven */ }").ok();
    assert_eq!(node.and_then(|node| node.get("bits")?.as_f64()), Some(7.0));
}

#[test]
fn reads_literals() {
    let node = parsed("[true, false, null, -Infinity]").ok();
    let items = node.as_ref().and_then(Node::as_array).map(<[Node]>::to_vec);
    let values: Option<Vec<Value>> =
        items.map(|items| items.into_iter().map(|item| item.value).collect());
    assert_eq!(
        values,
        Some(vec![
            Value::Bool(true),
            Value::Bool(false),
            Value::Null,
            Value::Number(f64::NEG_INFINITY)
        ])
    );
}

#[test]
fn spans_cover_the_value() {
    let node = parsed("{a: 'xy'}").ok();
    let span = node.and_then(|node| node.get("a").map(|value| value.span));
    assert_eq!(
        span.map(|span| (span.start.column, span.end.column)),
        Some((5, 9))
    );
}

#[test]
fn reports_line_and_column_of_an_unexpected_char() {
    let error = parsed("{\n  a: 1\n  b: 2\n}").err();
    let error = error.map(|error| (error.kind, error.span.start.line, error.span.start.column));
    assert_eq!(
        error,
        Some((
            ErrorKind::UnexpectedChar {
                found: 'b',
                expected: Expected::CommaOrCloseBrace
            },
            3,
            3
        ))
    );
}

#[test]
fn rejects_code() {
    let error = parsed("{signal: function () {}}").err();
    assert_eq!(
        error.map(|error| error.kind),
        Some(ErrorKind::UnknownWord {
            word: "function".to_string()
        })
    );
}

#[test]
fn deep_nesting_is_an_error_not_a_stack_overflow() {
    let text = "[".repeat(10_000);
    let error = parsed(&text).err();
    assert!(matches!(
        error.map(|error| error.kind),
        Some(ErrorKind::TooDeep { .. })
    ));
}

#[test]
fn trailing_content_is_an_error() {
    let error = parsed("{} {}").err();
    assert_eq!(
        error.map(|error| error.kind),
        Some(ErrorKind::TrailingContent)
    );
}

#[test]
fn an_empty_source_expects_a_value() {
    let error = parsed("  ").err();
    assert_eq!(
        error.map(|error| error.kind),
        Some(ErrorKind::UnexpectedEnd {
            expected: Expected::Value
        })
    );
}

#[test]
fn a_duplicate_key_warns_and_the_last_wins() {
    let mut warnings = Vec::new();
    let node = parse("{a: 1, a: 2}", &mut warnings).ok();
    assert_eq!(node.and_then(|node| node.get("a")?.as_f64()), Some(2.0));
    assert_eq!(
        warnings.first().map(|warning| warning.kind.clone()),
        Some(WarningKind::DuplicateKey("a".to_string()))
    );
}

#[test]
fn a_large_object_reads_in_linear_time_and_still_finds_a_duplicate() {
    let entries: Vec<String> = (0..20_000).map(|i| format!("k{i}: {i}")).collect();
    let tail = "k5: 9}";
    let text = format!("{{{}, {tail}", entries.join(", "));
    let mut warnings = Vec::new();
    let node = parse(&text, &mut warnings).ok();
    assert_eq!(node.as_ref().map(|node| node.members().len()), Some(20_001));
    assert_eq!(warnings.len(), 1);
    let offset = text.len() - tail.len();
    let span = warnings.first().map(|warning| warning.span);
    assert_eq!(
        span.map(|span| (span.start.offset, span.start.column, span.end.offset)),
        Some((offset, offset as u32 + 1, offset + 2))
    );
}

#[test]
fn a_huge_source_is_too_large() {
    let text = format!("'{}'", "a".repeat(crate::limits::MAX_SOURCE_BYTES));
    let error = parsed(&text).err();
    assert!(matches!(
        error.map(|error| error.kind),
        Some(ErrorKind::TooLarge { .. })
    ));
}
