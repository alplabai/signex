//! A stock multi-pad land placed on the top side, unrotated, from the
//! Components panel, then read back from the top copper Gerber that
//! File ▸ Fabrication Outputs writes. The Gerber frame is y up and seen from
//! above, so a real package's pin numbers run counter-clockwise there from
//! pin 1. Each pad flash is named by its `%TO.P` attribute, the board pad
//! number copied from the library file.
//!
//! The real `Stock.snxlib`: STOCK-IC_Generic's default footprint is SOIC-8,
//! STOCK-Q_NPN's is SOT-23, STOCK-Conn_2x05's is PinHeader-2x05.
//!
//! `every_stock_land_with_more_than_two_pads_is_numbered_as_seen_from_the_top`
//! reads every committed stock land with more than two pads and checks its
//! numbering against the kind declared for it in [`TURNS`].

use std::path::{Path, PathBuf};

use signex_app::app::{EditMsg, FabOutputsMsg, InputMsg, Message, Signex};
use signex_library::PadShape;
use signex_output::fab::FabFrame;
use signex_types::pcb::{Footprint, PcbBoard};
use uuid::Uuid;

use crate::board_part_place::{Fixture, click, open_with, place, placed};
use crate::fab_outputs::{menu_row, send};
use crate::library_footprint_pick::{key_of, select};
use crate::settle_support::settle;

/// The stock SOIC-8, SOT-23 and PinHeader-2x05 footprint files.
const SOIC8: &str = "019df45d-af5f-7bb0-914a-26b538180e51";
const SOT23: &str = "1fee7be8-629b-447a-a98e-746df8bed8af";
const HEADER_2X05: &str = "01a229f1-29bc-724d-be0c-cdc315de25b6";

/// Where each part is placed, in board model mm.
const AT: (f64, f64) = (20.0, 10.0);

/// Two coordinates closer than this, in mm, are the same.
const EPS: f64 = 1e-6;

/// The board side a part is placed on, and its copper image.
#[derive(Clone, Copy)]
enum Side {
    Top,
    Bottom,
}

impl Side {
    fn layer(self) -> &'static str {
        match self {
            Side::Top => "TopCopper",
            Side::Bottom => "BottomCopper",
        }
    }

    /// The end of the copper Gerber's file name on a two-layer board.
    fn copper_file(self) -> &'static str {
        match self {
            Side::Top => "-copper-l1-top.gbr",
            Side::Bottom => "-copper-l2-bottom.gbr",
        }
    }
}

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

/// The committed stock footprint folder.
fn stock_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/stock-library/footprints")
}

/// The one footprint of the stock file at `path`.
fn read_stock(path: &Path) -> signex_library::Footprint {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let file = signex_library::FootprintFile::from_bytes(&bytes).expect("a footprint file");
    file.footprints
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("{}: no footprint", path.display()))
}

/// The pad numbers of the stock footprint `uuid`, in the library file's order.
fn library_pad_numbers(uuid: &str) -> Vec<String> {
    read_stock(&stock_dir().join(format!("{uuid}.snxfpt")))
        .pads
        .iter()
        .map(|pad| pad.number.clone())
        .collect()
}

/// Place the stock row `pn` at [`AT`] as a user does (select, Place, click),
/// then Generate from File ▸ Fabrication Outputs. Returns the placed
/// footprint and the top copper Gerber.
fn place_and_export(pn: &str) -> (Footprint, String) {
    place_and_export_on(pn, Side::Top)
}

/// [`place_and_export`] on `side`: for the bottom, Flip Selection (`L`)
/// while the part is on the cursor. Returns the copper Gerber of `side`.
fn place_and_export_on(pn: &str, side: Side) -> (Footprint, String) {
    let Fixture { mut app, _tmp } = open_with(board());
    let key = key_of(&app, pn);
    select(&mut app, &key);
    place(&mut app, &key);
    if let Side::Bottom = side {
        settle(&mut app, Message::Edit(EditMsg::FlipSelection));
    }
    click(&mut app, AT.0, AT.1);
    settle(
        &mut app,
        Message::Input(InputMsg::EscapePressed { window: None }),
    );
    let footprint = placed(&app).pop().expect("placed");
    assert_eq!(footprint.layer, side.layer(), "on the chosen side");
    assert_eq!(footprint.rotation, 0.0, "unrotated");
    let gerber = copper(&mut app, side);
    (footprint, gerber)
}

/// Generate from File ▸ Fabrication Outputs and read the copper Gerber of
/// `side`.
fn copper(app: &mut Signex, side: Side) -> String {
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
        .find(|name| name.ends_with(side.copper_file()))
        .unwrap_or_else(|| panic!("a {} image in {:?}", side.layer(), written.files));
    std::fs::read_to_string(written.folder.join(name)).expect("read the copper image")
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

/// A two-row header seen from above, in a y-up frame (`pins` in number
/// order): pin 1 top left, pin 2 beside it on the right, pin 3 under pin 1,
/// so 1, 2, 3 turn clockwise; no pin is above pin 1.
fn assert_zigzag(name: &str, pins: &[[f64; 2]]) {
    let [one, two, three] = [pins[0], pins[1], pins[2]];
    assert!(
        one[0] < two[0] && (one[1] - two[1]).abs() < EPS,
        "{name}: pin 2 right of pin 1: {pins:?}"
    );
    assert!(
        (three[0] - one[0]).abs() < EPS && three[1] < one[1],
        "{name}: pin 3 under pin 1: {pins:?}"
    );
    assert!(
        pins.iter().all(|p| p[1] <= one[1] + EPS),
        "{name}: pin 1 on the top row: {pins:?}"
    );
    let turn = (two[0] - one[0]) * (three[1] - two[1]) - (two[1] - one[1]) * (three[0] - two[0]);
    assert!(turn < 0.0, "{name}: 1, 2, 3 turn clockwise: {pins:?}");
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

#[test]
fn a_stock_two_row_header_on_top_zigzags_from_the_top_left_in_the_top_copper_gerber() {
    let (footprint, gerber) = place_and_export("STOCK-Conn_2x05");
    assert_eq!(footprint.footprint_id, "PinHeader-2x05-P2.54mm");
    let pins = pins_in_library_order(&footprint, &gerber, HEADER_2X05);
    assert_zigzag("PinHeader-2x05", &pins);
    assert!(
        pins.iter()
            .enumerate()
            .all(|(i, p)| (p[0] < 0.0) == (i % 2 == 0)),
        "odd pins on the left, even pins on the right: {pins:?}"
    );
}

/// On the bottom side the part's top faces down, so seen from below its pins
/// run counter-clockwise as on the top. The Gerber frame stays y up and seen
/// from above for every layer, so the bottom copper shows the land mirrored:
/// pins 1..8 turn clockwise there, a negative signed area. The flip mirrors
/// x (docs/LIBRARY_FORMAT.md §4), so pin 1 is at the top of the right column.
#[test]
fn a_stock_soic8_on_the_bottom_runs_clockwise_in_the_bottom_copper_gerber() {
    let (footprint, gerber) = place_and_export_on("STOCK-IC_Generic", Side::Bottom);
    assert_eq!(footprint.footprint_id, "SOIC-8");
    let pins = pins_in_library_order(&footprint, &gerber, SOIC8);
    let area = signed_area(&pins);
    assert!(
        area < 0.0,
        "SOIC-8 on the bottom: pins 1..8 do not turn clockwise seen from above (signed area {area}): {pins:?}"
    );
    let (right, left) = pins.split_at(4);
    assert!(
        right.iter().all(|p| p[0] > 0.0) && left.iter().all(|p| p[0] < 0.0),
        "pins 1-4 on the right, 5-8 on the left: {pins:?}"
    );
    assert!(
        right.windows(2).all(|w| w[1][1] < w[0][1]),
        "pins 1-4 run down the right column: {pins:?}"
    );
}

// ── Every stock land with more than two pads ─────────────────────────

/// How a stock land's pad numbers run, seen from the top.
#[derive(Clone, Copy, Debug)]
enum Turn {
    /// Pads in number order go round counter-clockwise; the numbers in
    /// `left_out` (a QFN exposed pad) are not on the ring.
    Ring { left_out: &'static [&'static str] },
    /// Two rows, odd left and even right: 1 top left, 2 top right, 3 under 1.
    Zigzag,
    /// One straight row with pad 1 at one end, marked as the only square pad.
    Row,
}

const RING: Turn = Turn::Ring { left_out: &[] };

/// The kind of every stock land with more than two pads, by footprint name.
/// A land missing here fails the test, so a new one must be declared.
const TURNS: &[(&str, Turn)] = &[
    ("SOIC-8", RING),
    ("SOIC-14", RING),
    ("SOIC-16", RING),
    // No exposed pad; one would be named in `left_out`.
    ("QFN-16", RING),
    ("SOT-23", RING),
    ("Crystal-3225-4Pad", RING),
    ("PinHeader-2x05-P2.54mm", Turn::Zigzag),
    ("PinHeader-2x10-P2.54mm", Turn::Zigzag),
    ("PinHeader-1x03-P2.54mm", Turn::Row),
    ("PinHeader-1x04-P2.54mm", Turn::Row),
    ("PinHeader-1x05-P2.54mm", Turn::Row),
    ("PinHeader-1x06-P2.54mm", Turn::Row),
    ("PinHeader-1x07-P2.54mm", Turn::Row),
    ("PinHeader-1x08-P2.54mm", Turn::Row),
    ("PinHeader-1x09-P2.54mm", Turn::Row),
    ("PinHeader-1x10-P2.54mm", Turn::Row),
    ("TerminalBlock-1x03-P5.08mm", Turn::Row),
];

/// A ring with less area than this, in mm², has no clear turn.
const MIN_RING_AREA: f64 = 0.1;

/// The pads of `land` other than `left_out`, in number order.
fn pads_in_number_order<'a>(
    land: &'a signex_library::Footprint,
    left_out: &[&str],
) -> Vec<&'a signex_library::Pad> {
    let mut pads: Vec<_> = land
        .pads
        .iter()
        .filter(|pad| !left_out.contains(&pad.number.as_str()))
        .collect();
    pads.sort_by_key(|pad| {
        pad.number
            .parse::<u32>()
            .unwrap_or_else(|_| panic!("{}: pad {} is not a number", land.name, pad.number))
    });
    pads
}

fn assert_ring(name: &str, pads: &[&signex_library::Pad]) {
    let points: Vec<[f64; 2]> = pads.iter().map(|pad| pad.position).collect();
    // The footprint frame is y down (docs/LIBRARY_FORMAT.md §4), so
    // counter-clockwise seen from the top is a negative area here.
    let area = signed_area(&points);
    assert!(
        area < -MIN_RING_AREA,
        "{name}: pads do not turn counter-clockwise seen from the top (signed area {area} in the y-down file frame): {points:?}"
    );
}

/// Pad 1 sits at one end of a straight row and is its only square pad.
fn assert_row(name: &str, pads: &[&signex_library::Pad]) {
    let same = |axis: usize| {
        pads.iter()
            .all(|pad| (pad.position[axis] - pads[0].position[axis]).abs() < EPS)
    };
    let along = match (same(0), same(1)) {
        (true, false) => 1,
        (false, true) => 0,
        _ => panic!("{name}: the pads are not one straight row"),
    };
    let one = pads[0].position[along];
    let (low, high) = pads
        .iter()
        .map(|pad| pad.position[along])
        .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
    assert!(
        (one - low).abs() < EPS || (one - high).abs() < EPS,
        "{name}: pad 1 is not at an end of the row"
    );
    assert_eq!(pads[0].shape, PadShape::Rect, "{name}: pad 1 is square");
    assert!(
        pads[1..].iter().all(|pad| pad.shape != PadShape::Rect),
        "{name}: only pad 1 is square"
    );
}

#[test]
fn every_stock_land_with_more_than_two_pads_is_numbered_as_seen_from_the_top() {
    let mut checked = Vec::new();
    for entry in std::fs::read_dir(stock_dir()).expect("the stock footprints") {
        let path = entry.expect("a folder entry").path();
        if path.extension().is_none_or(|x| x != "snxfpt") {
            continue;
        }
        let land = read_stock(&path);
        let Some((_, turn)) = TURNS.iter().find(|(name, _)| *name == land.name) else {
            assert!(
                land.pads.len() <= 2,
                "{} has {} pads and no kind in TURNS",
                land.name,
                land.pads.len()
            );
            continue;
        };
        match *turn {
            Turn::Ring { left_out } => {
                assert_ring(&land.name, &pads_in_number_order(&land, left_out));
            }
            Turn::Zigzag => {
                // Seen from the top with y up: the file's y negated.
                let pins: Vec<[f64; 2]> = pads_in_number_order(&land, &[])
                    .iter()
                    .map(|pad| [pad.position[0], -pad.position[1]])
                    .collect();
                assert_zigzag(&land.name, &pins);
            }
            Turn::Row => assert_row(&land.name, &pads_in_number_order(&land, &[])),
        }
        checked.push(land.name.clone());
    }
    for (name, _) in TURNS {
        assert!(
            checked.iter().any(|c| c == name),
            "{name} is in TURNS but not in the stock library"
        );
    }
}

/// The eight lands redrawn at 0.0.2 (#4244).
const REDRAWN: [&str; 8] = [
    "SOIC-8",
    "SOIC-14",
    "SOIC-16",
    "QFN-16",
    "SOT-23",
    "Crystal-3225-4Pad",
    "PinHeader-2x05-P2.54mm",
    "PinHeader-2x10-P2.54mm",
];

/// #4244: DRC cautions on a footprint that still has one of the lands drawn
/// mirrored before 0.0.2. No committed stock land, as the board holds its
/// pads, is taken for one of them.
#[test]
fn no_committed_stock_land_is_taken_for_an_old_mirrored_land() {
    let mut ids = signex_types::object_id::SequentialIds::default();
    let mut seen = Vec::new();
    for entry in std::fs::read_dir(stock_dir()).expect("the stock footprints") {
        let path = entry.expect("a folder entry").path();
        if path.extension().is_none_or(|x| x != "snxfpt") {
            continue;
        }
        let land = read_stock(&path);
        let drawn = signex_library::drawn_board_footprint(&land, &mut ids);
        if REDRAWN.contains(&land.name.as_str()) {
            // Every pad reaches the board, so the comparison sees them all.
            assert!(drawn.unheld_pads.is_empty(), "{}", land.name);
            assert_eq!(drawn.footprint.footprint_id, land.name);
            seen.push(land.name.clone());
        }
        assert_eq!(
            signex_drc::old_stock_land(&drawn.footprint),
            None,
            "{} is taken for an old mirrored land",
            land.name
        );
    }
    for name in REDRAWN {
        assert!(
            seen.iter().any(|s| s == name),
            "{name} not in the stock library"
        );
    }
}

/// The ring test pins the turning direction only; QFN-16's pad 1 is also
/// pinned: the top pad of the west side, seen from the top (y down here).
#[test]
fn the_stock_qfn16_starts_at_the_top_of_its_west_side() {
    let land = std::fs::read_dir(stock_dir())
        .expect("the stock footprints")
        .map(|entry| entry.expect("a folder entry").path())
        .filter(|path| path.extension().is_some_and(|x| x == "snxfpt"))
        .map(|path| read_stock(&path))
        .find(|land| land.name == "QFN-16")
        .expect("QFN-16 in the stock library");
    let pads = pads_in_number_order(&land, &[]);
    let west = pads
        .iter()
        .map(|pad| pad.position[0])
        .fold(f64::INFINITY, f64::min);
    let west_side: Vec<[f64; 2]> = pads
        .iter()
        .map(|pad| pad.position)
        .filter(|p| (p[0] - west).abs() < EPS)
        .collect();
    let top = west_side.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let one = pads[0].position;
    assert!(
        (one[0] - west).abs() < EPS && (one[1] - top).abs() < EPS,
        "QFN-16 pad 1 is at {one:?}, not the top of the west side {west_side:?}"
    );
}
