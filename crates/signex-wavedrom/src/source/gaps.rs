// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-gaps.js, the root `gaps` string).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! The root `gaps` string: one word per cycle, each a mark drawn across
//! every lane half a cycle in (`.` draws nothing).

use std::collections::BTreeSet;

use super::Lane;
use super::text::wrong_type;
use crate::error::{Error, ErrorKind, Limit, ValueType, Warning, WarningKind};
use crate::json5::Node;
use crate::limits::{MAX_GAP_MARKS, MAX_GAP_WORD_WARNINGS};

/// What a `gaps` word draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GapKind {
    /// `0`: the backdrop alone.
    Blank,
    /// `1` or `|`: one line.
    Line,
    /// `2`: two lines.
    Double,
    /// `3`: three lines.
    Triple,
    /// `[` and `]`: square brackets.
    SquareOpen,
    SquareClose,
    /// `(` and `)`: round brackets.
    RoundOpen,
    RoundClose,
    /// `)(`, `((` and `))`: two round brackets.
    RoundCloseOpen,
    RoundOpenOpen,
    RoundCloseClose,
    /// `s`: the break mark on every lane whose wave reaches the cycle.
    Breaks,
}

/// A mark at a cycle (`column`, from 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GapMark {
    pub kind: GapKind,
    pub column: usize,
}

fn kind(word: &str) -> Option<GapKind> {
    Some(match word {
        "0" => GapKind::Blank,
        "1" | "|" => GapKind::Line,
        "2" => GapKind::Double,
        "3" => GapKind::Triple,
        "[" => GapKind::SquareOpen,
        "]" => GapKind::SquareClose,
        "(" => GapKind::RoundOpen,
        ")" => GapKind::RoundClose,
        ")(" => GapKind::RoundCloseOpen,
        "((" => GapKind::RoundOpenOpen,
        "))" => GapKind::RoundCloseClose,
        "s" => GapKind::Breaks,
        _ => return None,
    })
}

/// Reads the root `gaps` string. Every drawn mark counts against
/// `MAX_GAP_MARKS`, an `s` once per lane it marks.
pub(crate) fn gaps(
    node: &Node,
    lanes: &[Lane],
    warnings: &mut Vec<Warning>,
) -> Result<Vec<GapMark>, Error> {
    let text = node
        .as_str()
        .ok_or_else(|| wrong_type("gaps", ValueType::String, node.span))?;
    let mut wave_lengths: Vec<usize> = lanes
        .iter()
        .filter_map(|lane| lane.wave.as_ref())
        .map(|wave| wave.value.chars().count())
        .collect();
    wave_lengths.sort_unstable();
    let mut marks = Vec::new();
    let mut drawn = 0usize;
    let mut unknown = BTreeSet::new();
    for (column, word) in text.split_whitespace().enumerate() {
        if word == "." {
            continue;
        }
        let Some(kind) = kind(word) else {
            unknown.insert(word);
            continue;
        };
        drawn = drawn.saturating_add(if kind == GapKind::Breaks {
            // Lanes whose wave has more than `column` characters.
            wave_lengths.len() - wave_lengths.partition_point(|&length| length <= column)
        } else {
            1
        });
        if drawn > MAX_GAP_MARKS {
            return Err(Error::new(
                ErrorKind::TooLarge {
                    what: Limit::GapMarks,
                    limit: MAX_GAP_MARKS,
                },
                node.span,
            ));
        }
        marks.push(GapMark { kind, column });
    }
    // The first words one by one (in sorted order), the rest as a count.
    for word in unknown.iter().take(MAX_GAP_WORD_WARNINGS) {
        warnings.push(Warning {
            kind: WarningKind::UnknownGapMark((*word).to_string()),
            span: node.span,
        });
    }
    if unknown.len() > MAX_GAP_WORD_WARNINGS {
        warnings.push(Warning {
            kind: WarningKind::MoreUnknownGapMarks(unknown.len() - MAX_GAP_WORD_WARNINGS),
            span: node.span,
        });
    }
    Ok(marks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(gaps_text: &str, waves: &[&str]) -> (Result<Vec<GapMark>, ErrorKind>, Vec<Warning>) {
        let mut warnings = Vec::new();
        let lanes: Vec<Lane> = waves
            .iter()
            .map(|wave| {
                let span = crate::error::Span::at(crate::error::Position::START);
                let mut lane = Lane::empty(span);
                lane.wave = Some(super::super::Spanned {
                    value: (*wave).to_string(),
                    span,
                });
                lane
            })
            .collect();
        let source = format!("'{gaps_text}'");
        let result = crate::json5::parse(&source, &mut warnings)
            .and_then(|node| gaps(&node, &lanes, &mut warnings))
            .map_err(|error| error.kind);
        (result, warnings)
    }

    #[test]
    fn words_map_to_marks_by_cycle() {
        let (marks, warnings) = read(". 1 )( s ?", &["0101"]);
        let kinds: Vec<(GapKind, usize)> = marks
            .unwrap_or_default()
            .into_iter()
            .map(|mark| (mark.kind, mark.column))
            .collect();
        assert_eq!(
            kinds,
            vec![
                (GapKind::Line, 1),
                (GapKind::RoundCloseOpen, 2),
                (GapKind::Breaks, 3)
            ]
        );
        assert_eq!(
            warnings.first().map(|warning| warning.kind.clone()),
            Some(WarningKind::UnknownGapMark("?".to_string()))
        );
    }

    #[test]
    fn breaks_count_once_per_lane_they_mark() {
        let wave = "0".repeat(MAX_GAP_MARKS + 10);
        let lanes = vec![wave.as_str(); 8];
        let fits = format!("{} s", "1 ".repeat(MAX_GAP_MARKS - 8));
        assert!(read(&fits, &lanes).0.is_ok());
        let over = format!("{} s", "1 ".repeat(MAX_GAP_MARKS - 7));
        assert_eq!(
            read(&over, &lanes).0,
            Err(ErrorKind::TooLarge {
                what: Limit::GapMarks,
                limit: MAX_GAP_MARKS,
            })
        );
    }

    #[test]
    fn a_break_past_a_short_wave_marks_nothing_there() {
        let (marks, _) = read(". . . . . s", &["01", "0101010"]);
        assert_eq!(marks.map(|marks| marks.len()), Ok(1));
    }

    #[test]
    fn unknown_words_warn_one_by_one_up_to_the_cap_then_once() {
        let words: Vec<String> = (0..40).map(|i| format!("w{i:02}")).collect();
        let text = format!("{} w00", words.join(" "));
        let (_, warnings) = read(&text, &["0"]);
        assert_eq!(warnings.len(), MAX_GAP_WORD_WARNINGS + 1);
        assert_eq!(
            warnings.last().map(|warning| warning.kind.clone()),
            Some(WarningKind::MoreUnknownGapMarks(40 - MAX_GAP_WORD_WARNINGS))
        );
        let (_, few) = read("? ? !", &["0"]);
        assert_eq!(few.len(), 2);
    }
}
