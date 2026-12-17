//! What the sheet's directives (#2420, #1281, #1489) mean for connectivity, derived
//! once here so the netlist, ERC and the board read the same answer:
//!
//! - a Compile Mask takes what it covers out of the netlist and ERC
//!   ([`compile_masked`]);
//! - a Net Blanket gives every net it catches its net class
//!   ([`blanket_nets`], [`blanket_net_classes`]);
//! - a Net Parameters directive gives the net it sits on a class, a
//!   diff-pair class and routing rules ([`net_parameters`]);
//! - a Differential Pair directive pairs the net it sits on with its
//!   partner ([`diff_pairs`], `diff_pair_classes.rs`).
//!
//! Class order: Net Parameters, then Net Blanket, then the project's class
//! patterns ([`directive_net_classes`], [`fill_pattern_classes`]). Directives
//! that disagree on a net's class are listed by [`net_class_conflicts`] (#2656);
//! across a project's sheets, by `project_classes.rs`.
//! Design note: `docs/SCHEMATIC_DIRECTIVES.md`.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use signex_types::net::{Net, NetClassId, NetId, Netlist};
use signex_types::net_class::{NetClass, first_matching_class};
use signex_types::schematic::{
    Aabb, DirectiveKind, LabelType, NetRules, Point, SchDirective, SchematicSheet,
};
use uuid::Uuid;

use crate::net_class::wire_at_point;

pub use crate::diff_pair_classes::DiffPair;

/// `sheet` without what its Compile Masks cover; borrowed unchanged when it
/// has none. An object is covered when its anchor is inside a mask: a
/// symbol's origin, both ends of a wire or bus, the position of a label,
/// junction, no-connect, No-ERC directive or bus entry, and the whole box of
/// a sheet symbol.
pub fn compile_masked(sheet: &SchematicSheet) -> Cow<'_, SchematicSheet> {
    let masks: Vec<&SchDirective> = sheet
        .directives
        .iter()
        .filter(|d| matches!(d, SchDirective::CompileMask { .. }))
        .collect();
    if masks.is_empty() {
        return Cow::Borrowed(sheet);
    }
    let covered = |p: Point| masks.iter().any(|m| m.region_contains(p));
    let mut out = sheet.clone();
    out.symbols.retain(|s| !covered(s.position));
    out.wires.retain(|w| !(covered(w.start) && covered(w.end)));
    out.buses.retain(|b| !(covered(b.start) && covered(b.end)));
    out.labels.retain(|l| !covered(l.position));
    out.junctions.retain(|j| !covered(j.position));
    out.no_connects.retain(|n| !covered(n.position));
    out.no_erc_directives.retain(|n| !covered(n.position));
    out.bus_entries.retain(|e| !covered(e.position));
    out.child_sheets.retain(|c| {
        let far = Point::new(c.position.x + c.size.0, c.position.y + c.size.1);
        !(covered(c.position) && covered(far))
    });
    Cow::Owned(out)
}

/// How a Net Blanket holds a net.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlanketCatch {
    /// A wire lies wholly inside, or a junction does: caught.
    Inside,
    /// Its wires only cross the edge, and the blanket leaves such nets out.
    EdgeOnly,
    /// Its wires only cross the edge, and the blanket includes such nets.
    EdgeIncluded,
}

impl BlanketCatch {
    /// Whether the blanket's parameters reach the net.
    pub fn is_caught(self) -> bool {
        !matches!(self, Self::EdgeOnly)
    }
}

/// One net under a Net Blanket, for its Properties list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlanketNet {
    pub net: NetId,
    pub name: String,
    pub catch: BlanketCatch,
}

/// The power net names of `sheet`: the value of each power port and the
/// text of each power label. A Net Blanket never catches these nets, and
/// none is a differential pair half by name (`diff_pair_partners.rs`).
pub(crate) fn power_names(sheet: &SchematicSheet) -> HashSet<&str> {
    crate::build::name_carrying_ports(sheet)
        .into_iter()
        .map(|(_, name)| name)
        .chain(
            sheet
                .labels
                .iter()
                .filter(|l| l.label_type == LabelType::Power)
                .map(|l| l.text.as_str()),
        )
        .filter(|name| !name.is_empty())
        .collect()
}

/// Whether the segment `a`..`b` touches `r` (Liang-Barsky clip).
fn segment_touches(r: &Aabb, a: Point, b: Point) -> bool {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    for (p, q) in [
        (-dx, a.x - r.min_x),
        (dx, r.max_x - a.x),
        (-dy, a.y - r.min_y),
        (dy, r.max_y - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
            continue;
        }
        let t = q / p;
        if p < 0.0 {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// A sheet's wire ends and junction points by uuid, built once per sheet so
/// judging each net against a blanket does not scan the sheet per wire. The
/// first object of a uuid wins, as a scan in sheet order finds it.
pub(crate) struct SheetItems {
    wires: HashMap<Uuid, (Point, Point)>,
    junctions: HashMap<Uuid, Point>,
}

impl SheetItems {
    pub(crate) fn of(sheet: &SchematicSheet) -> Self {
        let mut wires = HashMap::with_capacity(sheet.wires.len());
        for w in &sheet.wires {
            wires.entry(w.uuid).or_insert((w.start, w.end));
        }
        let mut junctions = HashMap::with_capacity(sheet.junctions.len());
        for j in &sheet.junctions {
            junctions.entry(j.uuid).or_insert(j.position);
        }
        Self { wires, junctions }
    }
}

/// How `blanket` holds the net made of `wires` and `junctions` on the sheet
/// `items` lists; `None` when it does not reach it at all.
pub(crate) fn catch_of(
    items: &SheetItems,
    blanket: &SchDirective,
    wires: &[Uuid],
    junctions: &[Uuid],
) -> Option<BlanketCatch> {
    let SchDirective::Blanket {
        include_edge_nets, ..
    } = blanket
    else {
        return None;
    };
    let region = blanket.region()?;
    let on_sheet = |id: &Uuid| items.wires.get(id).copied();
    let inside = wires
        .iter()
        .filter_map(on_sheet)
        .any(|(start, end)| blanket.region_contains(start) && blanket.region_contains(end))
        || junctions.iter().any(|id| {
            items
                .junctions
                .get(id)
                .is_some_and(|at| blanket.region_contains(*at))
        });
    if inside {
        return Some(BlanketCatch::Inside);
    }
    let crosses = wires
        .iter()
        .filter_map(on_sheet)
        .any(|(start, end)| segment_touches(&region, start, end));
    match (crosses, include_edge_nets) {
        (false, _) => None,
        (true, true) => Some(BlanketCatch::EdgeIncluded),
        (true, false) => Some(BlanketCatch::EdgeOnly),
    }
}

/// Every net of `netlist` (built from `sheet`) that `blanket` reaches, in
/// netlist order: caught inside, or only crossing its edge. Power nets are
/// left out: a blanket never catches them.
pub fn blanket_nets(
    sheet: &SchematicSheet,
    netlist: &Netlist,
    blanket: &SchDirective,
) -> Vec<BlanketNet> {
    let power = power_names(sheet);
    let items = SheetItems::of(sheet);
    netlist
        .nets
        .iter()
        .filter(|net| !power.contains(net.name.as_str()))
        .filter_map(|net| {
            let catch = catch_of(&items, blanket, &net.wires, &net.junctions)?;
            Some(BlanketNet {
                net: net.id,
                name: net.name.clone(),
                catch,
            })
        })
        .collect()
}

/// The class a Net Blanket of `sheet` gives the net made of `wires` and
/// `junctions`: the first Blanket in sheet order that catches it and sets a
/// class. Never a power net's.
fn blanket_class<'s>(
    sheet: &'s SchematicSheet,
    items: &SheetItems,
    power: &HashSet<&str>,
    name: &str,
    wires: &[Uuid],
    junctions: &[Uuid],
) -> Option<&'s str> {
    if power.contains(name) {
        return None;
    }
    sheet.directives.iter().find_map(|d| {
        let class = d.net_class().filter(|_| d.region().is_some())?;
        catch_of(items, d, wires, junctions)
            .filter(|c| c.is_caught())
            .map(|_| class)
    })
}

/// The class each Net Blanket gives a net of `netlist` (built from
/// `sheet`): see [`blanket_nets`] for what a blanket catches. The first
/// Blanket in sheet order wins.
pub fn blanket_net_classes(sheet: &SchematicSheet, netlist: &Netlist) -> Vec<(NetId, String)> {
    let power = power_names(sheet);
    let items = SheetItems::of(sheet);
    netlist
        .nets
        .iter()
        .filter_map(|net| {
            let class =
                blanket_class(sheet, &items, &power, &net.name, &net.wires, &net.junctions)?;
            Some((net.id, class.to_string()))
        })
        .collect()
}

/// One Net Parameters directive resolved against the netlist.
#[derive(Debug, Clone, PartialEq)]
pub struct NetParametersOn {
    pub directive: Uuid,
    pub net: NetId,
    pub net_name: String,
    pub net_class: Option<String>,
    pub diff_pair_class: Option<String>,
    pub rules: NetRules,
}

/// The net of `netlist` (built from `sheet`) the wire under `at` is on.
pub(crate) fn net_at<'n>(
    sheet: &SchematicSheet,
    netlist: &'n Netlist,
    at: &Point,
) -> Option<&'n Net> {
    let wire = wire_at_point(sheet, at)?;
    netlist.nets.iter().find(|n| n.wires.contains(&wire))
}

/// Every Net Parameters directive of `sheet` that sits on a wire, with the
/// net it names, in sheet order. A directive on no wire is left out.
pub fn net_parameters(sheet: &SchematicSheet, netlist: &Netlist) -> Vec<NetParametersOn> {
    sheet
        .directives
        .iter()
        .filter_map(|d| {
            let SchDirective::NetParameters {
                uuid,
                position,
                rules,
                ..
            } = d
            else {
                return None;
            };
            let net = net_at(sheet, netlist, position)?;
            Some(NetParametersOn {
                directive: *uuid,
                net: net.id,
                net_name: net.name.clone(),
                net_class: d.net_class().map(str::to_string),
                diff_pair_class: d.diff_pair_class().map(str::to_string),
                rules: rules.clone(),
            })
        })
        .collect()
}

/// One directive giving a net a class.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassAssignment {
    pub directive: Uuid,
    /// [`DirectiveKind::NetParameters`] or [`DirectiveKind::Blanket`].
    pub kind: DirectiveKind,
    pub class: String,
    /// The directive's anchor: a Net Parameters flag's position, a Net
    /// Blanket's centre.
    pub at: Point,
}

impl ClassAssignment {
    pub(crate) fn of(directive: &SchDirective, class: &str) -> Self {
        Self {
            directive: directive.uuid(),
            kind: directive.kind(),
            class: class.to_string(),
            at: directive.anchor(),
        }
    }
}

/// Every class assignment the directives of `sheet` make to each net of
/// `netlist`, in rank order: the Net Parameters directives on the net in
/// sheet order, then the Net Blankets catching it in sheet order. The first
/// one is the class the net takes. Nets in id order; a net no directive
/// classes is left out.
pub fn class_assignments(
    sheet: &SchematicSheet,
    netlist: &Netlist,
) -> Vec<(NetId, Vec<ClassAssignment>)> {
    let mut by_net: Vec<(NetId, Vec<ClassAssignment>)> = Vec::new();
    let mut slot: HashMap<NetId, usize> = HashMap::new();
    let mut push = |net: NetId, assignment: ClassAssignment| match slot.get(&net) {
        Some(&i) => by_net[i].1.push(assignment),
        None => {
            slot.insert(net, by_net.len());
            by_net.push((net, vec![assignment]));
        }
    };
    for d in &sheet.directives {
        let SchDirective::NetParameters { position, .. } = d else {
            continue;
        };
        if let (Some(class), Some(net)) = (d.net_class(), net_at(sheet, netlist, position)) {
            push(net.id, ClassAssignment::of(d, class));
        }
    }
    let power = power_names(sheet);
    let items = SheetItems::of(sheet);
    let blankets: Vec<(&SchDirective, &str)> = sheet
        .directives
        .iter()
        .filter(|d| d.region().is_some())
        .filter_map(|d| Some((d, d.net_class()?)))
        .collect();
    for net in netlist
        .nets
        .iter()
        .filter(|n| !power.contains(n.name.as_str()))
    {
        for &(d, class) in &blankets {
            if catch_of(&items, d, &net.wires, &net.junctions).is_some_and(BlanketCatch::is_caught)
            {
                push(net.id, ClassAssignment::of(d, class));
            }
        }
    }
    by_net.sort_by_key(|(id, _)| id.0);
    by_net
}

/// A net two directives give different classes (#2656). The net takes the
/// `winner`'s class ([`class_assignments`] order); `overridden` lists every
/// later assignment naming another class, in rank order.
#[derive(Debug, Clone, PartialEq)]
pub struct NetClassConflict {
    pub net: NetId,
    pub net_name: String,
    pub winner: ClassAssignment,
    pub overridden: Vec<ClassAssignment>,
}

/// A net's assignments in rank order split into the winner and the later
/// ones naming another class; `None` when there are none or all agree. The
/// one conflict rule of the sheet and the project checks.
pub(crate) fn split_overridden<T>(list: Vec<T>, class: impl Fn(&T) -> &str) -> Option<(T, Vec<T>)> {
    let mut list = list.into_iter();
    let winner = list.next()?;
    let overridden: Vec<T> = list.filter(|a| class(a) != class(&winner)).collect();
    (!overridden.is_empty()).then_some((winner, overridden))
}

/// Every net of `netlist` (built from `sheet`) whose directives disagree on
/// its class, in net id order. Two directives naming the same class agree.
/// The sheet is read with its Compile Masks applied, as [`build_netlist`]
/// reads it, so a conflict is judged on the wires the netlist classed.
///
/// [`build_netlist`]: crate::build_netlist
pub fn net_class_conflicts(sheet: &SchematicSheet, netlist: &Netlist) -> Vec<NetClassConflict> {
    let compiled = compile_masked(sheet);
    class_assignments(&compiled, netlist)
        .into_iter()
        .filter_map(|(net, list)| {
            let (winner, overridden) = split_overridden(list, |a| a.class.as_str())?;
            let net_name = netlist
                .nets
                .iter()
                .find(|n| n.id == net)
                .map(|n| n.name.clone())
                .unwrap_or_default();
            Some(NetClassConflict {
                net,
                net_name,
                winner,
                overridden,
            })
        })
        .collect()
}

/// The class the directives of `sheet` give each net of `netlist`: the first
/// of its [`class_assignments`], so a Net Parameters directive on the net
/// (the first in sheet order that sets a class) outranks a Net Blanket.
pub fn directive_net_classes(sheet: &SchematicSheet, netlist: &Netlist) -> Vec<(NetId, String)> {
    class_assignments(sheet, netlist)
        .into_iter()
        .filter_map(|(id, list)| Some((id, list.into_iter().next()?.class)))
        .collect()
}

/// Give every net without a class the first project class whose names or
/// patterns match it; a class a directive set is kept, so the order is
/// Net Parameters, Net Blanket, then the project's patterns.
pub fn fill_pattern_classes(netlist: &mut Netlist, classes: &[NetClass]) {
    for net in netlist.nets.iter_mut().filter(|n| n.class.is_none()) {
        net.class = first_matching_class(classes, &net.name).map(|c| NetClassId(c.name.clone()));
    }
}

/// Every Differential Pair directive of `sheet` that sits on a wire whose
/// net (in `netlist`, built from `sheet`) carries a pair suffix, with both
/// halves looked up by name. No class is known here, so every suffix style
/// pairs (`diff_pair_classes::diff_pairs_with_classes`).
pub fn diff_pairs(sheet: &SchematicSheet, netlist: &Netlist) -> Vec<DiffPair> {
    crate::diff_pair_classes::diff_pairs_with_classes(sheet, netlist, &[])
}

/// Set each net's class from the directives of `sheet`
/// ([`directive_net_classes`]).
pub(crate) fn apply_directive_classes(sheet: &SchematicSheet, netlist: &mut Netlist) {
    for (id, class) in directive_net_classes(sheet, netlist) {
        if let Some(net) = net_by_id(&mut netlist.nets, id) {
            net.class = Some(NetClassId(class));
        }
    }
}

/// The net of `nets` with `id`: at `id - 1` where nets are numbered from 1
/// in order, as a built netlist is, else found by a scan.
fn net_by_id(nets: &mut [Net], id: NetId) -> Option<&mut Net> {
    let at = (id.0 as usize).wrapping_sub(1);
    if nets.get(at).is_some_and(|n| n.id == id) {
        return nets.get_mut(at);
    }
    nets.iter_mut().find(|n| n.id == id)
}

/// The project's sheets that have a Compile Mask, with what it covers taken
/// out, for the stitched netlist; `None` when no sheet has a mask. Only these
/// sheets are cloned: read them over the caller's map with [`MaskedSheets`].
pub(crate) fn masked_sheets(
    sheets: &HashMap<crate::SheetKey, SchematicSheet>,
) -> Option<HashMap<crate::SheetKey, SchematicSheet>> {
    let has_mask = |s: &SchematicSheet| {
        s.directives
            .iter()
            .any(|d| matches!(d, SchDirective::CompileMask { .. }))
    };
    let masked: HashMap<crate::SheetKey, SchematicSheet> = sheets
        .iter()
        .filter(|(_, sheet)| has_mask(sheet))
        .map(|(key, sheet)| (key.clone(), compile_masked(sheet).into_owned()))
        .collect();
    (!masked.is_empty()).then_some(masked)
}

/// The project's sheets as the stitched netlist reads them: a sheet with a
/// Compile Mask from its masked copy ([`masked_sheets`]), any other from the
/// caller's map.
#[derive(Clone, Copy)]
pub(crate) struct MaskedSheets<'a> {
    sheets: &'a HashMap<crate::SheetKey, SchematicSheet>,
    masked: Option<&'a HashMap<crate::SheetKey, SchematicSheet>>,
}

impl<'a> MaskedSheets<'a> {
    pub(crate) fn new(
        sheets: &'a HashMap<crate::SheetKey, SchematicSheet>,
        masked: Option<&'a HashMap<crate::SheetKey, SchematicSheet>>,
    ) -> Self {
        Self { sheets, masked }
    }

    pub(crate) fn get(self, key: &crate::SheetKey) -> Option<&'a SchematicSheet> {
        self.masked
            .and_then(|m| m.get(key))
            .or_else(|| self.sheets.get(key))
    }

    pub(crate) fn contains_key(self, key: &crate::SheetKey) -> bool {
        self.sheets.contains_key(key)
    }

    pub(crate) fn iter(self) -> impl Iterator<Item = (&'a crate::SheetKey, &'a SchematicSheet)> {
        self.sheets
            .iter()
            .map(move |(key, sheet)| (key, self.get(key).unwrap_or(sheet)))
    }
}
