//! Rule: PinsTouchNotConnected.
//!
//! Pin-to-pin contact is not a connection (ADR-0002 D5.1): the netlist never
//! joins two pins just because their tips share a point. A user who butts two
//! parts together usually *means* to connect them, so ERC says out loud that
//! nothing joined them and asks for a wire.
//!
//! Flagged: pin tips of two **different** symbols on one 1 µm point with no
//! wire endpoint, junction, label or no-connect there.
//!
//! Not flagged:
//! - stacked pins of one symbol — a part's own geometry, not a user contact;
//! - two power ports with non-blank values — same value joins by name, so
//!   nothing is missing;
//!   different values are `PowerPortShort`'s business (one touch, one
//!   diagnostic);
//! - a point where a wire, junction, label or no-connect sits — that anchor
//!   is what connects the pins, so they are connected.

use std::collections::HashMap;

use signex_net::pt_key;
use signex_types::schematic::{SchematicSheet, SelectedKind, net_label_name};
use uuid::Uuid;

use crate::context::{ErcContext, ErcPin, ErcSymbol, connection_gate};
use crate::diagnostic::Diagnostic;
use crate::{RuleKind, sel};

/// `designator.pin`, with a placeholder for an unannotated symbol. A power
/// port is named by its value instead ("GND power port").
fn pin_label(symbol: &ErcSymbol, pin: &ErcPin) -> String {
    if symbol.is_power && net_label_name(&symbol.value).is_some() {
        return format!("{} power port", symbol.value);
    }
    let reference = if symbol.reference.is_empty() {
        "(unnamed)"
    } else {
        symbol.reference.as_str()
    };
    format!("{reference}.{}", pin.number)
}

/// A port-to-port pair is never this rule's business: same value joins by
/// name, so nothing is missing; different values are `PowerPortShort`'s. A
/// blank-valued port names nothing, so it touches like any pin (#3676).
fn port_pair(a: &ErcSymbol, b: &ErcSymbol) -> bool {
    let named_port = |s: &ErcSymbol| s.is_power && net_label_name(&s.value).is_some();
    named_port(a) && named_port(b)
}

/// One pin of one placed symbol.
type PlacedPin<'a> = (&'a ErcSymbol, &'a ErcPin);

/// A power port whose pin sits on a part's pin with nothing there to connect
/// them: the case of this rule with a port. A command client that placed the
/// port is told so (`docs/AGENT_EDITS.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortOnPin {
    /// The power port symbol.
    pub port: Uuid,
    /// The port's value, the net it names.
    pub net: String,
    /// The part's pin, `designator.pin`.
    pub pin: String,
}

/// Every [`PortOnPin`] on `sheet`, by this rule's own test.
#[must_use]
pub fn power_ports_on_pins(sheet: &SchematicSheet) -> Vec<PortOnPin> {
    let ctx = ErcContext::from_snapshot(sheet);
    let mut found = Vec::new();
    for [a, b] in touching_pairs(&ctx) {
        let ((port, _), (symbol, pin)) = match (a.0.is_power, b.0.is_power) {
            (true, false) => (a, b),
            (false, true) => (b, a),
            _ => continue,
        };
        found.push(PortOnPin {
            port: port.uuid,
            net: port.value.clone(),
            pin: pin_label(symbol, pin),
        });
    }
    found
}

pub(crate) fn pins_touch_not_connected(ctx: &ErcContext, out: &mut Vec<Diagnostic>) {
    for [(first_symbol, first_pin), (symbol, pin)] in touching_pairs(ctx) {
        let (subject, advice) = if first_symbol.is_power || symbol.is_power {
            (
                "",
                "pin sits on a power port without a wire — connect with a wire or move the port",
            )
        } else {
            ("Pins ", "add a wire")
        };
        out.push(
            Diagnostic::new(
                RuleKind::PinsTouchNotConnected,
                format!(
                    "{subject}{} and {} touch but are not connected — {advice}",
                    pin_label(first_symbol, first_pin),
                    pin_label(symbol, pin),
                ),
                pin.world_pos,
            )
            .with_primary(sel(first_symbol.uuid, SelectedKind::Symbol))
            .with_peer(sel(symbol.uuid, SelectedKind::Symbol))
            .at_pin_number(format!("{}/{}", first_pin.anchor(), pin.anchor())),
        );
    }
}

/// The pin pairs this rule flags, each as (the first pin placed at the point,
/// the other pin), in a deterministic order.
fn touching_pairs(ctx: &ErcContext) -> Vec<[PlacedPin<'_>; 2]> {
    // The shared gate: the same anchors `build_netlist` treats as a connection.
    let anchors = connection_gate(&ctx.wires, &ctx.junctions, &ctx.labels, &ctx.no_connects);

    let mut by_point: HashMap<(i64, i64), Vec<PlacedPin<'_>>> = HashMap::new();
    for symbol in &ctx.symbols {
        for pin in &symbol.pins {
            by_point
                .entry(pt_key(&pin.world_pos))
                .or_default()
                .push((symbol, pin));
        }
    }

    // Deterministic order, independent of hash iteration; the pins at each
    // point by (symbol uuid, anchor), so which pin is "first" (the primary)
    // does not depend on document order.
    let mut points: Vec<_> = by_point.into_iter().collect();
    points.sort_by_key(|(k, _)| *k);
    for (_, pins) in &mut points {
        pins.sort_by_key(|(s, p)| (s.uuid, p.anchor()));
    }

    let mut pairs = Vec::new();
    for (_, pins) in points {
        let Some(&first) = pins.first() else {
            continue;
        };
        let (first_symbol, first_pin) = first;
        if anchors.contains(&first_pin.world_pos) {
            continue;
        }
        // Each pin of a different symbol pairs with the first pin placed
        // there, so a stack of three parts names every pair member once.
        for &(symbol, pin) in pins.iter().skip(1) {
            if symbol.uuid == first_symbol.uuid {
                continue;
            }
            if port_pair(first_symbol, symbol) {
                continue;
            }
            pairs.push([first, (symbol, pin)]);
        }
    }
    pairs
}
