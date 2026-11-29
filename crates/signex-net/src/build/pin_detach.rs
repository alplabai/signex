//! What ties one symbol pin to its net on its sheet, and whether that tie
//! can be taken off without touching any other connection (#2691: Compare
//! Board with Schematic moves a pin to the board's net).
//!
//! A pin is detachable when everything at its tip belongs to it alone: a
//! label or no-connect on the bare tip, or one wire run that leaves the tip
//! and ends at the first point where anything else connects, or at a loose
//! end (whose labels then name only this run and come off too). Any other
//! contact at the tip (a second wire, a junction, a label on the wire,
//! another pin) or a tap on the run's inside keeps the pin tied.
//! "Same point" is [`pt_key`]'s 1 µm bucket, as in the netlist.

use std::collections::HashSet;

use signex_types::schematic::{Point, SchematicSheet, pin_tips};
use uuid::Uuid;

use super::{point_on_segment, pt_key};
use crate::uf::Key;

/// The items that tie a pin to its net and only it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PinDetach {
    /// The pin's own wire run, from its tip.
    pub wires: Vec<Uuid>,
    /// Labels on the bare tip, or on the loose end of the run.
    pub labels: Vec<Uuid>,
    pub no_connects: Vec<Uuid>,
}

impl PinDetach {
    /// Nothing ties the pin.
    pub fn is_empty(&self) -> bool {
        self.wires.is_empty() && self.labels.is_empty() && self.no_connects.is_empty()
    }
}

/// The connecting points of a sheet, the detached pin's own tip left out.
struct Contacts<'a> {
    sheet: &'a SchematicSheet,
    /// Every other symbol pin tip.
    pins: Vec<Key>,
    /// Sheet-entry and bus-entry ends.
    ports: Vec<Key>,
}

/// What sits at one point, wires counted apart.
#[derive(Default)]
struct At {
    /// Wires with an end here.
    ends: Vec<Uuid>,
    /// Wires passing through here.
    through: usize,
    labels: Vec<Uuid>,
    no_connects: Vec<Uuid>,
    /// Pins, ports and junctions here.
    others: usize,
}

impl Contacts<'_> {
    fn at(&self, p: Key) -> At {
        let mut at = At::default();
        for wire in &self.sheet.wires {
            let (a, b) = (pt_key(&wire.start), pt_key(&wire.end));
            if a == p || b == p {
                at.ends.push(wire.uuid);
            } else if point_on_segment(p, a, b) {
                at.through += 1;
            }
        }
        at.labels = self
            .sheet
            .labels
            .iter()
            .filter(|l| pt_key(&l.position) == p)
            .map(|l| l.uuid)
            .collect();
        at.no_connects = self
            .sheet
            .no_connects
            .iter()
            .filter(|n| pt_key(&n.position) == p)
            .map(|n| n.uuid)
            .collect();
        let junctions = self
            .sheet
            .junctions
            .iter()
            .filter(|j| pt_key(&j.position) == p)
            .count();
        at.others = self
            .pins
            .iter()
            .chain(&self.ports)
            .filter(|q| **q == p)
            .count()
            + junctions;
        at
    }

    /// Whether any point item sits on the inside of the wire `a`..`b` (its
    /// ends not counted): a tap that taking the wire off would cut.
    fn tapped_inside(&self, wire: Uuid, a: Key, b: Key) -> bool {
        let inside = |p: Key| p != a && p != b && point_on_segment(p, a, b);
        let wire_ends = self
            .sheet
            .wires
            .iter()
            .filter(|w| w.uuid != wire)
            .flat_map(|w| [pt_key(&w.start), pt_key(&w.end)]);
        let points = self
            .sheet
            .labels
            .iter()
            .map(|l| pt_key(&l.position))
            .chain(self.sheet.junctions.iter().map(|j| pt_key(&j.position)))
            .chain(self.sheet.no_connects.iter().map(|n| pt_key(&n.position)))
            .chain(self.pins.iter().copied())
            .chain(self.ports.iter().copied());
        wire_ends.chain(points).any(inside)
    }
}

/// What ties the pin of `symbol` whose tip is at `tip` on `sheet`, when all
/// of it can be taken off; `None` when the pin shares its tie with anything
/// else. An empty [`PinDetach`]: nothing ties the pin.
pub fn pin_detach(sheet: &SchematicSheet, symbol: Uuid, tip: Point) -> Option<PinDetach> {
    let own = pt_key(&tip);
    let mut skipped_own = false;
    let mut pins = Vec::new();
    for sym in &sheet.symbols {
        let Some(lib) = sheet.resolve_lib_symbol(sym) else {
            continue;
        };
        for (_, at) in pin_tips(&lib, sym) {
            let key = pt_key(&at);
            // The detached pin itself, once; another pin of the same
            // symbol on the same point still counts.
            if sym.uuid == symbol && key == own && !skipped_own {
                skipped_own = true;
                continue;
            }
            pins.push(key);
        }
    }
    let ports = sheet
        .child_sheets
        .iter()
        .flat_map(|cs| cs.pins.iter().map(|p| pt_key(&p.position)))
        .chain(sheet.bus_entries.iter().flat_map(|e| {
            let end = Point::new(e.position.x + e.size.0, e.position.y + e.size.1);
            [pt_key(&e.position), pt_key(&end)]
        }))
        .collect();
    let contacts = Contacts { sheet, pins, ports };
    let at = contacts.at(own);
    if at.others > 0 || at.through > 0 || at.ends.len() > 1 {
        return None;
    }
    let Some(&first) = at.ends.first() else {
        return Some(PinDetach {
            wires: Vec::new(),
            labels: at.labels,
            no_connects: at.no_connects,
        });
    };
    // A label on the tip also names the wire's net: it is not the pin's alone.
    if !at.labels.is_empty() {
        return None;
    }
    let mut detach = wire_run(&contacts, first, own)?;
    detach.no_connects.extend(at.no_connects);
    Some(detach)
}

/// The run of wires from `from` along `first`, through plain corners (one
/// other wire end and nothing else), to the first point where anything else
/// connects, or to a loose end, whose labels and no-connects mark only this
/// run and come off with it. `None` when a wire of the run is tapped on its
/// inside.
fn wire_run(contacts: &Contacts<'_>, first: Uuid, from: Key) -> Option<PinDetach> {
    let mut run = PinDetach::default();
    let mut seen: HashSet<Uuid> = HashSet::new();
    let (mut wire, mut start) = (first, from);
    loop {
        let w = contacts.sheet.wires.iter().find(|w| w.uuid == wire)?;
        let (a, b) = (pt_key(&w.start), pt_key(&w.end));
        if contacts.tapped_inside(wire, a, b) {
            return None;
        }
        seen.insert(wire);
        run.wires.push(wire);
        let far = if a == start { b } else { a };
        let at = contacts.at(far);
        let next: Vec<Uuid> = at.ends.iter().copied().filter(|e| *e != wire).collect();
        let bare = at.through == 0 && at.others == 0;
        if bare && next.is_empty() {
            run.labels = at.labels;
            run.no_connects = at.no_connects;
            return Some(run);
        }
        let corner = bare && next.len() == 1 && at.labels.is_empty() && at.no_connects.is_empty();
        if !corner || seen.contains(&next[0]) {
            return Some(run);
        }
        (wire, start) = (next[0], far);
    }
}

#[cfg(test)]
#[path = "pin_detach_tests.rs"]
mod tests;
