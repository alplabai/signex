//! #2540: dragging a part whose pin sits on a junction of two or more wires
//! leaves those wires where they are and grows a stub to the pin.
//!
//! Fixture: the bundled sample sheet. C1 pin 1 is at (63.50, 99.06), where
//! the +5V wires (57.15, 99.06)-(63.50, 99.06) and (63.50, 99.06)-(66.04,
//! 99.06) end on a dot. Pin 2 is at (63.50, 106.68), with the GND wire down
//! to the dot at (63.50, 119.38). One step is 2.54 mm; down is +y.

use signex_net::{pt_key, uf::Key};
use signex_types::corner::DragWiringMode;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{Point, SchematicSheet, SelectedItem};

use crate::rubber_band_tests::{
    add_dot, add_resistor, add_wire, has, net_shape, segments, symbol_item,
};
use crate::test_support::test_sheet;
use crate::{Command, Engine, MovePreview};

const SAMPLE: &str = include_str!("../../signex-app/assets/sample-project/linear-regulator.snxsch");
const STEP: f64 = 2.54;
const PIN_1: (f64, f64) = (63.5, 99.06);
const RAIL: [((f64, f64), (f64, f64)); 2] = [((57.15, 99.06), PIN_1), (PIN_1, (66.04, 99.06))];

type Span = (Key, Key);

fn span(a: (f64, f64), b: (f64, f64)) -> Span {
    let (ka, kb) = (pt_key(&Point::new(a.0, a.1)), pt_key(&Point::new(b.0, b.1)));
    if ka <= kb { (ka, kb) } else { (kb, ka) }
}

/// The wires as direction-free spans in the netlist's 1 um key space.
fn spans(sheet: &SchematicSheet) -> Vec<Span> {
    let mut spans: Vec<Span> = (sheet.wires.iter())
        .map(|w| span((w.start.x, w.start.y), (w.end.x, w.end.y)))
        .collect();
    spans.sort_unstable();
    spans
}

fn sample() -> (SchematicSheet, SelectedItem) {
    let sheet = SnxSchematic::parse(SAMPLE)
        .expect("the sample parses")
        .sheet;
    let c1 = (sheet.symbols.iter())
        .find(|s| s.reference == "C1")
        .expect("C1")
        .uuid;
    (sheet, symbol_item(c1))
}

/// C1 dragged `steps` down (negative: up) in Auto with keep wires on: the
/// rail stays, a vertical stub reaches pin 1, the nets are the sheet's own
/// and nothing falls back to a plain move.
fn assert_rail_kept_with_a_stub(steps: i32) {
    let dy = f64::from(steps) * STEP;
    let (sheet, c1) = sample();
    let mut engine = Engine::new(sheet.clone()).expect("engine");
    engine
        .execute(Command::MoveSelection {
            items: vec![c1],
            dx: 0.0,
            dy,
            keep_wires: true,
            wiring: DragWiringMode::Auto,
        })
        .expect("move");
    let warnings = engine.take_warnings();
    assert!(warnings.is_empty(), "{steps} steps: {warnings:?}");
    let after = engine.document();
    assert_eq!(net_shape(after), net_shape(&sheet), "{steps} steps: nets");
    let wires = spans(after);
    for (a, b) in RAIL {
        assert!(
            wires.contains(&span(a, b)),
            "{steps} steps: the +5V rail moved: {wires:?}"
        );
    }
    let stub = span(PIN_1, (PIN_1.0, PIN_1.1 + dy));
    assert!(
        wires.contains(&stub),
        "{steps} steps: no stub to pin 1: {wires:?}"
    );
    let dot = pt_key(&Point::new(PIN_1.0, PIN_1.1));
    assert!(
        after.junctions.iter().any(|j| pt_key(&j.position) == dot),
        "{steps} steps: the rail's dot moved"
    );
}

#[test]
fn c1_dragged_up_keeps_the_rail_and_grows_a_stub() {
    for steps in 1..=2 {
        assert_rail_kept_with_a_stub(-steps);
    }
}

/// From three steps the stub passes pin 2's old tip, where the GND wire still
/// ends until pin 2 is rerouted: the stub waits for it (no plain move).
#[test]
fn c1_dragged_down_keeps_the_rail_and_grows_a_stub_past_its_own_gnd_wire() {
    for steps in 1..=7 {
        assert_rail_kept_with_a_stub(steps);
    }
}

/// The ghost of the drag is the commit.
#[test]
fn the_ghost_of_a_junction_drag_is_its_commit() {
    for steps in [2, 4] {
        let dy = f64::from(steps) * STEP;
        let (sheet, c1) = sample();
        let ghost = MovePreview::new(&sheet)
            .moved_with_wiring(&[(c1, 0.0, dy)], true, DragWiringMode::Auto)
            .0;
        let mut engine = Engine::new(sheet).expect("engine");
        engine
            .execute(Command::MoveSelection {
                items: vec![c1],
                dx: 0.0,
                dy,
                keep_wires: true,
                wiring: DragWiringMode::Auto,
            })
            .expect("move");
        assert_eq!(spans(&ghost), spans(engine.document()), "{steps} steps");
    }
}

/// A pin on a four-way dot moved off both axes has no stub that misses the
/// four wires, so they follow it as before (the fallback). The part lies
/// off the follow routes, so its own other pin does not block them.
#[test]
fn a_junction_pin_with_no_stub_that_fits_lets_its_wires_follow() {
    let mut sheet = test_sheet();
    // Pin 2 at (50, 50), pin 1 at (40, 50) inside the left wire: the body
    // lies away from the routes the right and down wires follow by.
    let tp = add_resistor(&mut sheet, "TP", Point::new(45.0, 50.0));
    for (a, b) in [
        ((30.0, 50.0), (50.0, 50.0)),
        ((50.0, 50.0), (70.0, 50.0)),
        ((50.0, 30.0), (50.0, 50.0)),
        ((50.0, 50.0), (50.0, 70.0)),
    ] {
        add_wire(&mut sheet, a, b);
    }
    add_dot(&mut sheet, (50.0, 50.0), true);
    let before = net_shape(&sheet);
    let mut engine = Engine::new(sheet).expect("engine");
    engine
        .execute(Command::MoveSelection {
            items: vec![symbol_item(tp)],
            dx: 5.0,
            dy: 5.0,
            keep_wires: true,
            wiring: DragWiringMode::Auto,
        })
        .expect("move");
    assert_eq!(net_shape(engine.document()), before);
    let segs = segments(&engine);
    assert!(
        !has(&segs, (30.0, 50.0), (50.0, 50.0)),
        "the wires followed: {segs:?}"
    );
}

/// C1 pin 1 lands here, inside the GND wire, six steps down.
const PIN_1_LANDED: (f64, f64) = (63.5, 114.3);

/// The name of the net pin `pin` of `part` is on in `sheet`, as the netlist
/// names it.
fn net_of_pin(sheet: &SchematicSheet, part: uuid::Uuid, pin: &str) -> Option<String> {
    (signex_net::build_netlist(sheet).nets.into_iter())
        .find(|net| (net.terminals.iter()).any(|t| t.symbol == part && t.pin == pin))
        .map(|net| net.name)
}

fn has_dot_at(sheet: &SchematicSheet, at: (f64, f64)) -> bool {
    let k = pt_key(&Point::new(at.0, at.1));
    sheet.junctions.iter().any(|j| pt_key(&j.position) == k)
}

/// C1 moved six steps down with keep wires, in Auto.
fn move_c1_down(sheet: &SchematicSheet, c1: SelectedItem) -> Engine {
    let mut engine = Engine::new(sheet.clone()).expect("engine");
    engine
        .execute(Command::MoveSelection {
            items: vec![c1],
            dx: 0.0,
            dy: 15.24,
            keep_wires: true,
            wiring: DragWiringMode::Auto,
        })
        .expect("move");
    engine
}

/// #2680, the issue's move: pin 1 lands inside the GND wire. Keep wires
/// keeps both pins on their nets, with no pin dot into GND.
#[test]
fn moving_c1_down_on_the_sample_keeps_its_nets() {
    let (sheet, c1) = sample();
    assert_eq!(net_of_pin(&sheet, c1.uuid, "1").as_deref(), Some("+5V"));
    assert_eq!(net_of_pin(&sheet, c1.uuid, "2").as_deref(), Some("GND"));
    let engine = move_c1_down(&sheet, c1);
    let after = engine.document();
    assert_eq!(net_shape(after), net_shape(&sheet), "nets");
    assert!(!has_dot_at(after, PIN_1_LANDED), "a pin dot into GND");
}

/// #2680, the fallback (Caner, 2026-11-27): with pin 1 stepped down to plain
/// it lands inside the GND wire, gets no dot there and joins neither net; the
/// +5V and GND nets stay apart and a notice names the pin and both nets.
#[test]
fn a_c1_pin_left_plain_on_the_sample_gets_no_dot_into_gnd() {
    let (sheet, c1) = sample();
    let mut engine = {
        let _plain = crate::exec::guarded::all_plain();
        move_c1_down(&sheet, c1)
    };
    let _ = crate::exec::guarded::take_record();
    let after = engine.document();
    assert!(!has_dot_at(after, PIN_1_LANDED), "a pin dot into GND");
    let pin_1 = net_of_pin(after, c1.uuid, "1");
    assert_ne!(pin_1.as_deref(), Some("GND"), "pin 1 joined GND");
    assert_ne!(pin_1.as_deref(), Some("+5V"), "pin 1 is still on +5V");
    let names: Vec<String> = (signex_net::build_netlist(after).nets.into_iter())
        .map(|net| net.name)
        .collect();
    assert!(
        names.iter().any(|n| n == "+5V") && names.iter().any(|n| n == "GND"),
        "+5V and GND are not two nets: {names:?}"
    );
    let warnings = engine.take_warnings();
    assert!(
        (warnings.iter()).any(|w| w.pins_not_kept().iter().any(|p| p == "C1 pin 1")),
        "{warnings:?}"
    );
    assert_left_bare(&engine.take_notices(), "C1 pin 1");
}

/// `notices` holds one [`crate::EngineNotice::PinsLeftBare`], and it names
/// `pin` inside a GND wire, from +5V; no [`crate::EngineNotice::PinDotRefused`]
/// beside it.
fn assert_left_bare(notices: &[crate::EngineNotice], pin: &str) {
    let bare = crate::BarePin {
        pin: pin.to_string(),
        wire_net: Some("GND".to_string()),
        was_on: Some("+5V".to_string()),
    };
    let left_bare: Vec<_> = (notices.iter())
        .filter_map(|n| match n {
            crate::EngineNotice::PinsLeftBare { pins } => Some(pins),
            _ => None,
        })
        .collect();
    assert_eq!(left_bare.len(), 1, "{notices:?}");
    assert!(left_bare[0].contains(&bare), "{notices:?}");
    assert!(
        !(notices.iter()).any(|n| matches!(n, crate::EngineNotice::PinDotRefused { .. })),
        "{notices:?}"
    );
}

/// #2680 probe of the narrowed (b): only C1 pin 1 starts plain. It is left
/// bare, which the guard now expects, so pin 2 is not taken down the ladder:
/// it is not warned and stays on GND, its wire following it.
#[test]
fn a_bare_plain_pin_does_not_take_its_partner_down_the_ladder() {
    let (sheet, c1) = sample();
    let pin_1_old = pt_key(&Point::new(PIN_1.0, PIN_1.1));
    let mut engine = {
        let _plain = crate::exec::guarded::plain_from_start([pin_1_old]);
        move_c1_down(&sheet, c1)
    };
    let _ = crate::exec::guarded::take_record();
    let after = engine.document();
    assert_eq!(net_of_pin(after, c1.uuid, "2").as_deref(), Some("GND"));
    let pin_1 = net_of_pin(after, c1.uuid, "1");
    assert_ne!(pin_1.as_deref(), Some("GND"), "pin 1 joined GND");
    assert_ne!(pin_1.as_deref(), Some("+5V"), "pin 1 is still on +5V");
    let warnings = engine.take_warnings();
    let warned: Vec<&String> = (warnings.iter())
        .flat_map(|w| w.pins_not_kept().iter())
        .collect();
    assert_eq!(warned, ["C1 pin 1"], "{warnings:?}");
}

/// #3198, the guard: J1 moved two steps down with keep wires, in Auto.
/// Pin 1 (+5V, at (50.80, 99.06)) lands on (50.80, 104.14), the top end of
/// the GND wire down from pin 2, where a wire end joins it with no dot. Pin 1
/// never joins GND that way (Caner, 2026-11-27, #3198): it keeps +5V when
/// its wire follows it; left as a plain move, it is on no net, the GND wire
/// end following pin 2 away, and the warning names it. Closes #3198.
#[test]
fn moving_j1_onto_the_gnd_wire_end_never_joins_pin_1_to_gnd() {
    let (sheet, _) = sample();
    let j1 = (sheet.symbols.iter())
        .find(|s| s.reference == "J1")
        .expect("J1")
        .uuid;
    assert_eq!(net_of_pin(&sheet, j1, "1").as_deref(), Some("+5V"));
    assert_eq!(net_of_pin(&sheet, j1, "2").as_deref(), Some("GND"));
    let mut engine = Engine::new(sheet.clone()).expect("engine");
    engine
        .execute(Command::MoveSelection {
            items: vec![symbol_item(j1)],
            dx: 0.0,
            dy: 2.0 * STEP,
            keep_wires: true,
            wiring: DragWiringMode::Auto,
        })
        .expect("move");
    let warnings = engine.take_warnings();
    let notices = engine.take_notices();
    let after = engine.document();
    let seen = format!(
        "warnings {warnings:?}\nnotices {notices:?}\nAFTER {}",
        crate::rubber_band_tests::describe(after)
    );
    let pin_1 = net_of_pin(after, j1, "1");
    assert_ne!(
        pin_1.as_deref(),
        Some("GND"),
        "J1 pin 1 joined GND through the wire end\n{seen}"
    );
    let stepped_down = (warnings.iter()).any(|w| w.pins_not_kept().iter().any(|p| p == "J1 pin 1"));
    if !stepped_down {
        // Pin 1's wire followed it: everything is as it was.
        assert_eq!(pin_1.as_deref(), Some("+5V"), "J1 pin 1 left +5V\n{seen}");
        assert_eq!(net_shape(after), net_shape(&sheet), "nets\n{seen}");
        return;
    }
    // Left as a plain move, pin 1 is on no net (Caner, 2026-11-27, #3198):
    // the nets are the sheet's own less J1 pin 1, which the warning names
    // ("could not keep J1 pin 1 connected").
    let without_pin_1 = |sheet: &signex_types::schematic::SchematicSheet| {
        let mut nets: Vec<_> = (net_shape(sheet).into_iter())
            .map(|(name, mut pins)| {
                pins.retain(|p| *p != (j1, "1".to_string()));
                (name, pins)
            })
            .filter(|(name, pins)| !(name.is_empty() && pins.is_empty()))
            .collect();
        nets.sort();
        nets
    };
    assert_eq!(without_pin_1(after), without_pin_1(&sheet), "nets\n{seen}");
    assert_ne!(pin_1.as_deref(), Some("+5V"), "J1 pin 1 on +5V\n{seen}");
}
