//! The #4046 fixture: on one sheet, a local net label and a power port of the
//! same name are one net; a local label never reaches a port that is only on
//! another sheet. Every reader of the rule checks these same sheets:
//! `build_netlist`, the incremental derive, the project stitcher and
//! `flood_net_elements` here, ERC's context in `signex-erc`, and Update PCB's
//! `diff_board` in `signex-engine`. Rule: `docs/NET_NAMING.md`, "Net scope
//! (fixed)".
//!
//! Each part has pin 1 five mm left of its origin and pin 2 five mm right of
//! it; a port's pin tip is its origin.

use std::collections::HashMap;

use signex_types::schematic::{
    Label, LabelType, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, SchematicSheet,
    Symbol, Wire,
};
use uuid::Uuid;

use crate::{ProjectGraph, ProjectRoot, SheetKey};

/// The name every port and label of the fixture carries.
pub const GND: &str = "GND";
/// The key of sheet A: the parts R1 to R3.
pub const SHEET_A: &str = "a.snxsch";
/// The key of sheet B: the part R4 and its GND port.
pub const SHEET_B: &str = "b.snxsch";

const fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x4046_0000_0000 + n)
}

/// Sheet A's parts.
pub const R1: Uuid = id(0x01);
pub const R2: Uuid = id(0x02);
pub const R3: Uuid = id(0x03);
/// Sheet B's part.
pub const R4: Uuid = id(0x04);
/// Sheet A's GND port, on R1.2.
pub const PWR1: Uuid = id(0x11);
/// Sheet B's GND port, on R4.2.
pub const PWR2: Uuid = id(0x12);
/// The wire on R1.2 (to the port), R2.2 and R3.2 (each to a local label).
pub const WIRE_R1_2: Uuid = id(0x21);
pub const WIRE_R2_2: Uuid = id(0x22);
pub const WIRE_R3_2: Uuid = id(0x23);
/// The wires joining R1.1, R2.1 and R3.1.
pub const WIRE_PIN1_A: Uuid = id(0x24);
pub const WIRE_PIN1_B: Uuid = id(0x25);

const PART: &str = "fixture:R";
const PORT: &str = "fixture:PWR";

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn lib(lib_id: &str, pins: &[(&str, Point, PinDirection)]) -> LibSymbol {
    LibSymbol {
        id: lib_id.to_string(),
        reference: String::new(),
        value: String::new(),
        footprint: String::new(),
        datasheet: String::new(),
        description: String::new(),
        keywords: String::new(),
        fp_filters: String::new(),
        in_bom: true,
        on_board: true,
        in_pos_files: true,
        duplicate_pin_numbers_are_jumpers: false,
        graphics: Vec::new(),
        pins: pins
            .iter()
            .map(|(number, position, direction)| LibPin {
                unit: 0,
                body_style: 1,
                pin: Pin {
                    direction: *direction,
                    shape_style: PinShapeStyle::Plain,
                    inside_mark: None,
                    position: *position,
                    rotation: 0.0,
                    length: 0.0,
                    name: String::new(),
                    number: (*number).to_string(),
                    visible: true,
                    name_visible: true,
                    number_visible: true,
                },
            })
            .collect(),
        show_pin_numbers: true,
        show_pin_names: true,
        pin_name_offset: 0.0,
    }
}

/// An empty sheet holding the part and port library entries.
fn sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet {
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    let part = lib(
        PART,
        &[
            ("1", pt(-5.0, 0.0), PinDirection::Passive),
            ("2", pt(5.0, 0.0), PinDirection::Passive),
        ],
    );
    let port = lib(PORT, &[("1", pt(0.0, 0.0), PinDirection::PowerInput)]);
    sheet.lib_symbols.insert(PART.to_string(), part);
    sheet.lib_symbols.insert(PORT.to_string(), port);
    sheet
}

fn part(sheet: &mut SchematicSheet, uuid: Uuid, reference: &str, at: Point) {
    sheet.symbols.push(Symbol {
        uuid,
        lib_id: PART.to_string(),
        reference: reference.to_string(),
        value: "1k".to_string(),
        position: at,
        ..Default::default()
    });
}

fn port(sheet: &mut SchematicSheet, uuid: Uuid, reference: &str, value: &str, at: Point) {
    sheet.symbols.push(Symbol {
        uuid,
        lib_id: PORT.to_string(),
        reference: reference.to_string(),
        value: value.to_string(),
        is_power: true,
        position: at,
        ..Default::default()
    });
}

fn wire(sheet: &mut SchematicSheet, uuid: Uuid, a: Point, b: Point) {
    sheet.wires.push(Wire {
        uuid,
        start: a,
        end: b,
        ..Default::default()
    });
}

fn local_label(sheet: &mut SchematicSheet, uuid: Uuid, text: &str, at: Point) {
    sheet
        .labels
        .push(Label::with_id(uuid, text, at, LabelType::Net));
}

/// R1, R2 and R3 at x = 20 and y = 20, 40, 60; their pins 1 wired together,
/// each pin 2 on a stub to x = 35.
fn three_parts() -> SchematicSheet {
    let mut sheet = sheet();
    for (uuid, reference, y) in [(R1, "R1", 20.0), (R2, "R2", 40.0), (R3, "R3", 60.0)] {
        part(&mut sheet, uuid, reference, pt(20.0, y));
    }
    wire(&mut sheet, WIRE_PIN1_A, pt(15.0, 20.0), pt(15.0, 40.0));
    wire(&mut sheet, WIRE_PIN1_B, pt(15.0, 40.0), pt(15.0, 60.0));
    wire(&mut sheet, WIRE_R1_2, pt(25.0, 20.0), pt(35.0, 20.0));
    wire(&mut sheet, WIRE_R2_2, pt(25.0, 40.0), pt(35.0, 40.0));
    wire(&mut sheet, WIRE_R3_2, pt(25.0, 60.0), pt(35.0, 60.0));
    sheet
}

/// Sheet A without its port: local GND labels on R2.2 and R3.2.
#[must_use]
pub fn labels_only() -> SchematicSheet {
    let mut sheet = three_parts();
    local_label(&mut sheet, id(0x31), GND, pt(35.0, 40.0));
    local_label(&mut sheet, id(0x32), GND, pt(35.0, 60.0));
    sheet
}

/// Sheet A, the issue's sheet: a GND port on R1.2 and local GND labels on
/// R2.2 and R3.2, all one net GND.
#[must_use]
pub fn one_sheet() -> SchematicSheet {
    let mut sheet = labels_only();
    port(&mut sheet, PWR1, "#PWR1", GND, pt(35.0, 20.0));
    sheet
}

/// Sheet B: R4 at (20, 20), pin 1 on a stub, a GND port on pin 2's stub.
#[must_use]
pub fn port_sheet() -> SchematicSheet {
    let mut sheet = sheet();
    part(&mut sheet, R4, "R4", pt(20.0, 20.0));
    wire(&mut sheet, id(0x41), pt(15.0, 20.0), pt(5.0, 20.0));
    wire(&mut sheet, id(0x42), pt(25.0, 20.0), pt(35.0, 20.0));
    port(&mut sheet, PWR2, "#PWR2", GND, pt(35.0, 20.0));
    sheet
}

/// R1 at (20, 20) with a local VCC label on pin 1's stub and a local GND
/// label on pin 2's, and a GND and a VCC port whose tips only touch at
/// (50, 50). The touching ports join nothing by name
/// (`touching_port_conflicts`), so the two labels stay two nets.
#[must_use]
pub fn touching_ports() -> SchematicSheet {
    let mut sheet = sheet();
    part(&mut sheet, R1, "R1", pt(20.0, 20.0));
    wire(&mut sheet, WIRE_PIN1_A, pt(15.0, 20.0), pt(5.0, 20.0));
    wire(&mut sheet, WIRE_R1_2, pt(25.0, 20.0), pt(35.0, 20.0));
    local_label(&mut sheet, id(0x31), "VCC", pt(5.0, 20.0));
    local_label(&mut sheet, id(0x32), GND, pt(35.0, 20.0));
    port(&mut sheet, PWR1, "#PWR1", GND, pt(50.0, 50.0));
    port(&mut sheet, PWR2, "#PWR2", "VCC", pt(50.0, 50.0));
    sheet
}

/// A project of flat pages, owned, for [`Project::graph`].
#[derive(Debug, Clone)]
pub struct Project {
    pub sheets: HashMap<SheetKey, SchematicSheet>,
    pub resolved: HashMap<SheetKey, HashMap<String, SheetKey>>,
    pub roots: Vec<ProjectRoot>,
}

impl Project {
    /// `pages` as flat top-level pages, the first the project root.
    #[must_use]
    pub fn of_pages(pages: Vec<(&str, SchematicSheet)>) -> Self {
        let mut project = Self {
            sheets: HashMap::new(),
            resolved: HashMap::new(),
            roots: Vec::new(),
        };
        for (key, sheet) in pages {
            let key = SheetKey::new(key);
            project.resolved.insert(key.clone(), HashMap::new());
            project.roots.push(ProjectRoot { key: key.clone() });
            project.sheets.insert(key, sheet);
        }
        project
    }

    /// The graph the stitcher reads.
    #[must_use]
    pub fn graph(&self) -> ProjectGraph<'_> {
        ProjectGraph {
            sheets: &self.sheets,
            resolved: &self.resolved,
            roots: &self.roots,
        }
    }
}

/// Sheet A ([`one_sheet`]) alone.
#[must_use]
pub fn one_sheet_project() -> Project {
    Project::of_pages(vec![(SHEET_A, one_sheet())])
}

/// Sheet A with its port and local labels, and sheet B with its port: R1.2,
/// R2.2, R3.2 and R4.2 are one net GND. The local labels reach sheet B
/// through sheet A's own port.
#[must_use]
pub fn joined_project() -> Project {
    Project::of_pages(vec![(SHEET_A, one_sheet()), (SHEET_B, port_sheet())])
}

/// Sheet A with local labels only, and sheet B with its port: the labels'
/// net and the port's net stay apart.
#[must_use]
pub fn apart_project() -> Project {
    Project::of_pages(vec![(SHEET_A, labels_only()), (SHEET_B, port_sheet())])
}
