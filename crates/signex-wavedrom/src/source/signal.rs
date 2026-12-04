// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/rec.js, lib/parse-wave-lanes.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! The `signal` list: lanes in drawing order, with the group brackets the
//! nested arrays make.

use super::Spanned;
use super::text::{RichText, js_number, rich_text, wrong_type};
use crate::error::{Error, ErrorKind, Limit, Span, ValueType, Warning, WarningKind};
use crate::json5::{Node, Value};
use crate::limits::{MAX_GROUPS, MAX_LANES, PERIOD_MAX, PHASE_MAX};

/// One row: a signal, a spacer (`{}`) or a row with only nodes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Lane {
    pub name: Option<RichText>,
    pub wave: Option<Spanned<String>>,
    pub data: Vec<RichText>,
    pub node: Option<Spanned<String>>,
    pub phase: f64,
    pub period: f64,
    /// Left indent from the groups around it.
    pub indent: f64,
    pub group_path: Vec<String>,
    pub span: Span,
}

/// A bracket drawn left of the lanes `first..first + count`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Group {
    pub x: f64,
    pub first: usize,
    pub count: usize,
    pub name: Option<String>,
}

/// Lanes and groups in the order the nested arrays give them.
#[derive(Debug, Default)]
pub(crate) struct Signals {
    pub lanes: Vec<Lane>,
    pub groups: Vec<Group>,
}

struct Walk<'w> {
    x: f64,
    signals: Signals,
    path: Vec<String>,
    warnings: &'w mut Vec<Warning>,
}

/// Reads the `signal` array.
pub(crate) fn signals(node: &Node, warnings: &mut Vec<Warning>) -> Result<Signals, Error> {
    let items = node
        .as_array()
        .ok_or_else(|| wrong_type("signal", ValueType::Array, node.span))?;
    let mut walk = Walk {
        x: 0.0,
        signals: Signals::default(),
        path: Vec::new(),
        warnings,
    };
    walk.items(items)?;
    Ok(walk.signals)
}

/// A group name is a leading string or number.
fn group_name(items: &[Node]) -> Option<String> {
    match items.first().map(|first| &first.value) {
        Some(Value::String(name)) => Some(name.clone()),
        Some(Value::Number(number)) => Some(js_number(*number)),
        _ => None,
    }
}

impl Walk<'_> {
    /// Walks one array; returns its own indent and name for the bracket the
    /// caller draws around it.
    fn items(&mut self, items: &[Node]) -> Result<(f64, Option<String>), Error> {
        let name = group_name(items);
        let indent = if name.is_some() { 25.0 } else { 10.0 };
        self.x += indent;
        if let Some(name) = &name {
            self.path.push(name.clone());
        }
        for item in items {
            match &item.value {
                Value::Array(children) => {
                    if self.signals.groups.len() >= MAX_GROUPS {
                        return Err(Error::new(
                            ErrorKind::TooLarge {
                                what: Limit::Groups,
                                limit: MAX_GROUPS,
                            },
                            item.span,
                        ));
                    }
                    let first = self.signals.lanes.len();
                    let (x, child_name) = self.items(children)?;
                    self.signals.groups.push(Group {
                        x,
                        first,
                        count: self.signals.lanes.len() - first,
                        name: child_name,
                    });
                }
                Value::Object(_) | Value::Null => self.lane(item)?,
                _ => {}
            }
        }
        let own_x = self.x;
        self.x -= indent;
        if name.is_some() {
            self.path.pop();
        }
        Ok((own_x, name))
    }

    fn lane(&mut self, node: &Node) -> Result<(), Error> {
        if self.signals.lanes.len() >= MAX_LANES {
            return Err(Error::new(
                ErrorKind::TooLarge {
                    what: Limit::Lanes,
                    limit: MAX_LANES,
                },
                node.span,
            ));
        }
        let mut lane = lane(node, self.warnings)?;
        lane.indent = self.x;
        lane.group_path = self.path.clone();
        self.signals.lanes.push(lane);
        Ok(())
    }
}

fn ranged(node: &Node, key: &str, min: f64, max: f64, open_min: bool) -> Result<f64, Error> {
    let value = node
        .as_f64()
        .ok_or_else(|| wrong_type(key, ValueType::Number, node.span))?;
    let below = if open_min { value <= min } else { value < min };
    if below || value > max || value.is_nan() {
        return Err(Error::new(
            ErrorKind::OutOfRange {
                key: key.to_string(),
                min,
                max,
            },
            node.span,
        ));
    }
    Ok(value)
}

fn spanned_string(node: &Node, key: &str) -> Result<Spanned<String>, Error> {
    let text = node
        .as_str()
        .ok_or_else(|| wrong_type(key, ValueType::String, node.span))?;
    Ok(Spanned {
        value: text.to_string(),
        span: node.span,
    })
}

/// Reads one lane object (`null` is read as a spacer).
fn lane(node: &Node, warnings: &mut Vec<Warning>) -> Result<Lane, Error> {
    let mut lane = Lane {
        name: None,
        wave: None,
        data: Vec::new(),
        node: None,
        phase: 0.0,
        period: 1.0,
        indent: 0.0,
        group_path: Vec::new(),
        span: node.span,
    };
    for member in node.members() {
        let value = &member.node;
        if matches!(value.value, Value::Null) {
            continue;
        }
        match member.key.as_str() {
            "name" => lane.name = rich_text(value, "name", warnings)?,
            "wave" => lane.wave = wave(value, warnings)?,
            "data" => lane.data = data(value, warnings)?,
            "node" => lane.node = Some(spanned_string(value, "node")?),
            "phase" => lane.phase = ranged(value, "phase", -PHASE_MAX, PHASE_MAX, false)?,
            "period" => lane.period = ranged(value, "period", 0.0, PERIOD_MAX, true)?,
            "over" | "under" => warnings.push(Warning {
                kind: WarningKind::UnsupportedFeature(format!("\"{}\"", member.key)),
                span: member.key_span,
            }),
            // Other keys are the author's own data; WaveJSON allows them.
            _ => {}
        }
    }
    Ok(lane)
}

fn wave(node: &Node, warnings: &mut Vec<Warning>) -> Result<Option<Spanned<String>>, Error> {
    if node.as_array().is_some() {
        warnings.push(Warning {
            kind: WarningKind::UnsupportedFeature("a piece-wise wave".to_string()),
            span: node.span,
        });
        return Ok(None);
    }
    spanned_string(node, "wave").map(Some)
}

/// A string is split on whitespace; an array gives one label per item.
fn data(node: &Node, warnings: &mut Vec<Warning>) -> Result<Vec<RichText>, Error> {
    match &node.value {
        Value::String(text) => Ok(text.split_whitespace().map(RichText::markup).collect()),
        Value::Array(items) => {
            let mut labels = Vec::with_capacity(items.len());
            for item in items {
                labels.push(rich_text(item, "data", warnings)?.unwrap_or_default());
            }
            Ok(labels)
        }
        Value::Number(number) => Ok(vec![RichText::unstyled(js_number(*number))]),
        _ => Err(wrong_type("data", ValueType::Text, node.span)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Signals {
        let mut warnings = Vec::new();
        crate::json5::parse(text, &mut warnings)
            .and_then(|node| signals(&node, &mut warnings))
            .unwrap_or_default()
    }

    #[test]
    fn nested_arrays_make_groups_and_indents() {
        let signals = read("[{name:'clk'}, ['Master', ['ctrl', {name:'w'}], {name:'a'}], {}]");
        let indents: Vec<f64> = signals.lanes.iter().map(|lane| lane.indent).collect();
        assert_eq!(indents, vec![10.0, 60.0, 35.0, 10.0]);
        let groups: Vec<(f64, usize, usize, Option<&str>)> = signals
            .groups
            .iter()
            .map(|g| (g.x, g.first, g.count, g.name.as_deref()))
            .collect();
        assert_eq!(
            groups,
            vec![(60.0, 1, 1, Some("ctrl")), (35.0, 1, 2, Some("Master"))]
        );
        assert_eq!(signals.lanes[1].group_path, vec!["Master", "ctrl"]);
    }

    #[test]
    fn data_string_is_split_on_whitespace() {
        let signals = read("[{data: ' A1  A2 '}]");
        let labels: Vec<&str> = signals.lanes[0].data.iter().map(RichText::plain).collect();
        assert_eq!(labels, vec!["A1", "A2"]);
    }

    #[test]
    fn a_null_lane_is_a_spacer() {
        assert_eq!(read("[null, {}]").lanes.len(), 2);
    }

    #[test]
    fn period_must_be_above_zero() {
        let mut warnings = Vec::new();
        let error = crate::json5::parse("[{period: 0}]", &mut warnings)
            .and_then(|node| signals(&node, &mut warnings))
            .err();
        assert!(matches!(
            error.map(|error| error.kind),
            Some(ErrorKind::OutOfRange { .. })
        ));
    }
}
