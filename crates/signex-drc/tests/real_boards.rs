//! The design-rule check on the five realistic corpus boards
//! (`signex-types/tests/corpus/pcb/real/`), against each board's own net
//! classes from its `.snxprj`. Their ratsnest: `pcb-geom`'s
//! `tests/ratsnest_real_boards.rs`.

use std::path::{Path, PathBuf};

use pcb_geom::{ItemRef, PickKind, layer_mask};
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

/// `(name, clearance, unconnected, keepout)`; shorts are zero on every
/// board, and so are the width and via kinds (no board has rule text).
const EXPECTED: [(&str, usize, usize, usize); 5] = [
    ("linear-regulator", 0, 0, 0),
    ("usb-c-power-input", 0, 0, 0),
    ("mcu-breakout-tqfp32", 0, 0, 0),
    ("sensor-4layer", 0, 0, 0),
    ("mixed-tht-smd", 0, 0, 0),
];

#[test]
fn every_real_board_is_free_of_shorts_and_matches_its_pinned_drc_counts() {
    for (name, clearance, unconnected, keepout) in EXPECTED {
        let report = drc(name);
        let listing = || {
            report
                .violations
                .iter()
                .map(|v| format!("  {:?} nets {:?} at {:?}", v.kind, v.nets, v.at.to_mm()))
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert!(
            report.skipped.is_empty(),
            "{name}: skipped {:?}",
            report.skipped
        );
        assert!(
            report.skipped_keepouts.is_empty(),
            "{name}: skipped keepouts {:?}",
            report.skipped_keepouts
        );
        assert_eq!(
            report.count(ViolationKind::Short),
            0,
            "{name}: shorts\n{}",
            listing()
        );
        assert_eq!(
            (
                report.count(ViolationKind::Clearance),
                report.count(ViolationKind::Unconnected),
                report.count(ViolationKind::Keepout),
            ),
            (clearance, unconnected, keepout),
            "{name}: (clearance, unconnected, keepout)\n{}",
            listing()
        );
        assert_eq!(
            report.violations.len(),
            clearance + unconnected + keepout,
            "{name}: other kinds\n{}",
            listing()
        );
    }
}

/// Positive control: the clean reports above are not the check seeing
/// nothing. Every board's first track leaves a pad; on another net it shorts
/// that pad.
#[test]
fn a_track_moved_to_another_net_shorts_on_every_real_board() {
    for (name, ..) in EXPECTED {
        let (mut board, classes) = load(name);
        let own = board.segments[0].net;
        let other = board.nets.iter().map(|n| n.number).find(|&n| n != own);
        board.segments[0].net = other.expect("a second net");
        let rules = DrcRules::for_board(&board, &classes).unwrap();
        assert!(
            run_drc(&board, &rules).count(ViolationKind::Short) >= 1,
            "{name}"
        );
    }
}

/// #4155: the GND solid zone on the bottom copper of linear-regulator
/// (0.5..35.5 x 0.5..19.5 mm) covers the through-hole pads J1.1 (+5V) and
/// J2.1 (+3V3), the Gerbers write them inside it: two shorts, nothing else.
#[test]
fn the_linear_regulators_solid_gnd_zone_shorts_both_power_header_pins() {
    let (board, classes) = load("linear-regulator");
    let rules = DrcRules::for_board(&board, &classes).expect("rules");
    let report = run_drc(&board, &rules);
    let uuid = |s: &str| Uuid::parse_str(s).expect("a uuid");
    let gnd_zone = uuid("5ca1ab1e-0001-4000-8000-00000000002d");
    let j1_1 = uuid("5ca1ab1e-0001-4000-8000-000000000003");
    let j2_1 = uuid("5ca1ab1e-0001-4000-8000-000000000017");
    let net = |name: &str| board.nets.iter().find(|n| n.name == name).unwrap().number;
    let names_pad = |v: &signex_drc::Violation, id: Uuid| {
        v.items
            .iter()
            .any(|i| matches!(i, ItemRef::Pad { pad, .. } if *pad == id))
    };
    let shorts: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.kind == ViolationKind::Short)
        .collect();
    assert_eq!(shorts.len(), 2, "{:?}", report.violations);
    for (pad, power) in [(j1_1, "+5V"), (j2_1, "+3V3")] {
        let short = shorts
            .iter()
            .find(|v| names_pad(v, pad))
            .unwrap_or_else(|| panic!("no short on the {power} pin: {shorts:?}"));
        let zone = ItemRef::Zone {
            zone: gnd_zone,
            kind: PickKind::Fills,
        };
        assert!(short.items.contains(&zone), "{short:?}");
        let nets = [short.nets.0, short.nets.1];
        assert!(nets.contains(&net("GND")) && nets.contains(&net(power)));
        assert_eq!(short.layers, layer_mask(std::iter::once("BottomCopper")));
    }
    assert_eq!(report.count(ViolationKind::Clearance), 0);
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
