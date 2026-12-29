//! Cross-sheet netlist stitching — [`build_project_netlist`] (ADR-0002 D8,
//! A3.1 increment 2c; re-keyed by resolved path in #466).
//!
//! A schematic project is a [`ProjectGraph`]: every sheet keyed by an opaque,
//! caller-resolved [`SheetKey`], plus a per-parent resolution map from each
//! `ChildSheet.filename` string to the child's key. [`assemble`] resolves
//! every reference against its own parent's directory and keys the sheets
//! before the graph reaches the stitcher; the stitcher never joins paths,
//! normalizes separators, or folds case; it only compares keys. This module
//! walks the hierarchy from
//! `graph.roots` and derives one [`Netlist`] for the whole design, on top of
//! the same per-sheet analysis [`build_netlist`](crate::build_netlist) uses —
//! so one root with an empty `resolved` map is byte-identical to
//! `build_netlist(root)`.
//!
//! **Multi-root / flat-stitch traversal (#430):** `graph.roots` is walked as
//! ordered by `root_order::order_roots`, each root an independent top-level
//! page — own subtree, own cycle-detection path, own name-chain seed; a peer
//! of the first root, not nested under it. A root already reached as an
//! earlier root's child is skipped rather than walked twice, so a declared
//! page that another page also references contributes exactly one occurrence
//! whichever way the two are named (#540). This is what lets a flat,
//! multi-page project — several sibling sheets, none referencing any other,
//! which is what `Add Existing Sheet` produces — stitch into one netlist
//! instead of leaving every page but the first out of it.
//!
//! Two-level union-find: **level 1** is the per-sheet derivation (wires,
//! junctions, on-sheet label merge) plus sheet-pin anchoring; **level 2** joins
//! the resulting per-occurrence net roots across the project by three rules —
//! same-name Global/Power labels, power-port symbols as global name carriers,
//! and sheet-pin ↔ child-label binding. These rules run over *every*
//! occurrence regardless of which root's subtree it came from, so cross-page
//! merging for a flat project falls out of the existing machinery unchanged —
//! no new net model. Structural problems are reported as [`StitchIssue`]s
//! in-band; the netlist is always produced, deterministically.

use std::collections::{HashMap, HashSet};

use signex_types::designator::compare_references;
use signex_types::net::{Net, NetId, Netlist, Terminal};
use signex_types::project::ChannelNaming;
use signex_types::schematic::{
    ChannelOccurrence, InstancePath, Label, LabelType, Point, SchematicSheet, net_join_key,
    normalize_port_name,
};
use uuid::Uuid;

use crate::build::name_choice::net_name_choice;
use crate::build::{
    MergedSheet, POWER_PORT_PRIORITY, SegmentIndex, anchor_point, collect_membership,
    collect_net_labels, collect_terminals_at, dedup_net_names, label_priority, merged_sheet,
    port_carriers, pt_key,
};
use crate::uf::{Key, find as uf_find, union as uf_union};

pub mod assemble;
mod buses;
mod channels;
#[cfg(test)]
mod channels_tests;
mod components;
mod cross_refs;
mod designators;
mod harness_peers;
mod members;
mod name_changes;
mod names;
mod net_index;
mod regroups;
mod root_order;
mod saved_naming;
mod sheet_numbers;
mod stitch_graph;

use stitch_graph::StitchGraph;

pub use channels::{ChannelDesignators, EntryBuses, channel_uuid};
pub(crate) use channels::{CompiledOccurrence, compiled_occurrences};
pub use components::{ComponentPin, ComponentReport, PlacedPin, PlacedSymbol, UnconnectedPin};
pub use cross_refs::{CrossRefPartner, PortCrossRef};
pub use harness_peers::global_harness_peer_paths;
pub use members::{NetMember, NetMemberKind, NetMembers};
pub use name_changes::{
    ProjectNetChange, project_name_changes, project_name_changes_as_written,
    project_name_changes_named,
};
pub use names::{MultiNamedNet, NetNameSource, multi_named_nets_named};
pub use net_index::{HoverPin, NetAnchor, NetHover, NetIndex, is_auto_name};
pub use regroups::{NetJoin, NetRegroups, NetSplit, project_net_regroups};
pub use saved_naming::naming_for_design;

pub use designators::instance_entry_designators;
pub use sheet_numbers::{
    NumberingIssue, PagePlacement, SheetNumbering, SheetPage, number_issues, parse_page_number,
    sheet_numbering, with_page_number,
};

/// Opaque, host-neutral identifier for one sheet within a [`ProjectGraph`] —
/// a resolved path made relative to a fixed base and normalized by the
/// caller. This crate never interprets a `SheetKey` as a path: no joining,
/// normalizing, or case-folding happens here, only comparison.
///
/// A newtype, not an alias, on purpose. The whole point of #466 is that a
/// resolved key and a raw `ChildSheet.filename` reference string are
/// different things that happen to share a representation — they sit side by
/// side in [`ProjectGraph::resolved`], and under an alias every one of those
/// call sites would still compile with the two swapped, silently resolving
/// the wrong sheet. That is the defect this module exists to remove, so the
/// distinction is carried in the type system rather than in a comment.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SheetKey(String);

impl SheetKey {
    /// Wrap a string the caller has already resolved and normalized.
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    /// Borrow the underlying string — for display and for hashing into
    /// caller-side maps, never for path interpretation.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for SheetKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// One entry point the stitcher walks the hierarchy from.
///
/// Every root starts with an **empty** name chain, so its qualifiable
/// (Hierarchical/Net) label names stay bare. For the primary root that is what
/// keeps the single-root byte-identity contract with `build_netlist`; for a
/// declared page (#430) it is the deliberate reading of what a page *is* — a
/// peer of the root rather than something nested under it, so a `VCC` on page
/// two is the same net as a `VCC` on page one.
///
/// A per-root name seed would be the knob for the other reading — qualifying a
/// page's sheet-scoped labels by its own stem, which changes exported net
/// names. Nothing asks for it, so it is not carried: add it back with the first
/// caller that wants it rather than shipping a field only a test ever sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRoot {
    pub key: SheetKey,
}

/// Pre-resolved input to [`build_project_netlist`]. The caller (the app) owns
/// every path/host decision — resolving a `ChildSheet.filename` against its
/// parent's directory, joining, normalizing, case-folding — and hands this
/// crate opaque keys; this crate only compares them.
#[derive(Debug, Clone, Copy)]
pub struct ProjectGraph<'a> {
    /// Every sheet in the project, keyed by its own [`SheetKey`] (root
    /// included).
    pub sheets: &'a HashMap<SheetKey, SchematicSheet>,
    /// Per-parent resolution: `resolved[parent_key][cs.filename]` is the
    /// child's [`SheetKey`]. The outer key is a resolved [`SheetKey`], the
    /// inner one the raw `ChildSheet.filename` string exactly as written on
    /// that parent — the newtype is what keeps the two from being transposed.
    /// A parent absent from this map, or a `cs.filename` missing from its
    /// submap, stitches as [`StitchIssue::MissingChild`].
    pub resolved: &'a HashMap<SheetKey, HashMap<String, SheetKey>>,
    /// Entry points the stitcher walks from: the project root first, then
    /// every declared page the root's hierarchy does not reach (#430). Order
    /// decides occurrence numbering and therefore [`NetId`] assignment, so the
    /// caller must produce it deterministically.
    ///
    /// This crate reorders one case before walking: a root that reaches
    /// another root is moved ahead of it, so the page contributing the nested
    /// occurrence is never stitched twice (#540). Everything else keeps the
    /// caller's order, which is what breaks ties.
    pub roots: &'a [ProjectRoot],
}

/// A structural problem found while stitching. The netlist is still produced
/// (best-effort, deterministic); issues tell consumers where it is degraded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StitchIssue {
    /// A `ChildSheet` names a reference with no entry in the parent's
    /// resolution map, or one that resolves to a key absent from `sheets`.
    MissingChild {
        parent_path: String,
        sheet_name: String,
        filename: String,
    },
    /// A declared root page whose key is absent from `sheets`; nothing of it
    /// is in the netlist.
    MissingRoot { key: String },
    /// A child reference closes a cycle (its resolved key is already on the
    /// DFS path); the edge is not stitched.
    SheetCycle {
        parent_path: String,
        filename: String,
    },
    /// Two different sheets carry the same schematic uuid (copy-as-template).
    DuplicateSheetUuid {
        filename_a: String,
        filename_b: String,
    },
    /// One child file instantiated N times where placements resolve a symbol
    /// to the same designator (no instance entry tells them apart): topology
    /// is expanded per occurrence, but the refdes collide.
    SharedReferenceAcrossInstances { filename: String, reference: String },
    /// Two distinct nets resolved to the same final name; a deterministic
    /// suffix was applied.
    NameCollision { name: String },
    /// Two distinct sheets the caller loaded collapsed onto one [`SheetKey`],
    /// so only one of them is in `sheets` at all — e.g. a case-fold collision
    /// on a case-insensitive host (`A.snxsch` vs `a.snxsch`). The caller's
    /// key-assembly step decides which one survives; `dropped` contributes
    /// nothing to the netlist and would be missing without this issue.
    ///
    /// Renamed from `AmbiguousChildFilename` in #466: the old name (and its
    /// message) described a *reference* string resolving two ways under the
    /// filename-keyed model, which per-parent resolution removed. What is
    /// left is a collision between two loaded sheets over one key, which is a
    /// different thing with a different remedy — renaming rather than reusing
    /// the name keeps a consumer from silently inheriting the old story.
    SheetKeyCollision {
        /// The key both sheets assembled to, as the caller derived it — not
        /// a string the user typed anywhere.
        key: String,
        /// The sheet that kept the key and is in the netlist.
        kept: String,
        /// The sheet that lost it and is absent from the netlist entirely.
        dropped: String,
    },
}

/// The whole-project netlist plus any structural issues found while stitching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectNetlist {
    pub netlist: Netlist,
    pub issues: Vec<StitchIssue>,
}

/// A level-2 node: a per-occurrence level-1 net root.
type L2 = (usize, Key);

/// One visited sheet in the hierarchy (an *occurrence* — the same file
/// instantiated twice yields two occurrences with distinct ids).
struct Occ<'a> {
    sheet: &'a SchematicSheet,
    /// The `ChildSheet.name` chain from the root (empty for the root sheet);
    /// used to qualify Hierarchical / Net names chosen off a non-root sheet.
    name_chain: Vec<String>,
    /// The `ChildSheet.uuid` chain from the root to this occurrence (empty for
    /// a root page); what a symbol's per-placement designator is keyed by.
    path: InstancePath,
    /// `path` with each channel step replaced by its sheet symbol's uuid: the
    /// one placement all channels of a repeat share, where a designator is
    /// stored. Equals `path` outside any repeated sheet.
    logical_path: InstancePath,
    /// The [`SheetKey`] this occurrence was reached by (a root's own key, or
    /// the child's resolved key). Occurrences that share a key are instances
    /// of one sheet.
    key: SheetKey,
    /// The channels this occurrence sits in, outermost first (empty outside
    /// any repeated sheet); its designators are renamed through each. The
    /// chain entry of a channel occurrence is the channel name (`CH1`).
    channels: Vec<ChannelOccurrence>,
    /// Set on the occurrence a repeated placement walks directly.
    channel: Option<channels::ChannelScope>,
}

/// Per-occurrence level-1 analysis, sampled after every level-1 union.
struct Analysis<'a> {
    /// Net root → terminals landing on it.
    terminals: HashMap<Key, Vec<Terminal>>,
    /// Net root → the world position of each of `terminals`' pin tips, in step.
    terminal_at: HashMap<Key, Vec<Point>>,
    /// Net root → the named sheet entries anchored on it.
    sheet_pins: HashMap<Key, Vec<members::SheetPinAt>>,
    /// Net root → labels on it (for naming).
    net_labels: HashMap<Key, Vec<&'a Label>>,
    /// Net root → power-port carrier `(value, pin tip, symbol uuid)` on it.
    power_by_root: HashMap<Key, Vec<(String, Point, Uuid)>>,
    /// Per `child_sheets` entry: each sheet pin's `(name, net root)`.
    pin_roots: Vec<Vec<(String, Key)>>,
    /// Hierarchical/Global label text → net roots carrying it (the child side
    /// of sheet-pin binding).
    port_labels: HashMap<String, Vec<Key>>,
    /// Net root → (wire uuids, junction uuids) on this sheet.
    membership: HashMap<Key, (Vec<Uuid>, Vec<Uuid>)>,
    /// Bus-typed sheet pins and Ports, with the member nets each carries
    /// (#1049).
    buses: buses::SheetBuses,
    /// Harness compiled names, typed sheet entries and ports (#1280).
    harness: crate::harness::SheetHarnessNets,
}

/// One visited sheet in the hierarchy, as the stitcher walks it: the same file
/// placed twice yields two occurrences.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetOccurrence {
    /// The sheet this occurrence was reached by.
    pub key: SheetKey,
    /// The `ChildSheet.uuid` chain from the walk root (empty for a root page).
    pub instance_path: InstancePath,
    /// The `ChildSheet.name` chain from the walk root, for display.
    pub name_chain: Vec<String>,
}

/// The occurrences [`build_project_netlist`] stitches, in its walk order
/// (pre-order, document order, roots in stitcher order). Later consumers
/// (BOM, annotation, the export context) reuse this walk instead of repeating
/// it.
pub fn project_occurrences(graph: &ProjectGraph) -> Vec<SheetOccurrence> {
    let mut issues = Vec::new();
    let (occs, _edges) = walk_occurrences(graph, &mut issues);
    occs.into_iter()
        .map(|o| SheetOccurrence {
            key: o.key,
            instance_path: o.path,
            name_chain: o.name_chain,
        })
        .collect()
}

/// Build the whole-project [`Netlist`] by stitching `graph.roots` down
/// through `graph.resolved`. See the module docs for the stitching rules —
/// and for the byte-identity contract with `build_netlist` for a single-root,
/// unresolved graph.
pub fn build_project_netlist(graph: &ProjectGraph) -> ProjectNetlist {
    stitch_project(graph, Want::Netlist).netlist
}

/// [`build_project_netlist`] with repeated sheets named through `naming`
/// rather than the default channel naming.
pub fn build_project_netlist_named(graph: &ProjectGraph, naming: &ChannelNaming) -> ProjectNetlist {
    stitch_named(graph, Want::Netlist, naming).netlist
}

/// [`build_project_netlist`] plus the [`NetIndex`] of what sits on each net.
pub fn build_project_netlist_indexed(graph: &ProjectGraph) -> (ProjectNetlist, NetIndex) {
    build_project_netlist_indexed_named(graph, &ChannelNaming::default())
}

/// [`build_project_netlist_indexed`] with repeated sheets named through
/// `naming`.
pub fn build_project_netlist_indexed_named(
    graph: &ProjectGraph,
    naming: &ChannelNaming,
) -> (ProjectNetlist, NetIndex) {
    let stitched = stitch_named(graph, Want::Members, naming);
    (
        stitched.netlist,
        NetIndex::from_members(stitched.members, stitched.placements, stitched.symbols),
    )
}

/// Every net of the stitched project that carries two or more different names,
/// with each name's sheet and position and the name the export uses (#1061).
/// Derived by the same stitch as [`build_project_netlist`], so the two agree.
pub fn multi_named_nets(graph: &ProjectGraph) -> Vec<MultiNamedNet> {
    stitch_project(graph, Want::Names).reports
}

/// What a stitch collects besides the netlist; the netlist refresh asks for
/// nothing extra and skips that work.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Want {
    Netlist,
    /// The name sources behind [`multi_named_nets`].
    Names,
    /// The members of every net, for [`NetIndex`].
    Members,
}

struct Stitched {
    netlist: ProjectNetlist,
    reports: Vec<MultiNamedNet>,
    members: Vec<NetMembers>,
    /// Every placement the walk reached, in walk order.
    placements: Vec<(SheetKey, InstancePath)>,
    /// Every non-power symbol per placement, for [`NetIndex::components`].
    symbols: Vec<PlacedSymbol>,
}

fn stitch_project(graph: &ProjectGraph, want: Want) -> Stitched {
    stitch_named(graph, want, &ChannelNaming::default())
}

fn stitch_named(graph: &ProjectGraph, want: Want, naming: &ChannelNaming) -> Stitched {
    let masked = crate::directives::masked_sheets(graph.sheets);
    let walked = StitchGraph::new(graph, masked.as_ref());
    let want_names = want == Want::Names;
    let want_members = want == Want::Members;
    let mut issues: Vec<StitchIssue> = Vec::new();

    // A masked copy keeps its sheet's uuid, so the caller's map answers this.
    detect_duplicate_uuids(graph.sheets, &mut issues);

    let (occs, edges) = walk_graph(&walked, &mut issues);

    detect_shared_references(&occs, naming, &mut issues);

    // ---- Level 1: per-occurrence analysis (all unions before any sampling) --
    // The unions do not depend on the placement: one per sheet, cloned.
    let mut bases: HashMap<&SheetKey, MergedSheet<'_>> = HashMap::new();
    let analyses: Vec<Analysis> = occs
        .iter()
        .map(|o| {
            let base = bases.entry(&o.key).or_insert_with(|| sheet_base(o.sheet));
            let mut a = analyze(o.sheet, &o.path, base, want_members);
            channels::rename_terminals(&mut a, o, naming);
            a
        })
        .collect();

    // ---- Level 2: union net roots across occurrences ------------------------
    let mut l2: HashMap<L2, L2> = HashMap::new();

    // Rules 1 & 2: same-name Global/Power labels and power-port carriers join
    // by bare name project-wide, through one shared name bucket keyed by
    // `net_join_key` (#3682).
    let mut name_bucket: HashMap<String, L2> = HashMap::new();
    for (oid, a) in analyses.iter().enumerate() {
        for (root, labels) in &a.net_labels {
            for l in labels {
                let Some(key) = net_join_key(&l.text) else {
                    continue;
                };
                if !matches!(l.label_type, LabelType::Global | LabelType::Power) {
                    continue;
                }
                bucket_join(&mut l2, &mut name_bucket, key, (oid, *root));
            }
        }
        for (root, values) in &a.power_by_root {
            for (v, ..) in values {
                let Some(key) = net_join_key(v) else {
                    continue;
                };
                bucket_join(&mut l2, &mut name_bucket, key, (oid, *root));
            }
        }
    }

    // Rule 3: a named sheet pin binds to child labels of the same text whose
    // kind is Hierarchical or Global (the codebase's port model). Local Net
    // labels never cross (rule 4) — they are simply absent from port_labels.
    for &(parent_occ, cs_index, child_occ) in &edges {
        let parent_a = &analyses[parent_occ];
        let child_a = &analyses[child_occ];
        for (pin_name, pin_root) in &parent_a.pin_roots[cs_index] {
            if let Some(child_roots) = child_a.port_labels.get(pin_name) {
                for &cr in child_roots {
                    uf_union(&mut l2, (parent_occ, *pin_root), (child_occ, cr));
                }
            }
        }
    }

    // Rule 3b (#1049): a bus-typed pin joins the same-keyed Hierarchical or
    // Global bus on its child member by member, and a Global bus joins every
    // same-keyed Global bus project-wide. A bus mints no net; each shared
    // member's net joins its counterpart.
    let mut bus_bucket: HashMap<String, L2> = HashMap::new();
    for &(parent_occ, cs_index, child_occ) in &edges {
        let child_ports = &analyses[child_occ].buses.ports;
        for pin in &analyses[parent_occ].buses.pins[cs_index] {
            for (_, port) in child_ports
                .iter()
                .filter(|(ty, p)| *ty != LabelType::Net && p.key == pin.key)
            {
                for m in buses::shared_members(pin, port) {
                    for &pr in pin.roots.get(m).into_iter().flatten() {
                        for &cr in port.roots.get(m).into_iter().flatten() {
                            uf_union(&mut l2, (parent_occ, pr), (child_occ, cr));
                        }
                    }
                }
            }
        }
    }
    for (oid, a) in analyses.iter().enumerate() {
        for (_, port) in a
            .buses
            .ports
            .iter()
            .filter(|(ty, _)| *ty == LabelType::Global)
        {
            for (m, roots) in &port.roots {
                for &root in roots {
                    let name = format!("{}\u{1}{m}", port.key);
                    bucket_join(&mut l2, &mut bus_bucket, &name, (oid, root));
                }
            }
        }
    }

    // Rule 3c (#1279): a `Repeat(<net>)` entry joins channel k to member k of
    // the parent bus it meets.
    channels::join_repeat_entries(&mut l2, &occs, &edges, &analyses);

    // Rule 3c (#1280, #2657): a harness-typed sheet entry joins the child's
    // same-named harness port by path, through sheets that pass it on; a
    // Global harness port joins every same-named one by path (#4374).
    crate::harness::join_across_sheets(&mut l2, &edges, analyses.len(), |occ| {
        &analyses[occ].harness
    });

    // Seed every net-root node so terminal-only nets (no label/binding) still
    // form their own group.
    for (oid, a) in analyses.iter().enumerate() {
        for root in a.terminals.keys() {
            uf_find(&mut l2, (oid, *root));
        }
        for root in a.net_labels.keys() {
            uf_find(&mut l2, (oid, *root));
        }
    }

    // ---- Group nodes into final nets ----------------------------------------
    let mut groups: HashMap<L2, Vec<L2>> = HashMap::new();
    for node in l2.keys().copied().collect::<Vec<_>>() {
        let r = uf_find(&mut l2, node);
        groups.entry(r).or_default().push(node);
    }

    let mut raw: Vec<RawNet> = Vec::new();
    // Multi-named groups with no terminal: no net is exported for them, but a
    // bare wire with two labels is still a naming problem to report.
    let mut pinless = Vec::new();
    // Groups with no terminal still join labels and sheet entries across
    // sheets, so navigation keeps them: (sort key, name, members).
    let mut pinless_members: Vec<(L2, String, Vec<NetMember>)> = Vec::new();
    let mut points = members::ElementPoints::default();
    for nodes in groups.into_values() {
        let mut listed = Vec::new();
        if want_members {
            let mut sorted = nodes.clone();
            sorted.sort_unstable();
            listed = members::collect_members(&sorted, &occs, &analyses, &mut points);
        }
        let mut net = assemble_net(nodes, &occs, &analyses, want_names, naming);
        if !net.terminals.is_empty() {
            net.members = listed;
            raw.push(net);
            continue;
        }
        if want_members {
            let name = net.name.clone().unwrap_or_default();
            pinless_members.push((net.sort_key, name, listed));
        }
        if let Some(report) = net.names {
            pinless.push((net.name.unwrap_or_default(), report));
        }
    }

    // Deterministic ids: sorted-root order extended by (occurrence, root).
    raw.sort_by_key(|r| r.sort_key);

    let mut multi = Vec::new();
    let mut listed_nets: Vec<NetMembers> = Vec::new();
    let mut nets: Vec<Net> = raw
        .into_iter()
        .enumerate()
        .map(|(idx, r)| {
            if let Some(report) = r.names {
                multi.push((idx, report));
            }
            let id = NetId(idx as u32 + 1);
            if want_members {
                listed_nets.push(NetMembers {
                    net: Some(id),
                    name: String::new(),
                    members: r.members,
                });
            }
            let name = r.name.unwrap_or_else(|| format!("N${}", id.0));
            let mut terminals = r.terminals;
            terminals.sort_by(|a, b| {
                compare_references(&a.reference, &b.reference)
                    .then_with(|| compare_references(&a.pin, &b.pin))
            });
            Net {
                id,
                name,
                class: None,
                wires: r.wires,
                junctions: r.junctions,
                terminals,
            }
        })
        .collect();

    // Two electrically distinct nets may resolve to one name — sibling children
    // that qualify to the same `chain/label`, or any of the single-sheet cases.
    // Suffix the later one and report it. Same pass `build_netlist` runs, so the
    // single-root netlist stays byte-identical.
    for name in dedup_net_names(&mut nets) {
        issues.push(StitchIssue::NameCollision { name });
    }

    // The names settle only after the dedup pass above.
    for (listing, net) in listed_nets.iter_mut().zip(&nets) {
        listing.name = net.name.clone();
    }
    pinless_members.sort_by_key(|(sort_key, ..)| *sort_key);
    listed_nets.extend(
        pinless_members
            .into_iter()
            .map(|(_, name, members)| NetMembers {
                net: None,
                name,
                members,
            }),
    );

    crate::project_classes::apply_project_classes(walked.sheets, &mut nets);
    let reports = names::collect_reports(multi, pinless, &nets);
    Stitched {
        netlist: ProjectNetlist {
            netlist: Netlist { nets },
            issues,
        },
        reports,
        members: listed_nets,
        placements: if want_members {
            occs.iter()
                .map(|o| (o.key.clone(), o.path.clone()))
                .collect()
        } else {
            Vec::new()
        },
        symbols: if want_members {
            components::placed_symbols(&occs, naming)
        } else {
            Vec::new()
        },
    }
}

/// A net assembled from a level-2 group, before id assignment and dedup.
struct RawNet {
    sort_key: L2,
    terminals: Vec<Terminal>,
    /// Wire / junction membership, aggregated across the net's occurrences.
    wires: Vec<Uuid>,
    junctions: Vec<Uuid>,
    /// Selected name (bare or already qualified), or `None` for an auto name.
    name: Option<String>,
    /// Every name source, when the net has two or more different names.
    names: Option<names::NameReport>,
    /// Every element on the net; filled only when a [`NetIndex`] is wanted.
    members: Vec<NetMember>,
}

/// Assemble one final net from its level-2 member nodes. A group with no
/// terminals (a dangling label/pin) forms no net: the caller drops it, keeping
/// only its name sources.
fn assemble_net(
    mut members: Vec<L2>,
    occs: &[Occ],
    analyses: &[Analysis],
    want_names: bool,
    naming: &ChannelNaming,
) -> RawNet {
    members.sort_unstable();

    // Terminals across all members.
    let mut terminals: Vec<Terminal> = Vec::new();
    for &(oid, root) in &members {
        if let Some(ts) = analyses[oid].terminals.get(&root) {
            terminals.extend(ts.iter().cloned());
        }
    }

    // Best name across members: the same rule as `best_net_name_of`
    // (Power > Global > Hierarchical > Net), with ties broken on the fully
    // qualified text so the winner never depends on member or file order.
    let qualify = |oid: usize, qualifiable: bool, text: &str| {
        channels::scoped_name(&occs[oid], qualifiable, text, naming)
    };
    // Each candidate as (priority, shown text, join key), both qualified the
    // same way, so a padded spelling gives way to its unpadded twin (#3682).
    let mut candidates: Vec<(u8, String, String)> = Vec::new();
    for &(oid, root) in &members {
        if let Some(labels) = analyses[oid].net_labels.get(&root) {
            for l in labels {
                let Some(key) = net_join_key(&l.text) else {
                    continue;
                };
                let p = label_priority(l.label_type);
                let q = matches!(l.label_type, LabelType::Hierarchical | LabelType::Net);
                candidates.push((p, qualify(oid, q, &l.text), qualify(oid, q, key)));
            }
        }
        if let Some(values) = analyses[oid].power_by_root.get(&root) {
            for (v, ..) in values {
                let Some(key) = net_join_key(v) else {
                    continue;
                };
                candidates.push((POWER_PORT_PRIORITY, v.clone(), key.to_string()));
            }
        }
    }
    let names: Vec<(u8, &str, &str)> = (candidates.iter())
        .map(|(p, text, key)| (*p, text.as_str(), key.as_str()))
        .collect();
    let best = net_name_choice(&names).map(|at| (names[at].0, names[at].1.to_string()));
    // A harness net no label names takes its compiled `<Type>.<Entry>` name
    // (#1280), the smallest when its occurrences differ.
    let name = best.map(|(_, n)| n).or_else(|| {
        members
            .iter()
            .filter_map(|&(oid, root)| analyses[oid].harness.names.get(&root))
            .min()
            .cloned()
    });

    // Wire / junction membership across every member occurrence.
    let mut wires: Vec<Uuid> = Vec::new();
    let mut junctions: Vec<Uuid> = Vec::new();
    for &(oid, root) in &members {
        if let Some((w, j)) = analyses[oid].membership.get(&root) {
            wires.extend(w.iter().copied());
            junctions.extend(j.iter().copied());
        }
    }

    let names = want_names
        .then(|| names::multi_name_sources(&members, occs, analyses, name.as_deref(), naming))
        .flatten();
    RawNet {
        sort_key: members[0],
        terminals,
        wires,
        junctions,
        name,
        names,
        members: Vec::new(),
    }
}

/// The placement-independent part of a sheet's level-1 analysis: the
/// per-sheet derivation plus sheet-pin anchoring, every union done.
fn sheet_base(sheet: &SchematicSheet) -> MergedSheet<'_> {
    let mut base = merged_sheet(sheet);
    // Anchor every child-sheet pin to the wire it sits on (endpoint or
    // interior), like a label — before sampling any root.
    let wire_pairs: Vec<(Point, Point)> = sheet.wires.iter().map(|w| (w.start, w.end)).collect();
    let wire_index = SegmentIndex::new(&wire_pairs);
    for cs in &sheet.child_sheets {
        for sp in &cs.pins {
            anchor_point(&mut base.parent, pt_key(&sp.position), &wire_index);
        }
    }
    base
}

/// Level-1 analysis for one placement of a sheet: its [`sheet_base`]
/// sampled into the tables the stitcher reads.
fn analyze<'a>(
    sheet: &'a SchematicSheet,
    path: &InstancePath,
    base: &MergedSheet<'_>,
    want_members: bool,
) -> Analysis<'a> {
    let mut parent = base.parent.clone();

    let mut terminals: HashMap<Key, Vec<Terminal>> = HashMap::new();
    let mut terminal_at: HashMap<Key, Vec<Point>> = HashMap::new();
    for (root, found) in collect_terminals_at(sheet, path, &mut parent) {
        terminal_at.insert(root, found.iter().map(|(_, at)| *at).collect());
        terminals.insert(root, found.into_iter().map(|(t, _)| t).collect());
    }
    let net_labels = collect_net_labels(sheet, &mut parent);
    let membership = collect_membership(sheet, &mut parent);

    let mut power_by_root: HashMap<Key, Vec<(String, Point, Uuid)>> = HashMap::new();
    for (root, value, tip, id) in port_carriers(&base.ports, &mut parent) {
        power_by_root
            .entry(root)
            .or_default()
            .push((value, tip, id));
    }

    let pin_roots: Vec<Vec<(String, Key)>> = sheet
        .child_sheets
        .iter()
        .map(|cs| {
            cs.pins
                .iter()
                .filter_map(|sp| {
                    let name = normalize_port_name(&sp.name)?;
                    Some((name.to_string(), uf_find(&mut parent, pt_key(&sp.position))))
                })
                .collect()
        })
        .collect();

    // Only a net index needs the entries' uuids; the plain netlist skips this.
    let mut sheet_pins: HashMap<Key, Vec<members::SheetPinAt>> = HashMap::new();
    for cs in sheet.child_sheets.iter().filter(|_| want_members) {
        for sp in &cs.pins {
            let Some(name) = normalize_port_name(&sp.name) else {
                continue;
            };
            let root = uf_find(&mut parent, pt_key(&sp.position));
            sheet_pins
                .entry(root)
                .or_default()
                .push(members::SheetPinAt {
                    sheet_symbol: cs.uuid,
                    pin: sp.uuid,
                    name: name.to_string(),
                    at: sp.position,
                });
        }
    }

    let mut port_labels: HashMap<String, Vec<Key>> = HashMap::new();
    for (root, labels) in &net_labels {
        for l in labels {
            let Some(name) = l.port_name() else {
                continue;
            };
            port_labels.entry(name.to_string()).or_default().push(*root);
        }
    }

    let buses = buses::sheet_buses(sheet, &mut parent);
    let harness = crate::harness::sample(sheet, &mut parent);

    Analysis {
        terminals,
        terminal_at,
        sheet_pins,
        net_labels,
        power_by_root,
        pin_roots,
        port_labels,
        membership,
        buses,
        harness,
    }
}

/// [`walk_graph`] over the sheets as the caller handed them, masks not
/// applied.
fn walk_occurrences<'a>(
    graph: &ProjectGraph<'a>,
    issues: &mut Vec<StitchIssue>,
) -> (Vec<Occ<'a>>, Vec<(usize, usize, usize)>) {
    walk_graph(&StitchGraph::new(graph, None), issues)
}

/// Walk every root top-level, recording the occurrence tree (pre-order,
/// document order) and its parent→child edges `(parent occ, cs index, child
/// occ)`. Structural issues (missing children, cycles) go to `issues`.
fn walk_graph<'a>(
    graph: &StitchGraph<'a>,
    issues: &mut Vec<StitchIssue>,
) -> (Vec<Occ<'a>>, Vec<(usize, usize, usize)>) {
    // Every root is walked as its own top-level page (#430). `visited`
    // accumulates every key any walk reaches — it only ever grows, and it is
    // consulted per iteration rather than precomputed, because walking one
    // root's subtree can reach a later root: a declared page that another page
    // happens to reference should contribute one occurrence, not two. Two
    // occurrences of one sheet duplicate its terminals, raise a spurious
    // `SharedReferenceAcrossInstances`, and shift every subsequent `NetId`.
    //
    // For that skip to fire, the *referencing* page has to be walked first,
    // which the caller's own order decides for reasons unrelated to who
    // references whom. `order_roots` is what puts the two in that order (#540);
    // the caller's order is kept as the tiebreak, so a flat project is walked
    // exactly as handed.
    let mut occs: Vec<Occ> = Vec::new();
    let mut edges: Vec<(usize, usize, usize)> = Vec::new(); // (parent occ, cs index, child occ)
    let mut path: Vec<SheetKey> = Vec::new();
    let mut visited: HashSet<SheetKey> = HashSet::new();
    for key in root_order::order_roots(graph) {
        if visited.contains(&key) {
            continue;
        }
        let Some(sheet) = graph.sheets.get(&key) else {
            issues.push(StitchIssue::MissingRoot {
                key: key.as_str().to_string(),
            });
            continue;
        };
        path.clear();
        let root = Occ {
            sheet,
            name_chain: Vec::new(),
            path: InstancePath::root(),
            logical_path: InstancePath::root(),
            key,
            channels: Vec::new(),
            channel: None,
        };
        visit(
            graph,
            root,
            &mut path,
            &mut occs,
            &mut edges,
            &mut visited,
            issues,
        );
    }

    (occs, edges)
}

/// DFS the hierarchy, recording occurrences, parent→child edges, and structural
/// issues (missing children, cycles).
///
/// Every key this walk reaches is inserted into `visited`, so the caller can
/// tell which of its remaining roots are already covered (#430). A repeated
/// placement (#1279) is walked once per channel.
fn visit<'a>(
    graph: &StitchGraph<'a>,
    occ: Occ<'a>,
    path: &mut Vec<SheetKey>,
    occs: &mut Vec<Occ<'a>>,
    edges: &mut Vec<(usize, usize, usize)>,
    visited: &mut HashSet<SheetKey>,
    issues: &mut Vec<StitchIssue>,
) -> usize {
    let my_id = occs.len();
    let parent_path = if occ.name_chain.is_empty() {
        occ.key.to_string()
    } else {
        occ.name_chain.join("/")
    };
    let (key, sheet) = (occ.key.clone(), occ.sheet);
    occs.push(occ);
    path.push(key.clone());
    visited.insert(key.clone());

    let submap = graph.resolved.get(&key);
    for (cs_index, cs) in sheet.child_sheets.iter().enumerate() {
        let Some(child_key) = submap.and_then(|m| m.get(cs.filename.as_str())) else {
            issues.push(StitchIssue::MissingChild {
                parent_path: parent_path.clone(),
                sheet_name: cs.name.clone(),
                filename: cs.filename.clone(),
            });
            continue;
        };
        if path.contains(child_key) {
            issues.push(StitchIssue::SheetCycle {
                parent_path: parent_path.clone(),
                filename: cs.filename.clone(),
            });
            continue;
        }
        match graph.sheets.get(child_key) {
            None => issues.push(StitchIssue::MissingChild {
                parent_path: parent_path.clone(),
                sheet_name: cs.name.clone(),
                filename: cs.filename.clone(),
            }),
            Some(child_sheet) => {
                let parent = &occs[my_id];
                let child = |chain_entry: String,
                             placement: Uuid,
                             scope: Option<channels::ChannelScope>| {
                    let mut name_chain = parent.name_chain.clone();
                    name_chain.push(chain_entry);
                    let mut inside = parent.channels.clone();
                    if let Some(scope) = &scope {
                        inside.push(scope.channel.clone());
                    }
                    Occ {
                        sheet: child_sheet,
                        name_chain,
                        path: parent.path.child(placement),
                        logical_path: parent.logical_path.child(cs.uuid),
                        key: child_key.clone(),
                        channels: inside,
                        channel: scope,
                    }
                };
                let children: Vec<Occ<'a>> = match channels::channel_scopes(cs) {
                    None => vec![child(cs.name.clone(), cs.uuid, None)],
                    Some(scopes) => scopes
                        .into_iter()
                        .map(|s| {
                            let id = channels::channel_uuid(cs.uuid, s.channel.number);
                            child(s.channel.name.clone(), id, Some(s))
                        })
                        .collect(),
                };
                for child_occ in children {
                    let cid = visit(graph, child_occ, path, occs, edges, visited, issues);
                    edges.push((my_id, cs_index, cid));
                }
            }
        }
    }

    path.pop();
    my_id
}

/// Union `node` into the level-2 class of `name`, seeding the bucket the first
/// time a name is seen.
fn bucket_join(l2: &mut HashMap<L2, L2>, bucket: &mut HashMap<String, L2>, name: &str, node: L2) {
    match bucket.get(name).copied() {
        Some(rep) => uf_union(l2, node, rep),
        None => {
            bucket.insert(name.to_string(), node);
            uf_find(l2, node);
        }
    }
}

/// Report each designator that two placements of one sheet key resolve to for
/// the same symbol. Per-occurrence expansion keeps the instances electrically
/// distinct; the designators collide only when their placements carry no
/// distinguishing instance entry (or carry the same one). One issue per
/// `(key, designator)`, in sorted-key then document order.
fn detect_shared_references(occs: &[Occ], naming: &ChannelNaming, issues: &mut Vec<StitchIssue>) {
    let mut by_key: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, o) in occs.iter().enumerate() {
        by_key.entry(o.key.as_str()).or_default().push(i);
    }
    let mut keys: Vec<&str> = by_key.keys().copied().collect();
    keys.sort_unstable();
    for key in keys {
        let occ_ids = &by_key[key];
        if occ_ids.len() < 2 {
            continue;
        }
        // Instances of one sheet share the same symbols; report each
        // colliding designator once, in the sheet's document order.
        let sheet = occs[occ_ids[0]].sheet;
        let mut seen: HashSet<String> = HashSet::new();
        for sym in &sheet.symbols {
            let mut resolved: HashSet<String> = HashSet::new();
            for &oid in occ_ids {
                let occ = &occs[oid];
                let base = sym.designator_in(&occ.logical_path);
                let designator = channels::channel_designator(base, &occ.channels, naming);
                if designator.is_empty() {
                    continue;
                }
                if !resolved.insert(designator.to_string()) && seen.insert(designator.to_string()) {
                    issues.push(StitchIssue::SharedReferenceAcrossInstances {
                        filename: key.to_string(),
                        reference: designator.into_owned(),
                    });
                }
            }
        }
    }
}

/// Report every pair of sheets that share a schematic uuid — copy-as-template
/// corruption. Sheet identity is the [`SheetKey`], never the uuid; every sheet
/// in the graph is checked uniformly, root included, since the root is just
/// another entry in `sheets`.
///
/// The scope is deliberately the **whole graph**, not just the sheets reachable
/// from the root (#537): since #430 a declared project page outside the
/// hierarchy is stitched as its own top-level root, so a uuid it shares with
/// any other sheet is the same corruption and must be reported.
fn detect_duplicate_uuids(
    sheets: &HashMap<SheetKey, SchematicSheet>,
    issues: &mut Vec<StitchIssue>,
) {
    let mut by_uuid: HashMap<Uuid, &SheetKey> = HashMap::new();
    let mut keys: Vec<&SheetKey> = sheets.keys().collect();
    keys.sort();
    for key in keys {
        let uuid = sheets[key].uuid;
        if uuid == Uuid::nil() {
            continue;
        }
        match by_uuid.get(&uuid) {
            Some(prev) => issues.push(StitchIssue::DuplicateSheetUuid {
                filename_a: prev.to_string(),
                filename_b: key.to_string(),
            }),
            None => {
                by_uuid.insert(uuid, key);
            }
        }
    }
}

#[cfg(test)]
mod tests;
