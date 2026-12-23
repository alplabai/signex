//! A stock multi-pad land placed on the top side, unrotated, from the
//! Components panel, then read back from the top copper Gerber that
//! File ▸ Fabrication Outputs writes. The Gerber frame is y up and seen from
//! above, so a real package's pin numbers run counter-clockwise there from
//! pin 1. Each pad flash is named by its `%TO.P` attribute, the board pad
//! number copied from the library file.
//!
//! The real `Stock.snxlib`: STOCK-IC_Generic's default footprint is SOIC-8,
//! STOCK-Q_NPN's is SOT-23.

use std::path::PathBuf;

use signex_app::app::{FabOutputsMsg, InputMsg, Message, Signex};
use signex_output::fab::FabFrame;
use signex_types::pcb::{Footprint, PcbBoard};
use uuid::Uuid;

use crate::board_part_place::{Fixture, click, open_with, place, placed};
use crate::fab_outputs::{menu_row, send};
use crate::library_footprint_pick::{key_of, select};
use crate::settle_support::settle;

/// The stock SOIC-8 and SOT-23 footprint files.
const SOIC8: &str = "019df45d-af5f-7bb0-914a-26b538180e51";
const SOT23: &str = "1fee7be8-629b-447a-a98e-746df8bed8af";

/// Where each part is placed, in board model mm.
const AT: (f64, f64) = (20.0, 10.0);

/// An empty 40 x 20 mm board.
fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "version": 1,
        "outline": [
            {"x": 0.0, "y": 0.0}, {"x": 40.0, "y": 0.0},
            {"x": 40.0, "y": 20.0}, {"x": 0.0, "y": 20.0}
        ]
    }))
    .unwrap()
}

/// The pad numbers of the stock footprint `uuid`, in the library file's order.
fn library_pad_numbers(uuid: &str) -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/stock-library/footprints")
        .join(format!("{uuid}.snxfpt"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let file = signex_library::FootprintFile::from_bytes(&bytes).expect("a footprint file");
    file.footprints[0]
        .pads
        .iter()
        .map(|pad| pad.number.clone())
        .collect()
}

/// Place the stock row `pn` at [`AT`] as a user does (select, Place, click),
/// then Generate from File ▸ Fabrication Outputs. Returns the placed
/// footprint and the top copper Gerber.
fn place_and_export(pn: &str) -> (Footprint, String) {
    let Fixture { mut app, _tmp } = open_with(board());
    let key = key_of(&app, pn);
    select(&mut app, &key);
    place(&mut app, &key);
    click(&mut app, AT.0, AT.1);
    settle(
        &mut app,
        Message::Input(InputMsg::EscapePressed { window: None }),
    );
    let footprint = placed(&app).pop().expect("placed");
    assert_eq!(footprint.layer, "TopCopper", "on the top side");
    assert_eq!(footprint.rotation, 0.0, "unrotated");
    (footprint, top_copper(&mut app))
}

fn top_copper(app: &mut Signex) -> String {
    menu_row(app);
    send(app, Message::from(FabOutputsMsg::GenerateRequested));
    let state = app.ui_state.fab_outputs.as_ref().expect("the dialog");
    let written = match &state.outcome {
        Some(Ok(written)) => written,
        other => panic!("written, not {other:?}"),
    };
    let name = written
        .files
        .iter()
        .find(|name| name.ends_with("-copper-l1-top.gbr"))
        .expect("a top copper image");
    std::fs::read_to_string(written.folder.join(name)).expect("read the top copper")
}

/// The scale from a Gerber coordinate integer to mm, from the file's
/// `%FS…%` and `%MO…%` lines.
fn mm_per_unit(gerber: &str) -> f64 {
    let format = gerber
        .lines()
        .find_map(|line| line.strip_prefix("%FSLAX"))
        .expect("absolute coordinates, leading zeros omitted");
    let decimals: i32 = format[1..2].parse().expect("the decimals");
    let unit = if gerber.contains("%MOIN*%") {
        25.4
    } else {
        assert!(gerber.contains("%MOMM*%"), "units in mm or inch");
        1.0
    };
    unit / 10f64.powi(decimals)
}

/// Every pad flash of `designator`: the pin its `%TO.P` attribute names and
/// its centre, in mm in the Gerber frame.
fn pad_flashes(gerber: &str, designator: &str) -> Vec<(String, [f64; 2])> {
    let scale = mm_per_unit(gerber);
    let prefix = format!("%TO.P,{designator},");
    let mut pin: Option<String> = None;
    let mut flashes = Vec::new();
    for line in gerber.lines() {
        if let Some(rest) = line.strip_prefix(prefix.as_str()) {
            pin = rest.strip_suffix("*%").map(str::to_owned);
        } else if line == "%TD*%" {
            pin = None;
        } else if let (Some(pin), Some(xy)) = (&pin, line.strip_suffix("D03*")) {
            let (x, y) = xy
                .strip_prefix('X')
                .and_then(|xy| xy.split_once('Y'))
                .unwrap_or_else(|| panic!("a flash at X…Y…: {line}"));
            let coord = |v: &str| v.parse::<i64>().expect("an integer coordinate") as f64 * scale;
            flashes.push((pin.clone(), [coord(x), coord(y)]));
        }
    }
    flashes
}

/// The pad centres of `footprint` in the Gerber, relative to its origin, in
/// the order of the library file's pad numbers.
fn pins_in_library_order(footprint: &Footprint, gerber: &str, library: &str) -> Vec<[f64; 2]> {
    let origin = FabFrame::of(&board())
        .of_mm(footprint.position, "footprint origin")
        .expect("a finite origin");
    let origin = [origin.x as f64 * 1e-6, origin.y as f64 * 1e-6];
    let flashes = pad_flashes(gerber, &footprint.reference);
    let numbers = library_pad_numbers(library);
    assert_eq!(
        flashes.len(),
        numbers.len(),
        "one flash per library pad: {flashes:?}"
    );
    numbers
        .iter()
        .map(|number| {
            let (_, at) = flashes
                .iter()
                .find(|(pin, _)| pin == number)
                .unwrap_or_else(|| panic!("no flash for pad {number}: {flashes:?}"));
            [at[0] - origin[0], at[1] - origin[1]]
        })
        .collect()
}

/// The signed area of the polygon through `points` in order: positive when
/// it turns counter-clockwise in a y-up frame.
fn signed_area(points: &[[f64; 2]]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

fn assert_counter_clockwise(name: &str, pins: &[[f64; 2]]) {
    let area = signed_area(pins);
    assert!(
        area > 0.0,
        "{name}: pins 1..{} turn clockwise seen from above (signed area {area}): {pins:?}",
        pins.len()
    );
}

#[test]
fn a_stock_soic8_on_top_runs_counter_clockwise_in_the_top_copper_gerber() {
    let (footprint, gerber) = place_and_export("STOCK-IC_Generic");
    assert_eq!(footprint.footprint_id, "SOIC-8");
    let pins = pins_in_library_order(&footprint, &gerber, SOIC8);
    assert_counter_clockwise("SOIC-8", &pins);
    // The stock land stands its rows upright: pin 1 at the top of the left
    // column, pins 1-4 down the left column, pins 5-8 up the right column.
    let (left, right) = pins.split_at(4);
    assert!(
        left.iter().all(|p| p[0] < 0.0) && right.iter().all(|p| p[0] > 0.0),
        "pins 1-4 on the left, 5-8 on the right: {pins:?}"
    );
    assert!(
        left.windows(2).all(|w| w[1][1] < w[0][1]),
        "pins 1-4 run down the left column: {pins:?}"
    );
    assert!(
        right.windows(2).all(|w| w[1][1] > w[0][1]),
        "pins 5-8 run up the right column: {pins:?}"
    );
}

#[test]
fn a_stock_sot23_on_top_runs_counter_clockwise_in_the_top_copper_gerber() {
    let (footprint, gerber) = place_and_export("STOCK-Q_NPN");
    assert_eq!(footprint.footprint_id, "SOT-23");
    let pins = pins_in_library_order(&footprint, &gerber, SOT23);
    assert_counter_clockwise("SOT-23", &pins);
    let [one, two, three] = [pins[0], pins[1], pins[2]];
    assert!(one[0] < 0.0 && one[1] < 0.0, "pin 1 bottom left: {pins:?}");
    assert!(two[0] > 0.0 && two[1] < 0.0, "pin 2 bottom right: {pins:?}");
    assert!(three[1] > 0.0, "pin 3 on top: {pins:?}");
}
