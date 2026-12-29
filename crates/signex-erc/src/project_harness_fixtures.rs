//! Projects of flat sheets with harness ports, for the Global harness port
//! pass (#4374): each sheet is a connector on a harness wire whose far end
//! carries a port label.

use std::collections::HashMap;

use signex_net::{ProjectGraph, ProjectRoot, SheetKey};
use signex_types::schematic::{
    ChildSheet, FillType, HarnessWire, Label, LabelType, Point, SchematicSheet, SheetPin,
};
use uuid::Uuid;

use crate::fixtures::harness_connector;

/// `main` as a flat root, and `io.snxsch`, a root whose Global port `UART`
/// only passes the harness on to the typed entry `UART` of `conn.snxsch`.
pub(crate) fn rev4381_global_port_through_a_carry(
    main: SchematicSheet,
    conn: SchematicSheet,
) -> OwnedProject {
    let (port, entry) = (pt(5.0, 20.0), pt(60.0, 20.0));
    let pin = SheetPin {
        uuid: Uuid::now_v7(),
        name: "UART".into(),
        direction: String::new(),
        position: entry,
        rotation: 0.0,
        auto_generated: false,
        user_moved: false,
        font: Default::default(),
    };
    let mut io = SchematicSheet::default();
    io.harness.wires.push(HarnessWire {
        uuid: Uuid::now_v7(),
        start: port,
        end: entry,
        locked: false,
    });
    io.labels.push(Label::new("UART", port, LabelType::Global));
    io.harness.entry_types.insert(pin.uuid, "UART".into());
    io.child_sheets.push(ChildSheet {
        uuid: Uuid::now_v7(),
        name: "conn".into(),
        filename: "conn.snxsch".into(),
        position: pt(60.0, 10.0),
        size: (20.0, 20.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![pin],
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    });
    let mut project = flat_project(vec![("main.snxsch", main), ("io.snxsch", io)]);
    let key = SheetKey::new("conn.snxsch");
    project.sheets.insert(key.clone(), conn);
    project.resolved.insert(key.clone(), HashMap::new());
    project.resolved.insert(
        SheetKey::new("io.snxsch"),
        HashMap::from([("conn.snxsch".to_string(), key)]),
    );
    project
}

/// A project's inputs, owned, so a test can hold the graph that borrows them.
pub(crate) struct OwnedProject {
    sheets: HashMap<SheetKey, SchematicSheet>,
    resolved: HashMap<SheetKey, HashMap<String, SheetKey>>,
    roots: Vec<ProjectRoot>,
}

impl OwnedProject {
    pub(crate) fn graph(&self) -> ProjectGraph<'_> {
        ProjectGraph {
            sheets: &self.sheets,
            resolved: &self.resolved,
            roots: &self.roots,
        }
    }
}

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A sheet with a connector of type `ty` and `entries`, and a label `kind`
/// named `name` at the far end of its harness wire.
pub(crate) fn port_sheet(
    ty: &str,
    entries: &[&str],
    name: &str,
    kind: LabelType,
) -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    let connector = harness_connector(ty, pt(10.0, 10.0), entries);
    let at = pt(60.0, 20.0);
    sheet.harness.wires.push(HarnessWire {
        uuid: Uuid::now_v7(),
        start: connector.tip_point(),
        end: at,
        locked: false,
    });
    sheet.labels.push(Label::new(name, at, kind));
    sheet.harness.connectors.push(connector);
    sheet
}

/// Every one of `sheets` (file name, sheet) a root of its own: a flat design.
pub(crate) fn flat_project(sheets: Vec<(&str, SchematicSheet)>) -> OwnedProject {
    let roots = sheets
        .iter()
        .map(|(key, _)| ProjectRoot {
            key: SheetKey::new(*key),
        })
        .collect();
    let resolved = sheets
        .iter()
        .map(|(key, _)| (SheetKey::new(*key), HashMap::new()))
        .collect();
    let sheets = sheets
        .into_iter()
        .map(|(key, sheet)| (SheetKey::new(key), sheet))
        .collect();
    OwnedProject {
        sheets,
        resolved,
        roots,
    }
}

/// Two flat sheets, each with `UART` (`TX`, `RX`) and a Global port `UART`.
pub(crate) fn two_flat_sheets() -> OwnedProject {
    let uart = || port_sheet("UART", &["TX", "RX"], "UART", LabelType::Global);
    flat_project(vec![("a.snxsch", uart()), ("b.snxsch", uart())])
}

/// A top sheet placing `child.snxsch` twice, and the child, a sheet as
/// [`port_sheet`] makes it.
pub(crate) fn child_placed_twice(child: SchematicSheet) -> OwnedProject {
    let symbol = |name: &str, x: f64| ChildSheet {
        uuid: Uuid::now_v7(),
        name: name.into(),
        filename: "child.snxsch".into(),
        position: pt(x, 10.0),
        size: (20.0, 20.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    };
    let mut top = SchematicSheet::default();
    top.child_sheets.push(symbol("one", 10.0));
    top.child_sheets.push(symbol("two", 60.0));
    let (top_key, child_key) = (SheetKey::new("top.snxsch"), SheetKey::new("child.snxsch"));
    OwnedProject {
        sheets: HashMap::from([(top_key.clone(), top), (child_key.clone(), child)]),
        resolved: HashMap::from([
            (
                top_key.clone(),
                HashMap::from([("child.snxsch".to_string(), child_key)]),
            ),
            (SheetKey::new("child.snxsch"), HashMap::new()),
        ]),
        roots: vec![ProjectRoot { key: top_key }],
    }
}
