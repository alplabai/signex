//! The `edge` list. An edge is a string (`"a~>b label"`, or with
//! Signal:Cell ends, `"req:2~>ack:3 t_ack"`), or an object holding that
//! string under `edge` plus the optional `thresholdHigh` / `thresholdLow`
//! levels in percent.

use super::Spanned;
use super::text::wrong_type;
use crate::error::{Error, ErrorKind, Limit, ValueType, Warning, WarningKind};
use crate::json5::{Node, Value};
use crate::limits::MAX_EDGES;

/// One edge. The threshold levels are checked here; drawing them comes
/// with the threshold lines.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Edge {
    pub text: Spanned<String>,
}

/// Reads the `edge` array.
pub(crate) fn edges(node: &Node, warnings: &mut Vec<Warning>) -> Result<Vec<Edge>, Error> {
    let items = node
        .as_array()
        .ok_or_else(|| wrong_type("edge", ValueType::Array, node.span))?;
    if items.len() > MAX_EDGES {
        return Err(Error::new(
            ErrorKind::TooLarge {
                what: Limit::Edges,
                limit: MAX_EDGES,
            },
            node.span,
        ));
    }
    items.iter().map(|item| edge(item, warnings)).collect()
}

fn edge(node: &Node, warnings: &mut Vec<Warning>) -> Result<Edge, Error> {
    match &node.value {
        Value::String(text) => Ok(Edge {
            text: Spanned {
                value: text.clone(),
                span: node.span,
            },
        }),
        Value::Object(_) => edge_object(node, warnings),
        _ => Err(wrong_type("edge", ValueType::StringOrObject, node.span)),
    }
}

fn edge_object(node: &Node, warnings: &mut Vec<Warning>) -> Result<Edge, Error> {
    let text = node
        .get("edge")
        .and_then(|text| {
            Some(Spanned {
                value: text.as_str()?.to_string(),
                span: text.span,
            })
        })
        .ok_or_else(|| wrong_type("edge", ValueType::String, node.span))?;
    let mut has_threshold = false;
    for member in node.members() {
        match member.key.as_str() {
            "edge" => {}
            key @ ("thresholdHigh" | "thresholdLow") => {
                percent(&member.node, key)?;
                has_threshold = true;
            }
            other => warnings.push(Warning {
                kind: WarningKind::UnknownKey(other.to_string()),
                span: member.key_span,
            }),
        }
    }
    if has_threshold {
        warnings.push(Warning {
            kind: WarningKind::UnsupportedFeature("threshold levels".to_string()),
            span: node.span,
        });
    }
    Ok(Edge { text })
}

/// A level from 0 to 100 percent; anything else is an error, never clamped.
fn percent(node: &Node, key: &str) -> Result<Spanned<f64>, Error> {
    let value = node
        .as_f64()
        .ok_or_else(|| wrong_type(key, ValueType::Number, node.span))?;
    if !(0.0..=100.0).contains(&value) {
        return Err(Error::new(
            ErrorKind::OutOfRange {
                key: key.to_string(),
                min: 0.0,
                max: 100.0,
            },
            node.span,
        ));
    }
    Ok(Spanned {
        value,
        span: node.span,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Vec<Edge>, ErrorKind> {
        let mut warnings = Vec::new();
        let node = crate::json5::parse(text, &mut warnings).map_err(|error| error.kind)?;
        edges(&node, &mut warnings).map_err(|error| error.kind)
    }

    #[test]
    fn strings_and_objects_are_edges() {
        let edges =
            read("['a~>b', {edge: 'vout:1~>vout:3 t_r', thresholdHigh: 90, thresholdLow: 10}]");
        let edges = edges.unwrap_or_default();
        assert_eq!(edges.len(), 2);
        assert_eq!(edges[1].text.value, "vout:1~>vout:3 t_r");
    }

    #[test]
    fn a_threshold_out_of_range_is_an_error() {
        assert!(matches!(
            read("[{edge: 'a~>b', thresholdLow: -5}]"),
            Err(ErrorKind::OutOfRange { .. })
        ));
    }

    #[test]
    fn an_object_without_edge_is_an_error() {
        assert!(matches!(
            read("[{thresholdHigh: 50}]"),
            Err(ErrorKind::WrongType { .. })
        ));
    }
}
