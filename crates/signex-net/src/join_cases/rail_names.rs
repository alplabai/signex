//! Designs where renaming a rail changes which pins are one net (#4071): the
//! new name is in use already, or something keeps the old one. Read by the
//! netlist comparison here and by the rename in `signex-app`. Rule:
//! `docs/NET_NAMING.md`, "Renaming a rail".

use signex_types::schematic::{Bus, BusEntry, Label, LabelType, Point, SchematicSheet, SheetPin};
use uuid::Uuid;

use super::label_port_join::{
    CHILD, GND, PWR1, Project, R1, R2, R3, R5, TOP, part, place_child, port, port_sheet, sheet,
    wire,
};

/// The rail of [`two_names`].
pub const RAIL: &str = "+3V3";
/// The local label of [`two_names`], a net of its own.
pub const OTHER: &str = "VDD_IO";
/// The bus of [`bus_member`].
pub const BUS: &str = "{GND SDA}";

const fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x4071_0000_0000 + n)
}

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn sheet_pin(uuid: Uuid, name: &str, position: Point) -> SheetPin {
    SheetPin {
        uuid,
        name: name.to_string(),
        direction: "input".to_string(),
        position,
        rotation: 0.0,
        auto_generated: false,
        user_moved: false,
        font: Default::default(),
    }
}

/// A stub from pin 2 of a part at (20, `y`) to (35, `y`), with a label there.
fn labelled_stub(sheet: &mut SchematicSheet, n: u128, y: f64, text: &str, kind: LabelType) {
    let end = pt(35.0, y);
    wire(sheet, id(n), pt(25.0, y), end);
    let label = Label::with_id(id(n + 0x100), text, end, kind);
    sheet.labels.push(label);
}

/// A port [`RAIL`] (`PWR1`) on R1.2 and a local label [`OTHER`] on R5.2: two
/// nets, which are one once the rail is named [`OTHER`].
#[must_use]
pub fn two_names() -> SchematicSheet {
    let mut sheet = sheet();
    part(&mut sheet, R1, "R1", pt(20.0, 20.0));
    part(&mut sheet, R5, "R5", pt(20.0, 40.0));
    wire(&mut sheet, id(0x01), pt(25.0, 20.0), pt(35.0, 20.0));
    port(&mut sheet, PWR1, "#PWR1", RAIL, pt(35.0, 20.0));
    labelled_stub(&mut sheet, 0x02, 40.0, OTHER, LabelType::Net);
    sheet
}

/// The top sheet has a GND port (`PWR2`) on R4.2 and the child's sheet pin
/// GND wired to R3.2. The child has a Port (global label) GND on R1.2 and,
/// `with_entry`, a sheet entry GND on R2.2. All are one net, and a rename of
/// the rail takes only R4.2 and R1.2 along.
#[must_use]
pub fn pin_bound_to_port(with_entry: bool) -> Project {
    let mut top = port_sheet();
    part(&mut top, R3, "R3", pt(20.0, 50.0));
    wire(&mut top, id(0x11), pt(25.0, 50.0), pt(60.0, 50.0));
    let pin = sheet_pin(id(0x12), GND, pt(60.0, 50.0));
    place_child(&mut top, id(0x13), CHILD, 60.0, vec![pin]);

    let mut child = sheet();
    part(&mut child, R1, "R1", pt(20.0, 20.0));
    labelled_stub(&mut child, 0x14, 20.0, GND, LabelType::Global);
    if with_entry {
        part(&mut child, R2, "R2", pt(20.0, 40.0));
        labelled_stub(&mut child, 0x15, 40.0, GND, LabelType::Hierarchical);
    }
    Project::of_hierarchy(TOP, top, vec![(CHILD, child)])
}

/// [`BUS`] down x = 100, with an entry to a wire labelled GND, on pin 1 of
/// the part `uuid`.
fn bus_with_gnd(sheet: &mut SchematicSheet, n: u128, uuid: Uuid, reference: &str) {
    sheet.buses.push(Bus {
        uuid: id(n),
        start: pt(100.0, 0.0),
        end: pt(100.0, 40.0),
        ..Default::default()
    });
    sheet.bus_entries.push(BusEntry {
        uuid: id(n + 1),
        position: pt(100.0, 5.0),
        size: (2.54, 2.54),
    });
    part(sheet, uuid, reference, pt(120.0, 7.54));
    wire(sheet, id(n + 2), pt(102.54, 7.54), pt(115.0, 7.54));
    let label = Label::with_id(id(n + 3), GND, pt(108.0, 7.54), LabelType::Net);
    sheet.labels.push(label);
}

/// The child's GND port (`PWR1`, on R1.2) is on R5.1 through a local label,
/// and R3.1 of the top sheet is on that net through the member GND of [`BUS`],
/// a sheet pin above and a sheet entry below. A rename of the rail takes the
/// child's wire off the bus member.
#[must_use]
pub fn bus_member() -> Project {
    let mut top = sheet();
    bus_with_gnd(&mut top, 0x21, R3, "R3");
    let pin = sheet_pin(id(0x31), BUS, pt(100.0, 40.0));
    place_child(&mut top, id(0x32), CHILD, 100.0, vec![pin]);

    let mut child = sheet();
    part(&mut child, R1, "R1", pt(20.0, 20.0));
    wire(&mut child, id(0x41), pt(25.0, 20.0), pt(35.0, 20.0));
    port(&mut child, PWR1, "#PWR1", GND, pt(35.0, 20.0));
    bus_with_gnd(&mut child, 0x42, R5, "R5");
    let entry = Label::with_id(id(0x51), BUS, pt(100.0, 40.0), LabelType::Hierarchical);
    child.labels.push(entry);
    Project::of_hierarchy(TOP, top, vec![(CHILD, child)])
}
