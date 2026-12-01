//! The preview of a changed value on an out-of-date plot (Q70, #3214):
//! when a value a cell read is different in the design now, each of its
//! figures with an axis for that value gets a dashed line at the new value
//! and a solid one at the value it was drawn with, without running the
//! cell. Only the tab's preview draws it; the PDF export prints the figure
//! as the cell drew it. `docs/NOTEBOOK_CELLS.md`, "Out-of-date plots", has
//! the rules.

mod axes;

use self::axes::{Axes, Axis, read_axes};
use super::inputs::{DesignValues, Field, InputValue};
use super::quantity::{Quantity, Unit};
use super::schedule::changed_inputs;

/// The id of the group the preview adds to a figure.
pub const PREVIEW_GROUP_ID: &str = "signex-change-preview";
/// The colour of the dashed line at the new value and its label.
pub const PREVIEW_INK: &str = "#d95f02";
/// The colour of the solid line at the value the figure was drawn with.
const DRAWN_INK: &str = "#555555";
/// The label's font size and the room between stacked labels.
const LABEL_SIZE: f64 = 8.0;
const LABEL_STEP: f64 = 10.0;

/// A value a cell read, with the value it has in the design now.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueShift {
    /// What the preview's label calls it: `C15`, `C15 ESR`.
    pub name: String,
    /// The names an axis label may give it: the designator, the Python
    /// name it was assigned to and the parameter's name.
    pub aliases: Vec<String>,
    pub was: Quantity,
    pub now: Quantity,
}

/// The values of `read` that changed in `design` and read as quantities
/// of one unit before and after.
pub fn value_shifts(read: &[InputValue], design: &dyn DesignValues) -> Vec<ValueShift> {
    changed_inputs(read, design)
        .into_iter()
        .filter_map(|(was, now)| {
            let (was_quantity, now_quantity) = (was.quantity?, now.quantity?);
            if was_quantity.unit != now_quantity.unit {
                return None;
            }
            let mut aliases = vec![was.designator.clone()];
            aliases.extend(was.symbol.clone());
            let name = match &was.field {
                Field::Value => was.designator.clone(),
                Field::Param(param) => {
                    aliases.push(param.clone());
                    format!("{} {param}", was.designator)
                }
            };
            Some(ValueShift {
                name,
                aliases,
                was: was_quantity,
                now: now_quantity,
            })
        })
        .collect()
}

/// `svg` with the preview of `shifts` drawn over it; `None` when no shift
/// has an axis in the figure, so the figure is shown as it is.
pub fn preview_svg(svg: &str, shifts: &[ValueShift]) -> Option<String> {
    let close = svg.rfind("</svg>")?;
    let mut marks = String::new();
    let mut count = 0usize;
    for plot in read_axes(svg) {
        for axis in &plot.axes {
            for shift in shifts {
                if let Some(mark) = mark(&plot, axis, shift, count) {
                    marks.push_str(&mark);
                    count += 1;
                }
            }
        }
    }
    if count == 0 {
        return None;
    }
    let mut out = String::with_capacity(svg.len() + marks.len() + 64);
    out.push_str(&svg[..close]);
    out.push_str(&format!("<g id=\"{PREVIEW_GROUP_ID}\">{marks}</g>\n"));
    out.push_str(&svg[close..]);
    Some(out)
}

/// The two lines and the label of `shift` on `axis`, if the axis is for it
/// and both values fall inside the plot area.
fn mark(plot: &Axes, axis: &Axis, shift: &ValueShift, index: usize) -> Option<String> {
    let factor = axis_factor(&axis.label, shift)?;
    let drawn = axis.position(shift.was.magnitude / factor)?;
    let new = axis.position(shift.now.magnitude / factor)?;
    let area = plot.area;
    if !area.holds(axis.horizontal, drawn) || !area.holds(axis.horizontal, new) {
        return None;
    }
    let label = escape(&format!("{} = {}", shift.name, shift.now.display()));
    let offset = LABEL_SIZE + 2.0 + LABEL_STEP * index as f64;
    if axis.horizontal {
        let (top, bottom) = (area.top, area.bottom);
        // The label beside the dashed line, on the side with more room.
        let (x, anchor) = if new - area.left > area.right - new {
            (new - 3.0, "end")
        } else {
            (new + 3.0, "start")
        };
        Some(format!(
            "{}{}{}",
            line((drawn, top), (drawn, bottom), false),
            line((new, top), (new, bottom), true),
            text(x, top + offset, anchor, &label),
        ))
    } else {
        let (left, right) = (area.left, area.right);
        let y = if new - area.top < offset {
            new + LABEL_SIZE + 2.0
        } else {
            new - 3.0
        };
        Some(format!(
            "{}{}{}",
            line((left, drawn), (right, drawn), false),
            line((left, new), (right, new), true),
            text(right - 3.0, y, "end", &label),
        ))
    }
}

/// A line from `from` to `to`: dashed in the preview's colour for the new
/// value, solid grey for the value the figure was drawn with.
fn line(from: (f64, f64), to: (f64, f64), dashed: bool) -> String {
    let (x0, y0) = from;
    let (x1, y1) = to;
    let style = if dashed {
        format!("stroke: {PREVIEW_INK}; stroke-width: 1.2; stroke-dasharray: 4 2")
    } else {
        format!("stroke: {DRAWN_INK}; stroke-width: 0.8")
    };
    format!("<path d=\"M {x0:.3} {y0:.3} L {x1:.3} {y1:.3}\" style=\"fill: none; {style}\"/>")
}

fn text(x: f64, y: f64, anchor: &str, label: &str) -> String {
    format!(
        "<text x=\"{x:.3}\" y=\"{y:.3}\" text-anchor=\"{anchor}\" \
         style=\"fill: {PREVIEW_INK}; font-family: DejaVu Sans, sans-serif; \
         font-size: {LABEL_SIZE}px\">{label}</text>"
    )
}

/// What one unit of the axis is in the shift's unit, if the axis label
/// names the value: `Output capacitance C (µF)` for `C = component("C15")
/// .value` gives 1e-6. A label with no unit counts in the unit itself.
fn axis_factor(label: &str, shift: &ValueShift) -> Option<f64> {
    let (name, unit) = split_unit(label);
    let names_it = name
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|word| shift.aliases.iter().any(|alias| alias == word));
    if !names_it {
        return None;
    }
    let Some(unit) = unit else {
        return Some(1.0);
    };
    let one = Quantity::parse(&format!("1 {unit}"), Unit::One)?;
    (one.unit == shift.was.unit && one.magnitude > 0.0).then_some(one.magnitude)
}

/// `Output capacitance C (µF)` as (`Output capacitance C`, `µF`); a label
/// with no unit in brackets at its end has none.
fn split_unit(label: &str) -> (&str, Option<&str>) {
    let label = label.trim();
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some(inner) = label.strip_suffix(close)
            && let Some(at) = inner.rfind(open)
        {
            return (&label[..at], Some(inner[at + 1..].trim()));
        }
    }
    (label, None)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
