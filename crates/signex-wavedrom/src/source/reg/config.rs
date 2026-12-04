// Ported from bit-field (github.com/wavedrom/bitfield @ 8f5fd3ef86: lib/schema.js, lib/render.js optDefaults).
// Copyright (c) 2015-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! A register diagram's `config`. `fontfamily` and `skin` are ignored with
//! a warning (the theme sets font and colours); `rect` style overrides are
//! not read.

use super::{js_round, out_of_range, reg_text, too_large};
use crate::error::{Error, Limit, ValueType, Warning, WarningKind};
use crate::json5::{Node, Value};
use crate::limits::{
    MAX_REG_BITS, MAX_REG_LANES, MAX_REG_LEGEND, REG_FONT_MAX, REG_FONT_MIN, REG_HSPACE_MIN,
    REG_OFFSET_MAX, REG_SPACE_MAX, REG_TRIM_MAX,
};
use crate::source::text::{js_number, wrong_type};

/// `config.label.left` / `right`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LaneLabel {
    /// The same text on every lane.
    Fixed(String),
    /// The lane index plus this number.
    Offset(f64),
    /// One text per lane, lane 0 first; a missing or empty one is the index.
    PerLane(Vec<Option<String>>),
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Margins {
    pub top: Option<f64>,
    pub right: Option<f64>,
    pub bottom: Option<f64>,
    pub left: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RegConfig {
    pub hspace: f64,
    pub vspace: Option<f64>,
    pub lanes: usize,
    pub bits: Option<usize>,
    pub fontsize: Option<f64>,
    pub fontweight: String,
    pub compact: bool,
    pub hflip: bool,
    pub vflip: bool,
    pub sparse: bool,
    pub uneven: bool,
    pub trim: Option<f64>,
    pub offset: f64,
    /// `None` without a legend; `Some` (maybe empty) with one. Source order
    /// is kept (a JavaScript object puts integer-like keys first).
    pub legend: Option<Vec<(String, Option<f64>)>>,
    pub margin: Margins,
    pub label_left: Option<LaneLabel>,
    pub label_right: Option<LaneLabel>,
}

impl Default for RegConfig {
    fn default() -> RegConfig {
        RegConfig {
            hspace: 800.0,
            vspace: None,
            lanes: 1,
            bits: None,
            fontsize: None,
            fontweight: "normal".to_string(),
            compact: false,
            hflip: false,
            vflip: false,
            sparse: false,
            uneven: false,
            trim: None,
            offset: 0.0,
            legend: None,
            margin: Margins::default(),
            label_left: None,
            label_right: None,
        }
    }
}

pub(super) fn read_config(node: &Node, warnings: &mut Vec<Warning>) -> Result<RegConfig, Error> {
    if !node.is_object() {
        return Err(wrong_type("config", ValueType::Object, node.span));
    }
    let mut config = RegConfig::default();
    for member in node.members() {
        let value = &member.node;
        let key = member.key.as_str();
        match key {
            "hspace" => config.hspace = rounded(value, key, REG_HSPACE_MIN, REG_SPACE_MAX)?,
            "vspace" => config.vspace = Some(positive(value, key, REG_SPACE_MAX)?),
            "lanes" => config.lanes = count(value, key, MAX_REG_LANES, Limit::RegLanes)?,
            "bits" => config.bits = Some(count(value, key, MAX_REG_BITS, Limit::RegBits)?),
            "fontsize" => config.fontsize = Some(rounded(value, key, REG_FONT_MIN, REG_FONT_MAX)?),
            "fontweight" => config.fontweight = fontweight(value, warnings),
            "compact" => config.compact = flag(value, key)?,
            "hflip" => config.hflip = flag(value, key)?,
            "vflip" => config.vflip = flag(value, key)?,
            "sparse" => config.sparse = flag(value, key)?,
            "uneven" => config.uneven = flag(value, key)?,
            "trim" => config.trim = Some(positive(value, key, REG_TRIM_MAX)?),
            "offset" => config.offset = ranged(value, key, -REG_OFFSET_MAX, REG_OFFSET_MAX)?,
            "legend" => config.legend = Some(legend(value)?),
            "margin" => config.margin = margins(value, warnings)?,
            "label" => lane_labels(value, &mut config, warnings)?,
            "skin" => warnings.push(Warning {
                kind: WarningKind::SkinIgnored(value.as_str().unwrap_or("").to_string()),
                span: value.span,
            }),
            "fontfamily" => warnings.push(Warning {
                kind: WarningKind::UnsupportedFeature("\"fontfamily\"".to_string()),
                span: member.key_span,
            }),
            other => warnings.push(Warning {
                kind: WarningKind::UnknownKey(other.to_string()),
                span: member.key_span,
            }),
        }
    }
    Ok(config)
}

fn number(node: &Node, key: &str) -> Result<f64, Error> {
    node.as_f64()
        .ok_or_else(|| wrong_type(key, ValueType::Number, node.span))
}

pub(super) fn ranged(node: &Node, key: &str, min: f64, max: f64) -> Result<f64, Error> {
    let value = number(node, key)?;
    if !(min..=max).contains(&value) {
        return Err(out_of_range(key, min, max, node.span));
    }
    Ok(value)
}

/// Rounded as upstream rounds (`Math.round`), then range-checked.
fn rounded(node: &Node, key: &str, min: f64, max: f64) -> Result<f64, Error> {
    let value = js_round(number(node, key)?);
    if !(min..=max).contains(&value) {
        return Err(out_of_range(key, min, max, node.span));
    }
    Ok(value)
}

/// Above zero, up to `max`.
fn positive(node: &Node, key: &str, max: f64) -> Result<f64, Error> {
    let value = number(node, key)?;
    if !(value > 0.0 && value <= max) {
        return Err(out_of_range(key, 0.0, max, node.span));
    }
    Ok(value)
}

/// A rounded count from 1; over `cap` is `TooLarge`.
fn count(node: &Node, key: &str, cap: usize, what: Limit) -> Result<usize, Error> {
    let value = js_round(number(node, key)?);
    if value.is_nan() || value < 1.0 {
        return Err(out_of_range(key, 1.0, cap as f64, node.span));
    }
    if value > cap as f64 {
        return Err(too_large(what, cap, node.span));
    }
    Ok(value as usize)
}

pub(super) fn optional_number(node: &Node, key: &str) -> Result<Option<f64>, Error> {
    match node.value {
        Value::Null => Ok(None),
        _ => number(node, key).map(Some),
    }
}

fn flag(node: &Node, key: &str) -> Result<bool, Error> {
    match node.value {
        Value::Bool(value) => Ok(value),
        Value::Null => Ok(false),
        _ => Err(wrong_type(key, ValueType::Bool, node.span)),
    }
}

/// CSS font weights only; anything else keeps `normal` with a warning.
fn fontweight(node: &Node, warnings: &mut Vec<Warning>) -> String {
    const WEIGHTS: [&str; 13] = [
        "normal", "bold", "bolder", "lighter", "100", "200", "300", "400", "500", "600", "700",
        "800", "900",
    ];
    let text = match &node.value {
        Value::String(text) => text.clone(),
        Value::Number(number) => js_number(*number),
        _ => String::new(),
    };
    if WEIGHTS.contains(&text.as_str()) {
        return text;
    }
    warnings.push(Warning {
        kind: WarningKind::UnsupportedFeature(format!("font weight {text:?}")),
        span: node.span,
    });
    "normal".to_string()
}

/// `{"label": type, ...}` in source order.
fn legend(node: &Node) -> Result<Vec<(String, Option<f64>)>, Error> {
    if !node.is_object() {
        return Err(wrong_type("legend", ValueType::Object, node.span));
    }
    let members = node.members();
    if members.len() > MAX_REG_LEGEND {
        return Err(too_large(Limit::RegLegend, MAX_REG_LEGEND, node.span));
    }
    let mut entries: Vec<(String, Option<f64>)> = Vec::with_capacity(members.len());
    for member in members {
        let kind = optional_number(&member.node, "legend")?;
        // A repeated key keeps its first place and takes the last value, as
        // a JavaScript object does; the parser has warned already.
        match entries.iter_mut().find(|(name, _)| *name == member.key) {
            Some(entry) => entry.1 = kind,
            None => entries.push((member.key.clone(), kind)),
        }
    }
    Ok(entries)
}

fn margins(node: &Node, warnings: &mut Vec<Warning>) -> Result<Margins, Error> {
    if !node.is_object() {
        return Err(wrong_type("margin", ValueType::Object, node.span));
    }
    let mut margins = Margins::default();
    for member in node.members() {
        let key = member.key.as_str();
        let slot = match key {
            "top" => &mut margins.top,
            "right" => &mut margins.right,
            "bottom" => &mut margins.bottom,
            "left" => &mut margins.left,
            other => {
                warnings.push(Warning {
                    kind: WarningKind::UnknownKey(other.to_string()),
                    span: member.key_span,
                });
                continue;
            }
        };
        *slot = Some(ranged(&member.node, key, -REG_SPACE_MAX, REG_SPACE_MAX)?);
    }
    Ok(margins)
}

fn lane_labels(
    node: &Node,
    config: &mut RegConfig,
    warnings: &mut Vec<Warning>,
) -> Result<(), Error> {
    if !node.is_object() {
        return Err(wrong_type("label", ValueType::Object, node.span));
    }
    for member in node.members() {
        match member.key.as_str() {
            "left" => config.label_left = lane_label(&member.node, "left", warnings)?,
            "right" => config.label_right = lane_label(&member.node, "right", warnings)?,
            other => warnings.push(Warning {
                kind: WarningKind::UnknownKey(other.to_string()),
                span: member.key_span,
            }),
        }
    }
    Ok(())
}

fn lane_label(
    node: &Node,
    key: &str,
    warnings: &mut Vec<Warning>,
) -> Result<Option<LaneLabel>, Error> {
    match &node.value {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(LaneLabel::Fixed(text.clone()))),
        Value::Number(_) => {
            let offset = ranged(node, key, -REG_OFFSET_MAX, REG_OFFSET_MAX)?;
            Ok(Some(LaneLabel::Offset(offset)))
        }
        Value::Array(items) => {
            let mut labels = Vec::with_capacity(items.len().min(MAX_REG_LANES));
            for item in items.iter().take(MAX_REG_LANES) {
                // JavaScript's `lab[index] || index`: empty text and 0 fall back.
                let text = match item.value {
                    Value::Number(number) if number == 0.0 || number.is_nan() => None,
                    Value::Bool(false) => None,
                    _ => reg_text(item, key, warnings)?,
                };
                labels.push(text.filter(|text| !text.is_empty()));
            }
            Ok(Some(LaneLabel::PerLane(labels)))
        }
        _ => Err(wrong_type(key, ValueType::Text, node.span)),
    }
}
