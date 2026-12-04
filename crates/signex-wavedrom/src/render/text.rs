//! Rich text drawn as one `<text>` with a `<tspan>` per styled run. Classes
//! resolve through the theme into presentation attributes (no CSS), so a
//! light and a dark theme need no fix-ups after drawing. Every attribute
//! value written here comes from the theme or a fixed word: none is copied
//! from the source.
//!
//! A head or foot caption whose text ends in `muted` runs draws them on a
//! line of their own, the subtitle: under the title in the head, under it
//! in the foot as well.

use crate::source::text::{Decoration, RichText, Run, Shift, TextColour, TextStyle};
use crate::svg::Element;
use crate::theme::{Color, FontMetrics, Theme};

/// Sub- and superscript size, against the text around them.
const SHIFT_SCALE: f64 = 0.7;
/// Baseline-to-baseline distance of a subtitle, against its largest size.
const LINE_PITCH: f64 = 1.25;

/// A `<text>` at (`x`, `y`) in the theme's foreground. `size` is the font
/// size, in pixels, the element inherits.
pub(crate) fn text(content: &RichText, x: f64, y: f64, size: f64, theme: &Theme) -> Element {
    let element = Element::new("text")
        .num("x", x)
        .num("y", y)
        .paint("fill", theme.foreground)
        .attr("xml:space", "preserve");
    with_runs(element, content, size, theme)
}

/// `element` with `content` as its children: unstyled runs as bare text,
/// styled runs as `<tspan>`s.
pub(crate) fn with_runs(element: Element, content: &RichText, size: f64, theme: &Theme) -> Element {
    let styled = content
        .runs()
        .iter()
        .any(|run| run.style != TextStyle::default());
    let mut element = if styled { element.inline() } else { element };
    for run in content.runs() {
        element = if run.style == TextStyle::default() {
            element.text(run.text.as_str())
        } else {
            element.child(tspan(run, size, theme))
        };
    }
    element
}

fn tspan(run: &Run, size: f64, theme: &Theme) -> Element {
    let style = run.style;
    let mut element = Element::new("tspan");
    let own = run_size(style, size, theme);
    if own != size {
        element = element.num("font-size", own);
    }
    if style.bold {
        element = element.attr("font-weight", "bold");
    }
    if style.italic {
        element = element.attr("font-style", "italic");
    }
    // v1 fonts are all monospace, so `<tt>` changes nothing yet.
    if style.monospace && !matches!(theme.font.metrics, FontMetrics::Monospace { .. }) {
        element = element.attr("font-family", "monospace");
    }
    if let Some(decoration) = style.decoration {
        let word = match decoration {
            Decoration::Overline => "overline",
            Decoration::Underline => "underline",
            Decoration::LineThrough => "line-through",
        };
        element = element.attr("text-decoration", word);
    }
    if let Some(shift) = style.shift {
        let word = match shift {
            Shift::Sub => "sub",
            Shift::Super => "super",
        };
        element = element.attr("baseline-shift", word);
    }
    if let Some(colour) = style.colour {
        element = element.paint("fill", resolve(colour, theme));
    }
    element.text(run.text.as_str())
}

/// The theme colour a text colour names.
fn resolve(colour: TextColour, theme: &Theme) -> Color {
    match colour {
        TextColour::Error => theme.error,
        TextColour::Warning => theme.warning,
        TextColour::Info => theme.info,
        TextColour::Success => theme.success,
        TextColour::Muted => theme.muted,
        TextColour::Custom(colour) => colour,
    }
}

/// A run's font size in pixels: its heading size, else `size`; smaller
/// when shifted.
fn run_size(style: TextStyle, size: f64, theme: &Theme) -> f64 {
    let base = style
        .heading
        .and_then(|level| {
            theme
                .font
                .headings_pt
                .get(usize::from(level).checked_sub(1)?)
        })
        .map_or(size, |points| points * 4.0 / 3.0);
    if style.shift.is_some() {
        base * SHIFT_SCALE
    } else {
        base
    }
}

/// The width of `content` drawn at `size` pixels.
pub(crate) fn width(content: &RichText, size: f64, theme: &Theme) -> f64 {
    content
        .runs()
        .iter()
        .map(|run| {
            theme
                .font
                .width(&run.text, run_size(run.style, size, theme))
        })
        .sum()
}

/// A caption split into its title and the muted subtitle line.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CaptionLines {
    pub title: RichText,
    pub subtitle: Option<RichText>,
}

/// Splits off the trailing `muted` runs as a subtitle, when something that
/// is not blank comes before them. The space between the lines is dropped.
pub(crate) fn caption_lines(content: &RichText) -> CaptionLines {
    let runs = content.runs();
    let muted = runs
        .iter()
        .rev()
        .take_while(|run| run.style.colour == Some(TextColour::Muted))
        .count();
    let split = runs.len() - muted;
    let (title, subtitle) = runs.split_at(split);
    let title = trim_end(title);
    let subtitle = trim_start(subtitle);
    if muted == 0 || title.plain().trim().is_empty() || subtitle.is_empty() {
        return CaptionLines {
            title: content.clone(),
            subtitle: None,
        };
    }
    CaptionLines {
        title,
        subtitle: Some(subtitle),
    }
}

fn trim_end(runs: &[Run]) -> RichText {
    let mut runs = runs.to_vec();
    while let Some(last) = runs.last_mut() {
        let kept = last.text.trim_end().len();
        last.text.truncate(kept);
        if !last.text.is_empty() {
            break;
        }
        runs.pop();
    }
    RichText::from_runs(runs)
}

fn trim_start(runs: &[Run]) -> RichText {
    let mut runs: Vec<Run> = runs
        .iter()
        .skip_while(|run| run.text.trim_start().is_empty())
        .cloned()
        .collect();
    if let Some(first) = runs.first_mut() {
        first.text = first.text.trim_start().to_string();
    }
    RichText::from_runs(runs)
}

/// The distance from the title's baseline to the subtitle's.
pub(crate) fn subtitle_pitch(subtitle: &RichText, size: f64, theme: &Theme) -> f64 {
    let largest = subtitle
        .runs()
        .iter()
        .map(|run| run_size(run.style, size, theme))
        .fold(0.0, f64::max);
    largest * LINE_PITCH
}

/// The extra height a caption's subtitle line takes (0 without one).
pub(crate) fn caption_extra(content: Option<&RichText>, theme: &Theme) -> f64 {
    let size = theme.font.size_px();
    content
        .and_then(|content| caption_lines(content).subtitle)
        .map_or(0.0, |subtitle| subtitle_pitch(&subtitle, size, theme))
}

/// The width of a caption's widest line (title or subtitle), 0 without one.
pub(crate) fn caption_width(content: Option<&RichText>, theme: &Theme) -> f64 {
    let size = theme.font.size_px();
    content.map_or(0.0, |content| {
        let CaptionLines { title, subtitle } = caption_lines(content);
        let subtitle = subtitle.map_or(0.0, |subtitle| width(&subtitle, size, theme));
        width(&title, size, theme).max(subtitle)
    })
}

/// A centred head (`is_head`) or foot caption whose first line's baseline
/// is at `y` for the foot, and whose last line's is at `y` for the head.
pub(crate) fn caption(
    content: &RichText,
    x: f64,
    y: f64,
    is_head: bool,
    theme: &Theme,
) -> Vec<Element> {
    let size = theme.font.size_px();
    let line =
        |content: &RichText, y: f64| text(content, x, y, size, theme).attr("text-anchor", "middle");
    let CaptionLines { title, subtitle } = caption_lines(content);
    let Some(subtitle) = subtitle else {
        return vec![line(&title, y)];
    };
    let pitch = subtitle_pitch(&subtitle, size, theme);
    let (title_y, subtitle_y) = if is_head {
        (y - pitch, y)
    } else {
        (y, y + pitch)
    };
    vec![line(&title, title_y), line(&subtitle, subtitle_y)]
}

#[cfg(test)]
mod tests;
