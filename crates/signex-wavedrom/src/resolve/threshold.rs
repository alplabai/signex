//! Threshold levels: an edge object's `thresholdHigh` / `thresholdLow`
//! become level lines on every lane the edge names. A lane is found from
//! the resolved ends, so a Signal:Cell end and a node letter both work.
//! See docs/WAVEFORMS.md, "Signex additions".

use std::collections::BTreeSet;

use super::{End, NodeMark, Pending};

/// Which of the two levels a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Direction {
    /// `thresholdHigh`, labelled `TH↑`.
    Up,
    /// `thresholdLow`, labelled `TH↓`.
    Down,
}

/// One level line on one lane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Threshold {
    pub lane: usize,
    /// 0 sits on the low rail, 100 on the high rail.
    pub level: f64,
    pub direction: Direction,
}

/// The threshold lines of `pending`, in edge order: per edge, each lane it
/// names once (from end first), high level before low. An edge whose end
/// names no node draws no line, as it draws no arc. A line equal to one
/// already listed (same lane, level and direction) is merged into it.
pub(super) fn thresholds(pending: &[Pending], nodes: &[NodeMark]) -> Vec<Threshold> {
    let mut lines = Vec::new();
    let mut seen = BTreeSet::new();
    for edge in pending {
        let levels = [
            edge.threshold_high.map(|level| (level, Direction::Up)),
            edge.threshold_low.map(|level| (level, Direction::Down)),
        ];
        if levels.iter().all(Option::is_none) {
            continue;
        }
        let (Some(from), Some(to)) = (lane_of(edge.from, nodes), lane_of(edge.to, nodes)) else {
            continue;
        };
        let lanes = [Some(from), (to != from).then_some(to)];
        for lane in lanes.into_iter().flatten() {
            for &(level, direction) in levels.iter().flatten() {
                // `+ 0.0` folds -0 into 0, which is drawn the same.
                if !seen.insert((lane, (level + 0.0).to_bits(), direction)) {
                    continue;
                }
                lines.push(Threshold {
                    lane,
                    level,
                    direction,
                });
            }
        }
    }
    lines
}

/// The lane an end sits on. A letter placed on several lanes counts where
/// it was placed last, as the drawn node does.
fn lane_of(end: End, nodes: &[NodeMark]) -> Option<usize> {
    match end {
        End::Cell { lane, .. } => Some(lane),
        End::Letter(letter) => nodes
            .iter()
            .rev()
            .find(|node| node.letter == letter)
            .map(|node| node.lane),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    fn thresholds_of(text: &str) -> Result<Vec<(usize, f64, Direction)>, ErrorKind> {
        let mut warnings = Vec::new();
        let node = crate::json5::parse(text, &mut warnings).map_err(|error| error.kind)?;
        let source = crate::source::read(&node, &mut warnings).map_err(|error| error.kind)?;
        let resolved = super::super::resolve(&source, &mut warnings).map_err(|error| error.kind)?;
        Ok(resolved
            .thresholds
            .iter()
            .map(|line| (line.lane, line.level, line.direction))
            .collect())
    }

    #[test]
    fn a_threshold_edge_marks_both_referenced_lanes_once() {
        let lines = thresholds_of(
            "{signal: [{name: 'clk', wave: 'p...'}, {name: 'a', wave: '01.0'},
                       {name: 'b', wave: '0.10'}],
              edge: [{edge: 'a:1~>b:2', thresholdHigh: 90, thresholdLow: 10}]}",
        );
        assert_eq!(
            lines,
            Ok(vec![
                (1, 90.0, Direction::Up),
                (1, 10.0, Direction::Down),
                (2, 90.0, Direction::Up),
                (2, 10.0, Direction::Down),
            ])
        );
    }

    #[test]
    fn an_edge_on_one_lane_draws_each_level_once() {
        let lines = thresholds_of(
            "{signal: [{name: 'v', wave: '01.0'}],
              edge: [{edge: 'v:1<->v:3 t_pulse', thresholdHigh: 50}]}",
        );
        assert_eq!(lines, Ok(vec![(0, 50.0, Direction::Up)]));
    }

    #[test]
    fn equal_lines_from_two_edges_merge_into_one() {
        let lines = thresholds_of(
            "{signal: [{name: 'a', wave: '0101'}, {name: 'b', wave: '1010'}],
              edge: [{edge: 'a:0~>b:1', thresholdHigh: 90, thresholdLow: 10},
                     {edge: 'b:2~>b:3', thresholdHigh: 90, thresholdLow: 5},
                     {edge: 'a:1~>a:2', thresholdLow: 0},
                     {edge: 'a:2~>a:3', thresholdLow: -0}]}",
        );
        assert_eq!(
            lines,
            Ok(vec![
                (0, 90.0, Direction::Up),
                (0, 10.0, Direction::Down),
                (1, 90.0, Direction::Up),
                (1, 10.0, Direction::Down),
                (1, 5.0, Direction::Down),
                (0, 0.0, Direction::Down),
            ])
        );
    }

    #[test]
    fn letter_edge_thresholds_find_their_lanes_by_node() {
        let lines = thresholds_of(
            "{signal: [{name: 'a', wave: '01', node: '.x'}, {}, {name: 'b', wave: '10', node: 'y.'}],
              edge: [{edge: 'x-|>y', thresholdLow: 25}]}",
        );
        assert_eq!(
            lines,
            Ok(vec![(0, 25.0, Direction::Down), (2, 25.0, Direction::Down)])
        );
    }

    #[test]
    fn a_letter_placed_twice_counts_on_its_last_lane() {
        let lines = thresholds_of(
            "{signal: [{name: 'a', wave: '01', node: '.x'}, {name: 'b', wave: '10', node: 'x.'}],
              edge: [{edge: 'b:1~>x', thresholdHigh: 70}]}",
        );
        assert_eq!(lines, Ok(vec![(1, 70.0, Direction::Up)]));
    }

    #[test]
    fn an_edge_to_a_missing_node_draws_no_threshold() {
        let lines = thresholds_of(
            "{signal: [{name: 'a', wave: '01', node: '.x'}],
              edge: [{edge: 'x~>q', thresholdHigh: 90}]}",
        );
        assert_eq!(lines, Ok(Vec::new()));
    }

    #[test]
    fn plain_string_edges_still_work() {
        let mut warnings = Vec::new();
        let source = crate::json5::parse(
            "{signal: [{name: 'a', wave: '01', node: '.x'}, {name: 'b', wave: '10', node: 'y.'}],
              edge: ['x~>y t', {edge: 'a:0->b:1'}]}",
            &mut warnings,
        )
        .and_then(|node| crate::source::read(&node, &mut warnings))
        .and_then(|source| super::super::resolve(&source, &mut warnings));
        assert!(
            source.is_ok_and(|resolved| resolved.thresholds.is_empty() && resolved.arcs.len() == 2)
        );
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn a_threshold_outside_0_to_100_is_out_of_range() {
        for level in ["-0.5", "100.5", "NaN"] {
            let lines = thresholds_of(&format!(
                "{{signal: [{{name: 'v', wave: '01'}}],
                  edge: [{{edge: 'v:0~>v:1', thresholdLow: {level}}}]}}"
            ));
            assert!(
                matches!(lines, Err(ErrorKind::OutOfRange { ref key, .. }) if key == "thresholdLow"),
                "{level}: {lines:?}"
            );
        }
    }
}
