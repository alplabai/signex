// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/eva-source.js, check()).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! WaveJSON read into typed values, each keeping the span it came from.

mod config;
mod edge;
mod gaps;
mod piece_wise;
pub(crate) mod reg;
mod signal;
pub(crate) mod text;

pub(crate) use config::{Caption, Config, Ticks};
pub(crate) use edge::Edge;
pub(crate) use gaps::{GapKind, GapMark};
pub(crate) use signal::{Group, Lane};

use crate::error::{Error, ErrorKind, Limit, Span, Warning, WarningKind};
use crate::json5::Node;
use crate::limits::MAX_PATH_NUMBERS;

/// A value and where it came from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Spanned<T> {
    pub value: T,
    pub span: Span,
}

/// A timing diagram as written.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct SignalSource {
    pub lanes: Vec<Lane>,
    pub groups: Vec<Group>,
    pub edges: Vec<Edge>,
    pub config: Config,
    pub head: Caption,
    pub foot: Caption,
    /// The marks of the root `gaps` string.
    pub gaps: Vec<GapMark>,
}

/// Reads the root object.
pub(crate) fn read(root: &Node, warnings: &mut Vec<Warning>) -> Result<SignalSource, Error> {
    if !root.is_object() {
        return Err(Error::new(ErrorKind::RootNotObject, root.span));
    }
    let Some(signal) = root.get("signal") else {
        return Err(missing_diagram(root));
    };
    let signals = signal::signals(signal, warnings)?;
    check_path_total(&signals.lanes)?;
    let mut source = SignalSource {
        lanes: signals.lanes,
        groups: signals.groups,
        ..SignalSource::default()
    };
    for member in root.members() {
        let value = &member.node;
        match member.key.as_str() {
            "signal" => {}
            "edge" => source.edges = edge::edges(value, warnings)?,
            "config" => source.config = config::config(value, warnings)?,
            "head" => source.head = config::caption(value, "head", warnings)?,
            "foot" => source.foot = config::caption(value, "foot", warnings)?,
            "gaps" => source.gaps = gaps::gaps(value, &source.lanes, warnings)?,
            other => warnings.push(Warning {
                kind: WarningKind::UnknownKey(other.to_string()),
                span: member.key_span,
            }),
        }
    }
    Ok(source)
}

/// All piece-wise paths together stay under `MAX_PATH_NUMBERS`.
fn check_path_total(lanes: &[Lane]) -> Result<(), Error> {
    let mut total = 0usize;
    for lane in lanes {
        total = total.saturating_add(lane.path_tokens());
        if total > MAX_PATH_NUMBERS {
            return Err(Error::new(
                ErrorKind::TooLarge {
                    what: Limit::PathNumbers,
                    limit: MAX_PATH_NUMBERS,
                },
                lane.span,
            ));
        }
    }
    Ok(())
}

/// No `signal` (nor `reg`, read before this): name `assign` if written.
fn missing_diagram(root: &Node) -> Error {
    if let Some(node) = root.get("assign") {
        return Error::new(
            ErrorKind::UnsupportedDiagram {
                kind: "assign".to_string(),
            },
            node.span,
        );
    }
    Error::new(ErrorKind::NoDiagram, Span::at(root.span.start))
}
