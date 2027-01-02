//! Netlist construction — derive the authoritative
//! [`Netlist`](signex_types::net::Netlist) from a parsed [`SchematicSheet`].
//!
//! The geometry is the shared [`SheetConnectivity`] derivation (union-find
//! over wire endpoints, junction T-merges, world-space pin projection, 1 µm
//! coordinate bucketing) that the ERC context also reads, so both agree on net
//! membership. On top of that it records the concrete [`Terminal`]s — reference designator + pin id — that
//! ERC never needed but the ratsnest / PCB net assignment / netlist exporter
//! all do.
//!
//! Scope (ADR-0001 A3.1): one sheet per call; net names come from the
//! highest-priority name on the net (see [`best_net_name_of`]). Single-sheet
//! same-name label *merging* is applied here, by
//! [`SheetConnectivity::merge_named_labels`], and every consumer of that type
//! is expected to apply it too. Cross-sheet stitching lives elsewhere (the
//! project-level stitcher).

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

use signex_types::designator::compare_references;
use signex_types::net::{Net, NetId, Netlist, Terminal};
use signex_types::schematic::{
    InstancePath, Label, LabelType, Point, SchematicSheet, net_join_key, net_label_name, pin_tips,
};
use uuid::Uuid;

mod connected_items;
pub use connected_items::{connected_net_items, is_connection_kind};
mod extent;
pub use extent::{NetExtent, net_extent_at};
mod gate;
pub use gate::ConnectedPoints;
mod pin_contacts;
use gate::touching_port_conflicts;
pub use pin_contacts::SheetPinContacts;
mod pin_detach;
pub use pin_detach::{PinDetach, pin_detach};
mod segment_index;
pub use segment_index::SegmentIndex;
mod wire_intent;
pub use wire_intent::{
    EndSpec, ExtraItem, ExtraKind, IntentNet, JoinedPort, RunEnd, WireIntent,
    has_connection_anchor, open_wire_ends, wire_intent,
};
pub(crate) mod name_choice;
mod placement_contacts;
pub use placement_contacts::placement_contacts;
mod placement_intent;
pub(crate) use placement_intent::name_changes;
pub use placement_intent::{
    NameChange, PlacementIntent, net_reaches_other_sheets, placement_intent,
};
mod rename_regroup;
pub use rename_regroup::{RenameRegroup, rename_regroup};

use crate::PointMap;
use crate::uf::{Key, find as uf_find, union as uf_union};

/// 1 µm integer bucket — the union-find key space and the single definition of
/// "same point" for the whole derivation (D5.5). `pub` so `signex-erc`'s rules
/// can compare positions with the exact same metric instead of hand-rolling a
/// second float-epsilon `same()` (issue #388). Defined once, on
/// [`Point::um_key`], so the types crate's own readers share it.
pub fn pt_key(p: &Point) -> Key {
    p.um_key()
}

/// True when `p` lies on segment `a`–`b` (endpoints included) in the integer
/// key space. A zero cross-product plus a bounding-box containment check;
/// the differences are taken in `i128` and the products compared as `u128`
/// magnitudes with their signs, so no key in the whole `i64` range overflows.
///
/// Collinearity is **exact** in the 1 µm bucket space (D5.5): `p` must sit
/// precisely on the integer line through `a`–`b`. For axis-aligned wires — the
/// overwhelming majority — every on-wire bucket is exactly collinear, so this is
/// tight. A point geometrically on a *diagonal* wire can round just off that
/// line and be rejected; we deliberately do **not** widen to a ±1-bucket band
/// here, because a band would also glue near-miss points that are not really on
/// the wire. The real fix is exact integer-nanometre coordinates (the schematic
/// model still stores `f64` mm); that migration is the future coordinate ADR's
/// job, and until then exact collinearity is the safe, deterministic rule.
///
/// `pub` so callers outside this crate (`signex-erc`'s rules) can anchor a
/// point to a wire's interior the same way [`logical_connectivity`] anchors
/// labels, instead of re-deriving an endpoint-only approximation that
/// disagrees with the netlist on mid-wire taps (issue #388).
pub fn point_on_segment(p: Key, a: Key, b: Key) -> bool {
    let d = |u: i64, v: i64| i128::from(u) - i128::from(v);
    if !products_equal((d(b.0, a.0), d(p.1, a.1)), (d(b.1, a.1), d(p.0, a.0))) {
        return false;
    }
    let within_x = p.0 >= a.0.min(b.0) && p.0 <= a.0.max(b.0);
    let within_y = p.1 >= a.1.min(b.1) && p.1 <= a.1.max(b.1);
    within_x && within_y
}

/// Whether `l.0 * l.1 == r.0 * r.1` for factors below 2^64 in magnitude,
/// whose products can pass `i128::MAX` but never `u128::MAX`.
fn products_equal(l: (i128, i128), r: (i128, i128)) -> bool {
    let sign = |(x, y): (i128, i128)| x.signum() * y.signum();
    let magnitude = |(x, y): (i128, i128)| x.unsigned_abs() * y.unsigned_abs();
    sign(l) == sign(r) && magnitude(l) == magnitude(r)
}

/// Rule 2 of anchoring, shared with the bus analysis so the two cannot drift:
/// of the segments that contain a point, pick the one with the smallest
/// normalised endpoint-key pair. `containing` yields `(tag, a, b)` per
/// containing segment; the tag of the winner is returned.
pub(crate) fn anchor_choice<T>(containing: impl IntoIterator<Item = (T, Key, Key)>) -> Option<T> {
    containing
        .into_iter()
        .min_by_key(|&(_, a, b)| (a.min(b), a.max(b)))
        .map(|(tag, _, _)| tag)
}

/// Attach a floating point to the wire it sits on, in the exact 1 µm key space.
///
/// Anchoring **attaches** a point to a segment; it never **asserts** a
/// connection between two segments — only a junction dot does that (issue
/// #107). Two rules keep that promise, and together they make the result a
/// function of the geometry alone rather than of the order `segments` happens
/// to arrive in (issue #402):
///
/// 1. If `pk` is already an endpoint of *any* segment, do nothing. It is
///    already a node of that segment's class (every caller's `parent` has the
///    segment endpoints unioned first), so unioning it into some *other*
///    segment would merge two electrically separate wires — exactly the
///    junction-less T that #107 says must stay disconnected.
/// 2. Otherwise `pk` taps one or more segment interiors. Anchor to exactly
///    **one**, chosen by a total order over the whole slice (smallest
///    normalised endpoint-key pair). Folding in a second candidate would
///    bridge two wires merely crossing at `pk`.
///
/// The old inline form — union into the first matching segment, then `break` —
/// broke both: at a junction-less T it bridged or not depending purely on which
/// wire the slice yielded first.
pub(crate) fn anchor_point<S: BuildHasher>(
    parent: &mut HashMap<Key, Key, S>,
    pk: Key,
    index: &SegmentIndex,
) {
    if index.is_endpoint(pk) {
        return;
    }
    if let Some((ak, bk)) = index.anchor_segment(pk) {
        // Either endpoint identifies the same class; take the smaller one so
        // the union argument itself carries no order dependence.
        uf_union(parent, pk, ak.min(bk));
    }
}

/// The connectivity gate for `sheet`: wire endpoints, junctions, labels,
/// and no-connects. A pin is a terminal only if its
/// world-space tip is in this set — see [`ConnectedPoints`].
pub fn connected_points(sheet: &SchematicSheet) -> ConnectedPoints {
    let mut gate = ConnectedPoints::new();
    gate.add_anchors(sheet.wires.iter().flat_map(|w| [w.start, w.end]));
    gate.add_anchors(sheet.junctions.iter().map(|j| j.position));
    gate.add_anchors(sheet.labels.iter().map(|l| l.position));
    gate.add_anchors(sheet.no_connects.iter().map(|nc| nc.position));
    gate
}

/// Rank of a name's source when a net carries more than one name: `Power (3) >
/// Global (2) > Hierarchical (1) > local Net (0)`. A power-port value ranks as
/// `Power`.
pub(crate) const POWER_PORT_PRIORITY: u8 = 3;

/// Whether a label of `kind` joins by name on its own sheet: with every
/// same-name label of these kinds and every same-name power port there
/// (#4046). `Hierarchical` binds to its parent's sheet pin instead. Only
/// `Global` and `Power` labels also join across sheets (the stitcher's rule),
/// so a local `Net` label reaches another sheet only through a port of its
/// own sheet. Rule: `docs/NET_NAMING.md`, "Net scope (fixed)".
#[must_use]
pub fn label_joins_by_name(kind: LabelType) -> bool {
    matches!(kind, LabelType::Global | LabelType::Power | LabelType::Net)
}

pub(crate) fn label_priority(kind: LabelType) -> u8 {
    match kind {
        LabelType::Power => POWER_PORT_PRIORITY,
        LabelType::Global => 2,
        LabelType::Hierarchical => 1,
        LabelType::Net => 0,
    }
}

/// True when candidate `(priority, text)` should replace `best` as the net's
/// name: a higher priority wins; on equal priority the lexicographically
/// smallest text wins (byte order). Depends only on the candidates, never on
/// document or iteration order, so the name is stable across runs.
pub(crate) fn name_outranks(priority: u8, text: &str, best: Option<(u8, &str)>) -> bool {
    best.is_none_or(|(bp, bt)| priority > bp || (priority == bp && text < bt))
}

/// The one name a net gets when it carries several (labels and power-port
/// values), as `(priority, text)`, or `None` when nothing names the net.
/// A padded spelling gives way to the unpadded spelling of its key at the
/// same priority (`name_choice::net_name_choice`, #3682).
/// Every other name stays an alias: it still joins nets by name, but the
/// netlist exports and ERC net names show only this one (net colour and
/// highlight use label text or geometry; the BOM has no net names). User-facing
/// description: `docs/NET_NAMING.md`.
///
/// Takes plain `(kind, text)` pairs so `signex-erc`, which holds its own label
/// snapshot type, names a net with this exact rule instead of a second copy.
pub fn best_net_name_of<'a>(
    labels: impl IntoIterator<Item = (LabelType, &'a str)>,
    power_values: &[&str],
) -> Option<(u8, String)> {
    let power = power_values.iter().map(|v| (POWER_PORT_PRIORITY, *v));
    let labelled = labels.into_iter().map(|(k, t)| (label_priority(k), t));
    // A blank name has no key and names nothing (#3676).
    let names: Vec<(u8, &str, &str)> = labelled
        .chain(power)
        .filter_map(|(p, text)| Some((p, text, net_join_key(text)?)))
        .collect();
    name_choice::net_name_choice(&names).map(|at| (names[at].0, names[at].1.to_string()))
}

pub(crate) fn best_net_name(labels: &[&Label], power_values: &[&str]) -> Option<(u8, String)> {
    best_net_name_of(
        labels.iter().map(|l| (l.label_type, l.text.as_str())),
        power_values,
    )
}

/// True when `lib_id` names the power-flag symbol (`power:PWR_FLAG`). A flag
/// marks a net as driven; it does not name it, so it never joins nets by value
/// (every flag placed from the active bar carries the same value, which would
/// short unrelated rails together).
pub fn is_power_flag(lib_id: &str) -> bool {
    lib_id.rsplit(':').next() == Some("PWR_FLAG")
}

/// Every pin of every power-port symbol with a non-blank value as
/// `(world tip, port value)` — the port's global net name. Power flags are
/// included only when `with_flags`: they touch like any port, but must not
/// name or join a net.
fn power_port_pins(sheet: &SchematicSheet, with_flags: bool) -> Vec<(Point, &str)> {
    power_port_pins_of(sheet, with_flags)
        .into_iter()
        .map(|(tip, value, _)| (tip, value))
        .collect()
}

/// [`power_port_pins`] with the owning symbol's uuid, so a finding on a port's
/// name can select the symbol.
fn power_port_pins_of(sheet: &SchematicSheet, with_flags: bool) -> Vec<(Point, &str, Uuid)> {
    let mut ports = Vec::new();
    for sym in &sheet.symbols {
        let blank = net_label_name(&sym.value).is_none();
        if !sym.is_power || blank || (!with_flags && is_power_flag(&sym.lib_id)) {
            continue;
        }
        let Some(lib_sym) = sheet.resolve_lib_symbol(sym) else {
            continue;
        };
        for (_, tip) in pin_tips(&lib_sym, sym) {
            ports.push((tip, sym.value.as_str(), sym.uuid));
        }
    }
    ports
}

/// [`power_port_pins`] minus the ports sitting on a contact-only tip (see
/// [`touching_port_conflicts`]) — the ports that carry a name. One filter shared
/// by the union-find merge and the name carriers, so `build_netlist` and
/// `build_project_netlist` can never disagree on which ports name a net.
fn joinable_power_ports(sheet: &SchematicSheet) -> Vec<(Point, &str, Uuid)> {
    let (segments, junctions) = wire_geometry(sheet);
    joinable_ports_in(sheet, &segments, &junctions)
}

/// The sheet's wires as `(start, end)` and its junction points.
fn wire_geometry(sheet: &SchematicSheet) -> (Vec<(Point, Point)>, Vec<Point>) {
    let segments = sheet.wires.iter().map(|w| (w.start, w.end)).collect();
    let junctions = sheet.junctions.iter().map(|j| j.position).collect();
    (segments, junctions)
}

/// [`joinable_power_ports`] over the sheet's `segments` and `junctions`
/// ([`wire_geometry`]) when the caller holds them already.
fn joinable_ports_in<'s>(
    sheet: &'s SchematicSheet,
    segments: &[(Point, Point)],
    junctions: &[Point],
) -> Vec<(Point, &'s str, Uuid)> {
    let ports = power_port_pins_of(sheet, false);
    let label_points: Vec<Point> = sheet.labels.iter().map(|l| l.position).collect();
    let tips: Vec<(Point, &str)> = ports.iter().map(|(t, v, _)| (*t, *v)).collect();
    let conflicted = touching_port_conflicts(&tips, segments, junctions, &label_points);
    ports
        .into_iter()
        .filter(|(tip, _, _)| !conflicted.contains(&pt_key(tip)))
        .collect()
}

/// The power-port symbols that name and join a net by value, as
/// `(symbol, value)`: [`joinable_power_ports`] by owner, so a caller outside
/// this crate judges a port's name-join as [`build_netlist`] does. One entry
/// per joinable pin, keyed by symbol only: a multi-pin port with one
/// conflicted pin still shows up through its other pins.
pub fn name_carrying_ports(sheet: &SchematicSheet) -> Vec<(Uuid, &str)> {
    joinable_power_ports(sheet)
        .into_iter()
        .map(|(_, value, id)| (id, value))
        .collect()
}

/// The power-port pin tips that name a net, as `(tip, value)`:
/// [`joinable_power_ports`] by tip, so a contact-only pin of a multi-pin port
/// is left out, as [`build_netlist`] leaves it out.
pub fn name_carrying_tips(sheet: &SchematicSheet) -> Vec<(Point, &str)> {
    joinable_power_ports(sheet)
        .into_iter()
        .map(|(tip, value, _)| (tip, value))
        .collect()
}

/// For each power-port symbol with a non-blank value on the sheet,
/// the net root each connected pin lands on, tagged with the port's `value`
/// (its global net name). Power ports are implicit global name carriers — ERC
/// already reads them so, while `build_netlist` used to ignore them; cross-sheet
/// supply rails and same-sheet power-only nets both depend on this. `parent`
/// must already be fully merged ([`logical_connectivity`]).
pub(crate) fn power_name_carriers<S: BuildHasher>(
    sheet: &SchematicSheet,
    parent: &mut HashMap<Key, Key, S>,
) -> Vec<(Key, String, Point, Uuid)> {
    port_carriers(&joinable_power_ports(sheet), parent)
}

/// [`power_name_carriers`] of the joinable `ports` a [`MergedSheet`] holds.
pub(crate) fn port_carriers<S: BuildHasher>(
    ports: &[(Point, &str, Uuid)],
    parent: &mut HashMap<Key, Key, S>,
) -> Vec<(Key, String, Point, Uuid)> {
    ports
        .iter()
        .map(|&(tip, value, id)| (uf_find(parent, pt_key(&tip)), value.to_string(), tip, id))
        .collect()
}

/// The electrical connectivity of a single sheet: a union-find over wire
/// endpoints with junction T-merges. This is the shared core both
/// [`build_netlist`] and the net-colour flood ([`flood_net_elements`]) read,
/// so they can never disagree on which points sit on the same net. The app
/// previously hand-rolled its own coarser copy (0.01 mm buckets, no interior
/// T-merge) — the "D4 leak" that let a highlight bleed across nets.
#[derive(Clone)]
pub struct SheetConnectivity {
    parent: PointMap<Key, Key>,
}

impl SheetConnectivity {
    /// Build connectivity for `sheet`: union each wire's two endpoints, then
    /// merge every wire whose segment passes through a junction dot —
    /// including a wire that ends on another wire's interior (a T-junction).
    /// Union-find over endpoints alone never merges that case, so the junction
    /// is what asserts the connection. Regression: issue #107.
    pub fn build(sheet: &SchematicSheet) -> Self {
        let wires: Vec<(Point, Point)> = sheet.wires.iter().map(|w| (w.start, w.end)).collect();
        let junctions: Vec<Point> = sheet.junctions.iter().map(|j| j.position).collect();
        Self::from_segments(&wires, &junctions)
    }

    /// The geometry-level core of [`build`](Self::build): the same wire-endpoint
    /// union plus junction T-merge, but over raw `(start, end)` segments and
    /// junction points rather than a [`SchematicSheet`]. This is the single
    /// connectivity primitive shared across the crate boundary — the ERC context
    /// feeds its own snapshot geometry through here so it derives net membership
    /// identically instead of hand-rolling a second union-find.
    pub fn from_segments(wires: &[(Point, Point)], junctions: &[Point]) -> Self {
        // Every node is a wire end or a junction.
        let nodes = 2 * wires.len() + junctions.len();
        let mut parent: PointMap<Key, Key> =
            PointMap::with_capacity_and_hasher(nodes, Default::default());
        for (start, end) in wires {
            uf_union(&mut parent, pt_key(start), pt_key(end));
        }
        let index = SegmentIndex::new(wires);
        for jp in junctions {
            let jk = pt_key(jp);
            for (start_key, _) in index.containing(jk) {
                uf_union(&mut parent, jk, start_key);
            }
        }
        Self { parent }
    }

    /// Join the nets wired to same-path harness entries, the last layer
    /// `build_netlist` applies (#1280, #4374). `joins` must come from the
    /// sheet this connectivity was built from.
    pub fn join_harness_entries(&mut self, joins: &crate::HarnessEntryJoins) {
        joins.join_into(&mut self.parent);
    }

    /// The union-find itself, for a derivation that reads it directly (see
    /// `incremental`).
    pub(crate) fn into_parent(self) -> PointMap<Key, Key> {
        self.parent
    }

    /// The canonical net root of point `p` — its union-find representative in
    /// the 1 µm key space. Two points sit on the same net iff their roots are
    /// equal. Takes `&mut self` because lookups path-compress.
    pub fn root_of(&mut self, p: &Point) -> Key {
        uf_find(&mut self.parent, pt_key(p))
    }

    /// The net root of `p` after anchoring it to any wire in `wires` whose
    /// segment it lies on — endpoint **or interior** — via
    /// [`point_on_segment`], the same anchoring [`logical_connectivity`]
    /// applies to labels before computing net roots. Use this (not
    /// [`root_of`](Self::root_of)) for points that are not themselves wire
    /// endpoints, such as a Net/Global/Power label sitting mid-span, so a
    /// "same net" comparison agrees with [`build_netlist`] by construction
    /// (issue #388) instead of missing the interior tap.
    ///
    /// Anchor only against the segments this connectivity was **built from**.
    /// For net connectivity — anything derived from `sheet.wires` — that means
    /// wire segments and never buses: a bus is a member bundle, not a single
    /// net, `build_netlist` never anchors labels against buses either, and
    /// anchoring to a bus interior would make the caller more lenient than the
    /// netlist (D5.4). Bus runs are grouped by [`analyse_buses`](crate::analyse_buses),
    /// which keeps its own bus-segment index and never feeds bus segments into
    /// this connectivity; mixing the two is what D5.4 forbids.
    pub fn root_of_anchored(&mut self, p: &Point, segments: &[(Point, Point)]) -> Key {
        self.root_of_anchored_in(p, &SegmentIndex::new(segments))
    }

    /// [`root_of_anchored`](Self::root_of_anchored) against a prebuilt
    /// [`SegmentIndex`] — build the index once and reuse it across a loop of
    /// points instead of re-scanning every wire per point.
    pub fn root_of_anchored_in(&mut self, p: &Point, index: &SegmentIndex) -> Key {
        let pk = pt_key(p);
        anchor_point(&mut self.parent, pk, index);
        uf_find(&mut self.parent, pk)
    }

    /// The *logical* layer on top of the physical connectivity: anchor each
    /// label to the wire it sits on (endpoint or interior, via
    /// [`root_of_anchored`](Self::root_of_anchored)), then merge net roots that
    /// share a same-name label whose kind joins by name — `Global`, `Power`,
    /// local `Net`. Names join by [`net_join_key`] (surrounding whitespace
    /// dropped, #3682). `Hierarchical` is excluded: it binds to a parent sheet's
    /// pins, not to same-name peers, and is left to cross-sheet stitching.
    ///
    /// Labels arrive as plain `(position, kind, text)` tuples so consumers
    /// outside `signex-net` — which hold their own snapshot types, not a
    /// [`SchematicSheet`] — apply the *same* merge instead of re-deriving a
    /// geometry-only copy that reports more nets than [`build_netlist`] does
    /// (issues #388, #396, #404).
    ///
    /// Anchoring and merging are both unions and [`uf_union`] re-`find`s its
    /// operands, so a representative re-pointed by a later merge never leaks a
    /// stale root. Callers must still read every root *after* this returns.
    pub fn merge_named_labels<'a>(
        &mut self,
        labels: impl IntoIterator<Item = (Point, LabelType, &'a str)>,
        segments: &[(Point, Point)],
    ) {
        let index = SegmentIndex::new(segments);
        let mut name_root: HashMap<&'a str, Key> = HashMap::new();
        for (pos, kind, text) in labels {
            let root = self.root_of_anchored_in(&pos, &index);
            let Some(key) = net_join_key(text) else {
                continue;
            };
            if !label_joins_by_name(kind) {
                continue;
            }
            match name_root.get(key) {
                Some(&existing) => uf_union(&mut self.parent, root, existing),
                None => {
                    name_root.insert(key, root);
                }
            }
        }
    }

    /// Join nets by power-port name: every power-port pin carrying the same
    /// value is one net (issue #675), and a port also joins every same-name
    /// label of a kind [`label_joins_by_name`] accepts, local `Net` labels
    /// included (#4046). This is one sheet; the stitcher joins only ports and `Global`
    /// / `Power` labels across sheets, so a local label meets another sheet's
    /// port only through a same-name port on its own sheet. A port taps the
    /// net at its pin tip exactly like a component pin: no interior anchoring.
    /// Different-value ports that only touch never join (ADR-0002 D5.1); a wire
    /// endpoint, junction or label on the tip is an anchor and joins them.
    ///
    /// Call after [`merge_named_labels`](Self::merge_named_labels); read every
    /// root only after this returns.
    pub fn merge_power_ports<'a>(
        &mut self,
        ports: impl IntoIterator<Item = (Point, &'a str)>,
        labels: impl IntoIterator<Item = (Point, LabelType, &'a str)>,
        segments: &[(Point, Point)],
        junctions: &[Point],
    ) {
        let labels: Vec<(Point, LabelType, &'a str)> = labels.into_iter().collect();
        let label_points: Vec<Point> = labels.iter().map(|(p, _, _)| *p).collect();
        let ports: Vec<(Point, &'a str)> = ports
            .into_iter()
            .filter(|(_, v)| net_label_name(v).is_some())
            .collect();
        let conflicted = touching_port_conflicts(&ports, segments, junctions, &label_points);
        let joinable = ports
            .into_iter()
            .filter(|(pos, _)| !conflicted.contains(&pt_key(pos)));
        self.join_ports_by_name(joinable, labels, segments);
    }

    /// [`merge_power_ports`](Self::merge_power_ports) for ports already
    /// cleared of blank values and contact-only tips.
    fn join_ports_by_name<'a>(
        &mut self,
        ports: impl IntoIterator<Item = (Point, &'a str)>,
        labels: impl IntoIterator<Item = (Point, LabelType, &'a str)>,
        segments: &[(Point, Point)],
    ) {
        let index = SegmentIndex::new(segments);
        let mut name_root: HashMap<&'a str, Key> = HashMap::new();
        for (pos, kind, text) in labels {
            let Some(key) = net_join_key(text) else {
                continue;
            };
            if !label_joins_by_name(kind) {
                continue;
            }
            let root = self.root_of_anchored_in(&pos, &index);
            match name_root.get(key) {
                Some(&existing) => uf_union(&mut self.parent, root, existing),
                None => {
                    name_root.insert(key, root);
                }
            }
        }
        for (pos, value) in ports {
            let Some(key) = net_join_key(value) else {
                continue;
            };
            let root = uf_find(&mut self.parent, pt_key(&pos));
            match name_root.get(key) {
                Some(&existing) => uf_union(&mut self.parent, root, existing),
                None => {
                    name_root.insert(key, root);
                }
            }
        }
    }
}

/// The wire and junction uuids the net-colour flood should paint when the
/// user clicks a wire — every wire and junction electrically connected to
/// `target_wire`. Returned by [`flood_net_elements`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FloodElements {
    pub wires: Vec<Uuid>,
    pub junctions: Vec<Uuid>,
}

/// Every wire and junction on the same net as `target_wire`, for the
/// net-colour flood. Returns `None` when `target_wire` is not a wire in
/// `sheet`. Uses the same [`merged_connectivity`] as [`build_netlist`], so the
/// highlight follows the real net exactly — it can neither bleed across nets
/// (the old 0.01 mm-bucket over-merge) nor miss a T-junction the way the app's
/// previous inline union-find did, and it paints *every* wire on the net,
/// including a physically disjoint one joined only by a same-name label
/// (issue #404 — a physical-only flood contradicted the netlist it claims to
/// colour). The sheet is read with its Compile Masks applied, as
/// [`build_netlist`] reads it; a wire a mask takes out paints only itself.
pub fn flood_net_elements(sheet: &SchematicSheet, target_wire: Uuid) -> Option<FloodElements> {
    if !sheet.wires.iter().any(|w| w.uuid == target_wire) {
        return None;
    }
    let compiled = crate::directives::compile_masked(sheet);
    let sheet: &SchematicSheet = &compiled;
    let Some(target) = sheet.wires.iter().find(|w| w.uuid == target_wire) else {
        return Some(FloodElements {
            wires: vec![target_wire],
            junctions: Vec::new(),
        });
    };
    let mut conn = merged_connectivity(sheet);
    let root = conn.root_of(&target.start);
    let wires = sheet
        .wires
        .iter()
        .filter(|w| conn.root_of(&w.start) == root)
        .map(|w| w.uuid)
        .collect();
    let junctions = sheet
        .junctions
        .iter()
        .filter(|j| conn.root_of(&j.position) == root)
        .map(|j| j.uuid)
        .collect();
    Some(FloodElements { wires, junctions })
}

/// A std-map copy of the fully merged per-sheet union-find, for the tests that
/// compare against a std `HashMap`. Code reads the union-find through
/// [`logical_connectivity`] (or [`merged_sheet`]), whose every union completes
/// before any root is sampled.
#[cfg(test)]
pub(crate) fn merged_sheet_parent(sheet: &SchematicSheet) -> HashMap<Key, Key> {
    merged_connectivity(sheet).parent.into_iter().collect()
}

/// A sheet's fully merged union-find ([`logical_connectivity`]) with the
/// power ports that name a net ([`joinable_power_ports`]), derived together
/// so the wire geometry and the port conflicts are worked out once.
pub(crate) struct MergedSheet<'s> {
    pub(crate) parent: HashMap<Key, Key>,
    pub(crate) ports: Vec<(Point, &'s str, Uuid)>,
}

pub(crate) fn merged_sheet(sheet: &SchematicSheet) -> MergedSheet<'_> {
    let (segments, junctions) = wire_geometry(sheet);
    let ports = joinable_ports_in(sheet, &segments, &junctions);
    let conn = merged_from(sheet, &segments, &junctions, &ports);
    // A std copy: `build_netlist` hands `parent` to `harness::sample`, which takes
    // std's `HashMap`, and a test destructures `MergedSheet` into a closure typed
    // on it (build/tests/pin_contact_and_power.rs:224-226).
    MergedSheet {
        parent: conn.parent.into_iter().collect(),
        ports,
    }
}

/// The logical connectivity of `sheet`: wires and junctions plus the
/// same-name label and power-port merges, the nets [`build_netlist`] reports.
/// Two points share a net iff their [`SheetConnectivity::root_of`] agree.
#[must_use]
pub fn logical_connectivity(sheet: &SchematicSheet) -> SheetConnectivity {
    merged_connectivity(sheet)
}

/// The whole per-sheet topology a consumer must read to agree with
/// [`build_netlist`]: the physical [`SheetConnectivity`] core (wire endpoints +
/// junction T-merges) **plus** the logical same-name label merge on top. Every
/// on-sheet consumer — the netlist, the net-colour flood, and ERC across the
/// crate boundary — goes through this pair; deriving only the physical half is
/// the #404 defect (a consumer reports more nets than the netlist has).
///
/// (`Global` and `Power` also join *across* sheets by name — the cross-sheet
/// stitcher's job; here we only ever see one sheet.)
///
/// Wire-order independence (#402/#420): every union routes through the canonical
/// min-root `uf_union`, and the junction-less T-junction anchor is picked by
/// `anchor_point`'s integer-key `min_by_key` — so a T merges the same way
/// regardless of `sheet.wires` order, and the fix reaches every consumer through
/// this single derivation (ADR-0002 D2/D5.3).
fn merged_connectivity(sheet: &SchematicSheet) -> SheetConnectivity {
    let (segments, junctions) = wire_geometry(sheet);
    let ports = joinable_ports_in(sheet, &segments, &junctions);
    merged_from(sheet, &segments, &junctions, &ports)
}

/// [`merged_connectivity`] over the sheet's [`wire_geometry`] and its
/// joinable power `ports`, worked out once by the caller.
fn merged_from(
    sheet: &SchematicSheet,
    segments: &[(Point, Point)],
    junctions: &[Point],
    ports: &[(Point, &str, Uuid)],
) -> SheetConnectivity {
    let mut conn = SheetConnectivity::from_segments(segments, junctions);
    let labels = || {
        sheet
            .labels
            .iter()
            .map(|l| (l.position, l.label_type, l.text.as_str()))
    };
    conn.merge_named_labels(labels(), segments);
    let named_ports = ports.iter().map(|&(tip, value, _)| (tip, value));
    conn.join_ports_by_name(named_ports, labels(), segments);
    // Same-named harness entries of one bundle are one net (#1280).
    crate::harness::join_entry_nets(sheet, &mut conn.parent);
    conn
}

/// Group each sheet label under its merged net root, so the highest-priority
/// label can name the net. A label whose text reads as a bus name (`D[0..7]`)
/// still names a net here, exactly as before buses had members: whether a
/// bus-name label should be allowed to name a net at all is decided with
/// cross-sheet buses (#1049); until then ERC flags one that touches no bus.
/// `parent` must already be fully merged
/// ([`logical_connectivity`]).
pub(crate) fn collect_net_labels<'a, S: BuildHasher>(
    sheet: &'a SchematicSheet,
    parent: &mut HashMap<Key, Key, S>,
) -> HashMap<Key, Vec<&'a Label>> {
    let mut net_labels: HashMap<Key, Vec<&Label>> = HashMap::new();
    for lbl in &sheet.labels {
        let root = uf_find(parent, pt_key(&lbl.position));
        net_labels.entry(root).or_default().push(lbl);
    }
    net_labels
}

/// Project every connected component pin to world space and group it as a
/// [`Terminal`] under its net root. A pin counts only if something lands on its
/// tip (wire/junction/label/no-connect) — see [`ConnectedPoints`]. `parent` must
/// already be fully merged ([`logical_connectivity`]).
pub(crate) fn collect_terminals<S: BuildHasher>(
    sheet: &SchematicSheet,
    path: &InstancePath,
    parent: &mut HashMap<Key, Key, S>,
) -> HashMap<Key, Vec<Terminal>> {
    collect_terminals_at(sheet, path, parent)
        .into_iter()
        .map(|(root, found)| (root, found.into_iter().map(|(t, _)| t).collect()))
        .collect()
}

/// How a terminal names its pin: the pin number when present, else its name.
/// A pin that lists several pads (`1,10`, #4424) is one terminal per pad, so
/// each pad lands on the net.
pub(crate) fn terminal_pin_ids(lp: &signex_types::schematic::LibPin) -> Vec<String> {
    lp.pin
        .terminal_ids()
        .into_iter()
        .map(str::to_string)
        .collect()
}

/// [`collect_terminals`] with the world position of each pin's tip beside it.
pub(crate) fn collect_terminals_at<S: BuildHasher>(
    sheet: &SchematicSheet,
    path: &InstancePath,
    parent: &mut HashMap<Key, Key, S>,
) -> HashMap<Key, Vec<(Terminal, Point)>> {
    collect_terminals_by(sheet, path, parent, terminal_pin_ids)
}

/// [`collect_terminals_at`] with one terminal per pin: a pin listing several
/// pads (#4424) is its first pad, the id a moved pin goes by. For the net
/// signatures, which ask what a net contains, not which pads it reaches.
pub(crate) fn collect_pin_terminals_at<S: BuildHasher>(
    sheet: &SchematicSheet,
    path: &InstancePath,
    parent: &mut HashMap<Key, Key, S>,
) -> HashMap<Key, Vec<(Terminal, Point)>> {
    collect_terminals_by(sheet, path, parent, |lp| {
        vec![lp.pin.terminal_id().to_string()]
    })
}

fn collect_terminals_by<S: BuildHasher>(
    sheet: &SchematicSheet,
    path: &InstancePath,
    parent: &mut HashMap<Key, Key, S>,
    pin_ids: impl Fn(&signex_types::schematic::LibPin) -> Vec<String>,
) -> HashMap<Key, Vec<(Terminal, Point)>> {
    let gate = connected_points(sheet);
    let mut net_terms: HashMap<Key, Vec<(Terminal, Point)>> = HashMap::new();
    for sym in &sheet.symbols {
        let Some(lib_sym) = sheet.resolve_lib_symbol(sym) else {
            continue;
        };
        for (lp, world_pos) in pin_tips(&lib_sym, sym) {
            if !gate.contains(&world_pos) {
                continue;
            }
            let root = uf_find(parent, pt_key(&world_pos));
            let terms = net_terms.entry(root).or_default();
            for pin in pin_ids(lp) {
                let terminal = Terminal {
                    symbol: sym.uuid,
                    reference: sym.designator_in(path).to_string(),
                    pin,
                    occurrence: path.clone(),
                };
                terms.push((terminal, world_pos));
            }
        }
    }
    net_terms
}

/// Group each wire and junction uuid under its net root — the geometric
/// membership of the net (what the net-flood highlights and the ratsnest read).
/// Wires and junctions are kept in document order for determinism. `parent`
/// must already be fully merged ([`logical_connectivity`]).
pub(crate) fn collect_membership<S: BuildHasher>(
    sheet: &SchematicSheet,
    parent: &mut HashMap<Key, Key, S>,
) -> HashMap<Key, (Vec<Uuid>, Vec<Uuid>)> {
    let mut m: HashMap<Key, (Vec<Uuid>, Vec<Uuid>)> = HashMap::new();
    for w in &sheet.wires {
        let root = uf_find(parent, pt_key(&w.start));
        m.entry(root).or_default().0.push(w.uuid);
    }
    for j in &sheet.junctions {
        let root = uf_find(parent, pt_key(&j.position));
        m.entry(root).or_default().1.push(j.uuid);
    }
    // #402/#420 — membership must be a pure function of the partition, not of
    // `sheet.wires`/`sheet.junctions` iteration order, so `Net.wires` /
    // `Net.junctions` stay byte-identical under a wire-order permutation — the
    // same guarantee `terminals` already gets from its sort. Without this the
    // net-colour flood / ratsnest / PCB net assignment (ADR-0002 D3.1/D7, the
    // consumers of these fields) would diverge on a document reorder even
    // though `NetId`/`name`/`terminals` do not.
    for (wires, junctions) in m.values_mut() {
        wires.sort_unstable();
        junctions.sort_unstable();
    }
    m
}

/// Enforce net-name uniqueness in net order: the first net to claim a name
/// keeps it; any later net with the same name is renamed with a deterministic
/// `_<n>` suffix. This closes two ambiguities a bare projection leaves — two
/// electrically distinct nets sharing a label (e.g. two non-merging
/// `Hierarchical` labels of one name on a sheet), and an auto `N$k` colliding
/// with a user label spelt `N$k`.
///
/// The suffix starts at the net's own `id` (stable across builds) and bumps
/// past any name some net already carries, a user label on a later net
/// included, so a suffix never renames a net the user labelled. The result
/// is deterministic and itself collision-free. Both entry points —
/// [`build_netlist`] and the cross-sheet stitcher — run this same pass, so the
/// names they emit agree. Returns each base name that collided, in net order,
/// for callers that surface it (the stitcher's `NameCollision`); single-sheet
/// callers discard it.
pub(crate) fn dedup_net_names(nets: &mut [Net]) -> Vec<String> {
    let original: HashSet<String> = nets.iter().map(|n| n.name.clone()).collect();
    let mut used: HashSet<String> = HashSet::with_capacity(nets.len());
    let mut collided: Vec<String> = Vec::new();
    let mut reported: HashSet<String> = HashSet::new();
    for net in nets.iter_mut() {
        if used.insert(net.name.clone()) {
            continue;
        }
        if reported.insert(net.name.clone()) {
            collided.push(net.name.clone());
        }
        let base = net.name.clone();
        let mut n = net.id.0;
        let mut candidate = format!("{base}_{n}");
        while original.contains(&candidate) || !used.insert(candidate.clone()) {
            n += 1;
            candidate = format!("{base}_{n}");
        }
        net.name = candidate;
    }
    collided
}

/// Build the authoritative [`Netlist`] for a single schematic sheet.
///
/// Physical connectivity is [`SheetConnectivity`] — union-find over wire
/// endpoints, with junctions merging wires that meet (including a wire
/// terminating on another's interior, a T-junction, issue #107). On top of
/// that, same-name labels join nets **within this sheet**: same-name `Global`,
/// `Power` (power nets like `GND` / `VCC`), or local `Net` labels each merge
/// every group *on this sheet* carrying that name into one net. `Global` and
/// `Power` labels also connect by name *across* sheets, but that whole-design
/// stitching is the cross-sheet increment's job — `build_netlist` sees a single
/// sheet, so it realises only the on-sheet part. `Hierarchical` labels connect
/// to a parent sheet's pins rather than to same-name peers, so they too are
/// left to cross-sheet stitching.
///
/// Component pins are projected to world space and attached as [`Terminal`]s to
/// the net their tip lands on. Output is deterministic: nets are numbered
/// `1..=N` in sorted-root order and each net's terminals are sorted by
/// `(reference, pin)`.
pub fn build_netlist(sheet: &SchematicSheet) -> Netlist {
    netlist_with_roots(sheet).0
}

/// [`build_netlist`] and, for each point of `at`, the index in its `nets` of
/// the net the point sits on, by the same derivation: `None` when no net
/// holds it (nothing there, or a net no pin lands on). For a point of an item
/// on the sheet: a label's position, a power port's pin tip, a junction.
#[must_use]
pub fn build_netlist_at(sheet: &SchematicSheet, at: &[Point]) -> (Netlist, Vec<Option<usize>>) {
    let (netlist, roots, mut parent) = netlist_with_roots(sheet);
    let found = (at.iter())
        .map(|p| roots.binary_search(&uf_find(&mut parent, pt_key(p))).ok())
        .collect();
    (netlist, found)
}

/// [`build_netlist`] with each net's union-find root, sorted (a net's index
/// is its root's), and the merged union-find the roots belong to.
fn netlist_with_roots(sheet: &SchematicSheet) -> (Netlist, Vec<Key>, HashMap<Key, Key>) {
    // A Compile Mask takes what it covers out of the netlist (#2420).
    let compiled = crate::directives::compile_masked(sheet);
    let sheet: &SchematicSheet = &compiled;
    let MergedSheet { mut parent, ports } = merged_sheet(sheet);
    let net_labels = collect_net_labels(sheet, &mut parent);
    // Power-port symbols carry their net's global name like a `Power` label, so
    // a `GND` port names its net even without a `GND` label. Group by root.
    let mut power_by_root: HashMap<Key, Vec<String>> = HashMap::new();
    for (root, value, ..) in port_carriers(&ports, &mut parent) {
        power_by_root.entry(root).or_default().push(value);
    }
    let mut membership = collect_membership(sheet, &mut parent);
    let mut net_terms = collect_terminals(sheet, &InstancePath::root(), &mut parent);
    let harness_names = crate::harness::sample(sheet, &mut parent).names;

    // A net exists wherever at least one terminal lands. A label with no pins
    // is a dangling label — it carries no connectivity, so it forms no net.
    //
    // `NetId` is the position in this sorted root order, and an unlabelled net
    // is named `N$<id>` from it. The root is the minimum key of its class
    // (`uf::union` keeps the smaller), so the order is a pure function of the
    // partition — but it is still *geometry*-derived: move a wire and the ids
    // renumber. `net_name` is a persisted PCB field (on pads, tracks, zones),
    // so a future schematic → PCB net sync MUST match by terminal set, never
    // by these auto-generated names (issue #402).
    let mut roots: Vec<Key> = net_terms.keys().copied().collect();
    roots.sort_unstable();

    let mut nets: Vec<Net> = (roots.iter().copied())
        .enumerate()
        .map(|(idx, root)| {
            let id = NetId(idx as u32 + 1);
            let labels = net_labels.get(&root).map(Vec::as_slice).unwrap_or(&[]);
            let power_vals: Vec<&str> = power_by_root
                .get(&root)
                .map(|v| v.iter().map(String::as_str).collect())
                .unwrap_or_default();
            let selected = best_net_name(labels, &power_vals);
            // A label names a harness net; `<Type>.<Entry>` only stands in
            // for the auto name (#1280).
            let name = selected
                .map(|(_, t)| t)
                .or_else(|| harness_names.get(&root).cloned())
                .unwrap_or_else(|| format!("N${}", id.0));

            let (wires, junctions) = membership.remove(&root).unwrap_or_default();
            let mut terminals = net_terms.remove(&root).unwrap_or_default();
            terminals.sort_by(|a, b| {
                compare_references(&a.reference, &b.reference)
                    .then_with(|| compare_references(&a.pin, &b.pin))
            });

            Net {
                id,
                name,
                class: None,
                wires,
                junctions,
                terminals,
            }
        })
        .collect();

    // Two distinct nets may still carry the same name (e.g. same-name
    // `Hierarchical` labels that don't merge on one sheet, or an auto `N$k`
    // meeting a user label of that spelling). Rename the later one.
    dedup_net_names(&mut nets);

    let mut netlist = Netlist { nets };
    crate::directives::apply_directive_classes(sheet, &mut netlist);
    (netlist, roots, parent)
}

#[cfg(test)]
mod tests;
