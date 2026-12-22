//! The intent check of one headless wire run (#2199): what a wire from
//! `start` to `end` pulled into its net besides the two points it was drawn
//! between. Rules and refusals: `docs/CLI.md`, "Wire intent".
//!
//! Pure and built on the netlist derivation ([`merged_connectivity`],
//! [`collect_terminals_at`], [`collect_net_labels`], [`power_name_carriers`]):
//! there is no second connectivity model. The caller applies the run to a
//! copy of the sheet and passes both versions.

use std::collections::{BTreeMap, HashMap, HashSet};

use signex_types::schematic::{
    InstancePath, LabelType, Point, SchematicSheet, join_key_or_self, net_label_name, pin_tips,
};
use uuid::Uuid;

use super::{
    SegmentIndex, best_net_name, build_netlist, collect_net_labels, collect_terminals_at,
    merged_connectivity, point_on_segment, power_name_carriers, power_port_pins_of, pt_key,
};
use crate::PointMap;
use crate::join_rule::{NetNames, needs_allow_merge};
use crate::uf::Key;

/// One end of the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunEnd {
    Start,
    End,
}

/// What kind of item a run pulled in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ExtraKind {
    Pin,
    Label,
    Junction,
    Wire,
    /// A child-sheet pin; the identity is `<pin> of <sheet name>`.
    SheetPin,
    /// A no-connect marker; only a placement reports one.
    NoConnect,
    /// A bus segment under a bus entry; only a placement reports one.
    Bus,
}

/// An item that was on another net before and is on the run's net now.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraItem {
    pub kind: ExtraKind,
    /// `designator.pin`, the label text, or the wire's uuid.
    pub identity: String,
    pub position: Point,
}

/// The net the run ended up on, when a pin lands on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentNet {
    pub name: String,
    /// `designator.pin`, sorted as the netlist sorts them.
    pub pins: Vec<String>,
}

/// A power port on the tip of a pin an end named, joined by the run (#4088).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct JoinedPort {
    /// The port's designator.
    pub port: String,
    /// The port's value: the net it names.
    pub net: String,
    /// The named pin, `designator.pin`.
    pub at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WireIntent {
    /// Items pulled in that the two ends did not name.
    pub extra: Vec<ExtraItem>,
    /// Power ports on a named pin's tip, on no wanted net before, that the run
    /// joins: one value at the tip, so the join names the net and shorts nothing.
    pub joined_ports: Vec<JoinedPort>,
    /// Power ports of different values sharing a named pin's tip, per tip: the
    /// join would short them. They are in `extra` as well.
    pub port_shorts: Vec<Vec<JoinedPort>>,
    /// Every name of the net at each end before the run (empty: unnamed).
    pub end_names: [Vec<String>; 2],
    /// The ends with nothing under them before the run.
    pub open: Vec<RunEnd>,
    /// Whether the run's two ends are on one net after it.
    pub joined: bool,
    pub net: Option<IntentNet>,
    /// The names at each end before the run, split as the join rule reads them.
    end_nets: [NetNames; 2],
}

impl WireIntent {
    /// Whether the run joins two named nets that carry different names, by
    /// the rule the project check uses (hierarchical labels are aliases).
    pub fn short(&self) -> bool {
        let [a, b] = &self.end_nets;
        needs_allow_merge(&[a, b], &a.own.union(&b.own).cloned().collect())
    }

    /// Every name of the two ends, distinct, in order.
    pub fn merged_names(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for name in self.end_names.iter().flatten() {
            if !all.contains(name) {
                all.push(name.clone());
            }
        }
        all
    }

    /// The run's short as a name change (#4052), in the shape a placement
    /// reports one: the named nets at the two ends, each net's names
    /// sorted, and every name the joined net carries. `None` when the run
    /// is no [`Self::short`].
    pub fn name_change(&self) -> Option<super::placement_intent::NameChange> {
        if !self.short() {
            return None;
        }
        let mut before: Vec<Vec<String>> = Vec::new();
        for net in self.end_nets.iter().filter(|net| net.is_named()) {
            let names: Vec<String> = net.all().into_iter().collect();
            if !before.contains(&names) {
                before.push(names);
            }
        }
        Some(super::placement_intent::NameChange {
            before,
            after: self.merged_names(),
            bus: false,
        })
    }
}

/// What the caller named at one end of the run: a point, and the pin when it
/// was given as a pin reference.
#[derive(Debug, Clone, PartialEq)]
pub struct EndSpec {
    pub at: Point,
    /// The placed symbol and pin id (`Terminal::symbol`, `Terminal::pin`) a
    /// pin reference named. Only that pin is intended at the point.
    pub pin: Option<(Uuid, String)>,
    /// The sheet pin (`SheetPin::uuid`) a sheet-entry reference named: like a
    /// named part pin, it is the one thing intended at the point.
    pub sheet_pin: Option<Uuid>,
}

impl EndSpec {
    /// An end given as a coordinate.
    pub fn at(at: Point) -> Self {
        Self {
            at,
            pin: None,
            sheet_pin: None,
        }
    }

    /// Whether the end was given as a reference, not a coordinate.
    fn is_reference(&self) -> bool {
        self.pin.is_some() || self.sheet_pin.is_some()
    }
}

/// Judge the run from `start` to `end` that turned `before` into `after`.
///
/// What an end intends is what is connected there before the run by the
/// netlist's own gate (wire ends, junctions, labels, terminal pins, sheet
/// pins) and what the caller named: a pin reference names only that pin, a
/// coordinate names the pins at the point, and power ports of one value on a
/// named pin's tip join with it (`joined_ports`). A wire passing under an end is a
/// T the caller asked for only for a coordinate end with no pin tip there.
pub fn wire_intent(
    before: &SchematicSheet,
    after: &SchematicSheet,
    start: EndSpec,
    end: EndSpec,
) -> WireIntent {
    let (ends, start, end) = ([start.clone(), end.clone()], start.at, end.at);
    let root = InstancePath::root();
    let segments = |s: &SchematicSheet| -> Vec<(Point, Point)> {
        s.wires.iter().map(|w| (w.start, w.end)).collect()
    };
    let before_index = SegmentIndex::new(&segments(before));

    // Anchor every point before reading any root: an anchor can re-root a class.
    let mut b = merged_connectivity(before);
    // A child-sheet pin joins the wire it sits on, end or interior, with no
    // junction: the project netlist anchors it as `SheetPinContacts` says.
    let sheet_pins: Vec<(Point, String)> = before
        .child_sheets
        .iter()
        .flat_map(|cs| {
            cs.pins
                .iter()
                .map(move |sp| (sp.position, format!("{} of {}", sp.name, cs.name)))
        })
        .collect();
    let named_sheet_pins: HashSet<Uuid> = ends.iter().filter_map(|e| e.sheet_pin).collect();
    let sheet_pin_ids: Vec<Uuid> = before
        .child_sheets
        .iter()
        .flat_map(|cs| cs.pins.iter().map(|sp| sp.uuid))
        .collect();
    let tip_keys = pin_tip_keys(before);
    let tapped_ends = ends
        .iter()
        .filter(|e| !e.is_reference() && !tip_keys.contains(&pt_key(&e.at)))
        .map(|e| &e.at);
    for p in tapped_ends.chain(sheet_pins.iter().map(|(p, _)| p)) {
        b.root_of_anchored_in(p, &before_index);
    }
    let wanted: HashSet<Key> = ends.iter().map(|e| b.root_of(&e.at)).collect();
    let mut end_names = [
        names_at_point(before, &mut b.parent, &start),
        names_at_point(before, &mut b.parent, &end),
    ];
    let mut end_nets = [start, end].map(|p| {
        let root = crate::uf::find(&mut b.parent, pt_key(&p));
        net_names_of_root(before, &mut b.parent, root)
    });
    let before_terminal_root: HashMap<(Uuid, String), Key> =
        collect_terminals_at(before, &root, &mut b.parent)
            .into_iter()
            .flat_map(|(r, found)| found.into_iter().map(move |(t, _)| ((t.symbol, t.pin), r)))
            .collect();
    let before_label_roots: Vec<Key> = before
        .labels
        .iter()
        .map(|l| b.root_of(&l.position))
        .collect();
    let before_junction_roots: Vec<Key> = before
        .junctions
        .iter()
        .map(|j| b.root_of(&j.position))
        .collect();
    let before_wire_roots: Vec<Key> = before.wires.iter().map(|w| b.root_of(&w.start)).collect();
    let before_sheet_pin_roots: Vec<Key> = sheet_pins.iter().map(|(p, _)| b.root_of(p)).collect();

    let after_index = SegmentIndex::new(&segments(after));
    let mut a = merged_connectivity(after);
    for p in std::iter::once(&start)
        .chain(std::iter::once(&end))
        .chain(before.wires.iter().map(|w| &w.start))
        .chain(sheet_pins.iter().map(|(p, _)| p))
    {
        a.root_of_anchored_in(p, &after_index);
    }
    let new_root = a.root_of(&start);
    let on_new = |a: &mut crate::SheetConnectivity, p: &Point| a.root_of(p) == new_root;

    let mut extra = Vec::new();
    let named: HashSet<(Uuid, String)> = ends.iter().filter_map(|e| e.pin.clone()).collect();
    let coord_keys: HashSet<Key> = ends
        .iter()
        .filter(|e| !e.is_reference())
        .map(|e| pt_key(&e.at))
        .collect();
    let named_tips = named_pin_tips(before, &ends, &root);
    let port_values: HashMap<Uuid, &str> = power_port_pins_of(before, false)
        .into_iter()
        .map(|(_, value, id)| (id, value))
        .collect();
    let mut port_joins: Vec<(Key, usize, JoinedPort, ExtraItem)> = Vec::new();
    for (found_root, found) in collect_terminals_at(after, &root, &mut a.parent) {
        if found_root != new_root {
            continue;
        }
        for (t, tip) in found {
            let id = (t.symbol, t.pin.clone());
            let key = pt_key(&tip);
            // A pin already on a wanted net is no surprise, wherever it sits.
            // Otherwise only the pin a reference named, or the pins at a
            // coordinate end, are intended: another pin on a referenced tip is
            // not the pin named.
            let on_wanted = before_terminal_root
                .get(&id)
                .is_some_and(|r| wanted.contains(r));
            let intended = named.contains(&id) || on_wanted || coord_keys.contains(&key);
            if intended {
                continue;
            }
            let item = ExtraItem {
                kind: ExtraKind::Pin,
                identity: format!("{}.{}", t.reference, t.pin),
                position: tip,
            };
            // A power port on a named pin's tip joins with it (#4088), unless
            // ports of other values share the tip (`settle_port_joins`).
            match named_tips.get(&key).zip(port_values.get(&t.symbol)) {
                Some(((side, pin), value)) => {
                    let port = JoinedPort {
                        port: t.reference.clone(),
                        net: (*value).to_string(),
                        at: pin.clone(),
                    };
                    port_joins.push((key, *side, port, item));
                }
                None => extra.push(item),
            }
        }
    }
    for (l, r) in before.labels.iter().zip(&before_label_roots) {
        if !wanted.contains(r) && on_new(&mut a, &l.position) {
            extra.push(ExtraItem {
                kind: ExtraKind::Label,
                identity: l.text.clone(),
                position: l.position,
            });
        }
    }
    for (j, r) in before.junctions.iter().zip(&before_junction_roots) {
        if !wanted.contains(r) && on_new(&mut a, &j.position) {
            extra.push(ExtraItem {
                kind: ExtraKind::Junction,
                identity: j.uuid.to_string(),
                position: j.position,
            });
        }
    }
    for (w, r) in before.wires.iter().zip(&before_wire_roots) {
        if !wanted.contains(r) && on_new(&mut a, &w.start) {
            extra.push(ExtraItem {
                kind: ExtraKind::Wire,
                identity: w.uuid.to_string(),
                position: w.start,
            });
        }
    }
    for (((p, name), r), id) in sheet_pins
        .iter()
        .zip(&before_sheet_pin_roots)
        .zip(&sheet_pin_ids)
    {
        // The sheet pin a reference named is what the caller wants.
        if named_sheet_pins.contains(id) {
            continue;
        }
        // A sheet pin on a referenced pin's tip is on the pin's net only if
        // something real (a wire end, junction or label) connects them there.
        let butted = ends
            .iter()
            .any(|e| e.is_reference() && pt_key(&e.at) == pt_key(p))
            && !has_connection_anchor(before, *p);
        if (!wanted.contains(r) || butted) && on_new(&mut a, p) {
            extra.push(ExtraItem {
                kind: ExtraKind::SheetPin,
                identity: name.clone(),
                position: *p,
            });
        }
    }
    let (joined_ports, port_shorts) = settle_port_joins(port_joins, &mut extra);
    for (end, port) in &joined_ports {
        end_nets[*end].own.insert(port.net.clone());
        if !end_names[*end].contains(&port.net) {
            end_names[*end].push(port.net.clone());
        }
    }
    extra.sort_by(|x, y| (x.kind, &x.identity).cmp(&(y.kind, &y.identity)));
    extra.dedup_by(|x, y| x.kind == y.kind && x.identity == y.identity);

    let open = [(RunEnd::Start, start), (RunEnd::End, end)]
        .into_iter()
        .filter(|(_, p)| !has_item_at(before, &before_index, &tip_keys, p))
        .map(|(end, _)| end)
        .collect();
    let joined = on_new(&mut a, &end);
    WireIntent {
        extra,
        joined_ports: joined_ports.into_iter().map(|(_, port)| port).collect(),
        port_shorts,
        end_names,
        open,
        joined,
        net: net_of_run(after, start),
        end_nets,
    }
}

/// The tip key of each pin an end named, with the end's index and the pin
/// as `designator.pin`.
fn named_pin_tips(
    sheet: &SchematicSheet,
    ends: &[EndSpec; 2],
    path: &InstancePath,
) -> HashMap<Key, (usize, String)> {
    ends.iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let (symbol, pin) = e.pin.as_ref()?;
            let sym = sheet.symbols.iter().find(|s| s.uuid == *symbol)?;
            let named = format!("{}.{pin}", sym.designator_in(path));
            Some((pt_key(&e.at), (i, named)))
        })
        .collect()
}

/// The ports found on named tips, per tip: one value there (compared by join
/// key, as `touching_port_conflicts` does) joins, with its end's index;
/// several would short, so each port stays an extra and the tip is a short.
fn settle_port_joins(
    found: Vec<(Key, usize, JoinedPort, ExtraItem)>,
    extra: &mut Vec<ExtraItem>,
) -> (Vec<(usize, JoinedPort)>, Vec<Vec<JoinedPort>>) {
    let mut by_tip: BTreeMap<Key, Vec<(usize, JoinedPort, ExtraItem)>> = BTreeMap::new();
    for (key, end, port, item) in found {
        by_tip.entry(key).or_default().push((end, port, item));
    }
    let (mut joined, mut shorts) = (Vec::new(), Vec::new());
    for (_, mut ports) in by_tip {
        ports.sort_by(|x, y| x.1.cmp(&y.1));
        ports.dedup_by(|x, y| x.1 == y.1);
        let values: HashSet<&str> = ports
            .iter()
            .map(|(_, p, _)| join_key_or_self(&p.net))
            .collect();
        if values.len() == 1 {
            joined.extend(ports.into_iter().map(|(end, port, _)| (end, port)));
            continue;
        }
        let (items, ports): (Vec<ExtraItem>, Vec<JoinedPort>) = ports
            .into_iter()
            .map(|(_, port, item)| (item, port))
            .unzip();
        extra.extend(items);
        shorts.push(ports);
    }
    (joined, shorts)
}

/// Every name of the net the key of `p` is in, best first.
fn names_at_point(
    sheet: &SchematicSheet,
    parent: &mut PointMap<Key, Key>,
    p: &Point,
) -> Vec<String> {
    let root = crate::uf::find(parent, pt_key(p));
    names_of_root(sheet, parent, root)
}

/// Every name of the net `root` (label texts and power-port values), the best
/// name by the netlist's rule first.
pub(super) fn names_of_root(
    sheet: &SchematicSheet,
    parent: &mut PointMap<Key, Key>,
    root: Key,
) -> Vec<String> {
    let labels = collect_net_labels(sheet, parent);
    let carriers = power_name_carriers(sheet, parent);
    let on_net: Vec<&signex_types::schematic::Label> =
        labels.get(&root).cloned().unwrap_or_default();
    let power: Vec<&str> = carriers
        .iter()
        .filter(|(r, ..)| *r == root)
        .map(|(_, value, ..)| value.as_str())
        .collect();
    let mut names: Vec<String> = best_net_name(&on_net, &power)
        .map(|(_, name)| name)
        .into_iter()
        .collect();
    let all = on_net
        .iter()
        .map(|l| l.text.clone())
        .chain(power.iter().map(|v| (*v).to_string()));
    for name in all {
        if net_label_name(&name).is_some() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// The names of the net `root` split for the join rule: on one sheet a
/// hierarchical label is an alias, every other label and power port an own
/// name (`docs/CLI.md`, "Why `allow_merge`").
pub(super) fn net_names_of_root(
    sheet: &SchematicSheet,
    parent: &mut PointMap<Key, Key>,
    root: Key,
) -> NetNames {
    let mut names = NetNames::default();
    let labels = collect_net_labels(sheet, parent);
    for label in labels.get(&root).into_iter().flatten() {
        if net_label_name(&label.text).is_none() {
            continue;
        }
        let side = match label.label_type {
            LabelType::Hierarchical => &mut names.aliases,
            _ => &mut names.own,
        };
        side.insert(label.text.clone());
    }
    // The carriers are already non-blank (`power_port_pins_of`).
    let carriers = power_name_carriers(sheet, parent);
    let power = carriers.into_iter().filter(|(r, ..)| *r == root);
    names.own.extend(power.map(|(_, value, ..)| value));
    names
}

/// Whether a wire end, a junction or a label sits at `p`: what makes a pin tip
/// there a connection (a no-connect flag does not).
pub fn has_connection_anchor(sheet: &SchematicSheet, p: Point) -> bool {
    let key = pt_key(&p);
    sheet
        .wires
        .iter()
        .any(|w| pt_key(&w.start) == key || pt_key(&w.end) == key)
        || sheet.junctions.iter().any(|j| pt_key(&j.position) == key)
        || sheet.labels.iter().any(|l| pt_key(&l.position) == key)
}

/// The 1 um keys of every pin tip on `sheet`.
pub(super) fn pin_tip_keys(sheet: &SchematicSheet) -> HashSet<Key> {
    sheet
        .symbols
        .iter()
        .filter_map(|sym| Some((sym, sheet.resolve_lib_symbol(sym)?)))
        .flat_map(|(sym, lib)| {
            pin_tips(&lib, sym)
                .map(|(_, tip)| pt_key(&tip))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether a pin tip, a wire (end or interior), a junction, a label, a sheet
/// pin or either end of a bus entry sits at `p`.
fn has_item_at(
    sheet: &SchematicSheet,
    index: &SegmentIndex,
    tips: &HashSet<Key>,
    p: &Point,
) -> bool {
    let key = pt_key(p);
    index.contains(key)
        || tips.contains(&key)
        || sheet.junctions.iter().any(|j| pt_key(&j.position) == key)
        || sheet.labels.iter().any(|l| pt_key(&l.position) == key)
        || sheet
            .child_sheets
            .iter()
            .any(|cs| cs.pins.iter().any(|sp| pt_key(&sp.position) == key))
        || crate::bus_ends::entry_end_at(sheet, key)
}

/// The netlist net the wire at `start` is on, if a pin lands on it.
fn net_of_run(after: &SchematicSheet, start: Point) -> Option<IntentNet> {
    let key = pt_key(&start);
    let wire = after
        .wires
        .iter()
        .find(|w| point_on_segment(key, pt_key(&w.start), pt_key(&w.end)))?;
    let netlist = build_netlist(after);
    let net = netlist.nets.iter().find(|n| n.wires.contains(&wire.uuid))?;
    Some(IntentNet {
        name: net.name.clone(),
        pins: net
            .terminals
            .iter()
            .map(|t| format!("{}.{}", t.reference, t.pin))
            .collect(),
    })
}
