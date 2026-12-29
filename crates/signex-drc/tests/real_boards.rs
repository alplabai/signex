//! The design-rule check on the five realistic corpus boards
//! (`signex-types/tests/corpus/pcb/real/`), against each board's own net
//! classes from its `.snxprj`. Their ratsnest: `pcb-geom`'s
//! `tests/ratsnest_real_boards.rs`.

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use signex_drc::{DrcReport, DrcRules, ViolationKind, run as run_drc};
use signex_types::format::SnxPcb;
use signex_types::net_class::NetClass;
use signex_types::pcb::PcbBoard;
use signex_types::project::parse_project_bytes;
use uuid::Uuid;

fn real_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../signex-types/tests/corpus/pcb/real")
}

fn load(name: &str) -> (PcbBoard, Vec<NetClass>) {
    let text = std::fs::read_to_string(real_dir().join(format!("{name}.snxpcb"))).unwrap();
    let board = SnxPcb::parse(&text).expect("board parses").board;
    let project = real_dir().join(format!("{name}.snxprj"));
    let bytes = std::fs::read(&project).unwrap();
    let classes = parse_project_bytes(
        &project,
        &bytes,
        signex_types::project::files_on_disk(&project),
    )
    .expect("project parses")
    .net_classes;
    (board, classes)
}

fn drc(name: &str) -> DrcReport {
    let (board, classes) = load(name);
    let rules = DrcRules::for_board(&board, &classes).expect("rules");
    assert!(!rules.from_default, "{name}: the board sets its clearance");
    run_drc(&board, &rules)
}

/// `(name, short, clearance, unconnected, keepout)`; the width and via kinds
/// are zero on every board (no board has rule text). Until #4258 four boards
/// drew GND as a solid zone over other nets' copper (2, 13, 56 and 12
/// shorts); their GND is now a pour, whose fill keeps clear of other nets,
/// so they have no short. The sensor board's planes stay solid zones with
/// an antipad round every other net's via and pad.
const EXPECTED: [(&str, usize, usize, usize, usize); 5] = [
    ("linear-regulator", 0, 0, 0, 0),
    ("usb-c-power-input", 0, 0, 0, 0),
    ("mcu-breakout-tqfp32", 0, 0, 0, 0),
    ("sensor-4layer", 0, 0, 0, 0),
    ("mixed-tht-smd", 0, 0, 0, 0),
];

/// The four boards whose GND became a pour (#4258).
const GND_POURS: [&str; 4] = [
    "linear-regulator",
    "usb-c-power-input",
    "mcu-breakout-tqfp32",
    "mixed-tht-smd",
];

/// Every board is checked before the test fails, and the failure lists each
/// board whose counts differ, with all its counts and findings.
#[test]
fn every_real_board_matches_its_pinned_drc_counts() {
    let mut differ = Vec::new();
    for (name, short, clearance, unconnected, keepout) in EXPECTED {
        let report = drc(name);
        let counts = [
            ViolationKind::Short,
            ViolationKind::Clearance,
            ViolationKind::Unconnected,
            ViolationKind::Keepout,
        ]
        .map(|kind| report.count(kind));
        let other = report.violations.len() - counts.iter().sum::<usize>();
        // A pour whose fill failed is named, not left to show as unconnected.
        let found = (
            counts,
            other,
            report.skipped.len(),
            report.failed_fills.len(),
        );
        let skipped_keepouts = report.skipped_keepouts.len();
        let expected = ([short, clearance, unconnected, keepout], 0, 0, 0);
        if found == expected && skipped_keepouts == 0 {
            continue;
        }
        let listing: Vec<String> = (report.violations.iter())
            .map(|v| format!("  {:?} nets {:?} at {:?}", v.kind, v.nets, v.at.to_mm()))
            .collect();
        differ.push(format!(
            "{name}: (short, clearance, unconnected, keepout) {:?}, pinned {:?}; \
             other kinds {other}; skipped {:?}; skipped keepouts {:?}\n{}",
            counts,
            expected.0,
            report.skipped,
            report.skipped_keepouts,
            listing.join("\n")
        ));
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// Positive control: the pinned reports above are not the check seeing
/// nothing. Every board's first track leaves a pad; on another net it shorts
/// that pad, a short that names the track and a pad.
#[test]
fn a_track_moved_to_another_net_shorts_on_every_real_board() {
    for (name, ..) in EXPECTED {
        let (mut board, classes) = load(name);
        let own = board.segments[0].net;
        let other = board.nets.iter().map(|n| n.number).find(|&n| n != own);
        board.segments[0].net = other.expect("a second net");
        let track = ItemRef::Track(board.segments[0].uuid);
        let rules = DrcRules::for_board(&board, &classes).unwrap();
        let report = run_drc(&board, &rules);
        let shorts_its_pad = report.violations.iter().any(|v| {
            v.kind == ViolationKind::Short
                && v.items.contains(&track)
                && v.items.iter().any(|i| matches!(i, ItemRef::Pad { .. }))
        });
        assert!(shorts_its_pad, "{name}");
    }
}

/// #4258 (was #4155's two shorts): the GND zone on the bottom copper of
/// linear-regulator (0.5..35.5 x 0.5..19.5 mm) is a pour now. Its fill keeps
/// its clearance from the through-hole pads J1.1 (+5V) and J2.1 (+3V3), so
/// no finding names either pin with GND, and GND stays connected.
#[test]
fn the_linear_regulators_gnd_pour_keeps_clear_of_both_power_header_pins() {
    let (board, classes) = load("linear-regulator");
    let rules = DrcRules::for_board(&board, &classes).expect("rules");
    let report = run_drc(&board, &rules);
    let uuid = |s: &str| Uuid::parse_str(s).expect("a uuid");
    let gnd_zone = uuid("5ca1ab1e-0001-4000-8000-00000000002d");
    let j1_1 = uuid("5ca1ab1e-0001-4000-8000-000000000003");
    let j2_1 = uuid("5ca1ab1e-0001-4000-8000-000000000017");
    let zone = board.zones.iter().find(|z| z.uuid == gnd_zone);
    assert!(zone.is_some_and(|z| z.is_pour()), "GND is a pour");
    let net = |name: &str| board.nets.iter().find(|n| n.name == name).unwrap().number;
    let names_pad = |v: &signex_drc::Violation, id: Uuid| {
        v.items
            .iter()
            .any(|i| matches!(i, ItemRef::Pad { pad, .. } if *pad == id))
    };
    for (pad, power) in [(j1_1, "+5V"), (j2_1, "+3V3")] {
        let against_gnd = (report.violations.iter())
            .find(|v| names_pad(v, pad) && [v.nets.0, v.nets.1].contains(&net("GND")));
        assert!(
            against_gnd.is_none(),
            "the {power} pin meets GND: {against_gnd:?}"
        );
    }
    assert_eq!(
        report.count(ViolationKind::Short),
        0,
        "{:?}",
        report.violations
    );
    assert_eq!(report.count(ViolationKind::Clearance), 0);
    assert_gnd_connected("linear-regulator", &board, &report);
}

/// Every GND pad of a board whose GND became a pour is still connected: no
/// `Unconnected` link of GND is left (#4258).
#[test]
fn every_gnd_pad_stays_connected_on_the_pour_boards() {
    for name in GND_POURS {
        let (board, classes) = load(name);
        let rules = DrcRules::for_board(&board, &classes).expect("rules");
        let report = run_drc(&board, &rules);
        assert_gnd_connected(name, &board, &report);
    }
}

fn assert_gnd_connected(name: &str, board: &PcbBoard, report: &DrcReport) {
    let gnd = (board.nets.iter())
        .find(|n| n.name == "GND")
        .unwrap_or_else(|| panic!("{name}: no GND"))
        .number;
    let left: Vec<_> = (report.violations.iter())
        .filter(|v| v.kind == ViolationKind::Unconnected && [v.nets.0, v.nets.1].contains(&gnd))
        .collect();
    assert!(left.is_empty(), "{name}: GND left unconnected: {left:?}");
}

#[test]
fn net_classes_raise_the_clearance_of_their_nets() {
    // The power class asks 0.25 mm against the board's 0.2 mm.
    let (board, classes) = load("linear-regulator");
    let rules = DrcRules::for_board(&board, &classes).unwrap();
    let net = |name: &str| board.nets.iter().find(|n| n.name == name).unwrap().number;
    assert_eq!(rules.clearance, 200_000);
    assert_eq!(rules.required(net("+5V"), net("LED_A")), 250_000);
    assert_eq!(rules.required(net("LED_A"), net("LED_A")), 200_000);
}
