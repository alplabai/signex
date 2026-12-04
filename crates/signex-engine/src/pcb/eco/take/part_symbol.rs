//! The part a board-only footprint is added to the schematic as (#2691): a
//! box with one pin per pad number, half down the left side and the rest
//! down the right, on the 2.54 mm grid. The person swaps it for a library
//! part later (Change Component); this carries the designator, value and
//! pads over, and names the library entry after the board's footprint.

use signex_types::schematic::{
    Aabb, FillType, Graphic, LibGraphic, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point,
};

const GRID: f64 = 2.54;
/// Half the body's width.
const HALF_WIDTH: f64 = 2.0 * GRID;

/// The rows of pins down each side.
fn rows(pads: usize) -> usize {
    pads.div_ceil(2).max(1)
}

/// The box the part covers with its origin at `at`, in sheet space (Y
/// down): across its pin tips, from one grid step above the first pin row
/// to one below the last, where the body ends.
pub(super) fn part_bounds(at: Point, pads: usize) -> Aabb {
    let reach = HALF_WIDTH + GRID;
    Aabb::new(
        at.x - reach,
        at.y - GRID,
        at.x + reach,
        at.y + rows(pads) as f64 * GRID,
    )
}

/// The letters a designator starts with (`R` of `R12`), for the library
/// entry's reference prefix.
fn prefix(reference: &str) -> String {
    let letters: String = reference
        .chars()
        .take_while(|c| c.is_alphabetic() || *c == '#')
        .collect();
    if letters.is_empty() {
        "U".to_string()
    } else {
        letters
    }
}

/// The library entry of the part: pins at local y = 0, -2.54, … with the
/// body round them; a pin's tip is its outer end (library space, Y up).
pub(super) fn board_part_symbol(
    reference: &str,
    value: &str,
    footprint: &str,
    pads: &[String],
) -> LibSymbol {
    let rows = rows(pads.len());
    let bottom = -(rows as f64) * GRID;
    let body = LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(-HALF_WIDTH, GRID),
            end: Point::new(HALF_WIDTH, bottom),
            width: 0.0,
            fill: FillType::None,
        },
        authored_fill: None,
    };
    let pins = pads
        .iter()
        .enumerate()
        .map(|(i, number)| {
            let (left, row) = (i < rows, i % rows);
            let x = HALF_WIDTH + GRID;
            LibPin {
                unit: 0,
                body_style: 1,
                pin: Pin {
                    direction: PinDirection::Passive,
                    shape_style: PinShapeStyle::Plain,
                    inside_mark: None,
                    position: Point::new(if left { -x } else { x }, -(row as f64) * GRID),
                    // The pin points from its tip to the body.
                    rotation: if left { 0.0 } else { 180.0 },
                    length: GRID,
                    name: number.clone(),
                    number: number.clone(),
                    visible: true,
                    name_visible: false,
                    number_visible: true,
                },
            }
        })
        .collect();
    let id = if footprint.is_empty() {
        format!("board_part:{reference}")
    } else {
        format!("board_part:{footprint}")
    };
    LibSymbol {
        id,
        reference: prefix(reference),
        value: value.to_string(),
        // The footprint is assigned in Assign Footprints (#2653).
        footprint: String::new(),
        datasheet: String::new(),
        description: "Added from the board by Compare Board with Schematic".to_string(),
        keywords: String::new(),
        fp_filters: String::new(),
        in_bom: true,
        on_board: true,
        in_pos_files: true,
        duplicate_pin_numbers_are_jumpers: false,
        graphics: vec![body],
        pins,
        show_pin_numbers: true,
        show_pin_names: false,
        pin_name_offset: 0.0,
    }
}
