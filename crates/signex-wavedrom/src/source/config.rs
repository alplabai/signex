// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/parse-config.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! `config`, `head` and `foot`. `vscale` is a Signex extension.

use super::text::{RichText, plain_text, rich_text, wrong_type};
use crate::error::{Error, ErrorKind, Span, ValueType, Warning, WarningKind};
use crate::json5::{Node, Value};
use crate::limits::{ARC_FONT_MAX, ARC_FONT_MIN, HSCALE_MAX, TICK_MAX, VSCALE_MAX, VSCALE_MIN};

/// The diagram-wide settings.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Config {
    /// Half cycles per cycle step, a whole number from 1 to 100.
    pub hscale: f64,
    pub vscale: f64,
    /// The first and last brick shown (`hbounds`, in bricks).
    pub xmin: f64,
    pub xmax: f64,
    /// Draw the dotted cycle marks.
    pub marks: bool,
    pub arc_font_size: Option<f64>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            hscale: 1.0,
            vscale: 1.0,
            xmin: 0.0,
            xmax: 1e12,
            marks: true,
            arc_font_size: None,
        }
    }
}

/// Tick or tock labels as written.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ticks {
    /// A number: labels count up from it.
    Offset(f64),
    /// A string split on whitespace, or an array: see `render::marks`.
    Words(Vec<String>),
}

/// `head` or `foot`.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Caption {
    pub text: Option<RichText>,
    pub tick: Option<Ticks>,
    pub tock: Option<Ticks>,
    pub every: Option<f64>,
}

impl Caption {
    /// Whether tick or tock labels take a row.
    pub fn has_ticks(&self) -> bool {
        self.tick.is_some() || self.tock.is_some()
    }
}

fn number(node: &Node, key: &str) -> Result<f64, Error> {
    node.as_f64()
        .ok_or_else(|| wrong_type(key, ValueType::Number, node.span))
}

fn ranged(node: &Node, key: &str, min: f64, max: f64) -> Result<f64, Error> {
    let value = number(node, key)?;
    if !(min..=max).contains(&value) {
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

/// Reads `config`.
pub(crate) fn config(node: &Node, warnings: &mut Vec<Warning>) -> Result<Config, Error> {
    if !node.is_object() {
        return Err(wrong_type("config", ValueType::Object, node.span));
    }
    let mut config = Config::default();
    for member in node.members() {
        let value = &member.node;
        match member.key.as_str() {
            "hscale" => config.hscale = hscale(number(value, "hscale")?),
            "vscale" => config.vscale = ranged(value, "vscale", VSCALE_MIN, VSCALE_MAX)?,
            "hbounds" => hbounds(value, &mut config)?,
            "marks" => config.marks = !matches!(value.value, Value::Bool(false)),
            "arcFontSize" => {
                config.arc_font_size =
                    Some(ranged(value, "arcFontSize", ARC_FONT_MIN, ARC_FONT_MAX)?);
            }
            "skin" => warnings.push(Warning {
                kind: WarningKind::SkinIgnored(value.as_str().unwrap_or("").to_string()),
                span: value.span,
            }),
            other => warnings.push(Warning {
                kind: WarningKind::UnknownKey(other.to_string()),
                span: member.key_span,
            }),
        }
    }
    Ok(config)
}

/// Upstream rounds and clamps: not above zero gives 1, above 100 gives 100.
fn hscale(value: f64) -> f64 {
    if value > 0.0 {
        value.round().clamp(1.0, HSCALE_MAX)
    } else {
        1.0
    }
}

/// `[first, last]` in cycles; ignored unless first < last.
fn hbounds(node: &Node, config: &mut Config) -> Result<(), Error> {
    let items = node
        .as_array()
        .ok_or_else(|| wrong_type("hbounds", ValueType::Array, node.span))?;
    let [first, last] = items else {
        return Ok(());
    };
    let first = ranged(first, "hbounds", -TICK_MAX, TICK_MAX)?.floor();
    let last = ranged(last, "hbounds", -TICK_MAX, TICK_MAX)?.ceil();
    if first < last {
        config.xmin = 2.0 * first;
        config.xmax = 2.0 * last.floor();
    }
    Ok(())
}

/// Reads `head` or `foot`.
pub(crate) fn caption(
    node: &Node,
    key: &str,
    warnings: &mut Vec<Warning>,
) -> Result<Caption, Error> {
    if !node.is_object() {
        return Err(wrong_type(key, ValueType::Object, node.span));
    }
    let mut caption = Caption::default();
    for member in node.members() {
        let value = &member.node;
        match member.key.as_str() {
            "text" => caption.text = rich_text(value, "text", warnings)?,
            "tick" => caption.tick = ticks(value, "tick", warnings)?,
            "tock" => caption.tock = ticks(value, "tock", warnings)?,
            "every" => caption.every = Some(ranged(value, "every", 1e-9, TICK_MAX)?),
            other => warnings.push(Warning {
                kind: WarningKind::UnknownKey(other.to_string()),
                span: member.key_span,
            }),
        }
    }
    Ok(caption)
}

/// `false` and `null` mean no labels; `true` counts from 1, as JavaScript
/// turns it into a number.
fn ticks(node: &Node, key: &str, warnings: &mut Vec<Warning>) -> Result<Option<Ticks>, Error> {
    let span: Span = node.span;
    match &node.value {
        Value::Null | Value::Bool(false) => Ok(None),
        Value::Bool(true) => Ok(Some(Ticks::Offset(1.0))),
        Value::Number(_) => Ok(Some(Ticks::Offset(ranged(node, key, -TICK_MAX, TICK_MAX)?))),
        Value::String(text) => Ok(Some(Ticks::Words(
            text.split_whitespace().map(str::to_string).collect(),
        ))),
        Value::Array(items) => {
            let mut words = Vec::with_capacity(items.len());
            for item in items {
                words.push(plain_text(item, key, warnings)?.unwrap_or_default());
            }
            Ok(Some(Ticks::Words(words)))
        }
        Value::Object(_) => Err(wrong_type(key, ValueType::Text, span)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_config(text: &str) -> Result<Config, ErrorKind> {
        let mut warnings = Vec::new();
        let node = crate::json5::parse(text, &mut warnings).map_err(|error| error.kind)?;
        config(&node, &mut warnings).map_err(|error| error.kind)
    }

    #[test]
    fn hscale_is_rounded_and_clamped() {
        assert_eq!(read_config("{hscale: 2.4}").map(|c| c.hscale), Ok(2.0));
        assert_eq!(read_config("{hscale: 500}").map(|c| c.hscale), Ok(100.0));
        assert_eq!(read_config("{hscale: -3}").map(|c| c.hscale), Ok(1.0));
    }

    #[test]
    fn vscale_out_of_range_is_an_error() {
        assert!(matches!(
            read_config("{vscale: 9}"),
            Err(ErrorKind::OutOfRange { .. })
        ));
        assert_eq!(read_config("{vscale: 2}").map(|c| c.vscale), Ok(2.0));
    }

    #[test]
    fn hbounds_convert_cycles_to_bricks() {
        let config = read_config("{hbounds: [1.5, 4]}");
        assert_eq!(config.map(|c| (c.xmin, c.xmax)), Ok((2.0, 8.0)));
    }

    #[test]
    fn marks_false_turns_them_off() {
        assert_eq!(read_config("{marks: false}").map(|c| c.marks), Ok(false));
    }
}
