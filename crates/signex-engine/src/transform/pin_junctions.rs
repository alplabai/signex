//! A pin end that lands on the middle of a wire joins it through a junction
//! dot (maintainer decision 2026-11-18). The netlist still connects only at
//! wire ends, dots, labels and no-connects (#107); the edit that makes the
//! contact (placing or moving a part, drawing or moving a wire) mints the
//! dot, in its own undo step, through `reconcile_wire_junctions`. A sheet that
//! already has such a bare contact is never changed on open: it is reported,
//! and [`pin_junction_repairs`] is the one-step repair.

use std::collections::{BTreeMap, HashMap, HashSet};

use signex_net::{SheetConnectivity, point_on_segment, pt_key, uf::Key};
use signex_types::object_id::IdSource;
use signex_types::schematic::{
    Junction, Point, SchematicSheet, SelectedItem, SelectedKind, Symbol, SymbolTransform, Wire,
    instance_pins,
};

use crate::Command;

/// The pin tips of `symbol` on `sheet` (its own unit), empty when its library
/// body is missing.
pub(crate) fn symbol_pin_tips(sheet: &SchematicSheet, symbol: &Symbol) -> Vec<Point> {
    let Some(lib) = sheet.resolve_lib_symbol(symbol) else {
        return Vec::new();
    };
    let xform = SymbolTransform::from_symbol(symbol);
    instance_pins(&lib, symbol)
        .map(|lib_pin| xform.apply(lib_pin.pin.position))
        .collect()
}

/// Whether `wire` holds a pin end of `tips` other than the one at `k`, end or
/// interior.
fn holds_another(wire: &Wire, k: Key, tips: &[Point]) -> bool {
    let (a, b) = (pt_key(&wire.start), pt_key(&wire.end));
    tips.iter()
        .map(pt_key)
        .any(|t| t != k && point_on_segment(t, a, b))
}

/// The nets of a sheet, built only when a tap needs them.
struct Nets<'s> {
    sheet: &'s SchematicSheet,
    cache: Option<(SheetConnectivity, HashSet<Key>)>,
}

impl Nets<'_> {
    /// The logical nets (wires, dots, same-name labels and power ports, as
    /// the netlist has them), and the wire end, dot and label points that
    /// connect a pin.
    fn built(&mut self) -> &mut (SheetConnectivity, HashSet<Key>) {
        let sheet = self.sheet;
        self.cache.get_or_insert_with(|| {
            let anchors = (sheet.wires.iter())
                .flat_map(|w| [pt_key(&w.start), pt_key(&w.end)])
                .chain(sheet.junctions.iter().map(|j| pt_key(&j.position)))
                .chain(sheet.labels.iter().map(|l| pt_key(&l.position)))
                .collect();
            (signex_net::logical_connectivity(sheet), anchors)
        })
    }

    /// Whether a pin end of `tips` other than the one at `k` is already on
    /// the logical net of `wire`: it is a wire end, dot or label point of it.
    fn net_holds_another(&mut self, wire: &Wire, k: Key, tips: &[Point]) -> bool {
        let (nets, anchors) = self.built();
        let net = nets.root_of(&wire.start);
        tips.iter().any(|other| {
            let at = pt_key(other);
            at != k && anchors.contains(&at) && nets.root_of(other) == net
        })
    }

    /// Whether wires `a` and `b` are on one net.
    fn same_net(&mut self, a: &Wire, b: &Wire) -> bool {
        let (nets, _) = self.built();
        nets.root_of(&a.start) == nets.root_of(&b.start)
    }

    /// Whether a dot at `at` would merge two nets: a wire through it, or a
    /// wire end, dot, label or power-port pin anchored there (a dotless T),
    /// is on another net than `wire`, which passes through it. `own` is the
    /// part whose pin end is at `at`: its own pin is not another net.
    fn merges_at(
        &mut self,
        at: &Point,
        wire: &Wire,
        through: &[&Wire],
        own: Option<uuid::Uuid>,
    ) -> bool {
        if through.iter().any(|other| !self.same_net(wire, other)) {
            return true;
        }
        let sheet = self.sheet;
        let k = pt_key(at);
        let (nets, anchors) = self.built();
        let root = nets.root_of(&wire.start);
        if anchors.contains(&k) && nets.root_of(at) != root {
            return true;
        }
        // A power port names its net across the sheet: its pin here joins it.
        // A power flag names none (`signex_net::is_power_flag`): a dot on its
        // bare pin merges nothing (#2684).
        let ports = (sheet.symbols.iter())
            .filter(|s| s.is_power && !signex_net::is_power_flag(&s.lib_id) && Some(s.uuid) != own);
        for port in ports {
            for tip in symbol_pin_tips(sheet, port) {
                if pt_key(&tip) == k && nets.root_of(&tip) != root {
                    return true;
                }
            }
        }
        false
    }
}

/// The pin ends inside a wire that may join it, and those refused because
/// a dot there would merge two nets (`Nets::merges_at`), each with the part
/// whose pin end it is.
#[derive(Default)]
struct Taps {
    safe: Vec<(Point, uuid::Uuid)>,
    crossed: Vec<(Point, uuid::Uuid)>,
}

/// Whether a dot at `k` would short `symbol`, whose pin end sits there: the
/// no-short rules of [`safe_taps`] for its pin ends. A dot joins every pin
/// end at its point, so a moved part's dot is checked for the others too.
fn shorts_part(
    sheet: &SchematicSheet,
    lines: &WireLines<'_>,
    nets: &mut Nets<'_>,
    symbol: &Symbol,
    k: Key,
) -> bool {
    let through = lines.through(k);
    let Some(&wire) = through.first() else {
        return false;
    };
    let tips = symbol_pin_tips(sheet, symbol);
    through.iter().any(|w| holds_another(w, k, &tips)) || nets.net_holds_another(wire, k, &tips)
}

/// The pin ends of the symbols of `sheet` that `pick` keeps which lie strictly
/// inside a wire and may join it. A dot must never short a part: a pin end
/// may not join a wire that holds another pin end of the same part (a wire
/// running along a resistor through both its pins), nor a wire whose net
/// already has one, nor a net another pin end of the part joins here. Nor may
/// a dot merge two nets: a pin end where wires of different nets pass or
/// meet (overlapping, crossing, or a bare T whose end sits there) gets none
/// (`crossed`, maintainer decision 2026-11-19).
fn safe_taps(
    sheet: &SchematicSheet,
    lines: &WireLines<'_>,
    pick: impl Fn(&Symbol) -> bool,
) -> Taps {
    let mut nets = Nets { sheet, cache: None };
    let mut out = Taps::default();
    for symbol in sheet.symbols.iter().filter(|symbol| pick(symbol)) {
        let tips = symbol_pin_tips(sheet, symbol);
        // The nets this part's pin ends join here, by a wire of each.
        let mut joined: Vec<&Wire> = Vec::new();
        for tip in &tips {
            let k = pt_key(tip);
            let through = lines.through(k);
            let Some(&wire) = through.first() else {
                continue;
            };
            if nets.merges_at(tip, wire, &through[1..], Some(symbol.uuid)) {
                out.crossed.push((*tip, symbol.uuid));
                continue;
            }
            let shorts = through.iter().any(|w| holds_another(w, k, &tips))
                || nets.net_holds_another(wire, k, &tips)
                || joined.iter().any(|other| nets.same_net(other, wire));
            if !shorts {
                joined.push(wire);
                out.safe.push((*tip, symbol.uuid));
            }
        }
    }
    out
}

/// Where the dots of `sheet` are.
fn dot_keys(sheet: &SchematicSheet) -> HashSet<Key> {
    (sheet.junctions.iter())
        .map(|j| pt_key(&j.position))
        .collect()
}

/// Whether `k` lies on `wire` and is not one of its ends.
fn strictly_inside(k: Key, wire: &Wire) -> bool {
    let (a, b) = (pt_key(&wire.start), pt_key(&wire.end));
    k != a && k != b && point_on_segment(k, a, b)
}

/// The wires of a sheet by the row or column they run along, so "which wire
/// passes through this point" reads one line, not the sheet.
struct WireLines<'a> {
    rows: BTreeMap<i64, Vec<&'a Wire>>,
    columns: BTreeMap<i64, Vec<&'a Wire>>,
    slanted: Vec<&'a Wire>,
}

impl<'a> WireLines<'a> {
    fn of(wires: &'a [Wire]) -> Self {
        let mut lines = Self {
            rows: BTreeMap::new(),
            columns: BTreeMap::new(),
            slanted: Vec::new(),
        };
        for wire in wires {
            let (a, b) = (pt_key(&wire.start), pt_key(&wire.end));
            if a.1 == b.1 {
                lines.rows.entry(a.1).or_default().push(wire);
            } else if a.0 == b.0 {
                lines.columns.entry(a.0).or_default().push(wire);
            } else {
                lines.slanted.push(wire);
            }
        }
        lines
    }

    /// The wires that pass through `k` with neither end there.
    fn through(&self, k: Key) -> Vec<&'a Wire> {
        let row = self.rows.get(&k.1).into_iter().flatten();
        let column = self.columns.get(&k.0).into_iter().flatten();
        row.chain(column)
            .chain(self.slanted.iter())
            .filter(|wire| strictly_inside(k, wire))
            .copied()
            .collect()
    }
}

/// Where a pin tip sits strictly inside a wire with no dot there: a contact
/// the netlist does not count, left by an older Signex or another tool. A
/// touch a dot would turn into a short of its own part, or where wires of two
/// nets overlap, is not one.
#[must_use]
pub fn bare_pin_taps(sheet: &SchematicSheet) -> Vec<Point> {
    let dots = dot_keys(sheet);
    let lines = WireLines::of(&sheet.wires);
    let mut seen: HashSet<Key> = HashSet::new();
    safe_taps(sheet, &lines, |_| true)
        .safe
        .into_iter()
        .map(|(tip, _)| tip)
        .filter(|tip| {
            let k = pt_key(tip);
            !dots.contains(&k) && seen.insert(k)
        })
        .collect()
}

/// The repair of [`bare_pin_taps`]: one dot per bare contact, as commands to
/// run as one batch (one undo step). Empty when there is nothing to repair.
/// Each dot is an automatic one, drawn and saved like any junction and
/// checked again on every later edit; its id comes from `ids` (#2429).
#[must_use]
pub fn pin_junction_repairs(sheet: &SchematicSheet, ids: &mut dyn IdSource) -> Vec<Command> {
    (bare_pin_taps(sheet).into_iter())
        .map(|at| Command::PlaceJunction {
            junction: pin_dot(at, ids),
        })
        .collect()
}

/// An automatic pin dot at `position`, its id from the caller's `ids`: the
/// engine mints none (#2429).
pub(crate) fn pin_dot(position: Point, ids: &mut dyn IdSource) -> Junction {
    Junction {
        uuid: ids.next_id(),
        position,
        minted: true,
        ..Junction::default()
    }
}

/// Where a pin end touches a wire strictly inside it with no dot: the bare
/// contacts a sheet holds, read before an edit so the edit leaves them be.
#[must_use]
#[cfg(test)]
pub(crate) fn bare_tap_keys(sheet: &SchematicSheet) -> HashSet<Key> {
    bare_tap_owners(sheet).into_keys().collect()
}

/// [`bare_tap_keys`] with the parts whose pin ends touch there, so an edit
/// can tell a contact it made from one a part already had.
#[must_use]
pub(crate) fn bare_tap_owners(sheet: &SchematicSheet) -> HashMap<Key, Vec<uuid::Uuid>> {
    let dots = dot_keys(sheet);
    let lines = WireLines::of(&sheet.wires);
    let mut owners: HashMap<Key, Vec<uuid::Uuid>> = HashMap::new();
    for symbol in &sheet.symbols {
        for tip in symbol_pin_tips(sheet, symbol) {
            let k = pt_key(&tip);
            if !dots.contains(&k) && !lines.through(k).is_empty() {
                owners.entry(k).or_default().push(symbol.uuid);
            }
        }
    }
    owners
}

/// What a reconcile decides for the pin ends an edit put inside a wire.
#[derive(Default)]
pub(crate) struct PinDots {
    /// The dots to mint.
    pub(crate) dots: Vec<Junction>,
    /// Pin ends left bare because a dot there would merge two nets.
    pub(crate) crossed: Vec<CrossedTap>,
}

/// A pin end left bare because a dot there would merge two nets.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CrossedTap {
    pub(crate) at: Point,
    /// The moved part whose pin end it is; `None` for a wire edit's. The
    /// notice names a moved part's pin first (#2684).
    pub(crate) moved: Option<uuid::Uuid>,
}

/// The dots an edit needs because a pin end now lies strictly inside a wire:
/// the pins of the `items` symbols on any wire, and any pin on the `items`
/// wires. Only places with no dot yet; called with the edit applied. A pin end
/// that touched a wire bare before the edit (`before`, see [`bare_tap_owners`])
/// stays bare: the edit did not make that contact, and only Repair Pin
/// Junctions turns an old bare touch into a connection. The dots' ids come
/// from `ids`.
pub(crate) fn pin_dots_for(
    sheet: &SchematicSheet,
    items: &[SelectedItem],
    before: Option<&HashMap<Key, Vec<uuid::Uuid>>>,
    ids: &mut dyn IdSource,
) -> PinDots {
    let kinds = |kind: SelectedKind| -> HashSet<uuid::Uuid> {
        (items.iter())
            .filter(|item| item.kind == kind)
            .map(|item| item.uuid)
            .collect()
    };
    let (symbols, wires) = (kinds(SelectedKind::Symbol), kinds(SelectedKind::Wire));
    if symbols.is_empty() && wires.is_empty() {
        return PinDots::default();
    }
    let lines = WireLines::of(&sheet.wires);
    let mut candidates = safe_taps(sheet, &lines, |symbol| symbols.contains(&symbol.uuid));
    // A moved part's pin end is a contact the edit made, even where another
    // part's pin already touched bare: its dot is minted, or its refused dot
    // is told (#2684). Not where that same part's pin already touched bare
    // (a turn about it): the edit did not make that contact.
    let moved_safe = moved_dots(sheet, &lines, std::mem::take(&mut candidates.safe), before);
    let moved_crossed: Vec<CrossedTap> = (std::mem::take(&mut candidates.crossed).into_iter())
        .map(|(at, part)| CrossedTap {
            at,
            moved: Some(part),
        })
        .collect();
    if !wires.is_empty() {
        let touched: Vec<&Wire> = (sheet.wires.iter())
            .filter(|wire| wires.contains(&wire.uuid))
            .collect();
        let on_touched = |tip: &Point| {
            touched
                .iter()
                .any(|wire| strictly_inside(pt_key(tip), wire))
        };
        let all = safe_taps(sheet, &lines, |_| true);
        candidates
            .safe
            .extend((all.safe.into_iter()).filter(|(tip, _)| on_touched(tip)));
        candidates
            .crossed
            .extend((all.crossed.into_iter()).filter(|(tip, _)| on_touched(tip)));
    }
    let made_here = |tip: &Point| before.is_none_or(|old| !old.contains_key(&pt_key(tip)));
    let mut taken = dot_keys(sheet);
    let wire_safe = (candidates.safe.into_iter())
        .map(|(tip, _)| tip)
        .filter(made_here);
    let dots = (moved_safe.into_iter())
        .chain(wire_safe)
        .filter(|tip| taken.insert(pt_key(tip)))
        .map(|tip| pin_dot(tip, ids))
        .collect();
    let mut seen: HashSet<Key> = HashSet::new();
    let wire_crossed = (candidates.crossed.into_iter())
        .filter(|(tip, _)| made_here(tip))
        .map(|(at, _)| CrossedTap { at, moved: None });
    let crossed = (moved_crossed.into_iter())
        .chain(wire_crossed)
        .filter(|tap| !taken.contains(&pt_key(&tap.at)) && seen.insert(pt_key(&tap.at)))
        .collect();
    PinDots { dots, crossed }
}

/// The moved parts' pin ends of `safe` that get a dot. Not one where that
/// part's own pin already touched bare before the edit (`before`): rotating
/// a part about such a pin leaves it bare. Nor one whose dot would short
/// another part with a pin end at the same point (`shorts_part`): the dot
/// joins that pin too, so it stays bare, as an own-part short does.
fn moved_dots(
    sheet: &SchematicSheet,
    lines: &WireLines<'_>,
    safe: Vec<(Point, uuid::Uuid)>,
    before: Option<&HashMap<Key, Vec<uuid::Uuid>>>,
) -> Vec<Point> {
    let owned_before = |k: Key, part: uuid::Uuid| {
        before.is_some_and(|old| old.get(&k).is_some_and(|ids| ids.contains(&part)))
    };
    let mut nets = Nets { sheet, cache: None };
    let mut owners: Option<HashMap<Key, Vec<uuid::Uuid>>> = None;
    let mut out = Vec::new();
    for (tip, part) in safe {
        let k = pt_key(&tip);
        if owned_before(k, part) {
            continue;
        }
        let owners = owners.get_or_insert_with(|| pin_owners(sheet));
        let others = (owners.get(&k).into_iter().flatten()).filter(|id| **id != part);
        let shorts = others
            .filter_map(|id| sheet.symbols.iter().find(|s| s.uuid == *id))
            .any(|other| shorts_part(sheet, lines, &mut nets, other, k));
        if !shorts {
            out.push(tip);
        }
    }
    out
}

/// The notice for the pin ends of `crossed` that `sheet` still leaves bare
/// where a dot would merge two nets: each pin with the two nets, as the
/// netlist names them. `None` when none is left.
pub(crate) fn crossed_taps_notice(
    sheet: &SchematicSheet,
    crossed: &[CrossedTap],
) -> Option<crate::EngineNotice> {
    if crossed.is_empty() {
        return None;
    }
    let dots = dot_keys(sheet);
    let lines = WireLines::of(&sheet.wires);
    let mut nets = Nets { sheet, cache: None };
    // The moved parts at each place, named before the parts already there.
    let movers = |k: Key| -> Vec<uuid::Uuid> {
        (crossed.iter())
            .filter(|tap| pt_key(&tap.at) == k)
            .filter_map(|tap| tap.moved)
            .collect()
    };
    // Per bare place: the wire through it, and a wire of the other net there
    // (through it, or ending on it in a bare T), when one is.
    let mut pairs: Vec<(Key, uuid::Uuid, Option<uuid::Uuid>)> = Vec::new();
    let mut seen: HashSet<Key> = HashSet::new();
    for tap in crossed {
        let tip = &tap.at;
        let k = pt_key(tip);
        if !seen.insert(k) || dots.contains(&k) {
            continue;
        }
        let through = lines.through(k);
        let Some(&first) = through.first() else {
            continue;
        };
        if !nets.merges_at(tip, first, &through[1..], None) {
            continue;
        }
        let crossing = through[1..].iter().find(|w| !nets.same_net(first, w));
        let other = crossing.map(|w| w.uuid).or_else(|| {
            (sheet.wires.iter())
                .find(|w| pt_key(&w.start) == k || pt_key(&w.end) == k)
                .map(|w| w.uuid)
        });
        pairs.push((k, first.uuid, other));
    }
    if pairs.is_empty() {
        return None;
    }
    let netlist = signex_net::build_netlist(sheet);
    let net_of = |wire: uuid::Uuid| {
        (netlist.nets.iter())
            .find(|net| net.wires.contains(&wire))
            .map(|net| net.name.clone())
    };
    // A label alone names the other net when no wire of it is there.
    let label_at = |k: Key| {
        (sheet.labels.iter())
            .find(|label| pt_key(&label.position) == k)
            .map(|label| label.text.clone())
    };
    let mut pins: Vec<crate::RefusedPinDot> = Vec::new();
    for (k, a, b) in &pairs {
        let through = net_of(*a);
        let other = match b {
            Some(wire) => net_of(*wire),
            None => label_at(*k),
        };
        for pin in pin_labels_at(sheet, *k, &movers(*k)) {
            pins.push(crate::RefusedPinDot {
                pin,
                through: through.clone(),
                other: other.clone(),
            });
        }
    }
    (!pins.is_empty()).then_some(crate::EngineNotice::PinDotRefused { pins })
}

/// The notice for the pins of `pins` (left as a plain move by keep wires,
/// each with whether its plain dot was left out) that `after` leaves alone
/// on their net where the plain move `plain` dots them into a wire or puts
/// them on a net with something else (narrowed (b), #2680, #3198): each with
/// that net and the net it was on in `before`, as the netlist names them.
/// A left-out dot is told even into a bare run of wire, or for a power
/// port's pin. `None` when there are none.
pub(crate) fn left_bare_notice(
    before: &SchematicSheet,
    plain: &SchematicSheet,
    after: &SchematicSheet,
    pins: &[(&crate::PinTip, bool)],
) -> Option<crate::EngineNotice> {
    if pins.is_empty() {
        return None;
    }
    let holds = |net: &signex_net::NetSignature, ident: &crate::PinIdent| match ident {
        crate::PinIdent::Terminal(s, p) => net.terminals.contains(&(*s, p.clone())),
        crate::PinIdent::SheetPin(u) => net.sheet_pins.contains(u),
    };
    let others = |net: &signex_net::NetSignature| {
        net.terminals.len() + net.sheet_pins.len() + net.labels.len() - 1
    };
    let (now, then) = (
        signex_net::net_signatures(after),
        signex_net::net_signatures(plain),
    );
    let net_in = |nets: &[signex_net::NetSignature], ident: &crate::PinIdent| {
        nets.iter().find(|net| holds(net, ident)).cloned()
    };
    let left: Vec<&crate::PinTip> = (pins.iter().copied())
        .filter(|(tip, _)| net_in(&now[..], tip.ident()).is_none_or(|net| others(&net) == 0))
        .filter(|(tip, dot_left_out)| {
            *dot_left_out || net_in(&then[..], tip.ident()).is_some_and(|net| others(&net) > 0)
        })
        .map(|(tip, _)| tip)
        .collect();
    if left.is_empty() {
        return None;
    }
    let (plain_netlist, was) = (
        signex_net::build_netlist(plain),
        signex_net::build_netlist(before),
    );
    let bare = (left.into_iter())
        .map(|tip| crate::BarePin {
            pin: tip.label().to_string(),
            other_net: net_now(&plain_netlist, tip).or_else(|| {
                net_in(&then[..], tip.ident())
                    .map(|net| net.name)
                    .filter(|name| !name.is_empty())
            }),
            was_on: net_before(before, &was, tip),
        })
        .collect();
    Some(crate::EngineNotice::PinsLeftBare { pins: bare })
}

/// The name of the net of `netlist` that the terminal of `tip` is on; `None`
/// for a sheet pin.
fn net_now(netlist: &signex_types::net::Netlist, tip: &crate::PinTip) -> Option<String> {
    let crate::PinIdent::Terminal(symbol, pin) = tip.ident() else {
        return None;
    };
    (netlist.nets.iter())
        .find(|net| (net.terminals.iter()).any(|t| t.symbol == *symbol && t.pin == *pin))
        .map(|net| net.name.clone())
}

/// The name of the net of `netlist` that `wire` is on.
fn net_of_wire(netlist: &signex_types::net::Netlist, wire: uuid::Uuid) -> Option<String> {
    (netlist.nets.iter())
        .find(|net| net.wires.contains(&wire))
        .map(|net| net.name.clone())
}

/// The name of the net `tip` was on in `before`: its terminal's, or for a
/// sheet pin the net of a wire at its old place.
fn net_before(
    before: &SchematicSheet,
    netlist: &signex_types::net::Netlist,
    tip: &crate::PinTip,
) -> Option<String> {
    if matches!(tip.ident(), crate::PinIdent::Terminal(..)) {
        return net_now(netlist, tip);
    }
    let k = tip.old_key();
    (before.wires.iter())
        .find(|w| point_on_segment(k, pt_key(&w.start), pt_key(&w.end)))
        .and_then(|w| net_of_wire(netlist, w.uuid))
}

/// "R1 pin 2" for every pin end of `sheet` at `k` that a refused dot left
/// unjoined. A power port's pin there is the other net, not a pin the edit
/// placed, so it is named only when no other part's pin is at `k` (a power
/// port moved onto the point itself). The pins of `moved` parts come first,
/// so the notice leads with the part the user moved.
fn pin_labels_at(sheet: &SchematicSheet, k: Key, moved: &[uuid::Uuid]) -> Vec<String> {
    let mut parts = Vec::new();
    let mut ports = Vec::new();
    let (first, rest): (Vec<&Symbol>, Vec<&Symbol>) =
        (sheet.symbols.iter()).partition(|symbol| moved.contains(&symbol.uuid));
    for symbol in first.into_iter().chain(rest) {
        let out = if symbol.is_power {
            &mut ports
        } else {
            &mut parts
        };
        let Some(lib) = sheet.resolve_lib_symbol(symbol) else {
            continue;
        };
        let xform = SymbolTransform::from_symbol(symbol);
        for lib_pin in instance_pins(&lib, symbol) {
            if pt_key(&xform.apply(lib_pin.pin.position)) != k {
                continue;
            }
            let pin = if lib_pin.pin.number.is_empty() {
                &lib_pin.pin.name
            } else {
                &lib_pin.pin.number
            };
            out.push(format!("{} pin {pin}", symbol.reference));
        }
    }
    if parts.is_empty() { ports } else { parts }
}

/// Where a wire end lies strictly inside another wire of `sheet` with no dot:
/// a dotless T, no connection (#107).
pub(crate) fn bare_t_keys(sheet: &SchematicSheet) -> HashSet<Key> {
    let dots = dot_keys(sheet);
    let lines = WireLines::of(&sheet.wires);
    (sheet.wires.iter())
        .flat_map(|wire| [pt_key(&wire.start), pt_key(&wire.end)])
        .filter(|k| !dots.contains(k) && !lines.through(*k).is_empty())
        .collect()
}

/// The pin dots of [`pin_dots_for`] when they were decided on another sheet:
/// a dot at each place of `frozen` where a wire still passes strictly through
/// and no dot stands yet. Geometry only; the no-short verdict is the one the
/// list was made with. The dots' ids come from `ids`.
pub(crate) fn frozen_pin_dots(
    sheet: &SchematicSheet,
    frozen: &[Point],
    ids: &mut dyn IdSource,
) -> Vec<Junction> {
    if frozen.is_empty() {
        return Vec::new();
    }
    let lines = WireLines::of(&sheet.wires);
    let mut taken = dot_keys(sheet);
    (frozen.iter())
        .filter(|at| !lines.through(pt_key(at)).is_empty())
        .filter(|at| taken.insert(pt_key(at)))
        .map(|at| pin_dot(*at, ids))
        .collect()
}

/// The pin dots `after` gained over `before`: new dots at a pin end that lies
/// strictly inside a wire. What a plain move decided, for its guarded pass to
/// keep (see [`frozen_pin_dots`]).
#[must_use]
pub(crate) fn new_pin_dots(before: &SchematicSheet, after: &SchematicSheet) -> Vec<Point> {
    let old: HashSet<uuid::Uuid> = before.junctions.iter().map(|j| j.uuid).collect();
    let fresh: Vec<Point> = (after.junctions.iter())
        .filter(|j| j.minted && !old.contains(&j.uuid))
        .map(|j| j.position)
        .collect();
    if fresh.is_empty() {
        return fresh;
    }
    let tips: HashSet<Key> = (after.symbols.iter())
        .flat_map(|symbol| symbol_pin_tips(after, symbol))
        .map(|tip| pt_key(&tip))
        .collect();
    let lines = WireLines::of(&after.wires);
    (fresh.into_iter())
        .filter(|at| tips.contains(&pt_key(at)) && !lines.through(pt_key(at)).is_empty())
        .collect()
}

/// The pin tips of the parts of `sheet` named in `ids`.
pub(crate) fn tip_keys_of(sheet: &SchematicSheet, ids: &HashSet<uuid::Uuid>) -> HashSet<Key> {
    (sheet.symbols.iter())
        .filter(|symbol| ids.contains(&symbol.uuid))
        .flat_map(|symbol| symbol_pin_tips(sheet, symbol))
        .map(|tip| pt_key(&tip))
        .collect()
}

/// Every pin tip of `sheet` with the parts whose pin ends sit there, for
/// judging an automatic pin dot again: it stays while a pin end and a wire
/// still meet there (it goes when the pin or the wire leaves). The no-short
/// rule is the minting's ([`pin_dots_for`]), never a reason to drop a dot.
#[must_use]
pub(crate) fn pin_owners(sheet: &SchematicSheet) -> HashMap<Key, Vec<uuid::Uuid>> {
    let mut owners: HashMap<Key, Vec<uuid::Uuid>> = HashMap::new();
    for symbol in &sheet.symbols {
        for tip in symbol_pin_tips(sheet, symbol) {
            owners.entry(pt_key(&tip)).or_default().push(symbol.uuid);
        }
    }
    owners
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rubber_band_tests::{add_resistor, add_wire, lib_pin, lib_symbol, place};
    use crate::test_support::test_sheet;
    use signex_types::object_id::SequentialIds;

    fn sheet_with_tap() -> SchematicSheet {
        let mut sheet = test_sheet();
        sheet
            .lib_symbols
            .insert("TP".to_string(), lib_symbol("TP", vec![lib_pin("1", 0.0)]));
        place(&mut sheet, "TP1", "TP", Point::new(20.0, 10.0));
        place(&mut sheet, "TP2", "TP", Point::new(0.0, 10.0));
        add_wire(&mut sheet, (0.0, 10.0), (40.0, 10.0));
        sheet
    }

    #[test]
    fn a_pin_mid_wire_is_a_bare_tap_and_one_on_the_end_is_not() {
        let sheet = sheet_with_tap();
        assert_eq!(bare_pin_taps(&sheet), vec![Point::new(20.0, 10.0)]);
        let tap = pt_key(&Point::new(20.0, 10.0));
        assert!(pin_owners(&sheet).contains_key(&tap));
    }

    #[test]
    fn a_dot_on_the_tap_ends_the_report_and_the_repair_adds_one_dot() {
        let mut sheet = sheet_with_tap();
        let mut ids = SequentialIds::default();
        let repairs = pin_junction_repairs(&sheet, &mut ids);
        assert_eq!(repairs.len(), 1);
        let Command::PlaceJunction { junction } = &repairs[0] else {
            panic!("a repair places a junction");
        };
        assert!(junction.minted);
        assert_eq!(junction.uuid, uuid::Uuid::from_u128(1), "the caller's id");
        sheet.junctions.push(junction.clone());
        assert!(bare_pin_taps(&sheet).is_empty());
        assert!(pin_junction_repairs(&sheet, &mut ids).is_empty());
    }

    /// A wire along a part through both its pin ends: a dot on each would short
    /// the part, so neither gets one, none is reported and none repaired.
    #[test]
    fn a_wire_through_both_pins_of_a_part_gets_no_dot() {
        let mut sheet = test_sheet();
        let r1 = add_resistor(&mut sheet, "R1", Point::new(20.0, 10.0)); // pins 15, 25
        let wire = add_wire(&mut sheet, (0.0, 10.0), (40.0, 10.0));
        assert!(bare_pin_taps(&sheet).is_empty());
        let items = [
            SelectedItem::new(wire, SelectedKind::Wire),
            SelectedItem::new(r1, SelectedKind::Symbol),
        ];
        assert!(
            pin_dots_for(&sheet, &items, None, &mut SequentialIds::default())
                .dots
                .is_empty()
        );
    }
}
