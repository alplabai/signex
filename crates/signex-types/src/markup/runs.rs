//! Markup lowered to drawable runs: the text a renderer shows, without the
//! sigils, and the stretches of it drawn at another scale, off the baseline
//! or under an overbar. The exports draw [`lower_markup`]; the canvas lowers
//! only the overbar ([`lower_overbars_only`], #4317), so the two agree on the
//! bar and the canvas leaves every other sigil as written.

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

/// `input` as the canvas draws it: only overbar markup is lowered. Each
/// `_~…~_` becomes its text, whose byte range in the result is returned, and
/// `\_~` is a literal `_~`. Outside a bar any other `\X` pair is written as
/// it is (so `\\_~A~_` keeps `\\` and bars A); inside one, every `\X` is
/// unescaped as the exports read a bar. Every other sigil stays as written,
/// also around a bar: `**_~A~_**` draws `**A**` with A under a bar. Text
/// without `_~` comes back as it is.
pub fn lower_overbars_only(input: &str) -> (String, Vec<Range<usize>>) {
    if !input.contains("_~") {
        return (input.to_owned(), Vec::new());
    }
    let mut text = String::with_capacity(input.len());
    let mut bars = Vec::new();
    let mut at = 0usize;
    while let Some(ch) = input[at..].chars().next() {
        let rest = &input[at..];
        if rest.starts_with("\\_~") {
            text.push_str("_~");
            at += 3;
            continue;
        }
        if ch == '\\'
            && let Some(escaped) = rest[1..].chars().next()
        {
            text.push(ch);
            text.push(escaped);
            at += 1 + escaped.len_utf8();
            continue;
        }
        if rest.starts_with("_~")
            && let Some((body, next)) = super::read_overbar(input, at + 2)
        {
            let start = text.len();
            text.push_str(&body);
            bars.push(start..text.len());
            at = next;
            continue;
        }
        text.push(ch);
        at += ch.len_utf8();
    }
    (text, bars)
}

/// [`lower_overbars_only`]'s text alone, borrowed when nothing is lowered.
pub fn overbars_only_text(input: &str) -> std::borrow::Cow<'_, str> {
    if input.contains("_~") {
        std::borrow::Cow::Owned(lower_overbars_only(input).0)
    } else {
        std::borrow::Cow::Borrowed(input)
    }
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
#[expect(
    clippy::single_range_in_vec_init,
    reason = "each expected list holds one overbar's byte range, not the numbers in it"
)]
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
    fn the_canvas_lowers_only_the_overbar() {
        let lowered = |text: &str| lower_overbars_only(text);
        assert_eq!(lowered("_~EN~_"), ("EN".into(), vec![0..2]));
        assert_eq!(lowered("_~CS~_/_~WR~_"), ("CS/WR".into(), vec![0..2, 3..5]));
        assert_eq!(lowered("A_~ÖE~_"), ("AÖE".into(), vec![1..4]));
        assert_eq!(lowered("\\_~EN~_"), ("_~EN~_".into(), vec![]));
        assert_eq!(lowered("_~A\\~_B~_"), ("A~_B".into(), vec![0..4]));
        // Every other sigil, an empty and an open bar stay as written.
        for text in [
            "A*B*C", "x^2^", "[a](b)", "**B**", "~~s~~", "\\*", "_~~_", "_~EN", "",
        ] {
            assert_eq!(lowered(text), (text.into(), vec![]), "{text}");
            assert_eq!(overbars_only_text(text), text);
        }
        assert_eq!(
            lowered("**B** _~CS~_ x^2^"),
            ("**B** CS x^2^".into(), vec![6..8])
        );
        assert!(matches!(
            overbars_only_text("A*B*C"),
            std::borrow::Cow::Borrowed(_)
        ));
    }

    /// An escaped backslash outside a bar is written as it is and does not
    /// escape the bar after it.
    #[test]
    fn the_canvas_keeps_an_escape_pair_before_a_bar() {
        assert_eq!(
            lower_overbars_only("\\\\_~A~_"),
            ("\\\\A".into(), vec![2..3])
        );
        assert_eq!(lower_overbars_only("\\*_~A~_"), ("\\*A".into(), vec![2..3]));
    }

    /// Inside a bar every escape is read as the exports read it.
    #[test]
    fn the_canvas_unescapes_inside_a_bar_as_the_exports_do() {
        assert_eq!(lower_overbars_only("_~\\*A~_"), ("*A".into(), vec![0..2]));
        assert_eq!(lower_markup("_~\\*A~_").overbar_byte_ranges(), vec![0..2]);
        assert_eq!(lower_markup("_~\\*A~_").text, "*A");
    }

    /// A bar inside another sigil is barred on the canvas, its sigils kept:
    /// the canvas lowers only the overbar.
    #[test]
    fn the_canvas_bars_an_overbar_inside_bold() {
        assert_eq!(
            lower_overbars_only("**_~A~_**"),
            ("**A**".into(), vec![2..3])
        );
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
