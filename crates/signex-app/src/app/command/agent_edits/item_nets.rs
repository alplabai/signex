//! The nets an edit list answers beyond its wire edits, read from the
//! document the whole list leaves: a label or power port an item placed or
//! renamed answers its net, the list names every net its items touched, and
//! a power port it placed on a part's pin without a wire is reported. See
//! `docs/AGENT_EDITS.md`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use signex_engine::{DocumentPatch, Engine};
use signex_net::build_netlist_at;
use signex_types::net::{Net, Netlist};
use signex_types::schematic::{Point, SchematicSheet, pin_tips};
use uuid::Uuid;

use super::apply::file_name;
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
/// and its junctions: compared across an item, to see what it did.
struct SheetItems {
    labels: HashMap<Uuid, String>,
    ports: HashMap<Uuid, String>,
    junctions: HashSet<Uuid>,
}

impl SheetItems {
    /// The items of the sheet at `path`; `None` when it is not loaded.
    fn on(app: &Signex, path: &Path) -> Option<Self> {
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

/// The patch bits an edit that places, removes or renames a label, a power
/// port or a junction reports.
const ON_NET_ITEMS: [DocumentPatch; 3] = [
    DocumentPatch::LABELS,
    DocumentPatch::SYMBOLS,
    DocumentPatch::JUNCTIONS,
];

/// Each sheet's [`SheetItems`] at the engine revision they were read at, so
/// a list reads a sheet's items again only after an edit that changed them:
/// a wire edit, or one that changed nothing, costs no read.
#[derive(Default)]
pub(super) struct ItemWatch {
    sheets: HashMap<PathBuf, (u64, SheetItems)>,
}

impl ItemWatch {
    /// Before an item on `path`: read its items unless the copy held is at
    /// the sheet's current revision.
    pub(super) fn before(&mut self, app: &Signex, path: &Path) {
        let revision = revision_of(app, path);
        let held = self.sheets.get(path).map(|(at, _)| *at);
        if revision.is_some() && held == revision {
            return;
        }
        match (revision, SheetItems::on(app, path)) {
            (Some(at), Some(items)) => {
                self.sheets.insert(path.to_path_buf(), (at, items));
            }
            _ => {
                self.sheets.remove(path);
            }
        }
    }

    /// What the item at `index` placed or renamed on `path`, which reported
    /// `patch`: nothing when the revision did not move or the patch names no
    /// label, symbol or junction (`DocumentPatch::NONE` reads as unknown).
    pub(super) fn after(
        &mut self,
        app: &Signex,
        index: usize,
        path: &Path,
        patch: DocumentPatch,
    ) -> Vec<Touched> {
        let Some(revision) = revision_of(app, path) else {
            self.sheets.remove(path);
            return Vec::new();
        };
        let Some((at, _)) = self.sheets.get_mut(path) else {
            return Vec::new();
        };
        if *at == revision {
            return Vec::new();
        }
        *at = revision;
        let named = ON_NET_ITEMS.iter().any(|bit| patch.intersects(*bit));
        if patch != DocumentPatch::NONE && !named {
            return Vec::new();
        }
        let Some(now) = SheetItems::on(app, path) else {
            self.sheets.remove(path);
            return Vec::new();
        };
        let Some((_, held)) = self.sheets.get_mut(path) else {
            return Vec::new();
        };
        let before = std::mem::replace(held, now);
        touched_by(index, path, &before, held)
    }
}

/// The engine revision of the sheet at `path`; `None` when it is not loaded.
fn revision_of(app: &Signex, path: &Path) -> Option<u64> {
    app.document_state.engines.get(path).map(Engine::revision)
}

/// What the item at `index` placed or renamed on `path`: the sheet's items
/// `after` it against `before`.
fn touched_by(index: usize, path: &Path, before: &SheetItems, after: &SheetItems) -> Vec<Touched> {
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
/// touched by name with its pins, and `warnings`. A net is held per sheet: a
/// sheet-local name (`N$1`) on two sheets is two nets.
#[derive(Default)]
pub(super) struct ListNets {
    nets: Vec<HeldNet>,
    warnings: Vec<String>,
}

/// One net of one sheet, with the pins the list reports on it.
struct HeldNet {
    path: PathBuf,
    name: String,
    pins: Vec<String>,
}

impl ListNets {
    /// Add `pins` to the net `name` of the sheet at `path`, each pin once.
    fn add(&mut self, path: &Path, name: &str, pins: impl IntoIterator<Item = String>) {
        let same = |net: &HeldNet| net.path == path && net.name == name;
        let at = match self.nets.iter().position(same) {
            Some(at) => at,
            None => {
                self.nets.push(HeldNet {
                    path: path.to_path_buf(),
                    name: name.to_string(),
                    pins: Vec::new(),
                });
                self.nets.len() - 1
            }
        };
        let held = &mut self.nets[at].pins;
        for pin in pins {
            if !held.contains(&pin) {
                held.push(pin);
            }
        }
    }

    fn add_net(&mut self, path: &Path, net: &Net) {
        self.add(path, &net.name, net_pins(net));
    }

    /// A wire edit's `net` answer, `{name, pins}`; `null` adds nothing.
    fn add_answer(&mut self, path: &Path, net: &Value) {
        let Some(name) = net.get("name").and_then(Value::as_str) else {
            return;
        };
        let pins = (net.get("pins").and_then(Value::as_array).into_iter())
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string);
        self.add(path, name, pins);
    }

    /// The `nets` object: by name, or by `<sheet file>:<name>` for a name
    /// the list touched on more than one sheet.
    fn nets_object(&self) -> Map<String, Value> {
        let mut object = Map::new();
        for net in &self.nets {
            let shared = self.nets.iter().filter(|n| n.name == net.name).count() > 1;
            let key = if shared {
                format!("{}:{}", file_name(&net.path), net.name)
            } else {
                net.name.clone()
            };
            object.insert(key, json!({ "pins": net.pins }));
        }
        object
    }

    /// Put `nets` and `warnings` in `answer`, each only when it holds
    /// something, so a list that touched no net answers as it always did.
    pub(super) fn add_to(self, answer: &mut Value) {
        let Some(object) = answer.as_object_mut() else {
            return;
        };
        if !self.nets.is_empty() {
            object.insert("nets".to_string(), Value::Object(self.nets_object()));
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
            list.add_answer(&listed.path, net);
        }
    }
    for (t, &slot) in touched.iter().zip(&slots) {
        let path = t.path.as_path();
        let index = slot.and_then(|i| found.get(path)?.get(i).copied().flatten());
        let Some(net) = index.and_then(|n| netlists.get(path)?.nets.get(n)) else {
            continue;
        };
        list.add_net(path, net);
        if t.kind != ItemKind::Junction {
            answer_net(results, t.index, &net.name);
        }
    }
    list.warnings = port_warnings(app, touched);
    list
}

/// Where `item` meets its net on `sheet`: a label's position, a power port's
/// pin tip, a junction's position; `None` once a later item removed it, and
/// for a port whose library symbol or pin does not resolve, which the
/// netlist gives no tip either.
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
            let lib = sheet.resolve_lib_symbol(port)?;
            pin_tips(&lib, port).next().map(|(_, tip)| tip)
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
    for t in touched
        .iter()
        .filter(|t| t.placed && t.kind == ItemKind::Port)
    {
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

#[cfg(test)]
#[path = "item_nets_tests.rs"]
mod tests;
