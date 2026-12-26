//! Markup lowered to drawable runs: the text a renderer shows, without the
//! sigils, and the stretches of it drawn at another scale, off the baseline
//! or under an overbar. Every renderer that draws schematic text reads this,
//! so the canvas and the exports agree on what a markup string looks like.

use std::ops::Range;

use super::{RichSegment, parse_signex_markup};

/// Height of an overbar above the baseline, in em of its run.
pub const OVERBAR_RISE_EM: f32 = 0.78;

/// Stroke width of an overbar, in em of its run.
pub const OVERBAR_STROKE_EM: f32 = 0.08;

/// Size of a subscript or superscript run, in em of the text.
pub const SCRIPT_SCALE: f32 = 0.72;

/// How far a subscript sits below the baseline, in em of the text.
pub const SUBSCRIPT_DROP_EM: f32 = 0.26;

/// How far a superscript sits above the baseline, in em of the text
/// (negative: y grows downwards).
pub const SUPERSCRIPT_RISE_EM: f32 = -0.34;

/// One stretch of [`ShownText::text`] drawn one way.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkupRun {
    /// The run's characters, as char indices into the shown text.
    pub chars: Range<usize>,
    /// Size of the run, in em of the text.
    pub scale: f32,
    /// Baseline shift, in em of the text, y down.
    pub baseline_offset: f32,
    /// Whether an overbar is drawn over the run.
    pub overbar: bool,
    /// The address a link run names, as written; `None` for other runs.
    pub url: Option<String>,
}

/// A markup string as drawn: its shown text and the runs that make it up, in
/// order, none empty, covering the text end to end.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShownText {
    pub text: String,
    pub runs: Vec<MarkupRun>,
}

impl ShownText {
    /// The text of `run`.
    pub fn run_text(&self, run: &MarkupRun) -> &str {
        &self.text[self.byte_range(run)]
    }

    /// The byte range of `run` in [`Self::text`].
    pub fn byte_range(&self, run: &MarkupRun) -> Range<usize> {
        let byte_at = |char_index: usize| {
            self.text
                .char_indices()
                .nth(char_index)
                .map_or(self.text.len(), |(at, _)| at)
        };
        byte_at(run.chars.start)..byte_at(run.chars.end)
    }

    /// The byte ranges in [`Self::text`] drawn under an overbar.
    pub fn overbar_byte_ranges(&self) -> Vec<Range<usize>> {
        self.runs
            .iter()
            .filter(|run| run.overbar)
            .map(|run| self.byte_range(run))
            .collect()
    }
}

/// Whether `input` can hold markup at all; text without any sigil is shown
/// as it is written.
fn may_hold_markup(input: &str) -> bool {
    input
        .bytes()
        .any(|b| matches!(b, b'*' | b'~' | b'^' | b'_' | b'[' | b'\\'))
}

/// `input` as drawn. Bold, italic and strike are shown as plain runs, a link
/// as its label; text without markup comes back unchanged as one plain run.
pub fn lower_markup(input: &str) -> ShownText {
    if !may_hold_markup(input) {
        let runs = (!input.is_empty())
            .then(|| plain_run(0..input.chars().count()))
            .into_iter()
            .collect();
        return ShownText {
            text: input.to_owned(),
            runs,
        };
    }
    let mut shown = ShownText::default();
    let mut at = 0usize;
    for segment in parse_signex_markup(input) {
        let (text, mut run) = segment_run(segment);
        let len = text.chars().count();
        if len == 0 {
            continue;
        }
        run.chars = at..at + len;
        at += len;
        shown.text.push_str(&text);
        shown.runs.push(run);
    }
    shown
}

/// The text a markup string shows, without its sigils.
pub fn shown_text(input: &str) -> std::borrow::Cow<'_, str> {
    if may_hold_markup(input) {
        std::borrow::Cow::Owned(lower_markup(input).text)
    } else {
        std::borrow::Cow::Borrowed(input)
    }
}

/// The text a markup string shows and the byte ranges of it drawn under an
/// overbar ([`ShownText::overbar_byte_ranges`]). Text without markup costs
/// one copy and no runs.
pub fn shown_with_overbars(input: &str) -> (String, Vec<Range<usize>>) {
    if !may_hold_markup(input) {
        return (input.to_owned(), Vec::new());
    }
    let shown = lower_markup(input);
    let overbars = shown.overbar_byte_ranges();
    (shown.text, overbars)
}

fn plain_run(chars: Range<usize>) -> MarkupRun {
    MarkupRun {
        chars,
        scale: 1.0,
        baseline_offset: 0.0,
        overbar: false,
        url: None,
    }
}

/// A segment's text and how it is drawn; the run's char range is set by the
/// caller.
fn segment_run(segment: RichSegment) -> (String, MarkupRun) {
    let plain = plain_run(0..0);
    match segment {
        RichSegment::Normal(text)
        | RichSegment::Bold(text)
        | RichSegment::Italic(text)
        | RichSegment::Strike(text) => (text, plain),
        RichSegment::Overbar(text) => (
            text,
            MarkupRun {
                overbar: true,
                ..plain
            },
        ),
        RichSegment::Subscript(text) => (
            text,
            MarkupRun {
                scale: SCRIPT_SCALE,
                baseline_offset: SUBSCRIPT_DROP_EM,
                ..plain
            },
        ),
        RichSegment::Superscript(text) => (
            text,
            MarkupRun {
                scale: SCRIPT_SCALE,
                baseline_offset: SUPERSCRIPT_RISE_EM,
                ..plain
            },
        ),
        RichSegment::Link { label, url } => (
            label,
            MarkupRun {
                url: Some(url),
                ..plain
            },
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_overbar_shows_its_text_under_one_bar() {
        let shown = lower_markup("_~EN~_");
        assert_eq!(shown.text, "EN");
        assert_eq!(shown.runs.len(), 1);
        assert!(shown.runs[0].overbar);
        assert_eq!(shown.runs[0].chars, 0..2);
        assert_eq!(shown.overbar_byte_ranges(), vec![0..2]);
    }

    #[test]
    fn plain_text_is_shown_as_written() {
        for text in ["VCC", "C:\\temp", "", "Ünïcode 3V3", "A_B"] {
            let shown = lower_markup(text);
            assert_eq!(shown.text, text);
            assert_eq!(shown_text(text), text);
            assert!(shown.overbar_byte_ranges().is_empty());
        }
        assert!(matches!(shown_text("VCC"), std::borrow::Cow::Borrowed(_)));
        assert_eq!(lower_markup("").runs, vec![]);
    }

    #[test]
    fn shown_with_overbars_agrees_with_the_runs() {
        for text in ["_~EN~_", "A_~ÖE~_x^2^", "VCC", "", "**B** _~CS~_ / _~WR~_"] {
            let shown = lower_markup(text);
            assert_eq!(
                shown_with_overbars(text),
                (shown.text.clone(), shown.overbar_byte_ranges()),
                "{text}"
            );
        }
        assert_eq!(shown_with_overbars("_~CS~_/_~WR~_").1, vec![0..2, 3..5]);
    }

    #[test]
    fn runs_cover_the_shown_text_in_order() {
        let shown = lower_markup("A_~ÖE~_x^2^");
        assert_eq!(shown.text, "AÖEx2");
        let texts: Vec<&str> = shown.runs.iter().map(|r| shown.run_text(r)).collect();
        assert_eq!(texts, ["A", "ÖE", "x", "2"]);
        assert_eq!(shown.overbar_byte_ranges(), vec![1..4]);
        assert_eq!(shown.runs[3].scale, SCRIPT_SCALE);
        assert_eq!(shown.runs[3].baseline_offset, SUPERSCRIPT_RISE_EM);
    }

    #[test]
    fn a_link_shows_its_label_and_keeps_its_address() {
        let shown = lower_markup("[site](https://example.com)");
        assert_eq!(shown.text, "site");
        assert_eq!(shown.runs[0].url.as_deref(), Some("https://example.com"));
    }
}
