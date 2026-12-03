//! The axes of a Matplotlib SVG figure, read back from the file: each plot
//! area and, per axis, its label and where a value sits along it.
//! Matplotlib draws text as glyph outlines and writes the text itself in a
//! comment before them (`<!-- 20 -->`), so the tick values and the axis
//! label are read from those comments. A figure drawn any other way reads
//! as having no axes, and gets no preview.

use roxmltree::{Document, Node, ParsingOptions};

/// How far, in SVG units, a tick may sit from the line through the first
/// and last tick before the axis reads as not linear (or not logarithmic).
const TICK_SLACK: f64 = 0.5;

/// One plot area with the axes drawn along it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Axes {
    pub area: PlotArea,
    pub axes: Vec<Axis>,
}

/// The plot area's edges, in the SVG's own units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PlotArea {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

/// One axis: along the bottom or top (`horizontal`) or a side.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Axis {
    pub horizontal: bool,
    /// The axis label as drawn: `Output capacitance C (µF)`.
    pub label: String,
    scale: Scale,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Spacing {
    Linear,
    Log,
}

/// Two ticks, as (value, position); a log axis keeps log10 of the value.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Scale {
    spacing: Spacing,
    first: (f64, f64),
    last: (f64, f64),
}

impl Scale {
    /// The scale through the lowest and highest tick, if every tick sits
    /// on it.
    fn fit(spacing: Spacing, ticks: &[(f64, f64)]) -> Option<Scale> {
        let by_value = |a: &&(f64, f64), b: &&(f64, f64)| a.0.total_cmp(&b.0);
        let first = *ticks.iter().min_by(by_value)?;
        let last = *ticks.iter().max_by(by_value)?;
        if last.0 - first.0 <= f64::EPSILON * last.0.abs().max(1.0) {
            return None;
        }
        let scale = Scale {
            spacing,
            first,
            last,
        };
        let on_it = ticks
            .iter()
            .all(|&(value, position)| (scale.at(value) - position).abs() <= TICK_SLACK);
        on_it.then_some(scale)
    }

    fn at(&self, value: f64) -> f64 {
        let (v0, p0) = self.first;
        let (v1, p1) = self.last;
        p0 + (value - v0) * (p1 - p0) / (v1 - v0)
    }
}

impl Axis {
    /// Where `value`, in the axis's own unit, sits along the axis.
    pub fn position(&self, value: f64) -> Option<f64> {
        let value = match self.scale.spacing {
            Spacing::Linear => value,
            Spacing::Log if value > 0.0 => value.log10(),
            Spacing::Log => return None,
        };
        let position = self.scale.at(value);
        position.is_finite().then_some(position)
    }
}

impl PlotArea {
    /// Whether `position` along an axis (`horizontal` or not) is inside
    /// the area.
    pub fn holds(&self, horizontal: bool, position: f64) -> bool {
        let (low, high) = if horizontal {
            (self.left, self.right)
        } else {
            (self.top, self.bottom)
        };
        low <= position && position <= high
    }
}

/// Every plot area of `svg` with the axes it can read.
pub(super) fn read_axes(svg: &str) -> Vec<Axes> {
    let options = ParsingOptions {
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    let Ok(document) = Document::parse_with_options(svg, options) else {
        return Vec::new();
    };
    document
        .descendants()
        .filter(|node| is_group(node, "axes_"))
        .filter_map(|node| read_one(&node))
        .collect()
}

fn read_one(node: &Node<'_, '_>) -> Option<Axes> {
    let patch = node.children().find(|child| is_group(child, "patch_"))?;
    let path = patch.children().find(|child| child.has_tag_name("path"))?;
    let area = area_of(path.attribute("d")?)?;
    let axes = node
        .children()
        .filter(|child| is_group(child, "matplotlib.axis_"))
        .filter_map(|child| read_axis(&child))
        .collect();
    Some(Axes { area, axes })
}

/// The bounding box of the plot area's background path.
fn area_of(d: &str) -> Option<PlotArea> {
    let numbers: Vec<f64> = d
        .split(|c: char| c.is_whitespace() || c == ',' || c.is_ascii_alphabetic())
        .filter(|part| !part.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    if numbers.len() < 4 || !numbers.len().is_multiple_of(2) {
        return None;
    }
    let xs = numbers.iter().step_by(2).copied();
    let ys = numbers.iter().skip(1).step_by(2).copied();
    let (left, right) = bounds(xs)?;
    let (top, bottom) = bounds(ys)?;
    (right > left && bottom > top).then_some(PlotArea {
        left,
        right,
        top,
        bottom,
    })
}

fn bounds(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    values.fold(None, |range, value| match range {
        None => Some((value, value)),
        Some((low, high)) => Some((low.min(value), high.max(value))),
    })
}

fn read_axis(node: &Node<'_, '_>) -> Option<Axis> {
    let mut horizontal = None;
    let mut ticks: Vec<(TickValue, f64)> = Vec::new();
    for tick in node.children().filter(|child| child.is_element()) {
        let along_x = is_group(&tick, "xtick_");
        if !along_x && !is_group(&tick, "ytick_") {
            continue;
        }
        if *horizontal.get_or_insert(along_x) != along_x {
            return None;
        }
        let Some(text) = tick
            .descendants()
            .find(|inner| is_group(inner, "text_"))
            .and_then(|inner| comment_of(&inner))
        else {
            // A minor tick has no label.
            continue;
        };
        let mark = tick
            .descendants()
            .find(|inner| inner.has_tag_name("use") && inner.attribute("x").is_some())?;
        let coordinate = if along_x { "x" } else { "y" };
        let position: f64 = mark.attribute(coordinate)?.parse().ok()?;
        ticks.push((TickValue::parse(&text)?, position));
    }
    let horizontal = horizontal?;
    // The label first; anything after it (an offset such as `1e−5`) would
    // change what the tick values mean.
    let mut texts = node
        .children()
        .filter(|child| is_group(child, "text_"))
        .filter_map(|child| comment_of(&child));
    let label = texts.next()?;
    if texts.next().is_some() {
        return None;
    }
    let scale = scale_of(&ticks)?;
    Some(Axis {
        horizontal,
        label,
        scale,
    })
}

fn scale_of(ticks: &[(TickValue, f64)]) -> Option<Scale> {
    let spacing = match ticks.first()?.0 {
        TickValue::Plain(_) => Spacing::Linear,
        TickValue::Decade(_) => Spacing::Log,
    };
    let points: Vec<(f64, f64)> = ticks
        .iter()
        .map(|&(value, position)| match (spacing, value) {
            (Spacing::Linear, TickValue::Plain(value)) => Some((value, position)),
            (Spacing::Log, TickValue::Decade(exponent)) => Some((exponent, position)),
            _ => None,
        })
        .collect::<Option<_>>()?;
    Scale::fit(spacing, &points)
}

/// A tick label: a number, or `10^{3}` on a log axis.
#[derive(Debug, Clone, Copy, PartialEq)]
enum TickValue {
    Plain(f64),
    /// The exponent of a power of ten.
    Decade(f64),
}

impl TickValue {
    fn parse(text: &str) -> Option<TickValue> {
        let text = text
            .strip_prefix("$\\mathdefault{")
            .and_then(|inner| inner.strip_suffix("}$"))
            .unwrap_or(text);
        // Matplotlib writes the minus sign as U+2212.
        let text = text.replace('\u{2212}', "-");
        if let Some(exponent) = text
            .strip_prefix("10^{")
            .and_then(|inner| inner.strip_suffix('}'))
        {
            return exponent.parse().ok().map(TickValue::Decade);
        }
        let value: f64 = text.parse().ok()?;
        value.is_finite().then_some(TickValue::Plain(value))
    }
}

fn is_group(node: &Node<'_, '_>, id_prefix: &str) -> bool {
    node.has_tag_name("g")
        && node
            .attribute("id")
            .is_some_and(|id| id.starts_with(id_prefix))
}

/// The text of the first comment directly inside `node`, trimmed; `None`
/// when it is empty or there is none.
fn comment_of(node: &Node<'_, '_>) -> Option<String> {
    let text = node
        .children()
        .find(Node::is_comment)
        .and_then(|comment| comment.text())?
        .trim();
    (!text.is_empty()).then(|| text.to_string())
}
