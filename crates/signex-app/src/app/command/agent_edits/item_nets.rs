//! The nets an edit list answers beyond its wire edits, read from the
//! document the whole list leaves: a label or power port an item placed or
//! renamed answers its net, the list names every net its items touched, and
//! a power port it placed on a part's pin without a wire is reported. See
//! `docs/AGENT_EDITS.md`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use signex_net::build_netlist_at;
use signex_types::net::{Net, Netlist};
use signex_types::schematic::{Point, SchematicSheet, pin_tips};
use uuid::Uuid;

use super::final_state::{ListedRun, settle_wire_nets, sheet_of};
use crate::app::Signex;

/// What an item may place or rename that sits on a net.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    Label,
    Port,
    Junction,
}

/// The labels and power ports of a sheet by uuid, with the name each gives,
/// and its junctions: read before and after each item, to see what it did.
pub(super) struct SheetItems {
    labels: HashMap<Uuid, String>,
    ports: HashMap<Uuid, String>,
    junctions: HashSet<Uuid>,
}

impl SheetItems {
    /// The items of the sheet at `path`; `None` when it is not loaded.
    pub(super) fn on(app: &Signex, path: &Path) -> Option<Self> {
        sheet_of(app, path).map(Self::of)
    }

    fn of(sheet: &SchematicSheet) -> Self {
        let labels = (sheet.labels.iter())
            .map(|l| (l.uuid, l.text.clone()))
            .collect();
        let ports = (sheet.symbols.iter())
            .filter(|s| s.is_power)
            .map(|s| (s.uuid, s.value.clone()))
            .collect();
        let junctions = sheet.junctions.iter().map(|j| j.uuid).collect();
        Self {
            labels,
            ports,
            junctions,
        }
    }
}

/// A label, power port or junction the item at `index` placed (`placed`) or
/// renamed on the sheet at `path`.
pub(super) struct Touched {
    index: usize,
    path: PathBuf,
    kind: ItemKind,
    uuid: Uuid,
    placed: bool,
}

/// What the item at `index` placed or renamed on `path`: the sheet's items
/// now against `before`, read just before the item ran.
pub(super) fn touched_by(
    app: &Signex,
    index: usize,
    path: &Path,
    before: Option<SheetItems>,
) -> Vec<Touched> {
    let (Some(before), Some(after)) = (before, SheetItems::on(app, path)) else {
        return Vec::new();
    };
    let mut found: Vec<(ItemKind, Uuid, bool)> = Vec::new();
    for (kind, now, was) in [
        (ItemKind::Label, &after.labels, &before.labels),
        (ItemKind::Port, &after.ports, &before.ports),
    ] {
        for (uuid, name) in now {
            match was.get(uuid) {
                None => found.push((kind, *uuid, true)),
                Some(old) if old != name => found.push((kind, *uuid, false)),
                Some(_) => {}
            }
        }
    }
    let placed = after.junctions.difference(&before.junctions);
    found.extend(placed.map(|uuid| (ItemKind::Junction, *uuid, true)));
    // Hash order is not an order: by uuid, so an answer is the same each run.
    found.sort_by_key(|(_, uuid, _)| *uuid);
    (found.into_iter())
        .map(|(kind, uuid, placed)| Touched {
            index,
            path: path.to_path_buf(),
            kind,
            uuid,
            placed,
        })
        .collect()
}

/// The list-level fields the nets give the answer: `nets`, each net any item
/// touched by name with its pins, and `warnings`.
#[derive(Default)]
pub(super) struct ListNets {
    nets: Vec<(String, Vec<String>)>,
    warnings: Vec<String>,
}

impl ListNets {
    /// Add `pins` to the net `name`, each pin once.
    fn add(&mut self, name: &str, pins: impl IntoIterator<Item = String>) {
        let at = match self.nets.iter().position(|(n, _)| n == name) {
            Some(at) => at,
            None => {
                self.nets.push((name.to_string(), Vec::new()));
                self.nets.len() - 1
            }
        };
        let held = &mut self.nets[at].1;
        for pin in pins {
            if !held.contains(&pin) {
                held.push(pin);
            }
        }
    }

    fn add_net(&mut self, net: &Net) {
        self.add(&net.name, net_pins(net));
    }

    /// A wire edit's `net` answer, `{name, pins}`; `null` adds nothing.
    fn add_answer(&mut self, net: &Value) {
        let Some(name) = net.get("name").and_then(Value::as_str) else {
            return;
        };
        let pins = (net.get("pins").and_then(Value::as_array).into_iter())
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string);
        self.add(name, pins);
    }

    /// Put `nets` and `warnings` in `answer`, each only when it holds
    /// something, so a list that touched no net answers as it always did.
    pub(super) fn add_to(self, answer: &mut Value) {
        let Some(object) = answer.as_object_mut() else {
            return;
        };
        if !self.nets.is_empty() {
            let nets: Map<String, Value> = (self.nets.into_iter())
                .map(|(name, pins)| (name, json!({ "pins": pins })))
                .collect();
            object.insert("nets".to_string(), Value::Object(nets));
        }
        if !self.warnings.is_empty() {
            object.insert("warnings".to_string(), json!(self.warnings));
        }
    }
}

/// A net's pins as an answer names them, `designator.pin`.
fn net_pins(net: &Net) -> impl Iterator<Item = String> + '_ {
    (net.terminals.iter()).map(|t| format!("{}.{}", t.reference, t.pin))
}

/// Settle the nets of a list that has run, on the document it leaves: each
/// wire edit's `net` ([`settle_wire_nets`]), the net of each label or power
/// port an item placed or renamed in that item's answer, and the list's
/// [`ListNets`]. One netlist per sheet serves all of them.
pub(super) fn settle_list_nets(
    app: &Signex,
    runs: &[ListedRun],
    touched: &[Touched],
    results: &mut [Value],
) -> ListNets {
    // Each touched item's anchor, by sheet; `slots` points into them.
    let mut points: HashMap<&Path, Vec<Point>> = HashMap::new();
    let slots: Vec<Option<usize>> = (touched.iter())
        .map(|t| {
            let at = sheet_of(app, &t.path).and_then(|sheet| anchor(sheet, t))?;
            let on = points.entry(t.path.as_path()).or_default();
            on.push(at);
            Some(on.len() - 1)
        })
        .collect();
    let mut netlists: HashMap<&Path, Netlist> = HashMap::new();
    let mut found: HashMap<&Path, Vec<Option<usize>>> = HashMap::new();
    for (path, at) in &points {
        if let Some(sheet) = sheet_of(app, path) {
            let (netlist, on) = build_netlist_at(sheet, at);
            netlists.insert(*path, netlist);
            found.insert(*path, on);
        }
    }
    settle_wire_nets(app, runs, results, &mut netlists);
    let mut list = ListNets::default();
    for listed in runs {
        if let Some(net) = results.get(listed.index).and_then(|r| r.get("net")) {
            list.add_answer(net);
        }
    }
    for (t, &slot) in touched.iter().zip(&slots) {
        let path = t.path.as_path();
        let index = slot.and_then(|i| found.get(path)?.get(i).copied().flatten());
        let Some(net) = index.and_then(|n| netlists.get(path)?.nets.get(n)) else {
            continue;
        };
        list.add_net(net);
        if t.kind != ItemKind::Junction {
            answer_net(results, t.index, &net.name);
        }
    }
    list.warnings = port_warnings(app, touched);
    list
}

/// Where `item` meets its net on `sheet`: a label's position, a power port's
/// pin tip, a junction's position; `None` once a later item removed it.
fn anchor(sheet: &SchematicSheet, item: &Touched) -> Option<Point> {
    match item.kind {
        ItemKind::Label => (sheet.labels.iter())
            .find(|l| l.uuid == item.uuid)
            .map(|l| l.position),
        ItemKind::Junction => (sheet.junctions.iter())
            .find(|j| j.uuid == item.uuid)
            .map(|j| j.position),
        ItemKind::Port => {
            let port = sheet.symbols.iter().find(|s| s.uuid == item.uuid)?;
            let lib = sheet.resolve_lib_symbol(port);
            let tip = (lib.as_deref())
                .and_then(|lib| pin_tips(lib, port).next())
                .map(|(_, tip)| tip);
            Some(tip.unwrap_or(port.position))
        }
    }
}

/// Answer the net `name` for the item at `index`: an item that only ran
/// answers `{"net": {"name": ..}}`, and an object answer without a `net`
/// gains one. A wire edit's own `net` stays.
fn answer_net(results: &mut [Value], index: usize, name: &str) {
    let Some(slot) = results.get_mut(index) else {
        return;
    };
    let net = json!({ "name": name });
    if slot.is_null() {
        *slot = json!({ "net": net });
    } else if let Some(object) = slot.as_object_mut() {
        object.entry("net").or_insert(net);
    }
}

/// One line for each power port the list placed whose pin sits on a part's
/// pin with nothing there to connect them, by the ERC rule's own test
/// (`signex_erc::power_ports_on_pins`).
fn port_warnings(app: &Signex, touched: &[Touched]) -> Vec<String> {
    let mut placed: BTreeMap<&Path, HashSet<Uuid>> = BTreeMap::new();
    for t in touched.iter().filter(|t| t.placed && t.kind == ItemKind::Port) {
        placed.entry(t.path.as_path()).or_default().insert(t.uuid);
    }
    let mut warnings: Vec<String> = Vec::new();
    for (path, ports) in placed {
        let Some(sheet) = sheet_of(app, path) else {
            continue;
        };
        for on_pin in signex_erc::power_ports_on_pins(sheet) {
            if !ports.contains(&on_pin.port) {
                continue;
            }
            let line = format!(
                "The {} power port sits on pin {} without a wire, so it does not connect; draw a wire to the pin.",
                on_pin.net, on_pin.pin
            );
            if !warnings.contains(&line) {
                warnings.push(line);
            }
        }
    }
    warnings
}
