//! What an edit list judges and answers by the document its edits leave, not
//! the one each edit saw: the ends of a wire it placed, which a later edit may
//! connect or disconnect, and the net a wire edit answers, which a later edit
//! may join or rename. See `docs/AGENT_EDITS.md`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_net::{EndSpec, RunEnd, build_netlist, point_on_segment, pt_key, wire_intent};
use signex_types::net::Netlist;
use signex_types::schematic::{Point, SchematicSheet, Wire, pin_tips};

use super::apply::{Prepared, file_name};
use super::end_cuts::{Cuts, cut_refusal};
use super::placed_run::PlacedRun;
use crate::app::Signex;
use crate::app::state::commands::wires::{WIRE_ANCHORS, open_refusal};

/// A point as `signex_net::pt_key` buckets it.
type Key = (i64, i64);

/// A wire a list's edit placed: the edit's index and the sheet it is on.
pub(super) struct ListedRun {
    pub(super) index: usize,
    pub(super) path: PathBuf,
    pub(super) run: PlacedRun,
}

/// The two ends of `run`: which, where, and where the other end is.
pub(super) fn run_ends(run: &PlacedRun) -> [(RunEnd, Point, Point); 2] {
    [
        (RunEnd::Start, run.start, run.end),
        (RunEnd::End, run.end, run.start),
    ]
}

pub(super) fn sheet_of<'a>(app: &'a Signex, path: &Path) -> Option<&'a SchematicSheet> {
    app.document_state.engines.get(path).map(|e| e.document())
}

/// What sits at the points of one sheet, read once per sheet: the wire ends
/// by count, and the labels, junctions, pin tips and sheet pins. The wire's
/// own check counts each of them, so a hit settles an end without it.
pub(super) struct Anchors {
    wire_ends: HashMap<Key, usize>,
    items: HashSet<Key>,
}

impl Anchors {
    pub(super) fn of(sheet: &SchematicSheet) -> Self {
        let mut wire_ends: HashMap<Key, usize> = HashMap::new();
        for wire in &sheet.wires {
            for p in [wire.start, wire.end] {
                *wire_ends.entry(pt_key(&p)).or_insert(0) += 1;
            }
        }
        let labels = sheet.labels.iter().map(|l| l.position);
        let junctions = sheet.junctions.iter().map(|j| j.position);
        let sheet_pins =
            (sheet.child_sheets.iter()).flat_map(|cs| cs.pins.iter().map(|sp| sp.position));
        let mut items: HashSet<Key> = (labels.chain(junctions).chain(sheet_pins))
            .map(|p| pt_key(&p))
            .collect();
        for sym in &sheet.symbols {
            if let Some(lib) = sheet.resolve_lib_symbol(sym) {
                items.extend(pin_tips(&lib, sym).map(|(_, tip)| pt_key(&tip)));
            }
        }
        Self { wire_ends, items }
    }
}

/// The refusal for the first edit whose wire has an end with nothing to
/// connect to on the sheet the list leaves. An end that met nothing when the
/// wire landed, and nothing since, is named in the words the edit's own check
/// uses; one a later edit cut off names that edit (`cuts`). A wire placed
/// with `allow_open=true` is not judged.
pub(super) fn open_end_refusal(
    app: &Signex,
    edits: &[Prepared],
    runs: &[ListedRun],
    cuts: &Cuts,
) -> Option<String> {
    let mut anchors: HashMap<&Path, Anchors> = HashMap::new();
    for (position, listed) in runs.iter().enumerate() {
        if listed.run.allow_open {
            continue;
        }
        let edit = edit_name(edits, listed.index);
        let Some(sheet) = sheet_of(app, &listed.path) else {
            return Some(format!("{edit}: {} is not loaded", file_name(&listed.path)));
        };
        let at: &Anchors =
            (anchors.entry(listed.path.as_path())).or_insert_with(|| Anchors::of(sheet));
        let run = &listed.run;
        let open: Vec<RunEnd> = (run_ends(run).into_iter())
            .filter(|(_, p, other)| end_left_open(sheet, at, run, *p, *other))
            .map(|(end, ..)| end)
            .collect();
        // An end open when placed and never joined since keeps the edit's
        // own words; one a later edit cut off names that edit.
        let (fresh, cut): (Vec<RunEnd>, Vec<RunEnd>) = (open.into_iter()).partition(|end| {
            run.open_when_placed.contains(end) && cuts.cutter(position, *end).is_none()
        });
        let mut why: Vec<String> = Vec::new();
        if !fresh.is_empty() {
            why.push(open_refusal(&fresh, run.start, run.end, WIRE_ANCHORS));
        }
        why.extend(
            cut.iter()
                .map(|end| cut_refusal(edits, cuts, position, run, *end)),
        );
        if !why.is_empty() {
            return Some(format!("{edit}: {}", why.join("; ")));
        }
    }
    None
}

/// "edit 3 (`place_wire`)": the edit at `index` as a refusal names it.
pub(super) fn edit_name(edits: &[Prepared], index: usize) -> String {
    format!("edit {} (`{}`)", index + 1, edits[index].id.as_str())
}

/// Whether the end `run` was placed with at `p` has nothing to connect to.
/// A run whose wires ([`run_wires`]) are gone, as a later edit deleted them,
/// leaves no end to judge. A wire end or a wire running through `p` is
/// judged there. With neither, a later edit moved the end: the run's wires
/// are judged at their ends but the run's `other` end, judged on its own.
pub(super) fn end_left_open(
    sheet: &SchematicSheet,
    anchors: &Anchors,
    run: &PlacedRun,
    p: Point,
    other: Point,
) -> bool {
    end_open_by(sheet, anchors, run, (p, other), |q| {
        open_at(sheet, anchors, q)
    })
}

/// [`end_left_open`] by what `anchors` and the wires settle alone, never the
/// full check: an end it cannot settle (a bus entry's) counts as open. For
/// naming the edit that cut an end off while the list runs; the verdict that
/// refuses the list stays [`end_left_open`]'s.
pub(super) fn end_left_open_quick(
    sheet: &SchematicSheet,
    anchors: &Anchors,
    run: &PlacedRun,
    p: Point,
    other: Point,
) -> bool {
    end_open_by(sheet, anchors, run, (p, other), |q| {
        !settled_at(sheet, anchors, pt_key(&q))
    })
}

/// The shape of [`end_left_open`], with `open` judging one wire end.
fn end_open_by(
    sheet: &SchematicSheet,
    anchors: &Anchors,
    run: &PlacedRun,
    (p, other): (Point, Point),
    open: impl Fn(Point) -> bool,
) -> bool {
    let own = run_wires(sheet, run);
    if own.is_empty() {
        return false;
    }
    let key = pt_key(&p);
    if anchors.wire_ends.contains_key(&key) || runs_through(sheet, key) {
        return open(p);
    }
    let other = pt_key(&other);
    (own.into_iter())
        .flat_map(|w| [w.start, w.end])
        .filter(|q| pt_key(q) != other)
        .any(open)
}

/// The run's wires on `sheet`: those still under the ids they were placed
/// under (a later edit may have moved them), else, when a fold or a move
/// dropped the ids, the wires lying over one of the run's segments. None
/// when the run is gone.
fn run_wires<'a>(sheet: &'a SchematicSheet, run: &PlacedRun) -> Vec<&'a Wire> {
    let by_id: Vec<&Wire> = (sheet.wires.iter())
        .filter(|w| run.wires.contains(&w.uuid))
        .collect();
    if !by_id.is_empty() {
        return by_id;
    }
    let covers = |w: &&Wire| {
        let (a, b) = (pt_key(&w.start), pt_key(&w.end));
        (run.segments.iter())
            .any(|(p, q)| point_on_segment(pt_key(p), a, b) && point_on_segment(pt_key(q), a, b))
    };
    sheet.wires.iter().filter(covers).collect()
}

/// Whether a wire end at `q` has nothing to connect to: the wire's own check
/// (`wire_intent`'s `open`) on the sheet without one wire that ends at `q`.
/// What `anchors` holds, a second wire end or a wire running through settles
/// it first; only a bus entry's end needs the full check.
fn open_at(sheet: &SchematicSheet, anchors: &Anchors, q: Point) -> bool {
    let key = pt_key(&q);
    if settled_at(sheet, anchors, key) {
        return false;
    }
    let mut without = sheet.clone();
    if let Some(index) = without.wires.iter().position(|w| ends_at(w, key)) {
        without.wires.remove(index);
    }
    !wire_intent(&without, sheet, EndSpec::at(q), EndSpec::at(q))
        .open
        .is_empty()
}

/// Whether a wire end at `key` connects by what `anchors` holds, a second
/// wire end or a wire running through: each is something the full check
/// counts too.
fn settled_at(sheet: &SchematicSheet, anchors: &Anchors, key: Key) -> bool {
    let ends = anchors.wire_ends.get(&key).copied().unwrap_or(0);
    ends >= 2 || anchors.items.contains(&key) || runs_through(sheet, key)
}

fn ends_at(wire: &Wire, key: Key) -> bool {
    pt_key(&wire.start) == key || pt_key(&wire.end) == key
}

/// Whether a wire runs through `key` without ending there.
fn runs_through(sheet: &SchematicSheet, key: Key) -> bool {
    (sheet.wires.iter())
        .any(|w| !ends_at(w, key) && point_on_segment(key, pt_key(&w.start), pt_key(&w.end)))
}

/// Put in each landed wire edit's answer the net its run is on once the list
/// has run, the name `find_items` reports after the commit; `null` when no
/// pin is on it or the run is gone. One netlist per sheet; a wire edit places
/// one run, so its `net` stays one value. A dry run placed nothing and keeps
/// its report. `netlists` holds the sheets' netlists built so far.
pub(super) fn settle_wire_nets<'a>(
    app: &Signex,
    runs: &'a [ListedRun],
    results: &mut [Value],
    netlists: &mut HashMap<&'a Path, Netlist>,
) {
    let mut settled: HashSet<usize> = HashSet::new();
    for listed in runs {
        let first = settled.insert(listed.index);
        debug_assert!(first, "edit {} placed more than one run", listed.index);
        let Some(report) = results.get_mut(listed.index).and_then(Value::as_object_mut) else {
            continue;
        };
        if !first || !report.contains_key("net") {
            continue;
        }
        let net = sheet_of(app, &listed.path).map_or(Value::Null, |sheet| {
            let netlist =
                (netlists.entry(listed.path.as_path())).or_insert_with(|| build_netlist(sheet));
            net_of_run(sheet, netlist, &listed.run)
        });
        report.insert("net".into(), net);
    }
}

/// The netlist net holding the run's wire ([`run_wires`]), reported as a
/// wire edit reports it (`wire_intent`'s `net`).
fn net_of_run(sheet: &SchematicSheet, netlist: &Netlist, run: &PlacedRun) -> Value {
    let Some(wire) = run_wires(sheet, run).into_iter().next() else {
        return Value::Null;
    };
    let Some(net) = netlist.nets.iter().find(|n| n.wires.contains(&wire.uuid)) else {
        return Value::Null;
    };
    let pins: Vec<String> = (net.terminals.iter())
        .map(|t| format!("{}.{}", t.reference, t.pin))
        .collect();
    json!({ "name": net.name, "pins": pins })
}
