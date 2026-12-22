//! Rule: NoConnectOnConnectedPin (#4162).
//!
//! A no-connect marker says its pin is left open on purpose; a wire end, a
//! junction or a label on the same point puts the pin on a net. The two
//! disagree, so ERC says so at the pin, with the net it is wired to. The
//! marker keeps the pin out of the net's members (`net_members`), so without
//! this rule nothing reports it. See `docs/ERC_RULES.md`, "No-connect markers".

use std::collections::HashSet;

use signex_net::pt_key;
use signex_types::schematic::SelectedKind;

use super::SheetNets;
use super::net_members::{NetMembers, net_members};
use crate::context::{ErcContext, ErcPin, ErcSymbol, connection_gate};
use crate::diagnostic::Diagnostic;
use crate::{RuleKind, sel};

pub(crate) fn no_connect_on_connected_pin(
    ctx: &ErcContext,
    sheet_nets: &mut SheetNets,
    out: &mut Vec<Diagnostic>,
) {
    if ctx.no_connects.is_empty() {
        return;
    }
    let marked: HashSet<(i64, i64)> = ctx
        .no_connects
        .iter()
        .map(|nc| pt_key(&nc.position))
        .collect();
    // The netlist's connection gate without the markers: what puts a pin on
    // a net.
    let wired = connection_gate(&ctx.wires, &ctx.junctions, &ctx.labels, &[]);
    let conn = sheet_nets.full();
    let mut hits = Vec::new();
    for symbol in ctx.symbols.iter().filter(|s| !s.is_power) {
        for pin in &symbol.pins {
            if marked.contains(&pt_key(&pin.world_pos)) && wired.contains(&pin.world_pos) {
                hits.push((symbol, pin, conn.root_of(&pin.world_pos)));
            }
        }
    }
    if hits.is_empty() {
        return;
    }
    let nets = net_members(ctx, conn);
    for (symbol, pin, root) in hits {
        let net = nets.iter().find(|n| n.root == root);
        out.push(finding(symbol, pin, net));
    }
}

/// The finding at `pin`, carrying the pin and, when the sheet has it, the net.
fn finding(symbol: &ErcSymbol, pin: &ErcPin, net: Option<&NetMembers>) -> Diagnostic {
    let reference = match symbol.reference.trim() {
        "" => "(unnamed)",
        r => r,
    };
    let net_finding = net.map(NetMembers::finding);
    let wired_to = match net_finding.as_ref().map(|n| n.name.as_str()) {
        Some(name) if !name.is_empty() => format!("net '{name}'"),
        _ => "an unnamed net".to_string(),
    };
    let message = format!(
        "Pin {reference}.{} has a no-connect marker but is wired to {wired_to} — remove the marker or the connection",
        pin.number
    );
    let d = Diagnostic::new(RuleKind::NoConnectOnConnectedPin, message, pin.world_pos)
        .with_primary(sel(symbol.uuid, SelectedKind::Symbol))
        .at_pin_number(pin.anchor());
    match net_finding {
        Some(net) => d.about_net(net),
        None => d,
    }
}

#[cfg(test)]
#[path = "tests/no_connect_on_connected_pin_tests.rs"]
mod tests;
