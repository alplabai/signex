//! Device sheet symbols (#3511): a sheet symbol whose child sheet is a
//! library device schematic, linked by `ChildSheet::library_sheet`. Its
//! entries come from the device sheet's ports; the device sheet is read-only
//! and only ever borrowed here. The rules: docs/DECISIONS.md, "Device sheet
//! symbols".

use signex_net::SheetPinContacts;
use signex_types::object_id::IdSource;
use signex_types::schematic::{
    ChildSheet, GRID_MM, LibrarySheetLink, Point, SchematicSheet, SheetPin, sheet_entry_port,
};

use crate::command::{Command, SheetPort};
use crate::sheet::{exposed_sheet_ports, free_pin_anchor, normalize_sheet_pin_direction};
use crate::sheet_placement::child_sheet_from_corners;
use crate::sheet_sync::sheet_symbol_from_sheet;

/// How a device sheet symbol's entries differ from its library sheet's ports.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DevicePortChanges {
    /// Ports with no entry on the symbol.
    pub added: Vec<String>,
    /// Entries with no port, by the name the entry has.
    pub removed: Vec<String>,
    /// Ports whose entry has another direction.
    pub changed: Vec<String>,
}

impl DevicePortChanges {
    /// The symbol's entries already match the library sheet's ports.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// The port each entry of `symbol` keeps, by index into `ports`, or `None`
/// for an entry with no port. An entry meets its port by `sheet_entry_port`;
/// a second entry for a port an earlier entry keeps has none.
fn entry_ports(symbol: &ChildSheet, ports: &[SheetPort]) -> Vec<Option<usize>> {
    let mut kept = vec![false; ports.len()];
    symbol
        .pins
        .iter()
        .map(|pin| {
            let name = sheet_entry_port(&symbol.name, &pin.name)?;
            let index = ports.iter().position(|port| port.name == name)?;
            let first = !std::mem::replace(&mut kept[index], true);
            first.then_some(index)
        })
        .collect()
}

fn direction_differs(pin: &SheetPin, port: &SheetPort) -> bool {
    normalize_sheet_pin_direction(&pin.direction) != normalize_sheet_pin_direction(&port.direction)
}

/// The ports no entry keeps.
fn unkept<'a>(
    ports: &'a [SheetPort],
    meets: &'a [Option<usize>],
) -> impl Iterator<Item = &'a SheetPort> + 'a {
    ports
        .iter()
        .enumerate()
        .filter(|(index, _)| !meets.contains(&Some(*index)))
        .map(|(_, port)| port)
}

fn port_changes(symbol: &ChildSheet, ports: &[SheetPort]) -> DevicePortChanges {
    let meets = entry_ports(symbol, ports);
    let mut changes = DevicePortChanges::default();
    for (pin, meet) in symbol.pins.iter().zip(&meets) {
        match meet {
            None => changes.removed.push(pin.name.clone()),
            Some(index) if direction_differs(pin, &ports[*index]) => {
                changes.changed.push(ports[*index].name.clone());
            }
            Some(_) => {}
        }
    }
    changes.added = unkept(ports, &meets)
        .map(|port| port.name.clone())
        .collect();
    changes
}

/// Compare `symbol`'s entries with `library_sheet`'s ports, by name; a
/// changed direction counts as changed.
pub fn device_port_changes(
    symbol: &ChildSheet,
    library_sheet: &SchematicSheet,
) -> DevicePortChanges {
    port_changes(symbol, &exposed_sheet_ports(library_sheet))
}

/// The command that applies `library_sheet`'s ports to the device sheet
/// symbol `symbol` on its sheet: kept entries stay in place, new ports get
/// entries, removed ports' entries are dropped. One undo step. `None` when
/// nothing differs.
pub fn update_from_library_command(
    symbol: &ChildSheet,
    library_sheet: &SchematicSheet,
) -> Option<Command> {
    let ports = exposed_sheet_ports(library_sheet);
    if port_changes(symbol, &ports).is_empty() {
        return None;
    }
    Some(Command::ApplyLibrarySheetPorts {
        sheet_id: symbol.uuid,
        ports,
    })
}

/// `Command::ApplyLibrarySheetPorts` on `symbol`: a kept entry keeps its
/// place, id and flags and takes its port's direction; every other entry is
/// dropped; a port with no entry gets one in the first free edge slot, as
/// Sync Sheet Pins places it. When its edge is full the body grows down a
/// grid step at a time until a slot is free, so every library port gets an
/// entry (#3511: Update from Library applies the library sheet's ports). A
/// dropped entry's spot stays taken, since its wire may still end there. New
/// ids come from `ids`. Returns whether anything changed.
pub(crate) fn apply_library_ports(
    symbol: &mut ChildSheet,
    ports: &[SheetPort],
    blockers: &SheetPinContacts,
    ids: &mut dyn IdSource,
) -> bool {
    let meets = entry_ports(symbol, ports);
    let old = std::mem::take(&mut symbol.pins);
    let mut taken: Vec<Point> = old.iter().map(|pin| pin.position).collect();
    let mut changed = false;
    for (mut pin, meet) in old.into_iter().zip(&meets) {
        let Some(index) = meet else {
            changed = true;
            continue;
        };
        if direction_differs(&pin, &ports[*index]) {
            pin.direction = normalize_sheet_pin_direction(&ports[*index].direction).to_string();
            changed = true;
        }
        symbol.pins.push(pin);
    }
    for port in unkept(ports, &meets) {
        let direction = normalize_sheet_pin_direction(&port.direction);
        let Some((x, y, rotation)) = growing_anchor(symbol, direction, &taken, blockers) else {
            continue;
        };
        taken.push(Point::new(x, y));
        symbol.pins.push(SheetPin {
            uuid: ids.next_id(),
            name: port.name.clone(),
            direction: direction.to_string(),
            position: Point::new(x, y),
            rotation,
            auto_generated: true,
            user_moved: false,
            font: Default::default(),
        });
        changed = true;
    }
    changed
}

/// How many grid steps the body may grow for one new entry before giving up
/// (a blocker on every slot below, which a real sheet does not have).
const MAX_GROW_STEPS: usize = 256;

/// The first free edge slot for a `direction` entry on `symbol`, growing its
/// body down one grid step at a time while the edge is full.
fn growing_anchor(
    symbol: &mut ChildSheet,
    direction: &str,
    taken: &[Point],
    blockers: &SheetPinContacts,
) -> Option<(f64, f64, f64)> {
    for _ in 0..MAX_GROW_STEPS {
        if let Some(anchor) = free_pin_anchor(symbol, direction, taken, blockers) {
            return Some(anchor);
        }
        symbol.size.1 += GRID_MM;
    }
    free_pin_anchor(symbol, direction, taken, blockers)
}

/// A new device sheet symbol for placement, named `name`, linked to
/// `library_sheet` by `link` and referencing `link.path`, one entry per
/// port. The body spans `corners`; equal corners (a click-place), or a drag
/// too small for `child_sheet_from_corners`, get the size fitted to the
/// ports at the first corner. A dragged body keeps its width and grows to
/// the fitted height when it is shorter, so every entry lies on its edge.
/// Ids come from `ids`.
pub fn device_sheet_symbol(
    library_sheet: &SchematicSheet,
    link: LibrarySheetLink,
    name: &str,
    corners: (Point, Point),
    ids: &mut dyn IdSource,
) -> ChildSheet {
    let (a, b) = corners;
    let body = child_sheet_from_corners(a, b, name, ids);
    let at = body.as_ref().map_or(a, |body| body.position);
    let mut symbol = sheet_symbol_from_sheet(library_sheet, &link.path, name, at, ids);
    if let Some(body) = body {
        fit_to_body(&mut symbol, body.size);
    }
    symbol.library_sheet = Some(link);
    symbol
}

/// Give `symbol` the dragged body `size`: the right-edge (output) entries
/// move with the right edge, and the height never drops below the fitted
/// one.
fn fit_to_body(symbol: &mut ChildSheet, size: (f64, f64)) {
    let right = symbol.position.x + size.0;
    for pin in &mut symbol.pins {
        if pin.direction == "output" {
            pin.position.x = right;
        }
    }
    symbol.size = (size.0, size.1.max(symbol.size.1));
}
