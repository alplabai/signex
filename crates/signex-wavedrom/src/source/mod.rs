// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/eva-source.js, check()).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! WaveJSON read into typed values, each keeping the span it came from.

mod config;
mod edge;
mod signal;
pub(crate) mod text;

pub(crate) use config::{Caption, Config, Ticks};
pub(crate) use edge::Edge;
pub(crate) use signal::{Group, Lane};

use crate::error::{Error, ErrorKind, Span, Warning, WarningKind};
use crate::json5::Node;

/// A value and where it came from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Spanned<T> {
    pub value: T,
    pub span: Span,
}

/// A timing diagram as written.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SignalSource {
    pub lanes: Vec<Lane>,
    pub groups: Vec<Group>,
    pub edges: Vec<Edge>,
    pub config: Config,
    pub head: Caption,
    pub foot: Caption,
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
    let mut source = SignalSource {
        lanes: signals.lanes,
        groups: signals.groups,
        edges: Vec::new(),
        config: Config::default(),
        head: Caption::default(),
        foot: Caption::default(),
    };
    for member in root.members() {
        let value = &member.node;
        match member.key.as_str() {
            "signal" => {}
            "edge" => source.edges = edge::edges(value, warnings)?,
            "config" => source.config = config::config(value, warnings)?,
            "head" => source.head = config::caption(value, "head", warnings)?,
            "foot" => source.foot = config::caption(value, "foot", warnings)?,
            "gaps" => warnings.push(Warning {
                kind: WarningKind::UnsupportedFeature("\"gaps\"".to_string()),
                span: member.key_span,
            }),
            other => warnings.push(Warning {
                kind: WarningKind::UnknownKey(other.to_string()),
                span: member.key_span,
            }),
        }
    }
    Ok(source)
}

/// No `signal`: name the kind written instead, if any.
fn missing_diagram(root: &Node) -> Error {
    for kind in ["reg", "assign"] {
        if let Some(node) = root.get(kind) {
            return Error::new(
                ErrorKind::UnsupportedDiagram {
                    kind: kind.to_string(),
                },
                node.span,
            );
        }
    }
    Error::new(ErrorKind::NoDiagram, Span::at(root.span.start))
}
