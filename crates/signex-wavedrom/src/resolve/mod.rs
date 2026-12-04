//! Edges resolved to node letters, and every node's lane and position.
//!
//! Signal:Cell ends (the extended edge syntax) get node letters
//! automatically: `a`–`z`, then `A`–`Z`, skipping every letter a
//! hand-written `node` string uses or a stock edge names, and reusing the
//! hand-written letter when one sits on that cell. Hand-written nodes are
//! kept. See docs/WAVEFORMS.md, "Signex additions".

mod grammar;
mod threshold;

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{Error, ErrorKind, Span, Warning, WarningKind};
use crate::source::{Lane, SignalSource};
use grammar::Endpoint;
pub(crate) use threshold::{Direction, Threshold};

/// The letters automatic nodes take, in order.
const AUTO_LETTERS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// A node: a letter at a wave position of a lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NodeMark {
    pub letter: char,
    pub lane: usize,
    pub position: usize,
}

/// An edge between two node letters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Arc {
    pub from: char,
    pub to: char,
    pub shape: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Resolved {
    /// In lane order, then position order (the order upstream places them).
    pub nodes: Vec<NodeMark>,
    pub arcs: Vec<Arc>,
    /// Threshold levels to draw, in edge order.
    pub thresholds: Vec<Threshold>,
}

/// An edge end once its signal is found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Letter(char),
    Cell { lane: usize, cell: usize },
}

struct Pending {
    from: End,
    to: End,
    shape: String,
    label: String,
    span: Span,
    threshold_high: Option<f64>,
    threshold_low: Option<f64>,
}

/// Resolves the edges of `source`.
pub(crate) fn resolve(
    source: &SignalSource,
    warnings: &mut Vec<Warning>,
) -> Result<Resolved, Error> {
    let mut cells = hand_nodes(&source.lanes);
    let pending = pending_edges(source)?;
    let taken = taken_letters(&cells, &pending);
    assign_letters(&pending, &taken, &mut cells)?;
    let nodes: Vec<NodeMark> = cells
        .iter()
        .enumerate()
        .flat_map(|(lane, positions)| {
            positions.iter().map(move |(&position, &letter)| NodeMark {
                letter,
                lane,
                position,
            })
        })
        .collect();
    let known: BTreeSet<char> = nodes.iter().map(|node| node.letter).collect();
    let thresholds = threshold::thresholds(&pending, &nodes);
    let mut arcs = Vec::with_capacity(pending.len());
    for edge in pending {
        let from = letter_of(edge.from, &cells);
        let to = letter_of(edge.to, &cells);
        let mut missing: Vec<char> = [from, to]
            .into_iter()
            .filter(|c| !known.contains(c))
            .collect();
        missing.dedup();
        if !missing.is_empty() {
            for letter in missing {
                warnings.push(Warning {
                    kind: WarningKind::UnknownNode(letter),
                    span: edge.span,
                });
            }
            continue;
        }
        arcs.push(Arc {
            from,
            to,
            shape: edge.shape,
            label: edge.label,
        });
    }
    Ok(Resolved {
        nodes,
        arcs,
        thresholds,
    })
}

/// The letters written in `node` strings, per lane by position.
fn hand_nodes(lanes: &[Lane]) -> Vec<BTreeMap<usize, char>> {
    lanes
        .iter()
        .map(|lane| {
            lane.node
                .as_ref()
                .map(|node| {
                    node.value
                        .chars()
                        .enumerate()
                        .filter(|&(_, c)| c != '.')
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect()
}

fn pending_edges(source: &SignalSource) -> Result<Vec<Pending>, Error> {
    let mut pending = Vec::with_capacity(source.edges.len());
    for edge in &source.edges {
        let text = &edge.text;
        let spec = grammar::parse(&text.value).map_err(|_| {
            Error::new(
                ErrorKind::InvalidEdge {
                    text: text.value.clone(),
                },
                text.span,
            )
        })?;
        let Some(spec) = spec else { continue };
        pending.push(Pending {
            from: end(spec.from, &source.lanes, text.span)?,
            to: end(spec.to, &source.lanes, text.span)?,
            shape: spec.shape,
            label: spec.label,
            span: text.span,
            threshold_high: edge.threshold_high,
            threshold_low: edge.threshold_low,
        });
    }
    Ok(pending)
}

/// Finds the lane a Signal:Cell end names, by exact name.
fn end(endpoint: Endpoint, lanes: &[Lane], span: Span) -> Result<End, Error> {
    let (signal, cell) = match endpoint {
        Endpoint::Node(letter) => return Ok(End::Letter(letter)),
        Endpoint::Cell { signal, cell } => (signal, cell),
    };
    let mut matches = lanes
        .iter()
        .enumerate()
        .filter(|(_, lane)| lane.name.as_ref().map(|name| name.plain()) == Some(signal.as_str()));
    let Some((index, lane)) = matches.next() else {
        return Err(Error::new(ErrorKind::UnknownSignal { name: signal }, span));
    };
    if matches.next().is_some() {
        return Err(Error::new(
            ErrorKind::AmbiguousSignal { name: signal },
            span,
        ));
    }
    let cells = lane
        .wave
        .as_ref()
        .map_or(0, |wave| wave.value.chars().count());
    if cell >= cells {
        return Err(Error::new(
            ErrorKind::CellOutOfRange {
                signal,
                cell,
                cells,
            },
            span,
        ));
    }
    Ok(End::Cell { lane: index, cell })
}

/// Letters automatic nodes may not take: every letter a `node` string
/// writes and every letter a stock edge end names, defined or not.
fn taken_letters(cells: &[BTreeMap<usize, char>], pending: &[Pending]) -> BTreeSet<char> {
    let written = cells.iter().flat_map(|lane| lane.values().copied());
    let named = pending
        .iter()
        .flat_map(|edge| [edge.from, edge.to])
        .filter_map(|end| match end {
            End::Letter(letter) => Some(letter),
            End::Cell { .. } => None,
        });
    written.chain(named).collect()
}

/// Gives every Signal:Cell end without a letter the next free one.
fn assign_letters(
    pending: &[Pending],
    taken: &BTreeSet<char>,
    cells: &mut [BTreeMap<usize, char>],
) -> Result<(), Error> {
    let mut needed: Vec<((usize, usize), Span)> = Vec::new();
    let mut seen = BTreeSet::new();
    for edge in pending {
        for end in [edge.from, edge.to] {
            let End::Cell { lane, cell } = end else {
                continue;
            };
            let has_letter = cells.get(lane).is_some_and(|lane| lane.contains_key(&cell));
            if !has_letter && seen.insert((lane, cell)) {
                needed.push(((lane, cell), edge.span));
            }
        }
    }
    let free: Vec<char> = AUTO_LETTERS
        .chars()
        .filter(|c| !taken.contains(c))
        .collect();
    if let Some((_, span)) = needed.get(free.len()) {
        return Err(Error::new(
            ErrorKind::TooManyNodes {
                needed: needed.len(),
                available: free.len(),
            },
            *span,
        ));
    }
    for (((lane, cell), _), letter) in needed.into_iter().zip(free) {
        if let Some(positions) = cells.get_mut(lane) {
            positions.insert(cell, letter);
        }
    }
    Ok(())
}

fn letter_of(end: End, cells: &[BTreeMap<usize, char>]) -> char {
    match end {
        End::Letter(letter) => letter,
        End::Cell { lane, cell } => cells
            .get(lane)
            .and_then(|positions| positions.get(&cell))
            .copied()
            .unwrap_or('\u{0}'),
    }
}

#[cfg(test)]
mod tests;
