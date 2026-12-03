//! The editor's highlighter over `signex_notebook::Highlights`: the spans
//! of the whole text come from one parse in `update`, and the editor reads
//! them line by line, so a raw block or an equation over several lines is
//! coloured on each. The find bar's matches (#3101, Q29) are painted over
//! the Typst colours.

use std::ops::Range;
use std::sync::Arc;

use iced::advanced::text as core_text;
use signex_notebook::{Highlights, Token};

use super::find::{Find, FindMatch};

/// What the highlighter reads: the Typst spans and the find matches.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Paints {
    pub highlights: Arc<Highlights>,
    pub found: Arc<[FindMatch]>,
    /// The index in `found` of the match selected in the editor.
    pub current: Option<usize>,
    /// The body line of each line the editor shows, while a section is
    /// folded (#3213); `None`: the editor shows every line.
    pub lines: Option<Arc<[usize]>>,
}

impl Paints {
    pub fn new(highlights: Arc<Highlights>, find: Option<&Find>) -> Self {
        Paints {
            highlights,
            found: find.map_or_else(|| Arc::from([]), |find| find.matches.clone()),
            current: find.and_then(|find| find.current),
            lines: None,
        }
    }

    /// The same paints for an editor that shows the body lines `lines`.
    pub fn shown(self, lines: Option<Arc<[usize]>>) -> Self {
        Paints { lines, ..self }
    }

    /// The paint of every span of 0-based shown line `shown`.
    fn line(&self, shown: usize) -> Vec<(Range<usize>, Paint)> {
        let line = match &self.lines {
            Some(lines) => match lines.get(shown) {
                Some(line) => *line,
                None => return Vec::new(),
            },
            None => shown,
        };
        let first = self.found.partition_point(|m| m.line < line);
        let found: Vec<(Range<usize>, Paint)> = self.found[first..]
            .iter()
            .enumerate()
            .take_while(|(_, m)| m.line == line)
            .map(|(offset, m)| {
                let paint = if self.current == Some(first + offset) {
                    Paint::Current
                } else {
                    Paint::Found
                };
                (m.start..m.end, paint)
            })
            .collect();
        paint_line(self.highlights.line(line), &found)
    }
}

/// How a span is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Paint {
    Typst(Token),
    /// A match of the find bar.
    Found,
    /// The match selected in the editor.
    Current,
}

/// The Typst spans `typst` of one line with the matches `found` (sorted,
/// not overlapping) painted over them: each Typst span keeps the parts no
/// match covers.
fn paint_line(
    typst: &[(Range<usize>, Token)],
    found: &[(Range<usize>, Paint)],
) -> Vec<(Range<usize>, Paint)> {
    let mut spans: Vec<(Range<usize>, Paint)> = found.to_vec();
    for (range, token) in typst {
        let mut from = range.start;
        for (hit, _) in found {
            if hit.end <= from || hit.start >= range.end {
                continue;
            }
            if hit.start > from {
                spans.push((from..hit.start, Paint::Typst(*token)));
            }
            from = from.max(hit.end);
        }
        if from < range.end {
            spans.push((from..range.end, Paint::Typst(*token)));
        }
    }
    spans.sort_by_key(|(range, _)| range.start);
    spans
}

/// The parser the editor runs: the spans of line `line`, by the line
/// counter the editor drives. The rich note editor (#1114, mockup row 203)
/// highlights its Typst with it too.
pub(crate) struct NotebookHighlighter {
    line: usize,
    paints: Paints,
}

impl core_text::Parser for NotebookHighlighter {
    type Settings = Paints;
    type Output = Paint;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Paint)>;

    fn new(settings: &Self::Settings) -> Self {
        NotebookHighlighter {
            line: 0,
            paints: settings.clone(),
        }
    }

    fn update(&mut self, new_settings: &Self::Settings) {
        self.paints = new_settings.clone();
        self.line = 0;
    }

    fn change_line(&mut self, line: usize) {
        self.line = self.line.min(line);
    }

    fn parse_line(&mut self, _line: &str) -> Self::Iterator<'_> {
        let at = self.line;
        self.line += 1;
        self.paints.line(at).into_iter()
    }

    fn current_line(&self) -> usize {
        self.line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::advanced::text::Parser as _;

    fn paints(text: &str) -> Paints {
        Paints::new(Arc::new(Highlights::of(text)), None)
    }

    #[test]
    fn lines_are_read_in_order_and_a_changed_line_rewinds() {
        let highlights = paints("= A\nplain\n$ x $\n");
        let mut parser = NotebookHighlighter::new(&highlights);
        let first: Vec<Paint> = parser.parse_line("= A").map(|(_, t)| t).collect();
        assert_eq!(first, [Paint::Typst(Token::Heading)]);
        assert!(parser.parse_line("plain").next().is_none());
        let third: Vec<Paint> = parser.parse_line("$ x $").map(|(_, t)| t).collect();
        assert_eq!(third, [Paint::Typst(Token::Math)]);
        assert_eq!(parser.current_line(), 3);
        parser.change_line(1);
        assert_eq!(parser.current_line(), 1);
        parser.update(&paints("plain\n"));
        assert_eq!(parser.current_line(), 0);
    }

    #[test]
    fn a_folded_editor_paints_each_shown_line_as_its_body_line() {
        // Body line 1 is folded away: shown line 1 is body line 2.
        let shown = paints("= A\nplain\n$ x $\n").shown(Some(Arc::from([0, 2, 3])));
        let mut parser = NotebookHighlighter::new(&shown);
        let first: Vec<Paint> = parser.parse_line("= A").map(|(_, t)| t).collect();
        assert_eq!(first, [Paint::Typst(Token::Heading)]);
        let second: Vec<Paint> = parser.parse_line("$ x $").map(|(_, t)| t).collect();
        assert_eq!(second, [Paint::Typst(Token::Math)]);
        assert!(parser.parse_line("").next().is_none());
        assert!(parser.parse_line("").next().is_none(), "past the map");
    }

    #[test]
    fn a_match_is_painted_over_the_typst_span_it_cuts() {
        let typst = [(0..10, Token::Heading)];
        let found = [(2..4, Paint::Found), (6..8, Paint::Current)];
        assert_eq!(
            paint_line(&typst, &found),
            [
                (0..2, Paint::Typst(Token::Heading)),
                (2..4, Paint::Found),
                (4..6, Paint::Typst(Token::Heading)),
                (6..8, Paint::Current),
                (8..10, Paint::Typst(Token::Heading)),
            ]
        );
        assert_eq!(paint_line(&[], &found), found.to_vec(), "on plain text");
    }

    #[test]
    fn the_selected_match_is_told_from_the_others_on_its_line() {
        let text = "= Power power\nplain\n";
        let mut find = Find {
            query: "power".into(),
            ..Find::default()
        };
        find.refresh(text, (0, 0));
        find.step(true);
        let paints = Paints::new(Arc::new(Highlights::of(text)), Some(&find));
        let painted: Vec<(Range<usize>, Paint)> = paints
            .line(0)
            .into_iter()
            .filter(|(_, paint)| !matches!(paint, Paint::Typst(_)))
            .collect();
        assert_eq!(painted, [(2..7, Paint::Found), (8..13, Paint::Current)]);
        assert!(paints.line(1).is_empty());
    }
}
