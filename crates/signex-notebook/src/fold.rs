//! Fold per section in the notebook source editor (#3213, mockup row 195).
//! A heading folds the lines of its section, up to the next heading of the
//! same or a higher level. A fold is a view of the text only: the text, its
//! edits and its undo history stay whole, and an edit that touches a
//! folded section unfolds it. See docs/DESIGN_NOTEBOOK_TAB.md, "Editor".

use std::collections::BTreeMap;
use std::ops::Range;

use crate::{Highlights, Token};

/// One heading line and the lines its section runs over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionSpan {
    /// The heading's 0-based line.
    pub heading: usize,
    /// `=` is 1, `==` is 2, ...
    pub depth: usize,
    /// The line after the section's last: the next heading of the same or
    /// a higher level, or the line count.
    pub end: usize,
}

impl SectionSpan {
    /// The lines a fold of this section hides: all but its heading.
    pub fn hidden(&self) -> Range<usize> {
        self.heading + 1..self.end
    }
}

/// The sections of `text`, by heading line, as `highlights` (read from the
/// same text) finds the headings: a `=` line in a raw block or a comment is
/// no heading. Lines are split as the editor splits them, on `\n`.
pub fn section_spans(text: &str, highlights: &Highlights) -> Vec<SectionSpan> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut heads: Vec<(usize, usize)> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let indent = line.len() - line.trim_start().len();
        let is_heading = highlights
            .line(index)
            .iter()
            .any(|(range, token)| *token == Token::Heading && range.start == indent);
        let depth = line[indent..].bytes().take_while(|b| *b == b'=').count();
        if is_heading && depth > 0 {
            heads.push((index, depth));
        }
    }
    heads
        .iter()
        .enumerate()
        .map(|(at, &(heading, depth))| SectionSpan {
            heading,
            depth,
            end: heads[at + 1..]
                .iter()
                .find(|(_, next)| *next <= depth)
                .map_or(lines.len(), |(line, _)| *line),
        })
        .collect()
}

/// The lines one edit replaced: lines `first..=old_last` of the old text
/// became lines `first..=new_last` of the new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineChange {
    pub first: usize,
    pub old_last: usize,
    pub new_last: usize,
}

impl LineChange {
    /// The change from `old` to `new`, `None` when they are equal. The text
    /// both share at the start and at the end is unchanged; `at_most`, the
    /// byte of `old` a typed edit was made at, keeps the change from being
    /// read later in a run of equal text than it was made (an Enter typed at
    /// the end of a line reads as on that line, not the next).
    pub fn between(old: &str, new: &str, at_most: Option<usize>) -> Option<Self> {
        if old == new {
            return None;
        }
        let mut prefix = old
            .bytes()
            .zip(new.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        if let Some(at) = at_most {
            prefix = prefix.min(at);
        }
        while !old.is_char_boundary(prefix) || !new.is_char_boundary(prefix) {
            prefix -= 1;
        }
        let mut suffix = old[prefix..]
            .bytes()
            .rev()
            .zip(new[prefix..].bytes().rev())
            .take_while(|(a, b)| a == b)
            .count();
        // The shared end must start on a character of both texts: "ş" and
        // "ğ" end in the same byte.
        while !old.is_char_boundary(old.len() - suffix) || !new.is_char_boundary(new.len() - suffix)
        {
            suffix -= 1;
        }
        let line_of = |text: &str, at: usize| text[..at].matches('\n').count();
        Some(LineChange {
            first: line_of(old, prefix),
            old_last: line_of(old, old.len() - suffix),
            new_last: line_of(new, new.len() - suffix),
        })
    }

    /// Where line `line` of the old text, below the change, is in the new.
    fn moved(&self, line: usize) -> usize {
        (line + self.new_last).saturating_sub(self.old_last)
    }
}

/// The folded sections of one text, by heading line, each with the text of
/// its heading line so a fold never lands on another heading.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SectionFolds {
    folded: BTreeMap<usize, String>,
}

impl SectionFolds {
    pub fn is_empty(&self) -> bool {
        self.folded.is_empty()
    }

    /// Whether the section headed at line `heading` is folded.
    pub fn is_folded(&self, heading: usize) -> bool {
        self.folded.contains_key(&heading)
    }

    /// Fold the section headed at `heading` of `text`, or unfold it.
    /// `false` when no section with a line to hide starts there.
    pub fn toggle(&mut self, text: &str, spans: &[SectionSpan], heading: usize) -> bool {
        if self.folded.remove(&heading).is_some() {
            return true;
        }
        let Some(span) = spans.iter().find(|span| span.heading == heading) else {
            return false;
        };
        if span.hidden().is_empty() {
            return false;
        }
        self.folded.insert(heading, line_text(text, heading));
        true
    }

    /// Unfold every fold that hides line `line`; `true` when one did.
    pub fn reveal(&mut self, spans: &[SectionSpan], line: usize) -> bool {
        let before = self.folded.len();
        self.folded.retain(|heading, _| {
            span_at(spans, *heading).is_none_or(|span| !span.hidden().contains(&line))
        });
        self.folded.len() != before
    }

    /// The hidden lines, as sorted ranges that do not overlap.
    pub fn hidden(&self, spans: &[SectionSpan]) -> Vec<Range<usize>> {
        let mut ranges: Vec<Range<usize>> = Vec::new();
        for heading in self.folded.keys() {
            let Some(span) = span_at(spans, *heading) else {
                continue;
            };
            let hidden = span.hidden();
            match ranges.last_mut() {
                Some(last) if hidden.start <= last.end => last.end = last.end.max(hidden.end),
                _ => ranges.push(hidden),
            }
        }
        ranges
    }

    /// Follow the edit `change` from the text with sections `old` to the
    /// text `new` with sections `new_spans`. A fold whose section the edit
    /// touched (its heading or a hidden line) unfolds; one below it moves
    /// with its lines. A fold whose heading text or section end is not what
    /// it was unfolds too, so the edit never hides a line it did not.
    pub fn edited(
        &mut self,
        old: &[SectionSpan],
        change: LineChange,
        new: &str,
        new_spans: &[SectionSpan],
    ) {
        let folded = std::mem::take(&mut self.folded);
        for (heading, title) in folded {
            let Some(span) = span_at(old, heading) else {
                continue;
            };
            if change.first < span.end && change.old_last >= span.heading {
                continue;
            }
            let (heading, end) = if change.old_last < span.heading {
                (change.moved(span.heading), change.moved(span.end))
            } else {
                (span.heading, span.end)
            };
            let same = span_at(new_spans, heading)
                .is_some_and(|now| now.end == end && line_text(new, heading) == title);
            if same {
                self.folded.insert(heading, title);
            }
        }
    }
}

fn span_at(spans: &[SectionSpan], heading: usize) -> Option<&SectionSpan> {
    spans.iter().find(|span| span.heading == heading)
}

fn line_text(text: &str, line: usize) -> String {
    text.split('\n').nth(line).unwrap_or_default().to_string()
}

/// A text with its hidden lines left out, as the editor shows it while a
/// section is folded, and the text line of each line shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoldedText {
    pub text: String,
    lines: Vec<usize>,
}

impl FoldedText {
    /// `text` without the lines `hidden` (sorted, not overlapping).
    pub fn of(text: &str, hidden: &[Range<usize>]) -> Self {
        let mut shown: Vec<&str> = Vec::new();
        let mut lines = Vec::new();
        for (index, line) in text.split('\n').enumerate() {
            if hidden.iter().any(|range| range.contains(&index)) {
                continue;
            }
            shown.push(line);
            lines.push(index);
        }
        FoldedText {
            text: shown.join("\n"),
            lines,
        }
    }

    /// The text line of each shown line.
    pub fn lines(&self) -> &[usize] {
        &self.lines
    }

    /// The text line shown as line `shown`.
    pub fn text_line(&self, shown: usize) -> usize {
        self.lines
            .get(shown)
            .or(self.lines.last())
            .copied()
            .unwrap_or(0)
    }

    /// The shown line of text line `line`: its own, or for a hidden line
    /// the folded heading's above it.
    pub fn shown_line(&self, line: usize) -> usize {
        self.lines
            .partition_point(|held| *held <= line)
            .saturating_sub(1)
    }
}
