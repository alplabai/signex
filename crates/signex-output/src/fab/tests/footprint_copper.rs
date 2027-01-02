//! #2912: a footprint's own drawings on copper are conductor on the copper
//! image, of the net of the own pad each touches, as the design rule check
//! reads them; on a legend they stay drawings.

use signex_types::pcb::{FpGraphic, PcbBoard, Point};
use signex_types::pcb_layer::CopperLayer;

use super::fixture::{fixture_board, p};
use crate::fab::collect;
use crate::fab::layers::{CopperStack, FabLayer};
use crate::fab::marks::{Function, Mark};
use crate::fab::notes::Tally;
use crate::fab::{DrawnCopperFault, FabExtras, FabNote, FabOptions, generate};
use uuid::Uuid;

fn drawing(kind: &str, layer: &str, a: Point, b: Point) -> FpGraphic {
    FpGraphic {
        graphic_type: kind.into(),
        layer: layer.into(),
        width: 0.2,
        start: Some(a),
        end: Some(b),
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        position: None,
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    }
}

/// The fixture board with R1 (at 5, 5; pad 1 GND at -1, 0, pad 2 VCC at
/// 1, 0) carrying `graphics`.
fn with_r1_drawings(graphics: Vec<FpGraphic>) -> PcbBoard {
    let mut board = fixture_board();
    board.footprints[0].graphics = graphics;
    board
}

/// The function and net of each mark on `layer`'s image, and the tally.
fn marks(board: &PcbBoard, layer: FabLayer) -> (Vec<(Function, Option<String>)>, Tally) {
    let extras = FabExtras::default();
    let stack = CopperStack::of(board, collect::used_copper(board, &extras).into_iter());
    let mut tally = Tally::default();
    let images = collect::collect(board, &extras, &stack, &mut tally);
    let marks = images
        .get(&layer)
        .into_iter()
        .flatten()
        .filter_map(|mark| match mark {
            Mark::Stroke {
                function,
                attributes,
                ..
            } => Some((*function, attributes.net.clone())),
            _ => None,
        })
        .collect();
    (marks, tally)
}

fn count(marks: &[(Function, Option<String>)], function: Function, net: Option<&str>) -> usize {
    marks
        .iter()
        .filter(|(f, n)| *f == function && n.as_deref() == net)
        .count()
}

/// An antenna feed from pad 2 is conductor of VCC; a logo that touches no
/// pad is conductor of no net; a copper text is conductor too. Nothing is
/// written as non-conductor any more.
#[test]
fn copper_drawings_are_conductor_of_the_pad_they_touch() {
    let top = FabLayer::Copper(CopperLayer::Top);
    let (before, _) = marks(&fixture_board(), top);
    let feed = drawing("line", "TopCopper", p(1.0, 0.0), p(1.0, 3.0));
    let logo = drawing("line", "TopCopper", p(-4.0, 3.0), p(-3.0, 3.0));
    let text = FpGraphic {
        text: "ANT".into(),
        font_size: 1.0,
        position: Some(p(0.0, -3.0)),
        ..drawing("text", "TopCopper", p(0.0, 0.0), p(0.0, 0.0))
    };
    let board = with_r1_drawings(vec![feed, logo, text]);
    let (after, tally) = marks(&board, top);
    assert_eq!(tally.skipped, 0);
    assert_eq!(count(&after, Function::NonConductor, None), 0, "{after:?}");
    let vcc = |m: &[_]| count(m, Function::Conductor, Some("VCC"));
    assert_eq!(vcc(&after) - vcc(&before), 1, "the feed: {after:?}");
    let no_net = |m: &[_]| count(m, Function::Conductor, None);
    assert!(
        no_net(&after) - no_net(&before) > 1,
        "the logo and the text"
    );
}

/// #4582: an inverted free text on copper over pad 2 is written as regions
/// of VCC, the net the design rule check and the pour give its ink.
#[test]
fn an_inverted_free_text_on_copper_is_of_the_pad_it_touches() {
    let top = FabLayer::Copper(CopperLayer::Top);
    let mut text = FpGraphic {
        text: "X".into(),
        font_size: 1.0,
        position: Some(p(1.0, 0.0)),
        ..drawing("text", "TopCopper", p(0.0, 0.0), p(0.0, 0.0))
    };
    text.text_style.face.inverted = true;
    let region_nets = |board: &PcbBoard| -> Vec<Option<String>> {
        let extras = FabExtras::default();
        let stack = CopperStack::of(board, collect::used_copper(board, &extras).into_iter());
        let mut tally = Tally::default();
        let images = collect::collect(board, &extras, &stack, &mut tally);
        assert_eq!(tally.skipped, 0);
        (images.get(&top).into_iter().flatten())
            .filter_map(|mark| match mark {
                Mark::Region { attributes, .. } => Some(attributes.net.clone()),
                _ => None,
            })
            .collect()
    };
    let before = region_nets(&fixture_board());
    let after = region_nets(&with_r1_drawings(vec![text]));
    let of = |nets: &[Option<String>], net: Option<&str>| {
        nets.iter().filter(|n| n.as_deref() == net).count()
    };
    assert!(
        of(&after, Some("VCC")) > of(&before, Some("VCC")),
        "{after:?}"
    );
    assert_eq!(of(&after, None), of(&before, None), "{after:?}");
}

/// #4582: the written Gerber gives the inverted free text's regions the
/// net the design rule check reads for it, taken from the drawing's copper.
#[test]
fn the_gerber_writes_an_inverted_free_text_as_regions_of_its_net() {
    let mut text = FpGraphic {
        text: "X".into(),
        font_size: 1.0,
        position: Some(p(1.0, 0.0)),
        ..drawing("text", "TopCopper", p(0.0, 0.0), p(0.0, 0.0))
    };
    text.text_style.face.inverted = true;
    let board = with_r1_drawings(vec![text]);
    let copper = pcb_geom::footprint_copper_drawings(&board.footprints[0]);
    assert_eq!(copper.len(), 1, "the text is copper");
    let net = (board.nets.iter())
        .find(|net| net.number == copper[0].net)
        .map(|net| net.name.clone())
        .expect("the text touches a pad with a net");
    let options = FabOptions {
        drill: false,
        centroid: false,
        test_netlist: false,
        ipc2581: false,
        odb: None,
        ..FabOptions::all("fab")
    };
    let gerber = |board: &PcbBoard| {
        let set = generate(board, &FabExtras::default(), &options).expect("generates");
        super::file(&set, "fab-copper-l1-top.gbr")
            .expect("the top copper is written")
            .to_owned()
    };
    let region = format!("%TO.N,{net}*%\nG36*");
    let before = gerber(&fixture_board());
    let after = gerber(&board);
    assert!(
        after.matches(&region).count() > before.matches(&region).count(),
        "{after}"
    );
}

/// On a legend a footprint drawing stays a drawing.
#[test]
fn a_footprint_drawing_on_a_legend_stays_a_drawing() {
    let silk = drawing("line", "TopSilkscreen", p(1.0, 0.0), p(1.0, 3.0));
    let board = with_r1_drawings(vec![silk]);
    let top = FabLayer::Copper(CopperLayer::Top);
    assert_eq!(marks(&board, top).0, marks(&fixture_board(), top).0);
    let legend = FabLayer::of_token("TopSilkscreen").expect("the top legend");
    let (on_legend, _) = marks(&board, legend);
    assert!(!on_legend.is_empty());
    assert!(
        on_legend
            .iter()
            .all(|(f, n)| *f == Function::Graphic && n.is_none())
    );
}

/// The Gerber file writes the feed with the conductor function and the
/// net attribute of its pad.
#[test]
fn the_gerber_writes_the_feed_as_conductor_of_its_net() {
    let feed = drawing("line", "TopCopper", p(1.0, 0.0), p(1.0, 3.0));
    let options = FabOptions {
        drill: false,
        centroid: false,
        test_netlist: false,
        ipc2581: false,
        odb: None,
        ..FabOptions::all("fab")
    };
    let gerber = |board: &PcbBoard| {
        let set = generate(board, &FabExtras::default(), &options).expect("generates");
        super::file(&set, "fab-copper-l1-top.gbr")
            .expect("the top copper is written")
            .to_owned()
    };
    let before = gerber(&fixture_board());
    let after = gerber(&with_r1_drawings(vec![feed]));
    assert!(!after.contains("NonConductor"), "{after}");
    assert!(after.contains("%TA.AperFunction,Conductor*%"));
    let vcc = |g: &str| g.matches("%TO.N,VCC*%").count();
    assert!(vcc(&after) > vcc(&before), "{after}");
}

/// A copper drawing that gives no copper is left out of the Gerber whole,
/// as the design rule check sees none of it, and the export names it by
/// its footprint's designator and its place among the drawings.
#[test]
fn a_copper_drawing_that_does_not_convert_is_left_out_and_named() {
    let mut bad = drawing("line", "TopCopper", p(1.0, 0.0), p(1.0, 3.0));
    bad.end = Some(p(f64::NAN, 3.0));
    let board = with_r1_drawings(vec![bad]);
    let top = FabLayer::Copper(CopperLayer::Top);
    let (after, tally) = marks(&board, top);
    assert_eq!(after, marks(&fixture_board(), top).0);
    assert_eq!(tally.skipped, 0, "named, not counted");
    let named = FabNote::FootprintCopperSkipped {
        designator: "R1".into(),
        footprint: Uuid::from_u128(10),
        index: 0,
        layer: CopperLayer::Top,
        number: 1,
        fault: DrawnCopperFault::Geometry(pcb_geom::GeomError::Unrepresentable("graphic.end")),
    };
    assert_eq!(tally.drawn_copper_skipped, vec![named.clone()]);
    let options = FabOptions {
        drill: false,
        centroid: false,
        test_netlist: false,
        ipc2581: false,
        odb: None,
        ..FabOptions::all("fab")
    };
    let set = generate(&board, &FabExtras::default(), &options).expect("generates");
    assert_eq!(set.notes, vec![named.clone()]);
    // Every copper output names it, once.
    let all = generate(&board, &FabExtras::default(), &FabOptions::all("fab")).expect("generates");
    assert_eq!(all.notes.iter().filter(|n| **n == named).count(), 1);
}
