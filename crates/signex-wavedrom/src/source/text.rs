//! Text values: lane names, data labels, captions, edge labels, group
//! names and tick labels.
//!
//! Rich text comes in two forms. A string may hold the stock markup tags
//! (`<b>`, `<i>`, `<o>`, `<ins>`, `<s>`, `<sub>`, `<sup>`, `<tt>` and their
//! closing tags). A JsonML array `["tspan", {attributes}, children…]` nests
//! styled runs. Both become a flat list of runs, each with its full style,
//! so drawing never looks at the source again. Only allowlisted attributes
//! with allowlisted values are read: nothing the author writes reaches the
//! SVG as an attribute value.

use crate::error::{Error, ErrorKind, Span, ValueType, Warning, WarningKind};
use crate::json5::{Node, Value};
use crate::limits::MAX_TEXT_DEPTH;
use crate::theme::Color;

/// Text colour a run asks for; the theme resolves the named ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextColour {
    Error,
    Warning,
    Info,
    Success,
    Muted,
    /// A `fill` attribute in `#rgb` or `#rrggbb`.
    Custom(Color),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decoration {
    Overline,
    Underline,
    LineThrough,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shift {
    Sub,
    Super,
}

/// The style of one run, inherited values already applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct TextStyle {
    /// Heading level 1..=6 (classes `h1`..`h6`).
    pub heading: Option<u8>,
    pub colour: Option<TextColour>,
    pub bold: bool,
    pub italic: bool,
    pub decoration: Option<Decoration>,
    pub shift: Option<Shift>,
    pub monospace: bool,
}

/// A stretch of text in one style.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Run {
    pub text: String,
    pub style: TextStyle,
}

/// Text as drawn: styled runs, and the same text without style.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct RichText {
    runs: Vec<Run>,
    plain: String,
}

impl RichText {
    /// Runs in order; empty runs are dropped and neighbours in the same
    /// style are joined.
    pub fn from_runs(runs: impl IntoIterator<Item = Run>) -> RichText {
        let mut text = RichText::default();
        for run in runs {
            text.push(run);
        }
        text
    }

    /// Text with no style and no markup.
    pub fn unstyled(text: impl Into<String>) -> RichText {
        RichText::from_runs([Run {
            text: text.into(),
            style: TextStyle::default(),
        }])
    }

    /// A string with the stock markup tags. Anything else, `<` included,
    /// is text.
    pub fn markup(text: &str) -> RichText {
        let mut runs = RichText::default();
        let mut style = TextStyle::default();
        let mut current = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('<') {
            let (before, tail) = rest.split_at(at);
            current.push_str(before);
            let tag = MARKUP_TAGS
                .iter()
                .find_map(|(tag, change)| Some((tail.strip_prefix(tag)?, *change)));
            match tag {
                Some((after, change)) => {
                    runs.push(Run {
                        text: std::mem::take(&mut current),
                        style,
                    });
                    change.apply(&mut style);
                    rest = after;
                }
                None => {
                    current.push('<');
                    rest = tail.get(1..).unwrap_or_default();
                }
            }
        }
        current.push_str(rest);
        runs.push(Run {
            text: current,
            style,
        });
        runs
    }

    fn push(&mut self, run: Run) {
        if run.text.is_empty() {
            return;
        }
        self.plain.push_str(&run.text);
        match self.runs.last_mut() {
            Some(last) if last.style == run.style => last.text.push_str(&run.text),
            _ => self.runs.push(run),
        }
    }

    pub fn runs(&self) -> &[Run] {
        &self.runs
    }

    /// The characters without style, for matching names and for
    /// `LaneInfo::name`.
    pub fn plain(&self) -> &str {
        &self.plain
    }

    pub fn is_empty(&self) -> bool {
        self.plain.is_empty()
    }
}

/// What a stock markup tag does to the style. A closing tag clears the
/// property whichever tag set it, as the stock markup does.
#[derive(Debug, Clone, Copy)]
enum TagChange {
    Decoration(Option<Decoration>),
    Bold(bool),
    Italic(bool),
    Shift(Option<Shift>),
    Monospace(bool),
}

impl TagChange {
    fn apply(self, style: &mut TextStyle) {
        match self {
            TagChange::Decoration(decoration) => style.decoration = decoration,
            TagChange::Bold(bold) => style.bold = bold,
            TagChange::Italic(italic) => style.italic = italic,
            TagChange::Shift(shift) => style.shift = shift,
            TagChange::Monospace(monospace) => style.monospace = monospace,
        }
    }
}

const MARKUP_TAGS: [(&str, TagChange); 16] = [
    ("<o>", TagChange::Decoration(Some(Decoration::Overline))),
    ("</o>", TagChange::Decoration(None)),
    ("<ins>", TagChange::Decoration(Some(Decoration::Underline))),
    ("</ins>", TagChange::Decoration(None)),
    ("<s>", TagChange::Decoration(Some(Decoration::LineThrough))),
    ("</s>", TagChange::Decoration(None)),
    ("<b>", TagChange::Bold(true)),
    ("</b>", TagChange::Bold(false)),
    ("<i>", TagChange::Italic(true)),
    ("</i>", TagChange::Italic(false)),
    ("<sub>", TagChange::Shift(Some(Shift::Sub))),
    ("</sub>", TagChange::Shift(None)),
    ("<sup>", TagChange::Shift(Some(Shift::Super))),
    ("</sup>", TagChange::Shift(None)),
    ("<tt>", TagChange::Monospace(true)),
    ("</tt>", TagChange::Monospace(false)),
];

/// Reads a text value: a string (with markup tags), a number, a boolean or
/// a JsonML `tspan` array. `None` for `null`; an object is a type error.
pub(crate) fn rich_text(
    node: &Node,
    key: &str,
    warnings: &mut Vec<Warning>,
) -> Result<Option<RichText>, Error> {
    match &node.value {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(RichText::markup(text))),
        Value::Number(number) => Ok(Some(RichText::unstyled(js_number(*number)))),
        Value::Bool(flag) => Ok(Some(RichText::unstyled(flag.to_string()))),
        Value::Array(_) => {
            let mut text = RichText::default();
            element(node, TextStyle::default(), 1, &mut text, warnings)?;
            Ok(Some(text))
        }
        Value::Object(_) => Err(wrong_type(key, ValueType::Text, node.span)),
    }
}

/// One JsonML element at nesting `depth` (the outermost array is 1).
fn element(
    node: &Node,
    inherited: TextStyle,
    depth: usize,
    text: &mut RichText,
    warnings: &mut Vec<Warning>,
) -> Result<(), Error> {
    if depth > MAX_TEXT_DEPTH {
        return Err(Error::new(
            ErrorKind::RichTextTooDeep {
                limit: MAX_TEXT_DEPTH,
            },
            node.span,
        ));
    }
    let Some((tag, rest)) = node.as_array().and_then(<[Node]>::split_first) else {
        return Ok(());
    };
    if tag.as_str() != Some("tspan") {
        let what = tag.as_str().map_or_else(
            || "an element without a tag name".to_string(),
            |tag| format!("<{tag}>"),
        );
        warnings.push(Warning {
            kind: WarningKind::UnsupportedMarkup(what),
            span: tag.span,
        });
        return Ok(());
    }
    let (style, children) = match rest.split_first() {
        Some((first, after)) if first.is_object() => {
            (attributes(first, inherited, warnings), after)
        }
        _ => (inherited, rest),
    };
    for child in children {
        let leaf = match &child.value {
            Value::String(leaf) => leaf.clone(),
            Value::Number(number) => js_number(*number),
            Value::Bool(flag) => flag.to_string(),
            Value::Null => continue,
            Value::Array(_) => {
                element(child, style, depth + 1, text, warnings)?;
                continue;
            }
            Value::Object(_) => {
                warnings.push(Warning {
                    kind: WarningKind::UnsupportedMarkup(
                        "an attribute object after the text".to_string(),
                    ),
                    span: child.span,
                });
                continue;
            }
        };
        text.push(Run { text: leaf, style });
    }
    Ok(())
}

/// The style an attribute object gives, on top of `inherited`. A class
/// colour or heading wins over the `fill` / `font-weight` attribute of the
/// same element, as a class rule beats a presentation attribute in SVG.
fn attributes(node: &Node, inherited: TextStyle, warnings: &mut Vec<Warning>) -> TextStyle {
    let mut style = inherited;
    let mut classes = None;
    for member in node.members() {
        let value = member.node.as_str();
        let allowed = match member.key.as_str() {
            "class" => {
                classes = Some(&member.node);
                value.is_some()
            }
            "fill" => match value.and_then(hex_colour) {
                Some(colour) => {
                    style.colour = Some(TextColour::Custom(colour));
                    true
                }
                None => false,
            },
            "font-weight" => set(value, &[("bold", true), ("normal", false)], &mut style.bold),
            "font-style" => set(
                value,
                &[("italic", true), ("normal", false)],
                &mut style.italic,
            ),
            "text-decoration" => set(
                value,
                &[
                    ("overline", Some(Decoration::Overline)),
                    ("underline", Some(Decoration::Underline)),
                    ("line-through", Some(Decoration::LineThrough)),
                    ("none", None),
                ],
                &mut style.decoration,
            ),
            "baseline-shift" => set(
                value,
                &[
                    ("sub", Some(Shift::Sub)),
                    ("super", Some(Shift::Super)),
                    ("baseline", None),
                ],
                &mut style.shift,
            ),
            "font-family" => set(value, &[("monospace", true)], &mut style.monospace),
            _ => false,
        };
        if !allowed {
            warnings.push(Warning {
                kind: WarningKind::DroppedAttribute(member.key.clone()),
                span: member.key_span,
            });
        }
    }
    if let Some(classes) = classes
        && let Some(words) = classes.as_str()
    {
        for word in words.split_whitespace() {
            if !apply_class(word, &mut style) {
                warnings.push(Warning {
                    kind: WarningKind::UnknownTextClass(word.to_string()),
                    span: classes.span,
                });
            }
        }
    }
    style
}

/// Sets `target` when `value` is one of the allowed words.
fn set<T: Copy>(value: Option<&str>, allowed: &[(&str, T)], target: &mut T) -> bool {
    let found = allowed
        .iter()
        .find(|(word, _)| Some(*word) == value)
        .map(|(_, setting)| *setting);
    if let Some(setting) = found {
        *target = setting;
    }
    found.is_some()
}

/// `h1`..`h6` set the size and bold; the five colour classes set the
/// colour. `false` for any other word.
fn apply_class(word: &str, style: &mut TextStyle) -> bool {
    let colour = match word {
        "error" => TextColour::Error,
        "warning" => TextColour::Warning,
        "info" => TextColour::Info,
        "success" => TextColour::Success,
        "muted" => TextColour::Muted,
        _ => {
            let level = match word.as_bytes() {
                [b'h', digit @ b'1'..=b'6'] => digit - b'0',
                _ => return false,
            };
            style.heading = Some(level);
            style.bold = true;
            return true;
        }
    };
    style.colour = Some(colour);
    true
}

/// `#rgb` or `#rrggbb`, nothing else.
fn hex_colour(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |hex: &str| u8::from_str_radix(hex, 16).ok();
    match digits.len() {
        3 => {
            let mut channels = digits.chars().map(|c| channel(&format!("{c}{c}")));
            Some(Color::rgb(
                channels.next()??,
                channels.next()??,
                channels.next()??,
            ))
        }
        6 => Some(Color::rgb(
            channel(digits.get(0..2)?)?,
            channel(digits.get(2..4)?)?,
            channel(digits.get(4..6)?)?,
        )),
        _ => None,
    }
}

/// A number as JavaScript writes it: integers without a decimal point.
pub(crate) fn js_number(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return format!("{}", value as i64);
    }
    format!("{value}")
}

/// A string read as a number the way JavaScript's `Number()` does: blank is
/// 0, `0x…` is hexadecimal, anything else not a number is NaN.
pub(crate) fn js_to_number(text: &str) -> f64 {
    let text = text.trim();
    if text.is_empty() {
        return 0.0;
    }
    let (sign, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    if unsigned == "Infinity" {
        return sign * f64::INFINITY;
    }
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return u64::from_str_radix(hex, 16).map_or(f64::NAN, |value| value as f64);
    }
    let is_decimal = unsigned
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'));
    if !is_decimal {
        return f64::NAN;
    }
    unsigned
        .parse::<f64>()
        .map_or(f64::NAN, |value| sign * value)
}

/// The plain text of `node` (tick labels), or `None` for `null`. An array
/// is flattened to its text with a warning; an object is a type error.
pub(crate) fn plain_text(
    node: &Node,
    key: &str,
    warnings: &mut Vec<Warning>,
) -> Result<Option<String>, Error> {
    match &node.value {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.clone())),
        Value::Number(number) => Ok(Some(js_number(*number))),
        Value::Bool(flag) => Ok(Some(flag.to_string())),
        Value::Array(items) => {
            warnings.push(Warning {
                kind: WarningKind::UnsupportedFeature("rich text in tick labels".to_string()),
                span: node.span,
            });
            let mut text = String::new();
            flatten(items, &mut text);
            Ok(Some(text))
        }
        Value::Object(_) => Err(wrong_type(key, ValueType::Text, node.span)),
    }
}

/// Appends the text leaves of a JsonML array: the first string of an array
/// is its tag name and attribute objects carry no text.
pub(crate) fn flatten(items: &[Node], text: &mut String) {
    let skip_tag = items.first().is_some_and(|first| first.as_str().is_some());
    for item in items.iter().skip(usize::from(skip_tag)) {
        match &item.value {
            Value::String(leaf) => text.push_str(leaf),
            Value::Number(number) => text.push_str(&js_number(*number)),
            Value::Array(children) => flatten(children, text),
            _ => {}
        }
    }
}

pub(crate) fn wrong_type(key: &str, expected: ValueType, span: Span) -> Error {
    Error::new(
        ErrorKind::WrongType {
            key: key.to_string(),
            expected,
        },
        span,
    )
}

#[cfg(test)]
mod tests;
