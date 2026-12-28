//! Signal harness connectivity (#1280): a harness wire carries every entry of
//! its type at once; this module turns per-sheet bundles (a union-find by
//! [`pt_key`]) into ordinary nets. A sheet with no harness takes none of these
//! steps. Bundles, nesting and naming: `docs/SIGNAL_HARNESSES.md`,
//! "Connectivity".

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::BuildHasher;

use signex_types::schematic::{LabelType, Point, SchematicSheet, normalize_port_name};
use uuid::Uuid;

use crate::build::{SegmentIndex, pt_key};
use crate::uf::{Key, find, union};

mod global;
pub(crate) use global::global_peer_paths;

/// A harness-typed sheet entry lying on a bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessSheetEntry {
    pub sheet_symbol: Uuid,
    pub pin: Uuid,
    pub name: String,
    pub harness_type: String,
}

/// A Hierarchical or Global label lying on a harness wire: the port a parent
/// sheet's harness-typed entry of the same name binds to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessPort {
    pub label: Uuid,
    pub name: String,
    /// The label's kind: a Global port also joins every same-named Global
    /// port of the project (#4374), a Hierarchical one only its parent's
    /// typed entry.
    pub label_type: LabelType,
}

/// One connected harness of a sheet.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HarnessBundle {
    /// Every harness type its connectors and typed sheet entries carry,
    /// sorted. Two or more is a type conflict.
    pub types: Vec<String>,
    /// Its connectors, in sheet order.
    pub connectors: Vec<Uuid>,
    pub sheet_entries: Vec<HarnessSheetEntry>,
    pub ports: Vec<HarnessPort>,
    pub wires: Vec<Uuid>,
    /// The entry names the bundle's connectors carry, in first-seen order.
    pub entry_names: Vec<String>,
    /// Whether the bundle hangs off an entry of another connector (nested).
    pub nested: bool,
    /// Every leaf signal its connectors carry, nested entries expanded.
    pub leaves: Vec<HarnessLeaf>,
}

/// One leaf signal a connector carries, by the path connectivity joins on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessLeaf {
    pub connector: Uuid,
    /// The connector's own entry the leaf runs through.
    pub entry: Uuid,
    /// Entry names from the connector down: `["UART", "TX"]`.
    pub path: Vec<String>,
}

impl HarnessLeaf {
    /// The path as connectivity compares it: `UART.TX`.
    #[must_use]
    pub fn dotted(&self) -> String {
        self.path.join(".")
    }

    /// Whether the leaf is the connector's own entry, not a nested one.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        self.path.len() == 1
    }
}

impl HarnessBundle {
    /// The type the bundle's net names use: the first of [`Self::types`].
    pub fn net_type(&self) -> Option<&str> {
        self.types.first().map(String::as_str)
    }

    /// Whether the bundle only passes a harness on: a harness port and a
    /// harness-typed sheet entry, no connector. Its signals are the far
    /// sides', carried through it.
    #[must_use]
    pub fn passes_through(&self) -> bool {
        passes_through(
            !self.connectors.is_empty(),
            !self.ports.is_empty(),
            !self.sheet_entries.is_empty(),
            self.nested,
        )
    }
}

/// The one pass-through rule, shared by [`HarnessBundle::passes_through`]
/// and the stitcher's [`Carry`]: inferred, never stored.
fn passes_through(
    has_connector: bool,
    has_port: bool,
    has_sheet_entry: bool,
    nested: bool,
) -> bool {
    !has_connector && !nested && has_port && has_sheet_entry
}

/// The harness union-find of one sheet.
struct Topology<'a> {
    sheet: &'a SchematicSheet,
    parent: HashMap<Key, Key>,
    index: SegmentIndex,
}

impl<'a> Topology<'a> {
    fn new(sheet: &'a SchematicSheet) -> Self {
        let segments: Vec<(Point, Point)> = sheet
            .harness
            .wires
            .iter()
            .map(|w| (w.start, w.end))
            .collect();
        let index = SegmentIndex::new(&segments);
        let mut topo = Self {
            sheet,
            parent: HashMap::new(),
            index,
        };
        for (start, end) in &segments {
            union(&mut topo.parent, pt_key(start), pt_key(end));
        }
        // A harness wire ending on another one joins it (a T contact needs no
        // dot: a bundle is typed, never two nets crossing).
        for (start, end) in &segments {
            topo.attach(*start);
            topo.attach(*end);
        }
        for c in &sheet.harness.connectors {
            topo.attach(c.tip_point());
        }
        for (_, at) in typed_entries(sheet) {
            topo.attach(at);
        }
        for label in port_labels(sheet) {
            if topo.index.contains(pt_key(&label.position)) {
                topo.attach(label.position);
            }
        }
        topo
    }

    /// Make `p` a node and join it to every harness wire it lies on.
    fn attach(&mut self, p: Point) {
        let pk = pt_key(&p);
        find(&mut self.parent, pk);
        let on: Vec<Key> = self.index.containing(pk).map(|(a, _)| a).collect();
        for a in on {
            union(&mut self.parent, pk, a);
        }
    }

    /// The bundle `p` touches: a node of the union-find, or a point on a
    /// harness wire.
    fn class_at(&mut self, p: Point) -> Option<Key> {
        let pk = pt_key(&p);
        if self.parent.contains_key(&pk) {
            return Some(find(&mut self.parent, pk));
        }
        let (a, _) = self.index.containing(pk).next()?;
        Some(find(&mut self.parent, a))
    }

    fn tip_class(&mut self, connector: usize) -> Key {
        let tip = self.sheet.harness.connectors[connector].tip_point();
        find(&mut self.parent, pt_key(&tip))
    }

    /// Whether a connector's tip lies on the bundle `class`.
    fn has_connector(&mut self, class: Key) -> bool {
        (0..self.sheet.harness.connectors.len()).any(|ci| self.tip_class(ci) == class)
    }

    /// The bundle nested at entry `entry` of connector `connector`, if its
    /// point touches a bundle other than the connector's own.
    fn nested_at(&mut self, connector: usize, entry: usize) -> Option<Key> {
        let own = self.tip_class(connector);
        let at = self.sheet.harness.connectors[connector].entry_point(entry);
        self.class_at(at).filter(|class| *class != own)
    }

    /// Every leaf signal of the bundle `class`: `(path, net point)`, each
    /// entry's per [`entry_leaves`](Self::entry_leaves).
    fn leaves(&mut self, class: Key, seen: &mut HashSet<Key>) -> Vec<(Vec<String>, Key)> {
        let mut out = Vec::new();
        if !seen.insert(class) {
            return out;
        }
        for ci in 0..self.sheet.harness.connectors.len() {
            if self.tip_class(ci) != class {
                continue;
            }
            for ei in 0..self.sheet.harness.connectors[ci].entries.len() {
                out.extend(self.entry_leaves(ci, ei, seen));
            }
        }
        out
    }

    /// The leaves entry `entry` of connector `connector` contributes, each
    /// path led by the entry's name: its nested bundle's leaves, or the entry
    /// itself at its own point when it nests no bundle or one with no leaves.
    /// The one rule [`leaves`](Self::leaves) and
    /// [`connector_leaves`](Self::connector_leaves) share.
    fn entry_leaves(
        &mut self,
        connector: usize,
        entry: usize,
        seen: &mut HashSet<Key>,
    ) -> Vec<(Vec<String>, Key)> {
        let name = self.sheet.harness.connectors[connector].entries[entry]
            .name
            .clone();
        let nested = match self.nested_at(connector, entry) {
            Some(sub) => self.leaves(sub, seen),
            None => Vec::new(),
        };
        if nested.is_empty() {
            let at = self.sheet.harness.connectors[connector].entry_point(entry);
            return vec![(vec![name], pt_key(&at))];
        }
        nested
            .into_iter()
            .map(|(mut path, key)| {
                path.insert(0, name.clone());
                (path, key)
            })
            .collect()
    }

    /// The leaves of every connector on the bundle `class`, each tied to the
    /// connector's own entry ([`entry_leaves`](Self::entry_leaves)).
    fn connector_leaves(&mut self, class: Key) -> Vec<HarnessLeaf> {
        let mut out = Vec::new();
        for ci in 0..self.sheet.harness.connectors.len() {
            if self.tip_class(ci) != class {
                continue;
            }
            let connector = self.sheet.harness.connectors[ci].uuid;
            for ei in 0..self.sheet.harness.connectors[ci].entries.len() {
                let entry = self.sheet.harness.connectors[ci].entries[ei].uuid;
                let seen = &mut HashSet::from([class]);
                for (path, _) in self.entry_leaves(ci, ei, seen) {
                    out.push(HarnessLeaf {
                        connector,
                        entry,
                        path,
                    });
                }
            }
        }
        out
    }

    /// Every bundle class some entry nests.
    fn nested_classes(&mut self) -> HashSet<Key> {
        let mut out = HashSet::new();
        for ci in 0..self.sheet.harness.connectors.len() {
            for ei in 0..self.sheet.harness.connectors[ci].entries.len() {
                if let Some(sub) = self.nested_at(ci, ei) {
                    out.insert(sub);
                }
            }
        }
        out
    }

    /// The type of the bundle `class`: its connectors' and typed entries'
    /// types, sorted.
    fn types_of(&mut self, class: Key) -> Vec<String> {
        let mut types = BTreeSet::new();
        for ci in 0..self.sheet.harness.connectors.len() {
            if self.tip_class(ci) == class {
                types.insert(self.sheet.harness.connectors[ci].harness_type.clone());
            }
        }
        for (ty, at) in typed_entries(self.sheet) {
            if self.class_at(at) == Some(class) {
                types.insert(ty.to_string());
            }
        }
        types.into_iter().filter(|t| !t.trim().is_empty()).collect()
    }

    /// Every top-level bundle class, in a stable order.
    fn top_classes(&mut self) -> Vec<Key> {
        let nested = self.nested_classes();
        let mut classes = BTreeSet::new();
        for ci in 0..self.sheet.harness.connectors.len() {
            classes.insert(self.tip_class(ci));
        }
        for (_, at) in typed_entries(self.sheet) {
            if let Some(class) = self.class_at(at) {
                classes.insert(class);
            }
        }
        classes
            .into_iter()
            .filter(|c| !nested.contains(c))
            .collect()
    }
}

/// Every harness-typed sheet entry of `sheet` as `(type, point)`.
fn typed_entries(sheet: &SchematicSheet) -> Vec<(&str, Point)> {
    sheet
        .child_sheets
        .iter()
        .flat_map(|cs| cs.pins.iter())
        .filter_map(|p| sheet.harness.entry_type(p.uuid).map(|t| (t, p.position)))
        .collect()
}

/// The labels that can be harness ports: Hierarchical and Global.
fn port_labels(sheet: &SchematicSheet) -> impl Iterator<Item = &signex_types::schematic::Label> {
    sheet
        .labels
        .iter()
        .filter(|l| matches!(l.label_type, LabelType::Hierarchical | LabelType::Global))
}

/// The leaves of a bundle grouped by path, paths joined with `.`.
fn by_path(leaves: Vec<(Vec<String>, Key)>) -> BTreeMap<String, Vec<Key>> {
    let mut out: BTreeMap<String, Vec<Key>> = BTreeMap::new();
    for (path, key) in leaves {
        out.entry(path.join(".")).or_default().push(key);
    }
    out
}

/// Every leaf entry point of `sheet`'s bundles, mapped to the least entry
/// point it is joined to: same-path entries of one bundle are one set, and
/// sets sharing a point are one, and so are the same-path leaves of Global
/// ports of one name (`global`, #4374). Empty for a sheet without
/// connectors. The one rule [`join_entry_nets`] and the incremental derive (#2657) read.
pub(crate) fn entry_joins(sheet: &SchematicSheet) -> HashMap<Key, Key> {
    let mut joins: HashMap<Key, Key> = HashMap::new();
    if sheet.harness.connectors.is_empty() {
        return joins;
    }
    let mut topo = Topology::new(sheet);
    for class in topo.top_classes() {
        let leaves = topo.leaves(class, &mut HashSet::new());
        for keys in by_path(leaves).into_values() {
            let Some((&first, rest)) = keys.split_first() else {
                continue;
            };
            find(&mut joins, first);
            for &k in rest {
                union(&mut joins, first, k);
            }
        }
    }
    // Same-named Global ports join leaf by leaf, across bundles (#4374).
    global::join_global_ports(&mut topo, &mut joins);
    let keys: Vec<Key> = joins.keys().copied().collect();
    keys.into_iter().map(|k| (k, find(&mut joins, k))).collect()
}

/// Join, in the net union-find `parent`, the nets wired to same-path entries
/// of every bundle of `sheet`. A sheet without harness objects is left as it
/// is. The one call [`crate::build`]'s per-sheet derivation makes.
pub(crate) fn join_entry_nets<S: BuildHasher>(
    sheet: &SchematicSheet,
    parent: &mut HashMap<Key, Key, S>,
) {
    HarnessEntryJoins::of_sheet(sheet).join_into(parent);
}

/// A sheet's harness joins ([`entry_joins`]) for a consumer that builds its
/// own [`SheetConnectivity`](crate::SheetConnectivity): ERC joins them with
/// [`join_harness_entries`](crate::SheetConnectivity::join_harness_entries),
/// so it joins the entries the netlist joins (#4374).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HarnessEntryJoins(Vec<(Key, Key)>);

impl HarnessEntryJoins {
    /// The joins of `sheet`; none for a sheet without connectors.
    #[must_use]
    pub fn of_sheet(sheet: &SchematicSheet) -> Self {
        let mut joins: Vec<(Key, Key)> = entry_joins(sheet).into_iter().collect();
        joins.sort_unstable();
        Self(joins)
    }

    /// Join each entry point with the one it is joined to in `parent`.
    pub(crate) fn join_into<S: BuildHasher>(&self, parent: &mut HashMap<Key, Key, S>) {
        for &(key, join) in &self.0 {
            union(parent, key, join);
        }
    }
}

/// The leaves of one bundle as `(path, net root)`, sampled from `parent`.
pub(crate) type Leaves = Vec<(String, Key)>;

/// What the netlist reads from a sheet's harnesses, sampled after every
/// level-1 union.
#[derive(Debug, Default)]
pub(crate) struct SheetHarnessNets {
    /// Net root -> its compiled name `<Type>.<path>`, the name a net takes
    /// when no label names it.
    pub(crate) names: HashMap<Key, String>,
    /// Per `child_sheets` entry: each harness-typed sheet entry on a bundle
    /// with leaves.
    pub(crate) pins: Vec<Vec<BundleEnd>>,
    /// Each harness port on a bundle with leaves.
    pub(crate) ports: Vec<BundleEnd>,
    /// The Global ones of `ports` (#4374): they join by name project-wide.
    pub(crate) global_ports: Vec<BundleEnd>,
    /// The bundles that only pass a harness on; their ports and typed
    /// entries are listed here, not in `pins` / `ports`.
    pub(crate) carries: Vec<Carry>,
}

/// A typed sheet entry or a harness port where a harness leaves its sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BundleEnd {
    /// The entry's or port's name.
    pub(crate) name: String,
    /// The port's label; `None` for a typed sheet entry.
    pub(crate) label: Option<Uuid>,
    /// The bundle it lies on, by its union-find class.
    pub(crate) bundle: Key,
    /// The bundle's leaves.
    pub(crate) leaves: Leaves,
}

/// A bundle that passes a harness on (#2657): it has no nets of its own, so
/// the stitcher joins, path by path, every side it meets through it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Carry {
    /// `(child_sheets index, entry name)` of each typed sheet entry on it.
    pub(crate) pins: Vec<(usize, String)>,
    /// The name of each harness port on it.
    pub(crate) ports: Vec<String>,
    /// The names of the Global ones of `ports` (#4374).
    pub(crate) global_ports: Vec<String>,
}

/// Sample `sheet`'s harness nets from the fully merged net union-find
/// `parent`. Empty for a sheet without harness objects.
pub(crate) fn sample(sheet: &SchematicSheet, parent: &mut HashMap<Key, Key>) -> SheetHarnessNets {
    let mut out = SheetHarnessNets {
        pins: vec![Vec::new(); sheet.child_sheets.len()],
        ..Default::default()
    };
    if sheet.harness.connectors.is_empty() && sheet.harness.wires.is_empty() {
        return out;
    }
    let mut topo = Topology::new(sheet);
    for class in topo.top_classes() {
        let Some(ty) = topo.types_of(class).into_iter().next() else {
            continue;
        };
        for (path, root) in root_leaves(&mut topo, class, parent) {
            let name = format!("{ty}.{path}");
            let slot = out.names.entry(root).or_insert_with(|| name.clone());
            if name < *slot {
                *slot = name;
            }
        }
    }
    let nested = topo.nested_classes();
    // Connector-less bundles: a carry when it has a port and a typed entry,
    // or two typed entries of one type (#4061).
    let mut carries: BTreeMap<Key, Carry> = BTreeMap::new();
    let mut carry_types: BTreeMap<Key, BTreeSet<&str>> = BTreeMap::new();
    for (index, cs) in sheet.child_sheets.iter().enumerate() {
        for pin in &cs.pins {
            let Some(ty) = sheet.harness.entry_type(pin.uuid) else {
                continue;
            };
            let (Some(name), Some(class)) =
                (normalize_port_name(&pin.name), topo.class_at(pin.position))
            else {
                continue;
            };
            if !topo.has_connector(class) && !nested.contains(&class) {
                let carry = carries.entry(class).or_default();
                carry.pins.push((index, name.to_string()));
                carry_types.entry(class).or_default().insert(ty);
                continue;
            }
            out.pins[index].push(BundleEnd {
                name: name.to_string(),
                label: None,
                bundle: class,
                leaves: root_leaves(&mut topo, class, parent),
            });
        }
    }
    for label in port_labels(sheet) {
        if !topo.index.contains(pt_key(&label.position)) {
            continue;
        }
        let (Some(name), Some(class)) = (label.port_name(), topo.class_at(label.position)) else {
            continue;
        };
        let global = label.label_type == LabelType::Global;
        if !topo.has_connector(class) && !nested.contains(&class) {
            let carry = carries.entry(class).or_default();
            carry.ports.push(name.to_string());
            if global {
                carry.global_ports.push(name.to_string());
            }
            continue;
        }
        let end = BundleEnd {
            name: name.to_string(),
            label: Some(label.uuid),
            bundle: class,
            leaves: root_leaves(&mut topo, class, parent),
        };
        if global {
            out.global_ports.push(end.clone());
        }
        out.ports.push(end);
    }
    // A connector-less bundle that is not a carry has no leaves, so it joins
    // nothing either way.
    out.carries = carries
        .into_iter()
        .filter(|(class, c)| {
            passes_through(false, !c.ports.is_empty(), !c.pins.is_empty(), false)
                || joins_typed_entries(c, carry_types.get(class))
        })
        .map(|(_, c)| c)
        .collect();
    out
}

/// Whether a connector-less bundle with no port joins the typed sheet
/// entries on it (#4061): two or more, all of one harness type. Their
/// children's harnesses then join by entry path through it. Entries of two
/// types are not joined; ERC's type conflict names both.
fn joins_typed_entries(carry: &Carry, types: Option<&BTreeSet<&str>>) -> bool {
    carry.ports.is_empty() && carry.pins.len() >= 2 && types.is_some_and(|t| t.len() == 1)
}

/// The leaves of the bundle `class` as `(path, net root)`, sorted.
fn root_leaves(topo: &mut Topology<'_>, class: Key, parent: &mut HashMap<Key, Key>) -> Leaves {
    let mut leaves: Leaves = Vec::new();
    for (path, keys) in by_path(topo.leaves(class, &mut HashSet::new())) {
        for k in keys {
            leaves.push((path.clone(), find(parent, k)));
        }
    }
    leaves.sort();
    leaves.dedup();
    leaves
}

/// Join, in the project's level-2 union-find, each harness-typed sheet entry
/// with the same-named harness port of its child, leaf by leaf of the same
/// path. `edges` are the stitcher's `(parent occurrence, sheet symbol index,
/// child occurrence)`; `harness_of` reads an occurrence's sampled harness.
/// A sheet that only passes the harness on joins the sides it meets
/// ([`join_through_carries`]). `occurrences` is how many there are: a Global
/// harness port joins the same-named ones of all of them, edge or not.
pub(crate) fn join_across_sheets<'a>(
    l2: &mut HashMap<(usize, Key), (usize, Key)>,
    edges: &[(usize, usize, usize)],
    occurrences: usize,
    harness_of: impl Fn(usize) -> &'a SheetHarnessNets,
) {
    for &(parent_occ, cs_index, child_occ) in edges {
        let Some(pins) = harness_of(parent_occ).pins.get(cs_index) else {
            continue;
        };
        let ports = &harness_of(child_occ).ports;
        for pin in pins {
            for port in ports.iter().filter(|port| port.name == pin.name) {
                for (path, pr) in &pin.leaves {
                    for (_, cr) in port.leaves.iter().filter(|(p, _)| p == path) {
                        union(l2, (parent_occ, *pr), (child_occ, *cr));
                    }
                }
            }
        }
    }
    join_through_carries(l2, edges, occurrences, &harness_of);
}

/// One carry of one occurrence: `(occurrence, index in its carries)`.
type CarryId = (usize, usize);

/// The end one side brings to a carry: `(occurrence, end)`.
pub(crate) type Side<'a> = (usize, &'a BundleEnd);

/// The net roots a carried harness joins, per harness path.
type PathRoots<'a> = BTreeMap<&'a str, Vec<(usize, Key)>>;

/// Join every side a chain of carries meets ([`carry_chains`]): the sides'
/// leaves of the same path are one net.
fn join_through_carries<'a>(
    l2: &mut HashMap<(usize, Key), (usize, Key)>,
    edges: &[(usize, usize, usize)],
    occurrences: usize,
    harness_of: &impl Fn(usize) -> &'a SheetHarnessNets,
) {
    for sides in carry_chains(edges, occurrences, harness_of).into_values() {
        // Path -> the net roots of that path, in a fixed order.
        let mut paths: PathRoots<'_> = BTreeMap::new();
        for (_, (occ, end)) in sides {
            for (path, root) in &end.leaves {
                paths.entry(path.as_str()).or_default().push((occ, *root));
            }
        }
        for nodes in paths.values() {
            let Some((&first, rest)) = nodes.split_first() else {
                continue;
            };
            for &node in rest {
                union(l2, first, node);
            }
        }
    }
}

/// Every side a chain of carries meets, by chain, each with the carry it is
/// attached to (#2657). Carries that face each other across an edge are one
/// carry; each side with leaves (a parent's typed entry or a child's port on
/// a bundle with connectors) is attached to it. A Global port's name is one
/// more node of the chains (#4374): every carry and every side holding that
/// name meets there. The one rule the netlist and ERC's Global port check
/// read.
pub(crate) fn carry_chains<'a>(
    edges: &[(usize, usize, usize)],
    occurrences: usize,
    harness_of: &impl Fn(usize) -> &'a SheetHarnessNets,
) -> BTreeMap<CarryId, Vec<(CarryId, Side<'a>)>> {
    let mut chains: HashMap<CarryId, CarryId> = HashMap::new();
    let mut sides: Vec<(CarryId, Side<'a>)> = Vec::new();
    for &(parent_occ, cs_index, child_occ) in edges {
        let up = harness_of(parent_occ);
        let down = harness_of(child_occ);
        let up_carries = carry_pins(up, cs_index);
        let down_carries = carry_ports(down);
        for &(ci, name) in &up_carries {
            for &(cj, _) in down_carries.iter().filter(|(_, n)| *n == name) {
                union(&mut chains, (parent_occ, ci), (child_occ, cj));
            }
            for port in down.ports.iter().filter(|port| port.name == name) {
                sides.push(((parent_occ, ci), (child_occ, port)));
            }
        }
        let Some(pins) = up.pins.get(cs_index) else {
            continue;
        };
        for &(cj, name) in &down_carries {
            for pin in pins.iter().filter(|pin| pin.name == name) {
                sides.push(((child_occ, cj), (parent_occ, pin)));
            }
        }
    }
    global::join_global_names(&mut chains, &mut sides, occurrences, harness_of);
    let mut out: BTreeMap<CarryId, Vec<(CarryId, Side<'a>)>> = BTreeMap::new();
    for (carry, side) in sides {
        out.entry(find(&mut chains, carry))
            .or_default()
            .push((carry, side));
    }
    out
}

/// `(carry index, entry name)` of each carry's typed entry on the sheet
/// symbol `cs_index`.
fn carry_pins(h: &SheetHarnessNets, cs_index: usize) -> Vec<(usize, &str)> {
    h.carries
        .iter()
        .enumerate()
        .flat_map(|(i, c)| {
            c.pins
                .iter()
                .filter(move |(cs, _)| *cs == cs_index)
                .map(move |(_, name)| (i, name.as_str()))
        })
        .collect()
}

/// `(carry index, port name)` of each carry's harness port.
fn carry_ports(h: &SheetHarnessNets) -> Vec<(usize, &str)> {
    h.carries
        .iter()
        .enumerate()
        .flat_map(|(i, c)| c.ports.iter().map(move |name| (i, name.as_str())))
        .collect()
}

/// Every bundle of `sheet`, top-level and nested, for ERC and the editor.
/// Empty for a sheet without harness objects.
pub fn harness_bundles(sheet: &SchematicSheet) -> Vec<HarnessBundle> {
    let h = &sheet.harness;
    if h.connectors.is_empty() && h.wires.is_empty() {
        return Vec::new();
    }
    let mut topo = Topology::new(sheet);
    let nested = topo.nested_classes();
    let mut bundles: BTreeMap<Key, HarnessBundle> = BTreeMap::new();
    for (ci, c) in h.connectors.iter().enumerate() {
        let class = topo.tip_class(ci);
        let b = bundles.entry(class).or_default();
        b.connectors.push(c.uuid);
        for e in &c.entries {
            if !b.entry_names.contains(&e.name) {
                b.entry_names.push(e.name.clone());
            }
        }
    }
    for w in &h.wires {
        let class = find(&mut topo.parent, pt_key(&w.start));
        bundles.entry(class).or_default().wires.push(w.uuid);
    }
    for cs in &sheet.child_sheets {
        for pin in &cs.pins {
            let Some(ty) = h.entry_type(pin.uuid) else {
                continue;
            };
            let Some(class) = topo.class_at(pin.position) else {
                continue;
            };
            bundles
                .entry(class)
                .or_default()
                .sheet_entries
                .push(HarnessSheetEntry {
                    sheet_symbol: cs.uuid,
                    pin: pin.uuid,
                    name: pin.name.trim().to_string(),
                    harness_type: ty.to_string(),
                });
        }
    }
    for label in port_labels(sheet) {
        if !topo.index.contains(pt_key(&label.position)) {
            continue;
        }
        let (Some(name), Some(class)) = (label.port_name(), topo.class_at(label.position)) else {
            continue;
        };
        bundles.entry(class).or_default().ports.push(HarnessPort {
            label: label.uuid,
            name: name.to_string(),
            label_type: label.label_type,
        });
    }
    let classes: Vec<Key> = bundles.keys().copied().collect();
    for class in classes {
        let types = topo.types_of(class);
        let leaves = topo.connector_leaves(class);
        if let Some(b) = bundles.get_mut(&class) {
            b.types = types;
            b.nested = nested.contains(&class);
            b.leaves = leaves;
        }
    }
    bundles.into_values().collect()
}

/// Whether `p` lies on a harness wire of `sheet` (end or interior), so a
/// sheet entry or label there is joined by the harness, not left floating.
pub fn on_harness(sheet: &SchematicSheet, p: &Point) -> bool {
    harness_segments_touch(sheet.harness.wires.iter().map(|w| (w.start, w.end)), p)
}

/// [`on_harness`] over plain segments, for a caller holding its own copy.
pub fn harness_segments_touch(
    segments: impl IntoIterator<Item = (Point, Point)>,
    p: &Point,
) -> bool {
    let pk = pt_key(p);
    segments
        .into_iter()
        .any(|(a, b)| crate::build::point_on_segment(pk, pt_key(&a), pt_key(&b)))
}

/// One entry the far side of a harness expects and this side lacks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessMismatch {
    /// The connector on this side.
    pub connector: Uuid,
    /// The entry of this side that stands where the expected one should
    /// (an entry the far side lacks), when there is one.
    pub entry: Option<Uuid>,
    /// That entry's name.
    pub has: Option<String>,
    /// The entry the far side carries and this side lacks.
    pub expects: String,
}

/// The entries `far` carries that the connector `entries` (`(uuid, name)`)
/// lacks, each paired, in order, with an entry of this side that `far`
/// lacks. Empty when both carry the same names.
pub fn harness_mismatches(
    connector: Uuid,
    entries: &[(Uuid, String)],
    far: &[String],
) -> Vec<HarnessMismatch> {
    let mut extra = entries.iter().filter(|(_, n)| !far.contains(n));
    far.iter()
        .filter(|name| !entries.iter().any(|(_, n)| n == *name))
        .map(|expects| {
            let has = extra.next();
            HarnessMismatch {
                connector,
                entry: has.map(|(id, _)| *id),
                has: has.map(|(_, n)| n.clone()),
                expects: expects.clone(),
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "harness_tests.rs"]
mod tests;
