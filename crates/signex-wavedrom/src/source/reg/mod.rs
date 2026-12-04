// Ported from bit-field (github.com/wavedrom/bitfield @ 8f5fd3ef86: lib/schema.js, lib/render.js).
// Copyright (c) 2015-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! `{reg: [...], config: {...}}`: a bit-field register diagram, read and
//! checked here so that drawing it cannot fail. Numbers upstream rounds
//! (`hspace`, `lanes`, `bits`, `fontsize`) are rounded; values outside a
//! range are errors, never a silent default.

mod config;

pub(crate) use config::{LaneLabel, RegConfig};

use super::text::{flatten, plain_text, wrong_type};
use crate::error::{Error, ErrorKind, Limit, Span, ValueType, Warning, WarningKind};
use crate::json5::{Node, Value};
use crate::limits::{
    MAX_REG_ATTR_ROWS, MAX_REG_BITS, MAX_REG_LABELS, MAX_REG_TEXT_BYTES, REG_ROTATE_MAX,
};
use config::{optional_number, ranged, read_config};

/// A field label: text, or a number drawn as binary, one digit per bit.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RegLabel {
    Text(String),
    Bits(i64),
}

/// One field, starting from bit 0.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RegField {
    pub bits: usize,
    pub name: Option<RegLabel>,
    /// Rows under the field; a `None` row is skipped but keeps its place.
    pub attrs: Vec<Option<RegLabel>>,
    /// `type`: 2..=7 pick a colour, any other number a grey shade.
    pub kind: Option<f64>,
    pub rotate: Option<f64>,
    pub span: Span,
}

impl RegField {
    /// No name and no type: drawn as reserved.
    pub fn is_reserved(&self) -> bool {
        self.name.is_none() && self.kind.is_none()
    }
}

/// A register diagram as written.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RegSource {
    pub fields: Vec<RegField>,
    pub config: RegConfig,
}

impl RegSource {
    /// The register width: `config.bits`, else the fields' sum.
    pub fn width_bits(&self) -> usize {
        self.config
            .bits
            .unwrap_or_else(|| self.fields.iter().map(|field| field.bits).sum())
    }

    /// Bits per lane (upstream's `mod`), at least 1.
    pub fn lane_bits(&self) -> usize {
        self.width_bits().div_ceil(self.config.lanes.max(1)).max(1)
    }
}

/// Reads a register diagram: `None` when the root is not one (no `reg`,
/// or a `signal` list, which wins as upstream).
pub(crate) fn read(root: &Node, warnings: &mut Vec<Warning>) -> Result<Option<RegSource>, Error> {
    if !root.is_object() || root.get("signal").is_some() {
        return Ok(None);
    }
    let Some(reg) = root.get("reg") else {
        return Ok(None);
    };
    let items = reg
        .as_array()
        .ok_or_else(|| wrong_type("reg", ValueType::Array, reg.span))?;
    let mut fields = Vec::with_capacity(items.len().min(MAX_REG_BITS));
    let mut total = 0usize;
    for item in items {
        let field = field(item, warnings)?;
        total = total.saturating_add(field.bits);
        if total > MAX_REG_BITS {
            return Err(too_large(Limit::RegBits, MAX_REG_BITS, item.span));
        }
        fields.push(field);
    }
    let mut config = RegConfig::default();
    let mut config_span = reg.span;
    for member in root.members() {
        match member.key.as_str() {
            "reg" => {}
            "config" => {
                config = read_config(&member.node, warnings)?;
                config_span = member.node.span;
            }
            other => warnings.push(Warning {
                kind: WarningKind::UnknownKey(other.to_string()),
                span: member.key_span,
            }),
        }
    }
    let source = RegSource { fields, config };
    if source.width_bits() == 0 {
        return Err(out_of_range("bits", 1.0, MAX_REG_BITS as f64, reg.span));
    }
    check_labels(&source)?;
    check_lane_labels(&source.config, config_span)?;
    Ok(Some(source))
}

fn field(node: &Node, warnings: &mut Vec<Warning>) -> Result<RegField, Error> {
    if !node.is_object() {
        return Err(wrong_type("reg", ValueType::Object, node.span));
    }
    let mut field = RegField {
        bits: 0,
        name: None,
        attrs: Vec::new(),
        kind: None,
        rotate: None,
        span: node.span,
    };
    for member in node.members() {
        let value = &member.node;
        match member.key.as_str() {
            "bits" => field.bits = field_bits(value)?,
            "name" => field.name = label(value, "name", warnings)?,
            "attr" => field.attrs = attrs(value, warnings)?,
            "type" => field.kind = optional_number(value, "type")?,
            "rotate" => {
                field.rotate = Some(ranged(value, "rotate", -REG_ROTATE_MAX, REG_ROTATE_MAX)?);
            }
            "rect" => warnings.push(Warning {
                kind: WarningKind::UnsupportedFeature("\"rect\"".to_string()),
                span: member.key_span,
            }),
            other => warnings.push(Warning {
                kind: WarningKind::UnknownKey(other.to_string()),
                span: member.key_span,
            }),
        }
    }
    if field.bits == 0 {
        return Err(wrong_type("bits", ValueType::Integer, node.span));
    }
    Ok(field)
}

/// `bits`: a whole number from 1 up to the bit cap.
fn field_bits(node: &Node) -> Result<usize, Error> {
    let value = node
        .as_f64()
        .filter(|value| value.fract() == 0.0)
        .ok_or_else(|| wrong_type("bits", ValueType::Integer, node.span))?;
    if value < 1.0 {
        return Err(out_of_range("bits", 1.0, MAX_REG_BITS as f64, node.span));
    }
    if value > MAX_REG_BITS as f64 {
        return Err(too_large(Limit::RegBits, MAX_REG_BITS, node.span));
    }
    Ok(value as usize)
}

/// A name or attribute row: a number is drawn as binary.
fn label(node: &Node, key: &str, warnings: &mut Vec<Warning>) -> Result<Option<RegLabel>, Error> {
    if let Value::Number(number) = node.value {
        return Ok(Some(RegLabel::Bits(to_i64(number))));
    }
    Ok(reg_text(node, key, warnings)?.map(RegLabel::Text))
}

/// Register labels are plain text: a JsonML array is drawn as its text
/// with a warning, and markup in a string is drawn literally.
pub(super) fn reg_text(
    node: &Node,
    key: &str,
    warnings: &mut Vec<Warning>,
) -> Result<Option<String>, Error> {
    let Some(items) = node.as_array() else {
        return plain_text(node, key, warnings);
    };
    warnings.push(Warning {
        kind: WarningKind::UnsupportedFeature("rich text in register labels".to_string()),
        span: node.span,
    });
    let mut text = String::new();
    flatten(items, &mut text);
    Ok(Some(text))
}

/// `attr`: one row, or an array of rows (`null` rows are skipped but keep
/// their place); at most `MAX_REG_ATTR_ROWS` rows.
fn attrs(node: &Node, warnings: &mut Vec<Warning>) -> Result<Vec<Option<RegLabel>>, Error> {
    match node.as_array() {
        Some(items) if items.len() > MAX_REG_ATTR_ROWS => {
            Err(too_large(Limit::RegAttrRows, MAX_REG_ATTR_ROWS, node.span))
        }
        Some(items) => items
            .iter()
            .map(|item| label(item, "attr", warnings))
            .collect(),
        None => {
            let row = label(node, "attr", warnings)?;
            Ok(row.into_iter().map(Some).collect())
        }
    }
}

/// A number as JavaScript's integer bit operations read it, without the
/// 32-bit wrap: the fraction is dropped, out-of-range values saturate.
fn to_i64(value: f64) -> i64 {
    if value.is_finite() {
        value.trunc() as i64
    } else {
        0
    }
}

/// Counts the texts drawing will make, and their bytes, lane by lane: a
/// field's name and rows are drawn again in every lane it covers, so a
/// small register width split over many lanes would otherwise multiply a
/// wide binary label or a long name without bound. A `null` row counts as
/// a label: it still takes a row of height.
fn check_labels(source: &RegSource) -> Result<(), Error> {
    let lane_bits = source.lane_bits();
    let lanes = source.config.lanes;
    let mut lsb = 0usize;
    let (mut labels, mut bytes) = (0usize, 0usize);
    for field in &source.fields {
        let msb = lsb + field.bits - 1;
        let first = lsb / lane_bits;
        let last = (msb / lane_bits).min(lanes.saturating_sub(1));
        let drawn_lanes = if first < lanes { last - first + 1 } else { 0 };
        let cells = |label: Option<&RegLabel>| match label {
            None | Some(RegLabel::Text(_)) => 1,
            Some(RegLabel::Bits(_)) => field.bits,
        };
        let text_bytes = |label: Option<&RegLabel>| match label {
            Some(RegLabel::Text(text)) => text.len(),
            _ => 0,
        };
        let rows = || field.attrs.iter().map(Option::as_ref);
        let per_lane = 2
            + field.name.as_ref().map_or(0, |name| cells(Some(name)))
            + rows().map(cells).sum::<usize>();
        let per_lane_bytes =
            text_bytes(field.name.as_ref()) + rows().map(text_bytes).sum::<usize>();
        labels = labels.saturating_add(drawn_lanes.saturating_mul(per_lane));
        bytes = bytes.saturating_add(drawn_lanes.saturating_mul(per_lane_bytes));
        if labels > MAX_REG_LABELS {
            return Err(too_large(Limit::RegLabels, MAX_REG_LABELS, field.span));
        }
        if bytes > MAX_REG_TEXT_BYTES {
            let limit = MAX_REG_TEXT_BYTES;
            return Err(too_large(Limit::RegTextBytes, limit, field.span));
        }
        lsb += field.bits;
    }
    Ok(())
}

/// Lane labels are drawn on every lane: their bytes, over all lanes, share
/// the text budget's cap on their own.
fn check_lane_labels(config: &RegConfig, span: Span) -> Result<(), Error> {
    let lanes = config.lanes;
    let bytes = |label: &Option<LaneLabel>| match label {
        Some(LaneLabel::Fixed(text)) => text.len().saturating_mul(lanes),
        Some(LaneLabel::PerLane(texts)) => texts
            .iter()
            .take(lanes)
            .map(|text| text.as_ref().map_or(0, String::len))
            .sum::<usize>(),
        Some(LaneLabel::Offset(_)) | None => 0,
    };
    let total = bytes(&config.label_left).saturating_add(bytes(&config.label_right));
    if total > MAX_REG_TEXT_BYTES {
        return Err(too_large(Limit::RegTextBytes, MAX_REG_TEXT_BYTES, span));
    }
    Ok(())
}

/// JavaScript's `Math.round`: halves round up, towards +∞.
pub(crate) fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn too_large(what: Limit, limit: usize, span: Span) -> Error {
    Error::new(ErrorKind::TooLarge { what, limit }, span)
}

fn out_of_range(key: &str, min: f64, max: f64, span: Span) -> Error {
    Error::new(
        ErrorKind::OutOfRange {
            key: key.to_string(),
            min,
            max,
        },
        span,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_reg(text: &str) -> Result<RegSource, ErrorKind> {
        let mut warnings = Vec::new();
        let root = crate::json5::parse(text, &mut warnings).map_err(|error| error.kind)?;
        match read(&root, &mut warnings) {
            Ok(Some(source)) => Ok(source),
            Ok(None) => Err(ErrorKind::NoDiagram),
            Err(error) => Err(error.kind),
        }
    }

    #[test]
    fn bits_default_to_the_field_sum() {
        let source = read_reg("{reg: [{bits: 8}, {bits: 7}, {bits: 3}]}");
        assert_eq!(source.as_ref().map(RegSource::width_bits), Ok(18));
        assert_eq!(source.map(|s| s.lane_bits()), Ok(18));
    }

    #[test]
    fn config_bits_and_lanes_set_the_lane_width() {
        let source = read_reg("{reg: [{bits: 8}], config: {bits: 31, lanes: 2}}");
        assert_eq!(
            source.map(|s| (s.width_bits(), s.lane_bits())),
            Ok((31, 16))
        );
    }

    #[test]
    fn numbers_are_binary_labels_and_strings_text() {
        let source = read_reg("{reg: [{bits: 7, name: 0x37, attr: ['RO', null, 2.9]}]}");
        let field = source.ok().and_then(|s| s.fields.into_iter().next());
        assert_eq!(
            field.map(|f| (f.name, f.attrs)),
            Some((
                Some(RegLabel::Bits(0x37)),
                vec![
                    Some(RegLabel::Text("RO".to_string())),
                    None,
                    Some(RegLabel::Bits(2))
                ]
            ))
        );
    }

    #[test]
    fn signal_wins_over_reg() {
        assert_eq!(
            read_reg("{signal: [], reg: [{bits: 1}]}"),
            Err(ErrorKind::NoDiagram)
        );
    }

    #[test]
    fn a_field_needs_whole_bits() {
        let wrong = ErrorKind::WrongType {
            key: "bits".to_string(),
            expected: ValueType::Integer,
        };
        assert_eq!(read_reg("{reg: [{name: 'a'}]}"), Err(wrong.clone()));
        assert_eq!(read_reg("{reg: [{bits: 2.5}]}"), Err(wrong));
        assert!(matches!(
            read_reg("{reg: [{bits: 0}]}"),
            Err(ErrorKind::OutOfRange { .. })
        ));
    }

    #[test]
    fn hspace_is_rounded_then_checked() {
        let source = read_reg("{reg: [{bits: 1}], config: {hspace: 640.4}}");
        assert_eq!(source.map(|s| s.config.hspace), Ok(640.0));
        assert!(matches!(
            read_reg("{reg: [{bits: 1}], config: {hspace: 39}}"),
            Err(ErrorKind::OutOfRange { .. })
        ));
    }

    #[test]
    fn js_round_rounds_halves_up() {
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_round(-2.6), -3.0);
    }
}
