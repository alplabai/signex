//! Rubber-band wires: keep connections when a move carries pins away.
//!
//! A plain move translates the selected items and nothing else, so a wire
//! ending on a moved symbol's pin is left behind and the connection silently
//! breaks (#963). With `keep_wires` the engine runs this pass inside the same
//! command, so the move and the wire edits are one history step and one
//! patch.
//!
//! # The rule: never change connectivity or net names
//!
//! "Never" is measured against what the user asked for: the plain move's
//! nets, with every moved pin that was on a net kept on the net its old tip
//! sits on there. A co-selected label, dot or wire that leaves its wire is the
//! user's own edit and is not held against the pass. A tip the guard (see
//! [`guard`]) has to leave as a plain move is exactly that - the plain-move
//! result for that pin, with a warning - so when every offender ends plain the
//! commit is the plain move, and "never changes connectivity" means: never
//! beyond what a plain move would do. Buses and bus entries are not part of
//! net connectivity and are not obstacles (see the bus test).
//!
//! Every moved pin whose old tip was connected to something is reconnected
//! at its new tip, and nothing else changes connectivity. Per old tip `K`
//! (matched in the netlist's own 1 um key space, so "same point" cannot
//! disagree with the netlist):
//!
//! * **Anchored** - something that does not move also holds `K`: another
//!   symbol's pin tip, a net label, a sheet pin, a junction that a stationary
//!   wire passes through, a wire that already moved away from the pair. The
//!   wires and labels stay exactly where they are and a new orthogonal path
//!   `K -> corner -> new tip` is added, so the old net keeps every member and
//!   every name and the pin joins it at its new position.
//! * **Junction** - a pin with two or more wire ends on `K` (#2540): the
//!   wires and dots stay as for an anchored tip, so a stub from `K` grows or
//!   shrinks to the pin. Only when no stub fits do the wires follow, as for
//!   a free tip.
//! * **Free** - only the moved pin and unselected wire ends (one, for a
//!   pin) plus movable junction dots sit on `K`. Each attached wire end
//!   follows the pin:
//!   - a wire between two moved pins that move alike translates whole;
//!   - an orthogonal wire stays orthogonal: if its far joint is a plain
//!     elbow (exactly two wire ends, nothing else) the elbow slides along
//!     its other leg, so repeated moves never pile up segments; otherwise a
//!     corner is inserted. The preferred corner keeps the wire's direction
//!     at the fixed end (horizontal wire: `(new.x, fixed.y)`, vertical wire:
//!     `(fixed.x, new.y)`), the alternative is the other L;
//!   - a result of zero length is dropped when something else still holds
//!     the point, and otherwise left alone (the pin lands on that end).
//!     Dots on `K` move with the tip.
//!
//! # Collisions
//!
//! A new or stretched span may not touch any foreign wire (end or interior),
//! pin tip, label, junction or no-connect, except at the points it is meant
//! to join (the fixed end, the old tip, the new tip). The candidates are
//! tried in order - slide, preferred corner, other corner, then (free tips)
//! the anchored path with both corners. If every candidate collides the pin is
//! moved without rubber-banding, and a warning names it. A wire with a label
//! or another wire's end on its interior is never shortened or translated;
//! that makes the tip anchored instead. A pin's new path that meets the old
//! tip of a pin not rerouted yet is laid after every other tip, so the
//! part's own wires that follow that pin are out of its way (#2540).
//!
//! # Drag wiring mode
//!
//! `Policy::wiring` (the move command's `wiring` operand, #1669) overrides
//! the corner choice above. `Auto` is the rule as described. Every other
//! mode skips the slide and bends by its drawing rule (`CornerRule::legs`)
//! from the fixed end (free tip) or the old tip (anchored), its flip as the
//! fallback: `HorizontalFirst` and `VerticalFirst` leave in that direction
//! first, the other L as fallback; `Angle45Start` and `Angle45End` put a 45°
//! leg first or last, the other one as fallback (#2516); `Straight` inserts
//! no corner: one leg at any slope. Collisions and the guard apply as above.
//! Rationale: `docs/DECISIONS.md`, 2026-11-18 and 2026-11-25.
//!
//! Which items drag wires: pins of moved symbols (power ports included,
//! unit-filtered), pins of moved child sheets and individually moved sheet
//! pins. Labels, junctions, no-connects and text never drag wires on their
//! own. A selected wire carries what joins it (its ends, and the dots and
//! sheet pins on its span) by the same rules, see [`wire_contacts`].

#[cfg(test)]
mod counters;
mod env;
mod guard;
mod guard_local;
mod intent;
mod wire_contacts;

pub use intent::{pin_dots_to_keep, plain_pin_dots_left_out};
pub use wire_contacts::{
    WireContact, bailing_points, carried_points, carry_points, follow_wire_grip, held_at,
    moved_wire_contacts, wire_axis, wire_contact_points,
};

pub use guard::{BeforeNets, Guard, Policy, before_nets};
#[cfg(test)]
pub(crate) use guard::{reasons, self_check, tally};

use std::collections::{BTreeMap, HashSet};

use env::Env;

#[cfg(test)]
pub(crate) use env::{scan_all_on, wires_overlap};

use signex_net::{pt_key, uf::Key};
use signex_types::object_id::IdSource;
use signex_types::schematic::{
    Point, SchematicSheet, SelectedItem, SelectedKind, SymbolTransform, instance_pins,
};
use uuid::Uuid;

/// A pin that is about to move, remembered by where its tip is now.
#[derive(Debug, Clone)]
pub struct PinTip {
    owner: Uuid,
    source: TipSource,
    old: Point,
    label: String,
    ident: PinIdent,
    power: bool,
    /// The net name a power port gives its net (its value), else empty.
    power_name: String,
}

/// How the netlist names a pin: a component terminal or a child-sheet pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinIdent {
    Terminal(Uuid, String),
    SheetPin(Uuid),
}

impl PinTip {
    /// The netlist identity of this pin.
    #[must_use]
    pub fn ident(&self) -> &PinIdent {
        &self.ident
    }

    /// "R1 pin 2" - how the pin is named to the user.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// True for a child-sheet pin, which is anchored to a wire it sits on.
    #[must_use]
    pub fn is_sheet_pin(&self) -> bool {
        matches!(self.ident, PinIdent::SheetPin(_))
    }

    /// True for a power port's pin, which can be what names its net.
    #[must_use]
    pub fn is_power(&self) -> bool {
        self.power
    }

    /// The name a power port gives its net; empty for any other pin.
    #[must_use]
    pub fn power_name(&self) -> &str {
        &self.power_name
    }

    /// Key of the tip's position before the move.
    #[must_use]
    pub fn old_key(&self) -> Key {
        pt_key(&self.old)
    }

    /// Where the tip is in `document` (after the move); `None` when its
    /// part or pin is gone.
    #[must_use]
    pub fn now(&self, document: &SchematicSheet) -> Option<Point> {
        match self.source {
            TipSource::SymbolPin(local) => (document.symbols.iter())
                .find(|s| s.uuid == self.owner)
                .map(|s| SymbolTransform::from_symbol(s).apply(local)),
            TipSource::SheetPin => (document.child_sheets.iter())
                .flat_map(|c| c.pins.iter())
                .find(|p| p.uuid == self.owner)
                .map(|p| p.position),
        }
    }
}

/// A point a selected wire carries: one contact of a guarded move, beside the
/// moved pins. Read with the move applied, so `new` is where the wire put it.
#[derive(Debug, Clone, Copy)]
pub struct WirePoint {
    wire: Uuid,
    old: Point,
    new: Point,
}

impl WirePoint {
    /// The dragged wire.
    #[must_use]
    pub fn wire(&self) -> Uuid {
        self.wire
    }

    /// Where the point was before the move.
    #[must_use]
    pub fn old(&self) -> Point {
        self.old
    }

    /// Where the wire put it.
    #[must_use]
    pub fn new_point(&self) -> Point {
        self.new
    }

    /// Key of the point before the move: its key in the guard's policy.
    #[must_use]
    pub fn old_key(&self) -> Key {
        pt_key(&self.old)
    }

    /// Key of the point where the wire put it.
    #[must_use]
    pub fn new_key(&self) -> Key {
        pt_key(&self.new)
    }

    fn as_move(&self) -> Move {
        Move {
            old: self.old,
            new: self.new,
            sheet_pin: false,
            wire: Some(WireJoin::Carried(self.wire)),
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum TipSource {
    /// A library pin at this local position of the owning symbol.
    SymbolPin(Point),
    /// A child sheet's pin (owner is the pin's uuid).
    SheetPin,
}

/// What the pass changed: wires and dots for the patch.
#[derive(Debug, Default)]
pub struct Follow {
    pub touched: Vec<SelectedItem>,
    /// Old-tip keys whose handling edited something; the only tips the pass
    /// can be blamed for when a net difference names no moved pin.
    pub edited_tips: Vec<Key>,
    /// The selected wires the carry pass could not carry whole: they moved
    /// plainly at every point (`wire_contacts`).
    pub bailed: Vec<Uuid>,
}

/// Pin tips carried by `items`, read before they move.
pub fn moved_pin_tips(document: &SchematicSheet, items: &[SelectedItem]) -> Vec<PinTip> {
    let mut tips = Vec::new();
    for item in items {
        match item.kind {
            SelectedKind::Symbol => {
                let Some(symbol) = document.symbols.iter().find(|s| s.uuid == item.uuid) else {
                    continue;
                };
                let Some(lib) = document.resolve_lib_symbol(symbol) else {
                    continue;
                };
                let xform = SymbolTransform::from_symbol(symbol);
                for lib_pin in instance_pins(&lib, symbol) {
                    let name = if lib_pin.pin.number.is_empty() {
                        &lib_pin.pin.name
                    } else {
                        &lib_pin.pin.number
                    };
                    tips.push(PinTip {
                        owner: symbol.uuid,
                        source: TipSource::SymbolPin(lib_pin.pin.position),
                        old: xform.apply(lib_pin.pin.position),
                        label: format!("{} pin {name}", symbol.reference),
                        // A pin listing several pads is known by its first
                        // pad, as the net signatures hold it (#4424).
                        ident: PinIdent::Terminal(
                            symbol.uuid,
                            lib_pin.pin.terminal_id().to_string(),
                        ),
                        power: symbol.is_power,
                        power_name: if symbol.is_power {
                            symbol.value.clone()
                        } else {
                            String::new()
                        },
                    });
                }
            }
            SelectedKind::ChildSheet => {
                if let Some(child) = document.child_sheets.iter().find(|c| c.uuid == item.uuid) {
                    for pin in &child.pins {
                        tips.push(sheet_pin_tip(&child.name, pin));
                    }
                }
            }
            SelectedKind::SheetPin => {
                for child in &document.child_sheets {
                    if let Some(pin) = child.pins.iter().find(|p| p.uuid == item.uuid) {
                        tips.push(sheet_pin_tip(&child.name, pin));
                    }
                }
            }
            _ => {}
        }
    }
    tips
}

fn sheet_pin_tip(sheet_name: &str, pin: &signex_types::schematic::SheetPin) -> PinTip {
    PinTip {
        owner: pin.uuid,
        source: TipSource::SheetPin,
        old: pin.position,
        label: format!("{sheet_name} pin {}", pin.name),
        ident: PinIdent::SheetPin(pin.uuid),
        power: false,
        power_name: String::new(),
    }
}

/// One pin that really moved.
pub(super) struct Move {
    pub(super) old: Point,
    pub(super) new: Point,
    /// A child-sheet pin: it also connects through a wire's interior.
    pub(super) sheet_pin: bool,
    /// A point a selected wire carries, rather than a pin.
    pub(super) wire: Option<WireJoin>,
}

/// How a point a selected wire carries treats what holds its old place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WireJoin {
    /// The wire was dragged whole: a pin, label or wire it joined there keeps
    /// the connection through a new path.
    Carried(Uuid),
    /// One end was dragged by its grip: it leaves the pin or wire it sat on;
    /// only the wire ends attached there follow it.
    Grip(Uuid),
}

impl WireJoin {
    /// The dragged wire; a new path copies its stroke and colour.
    pub(super) fn wire(self) -> Uuid {
        match self {
            Self::Carried(wire) | Self::Grip(wire) => wire,
        }
    }
}

fn resolve_moves(document: &SchematicSheet, tips: &[PinTip]) -> (Vec<Move>, HashSet<Uuid>) {
    let mut moves = Vec::new();
    let mut owners = HashSet::new();
    for tip in tips {
        let Some(new) = tip.now(document) else {
            continue;
        };
        if pt_key(&new) == pt_key(&tip.old) {
            continue;
        }
        owners.insert(tip.owner);
        moves.push(Move {
            old: tip.old,
            new,
            sheet_pin: matches!(tip.source, TipSource::SheetPin),
            wire: None,
        });
    }
    (moves, owners)
}

/// Drag the wires attached to `tips` along with a move that has already
/// been applied to `document`. See the module docs for the rules. New wires
/// take their ids from `ids`.
pub fn follow_moved_pins(
    document: &mut SchematicSheet,
    tips: &[PinTip],
    items: &[SelectedItem],
    policy: &Policy,
    ids: &mut dyn IdSource,
) -> Follow {
    let (moves, moving) = resolve_moves(document, tips);
    if moves.is_empty() {
        return Follow::default();
    }
    let selected: HashSet<Uuid> = items.iter().map(|item| item.uuid).collect();
    let old_tips = moves.iter().map(|mv| pt_key(&mv.old)).collect();
    let mut env = Env::new(document, selected, moving, old_tips, policy.clone(), ids);
    let mut out = Follow::default();

    let mut by_tip: BTreeMap<Key, Vec<&Move>> = BTreeMap::new();
    for mv in &moves {
        by_tip.entry(pt_key(&mv.old)).or_default().push(mv);
    }

    env.reroute_all(&by_tip, &mut out);
    env.write_back(document);
    out
}
