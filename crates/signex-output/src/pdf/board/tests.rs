use super::*;
use crate::board_report::tests::fixture;

fn options(sets: &[BoardLayerSet], pages: BoardPrintPages) -> BoardPrintOptions {
    BoardPrintOptions {
        sets: sets.to_vec(),
        pages,
        ..BoardPrintOptions::default()
    }
}

/// `/Type /Page` objects in the file, the page tree's `/Pages` left out.
fn page_objects(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    text.matches("/Type /Page").count() - text.matches("/Type /Pages").count()
}

#[test]
fn one_page_per_chosen_set() {
    let sets = [
        BoardLayerSet::Top,
        BoardLayerSet::Bottom,
        BoardLayerSet::Mechanical,
    ];
    let out = board_pdf(
        &fixture(),
        &options(&sets, BoardPrintPages::PerSet),
        &BoardPrintText::default(),
    )
    .expect("pdf");
    assert!(out.bytes.starts_with(b"%PDF-"));
    assert_eq!(out.pages.len(), 3);
    assert_eq!(page_objects(&out.bytes), 3);
    let printed: Vec<Vec<BoardLayerSet>> = out.pages.iter().map(|p| p.sets.clone()).collect();
    assert_eq!(
        printed,
        [
            vec![BoardLayerSet::Top],
            vec![BoardLayerSet::Bottom],
            vec![BoardLayerSet::Mechanical],
        ]
    );
    let mirrored: Vec<bool> = out.pages.iter().map(|p| p.mirrored).collect();
    assert_eq!(
        mirrored,
        [false, true, false],
        "the bottom page reads from below"
    );
}

#[test]
fn a_composite_print_is_one_page_with_every_set() {
    let sets = [BoardLayerSet::Bottom, BoardLayerSet::Top];
    let out = board_pdf(
        &fixture(),
        &options(&sets, BoardPrintPages::Composite),
        &BoardPrintText::default(),
    )
    .expect("pdf");
    assert_eq!(out.pages.len(), 1);
    assert_eq!(page_objects(&out.bytes), 1);
    assert_eq!(
        out.pages[0].sets,
        [BoardLayerSet::Top, BoardLayerSet::Bottom],
        "sets print in their fixed order"
    );
    assert!(!out.pages[0].mirrored);
}

#[test]
fn a_one_to_one_page_measures_the_board_size() {
    let print = BoardPrintOptions {
        scale: BoardPrintScale::OneToOne,
        ..options(&[BoardLayerSet::Top], BoardPrintPages::PerSet)
    };
    let board = fixture();
    let out = board_pdf(&board, &print, &BoardPrintText::default()).expect("pdf");
    assert_eq!(out.pages[0].scale, 1.0);
    assert_eq!(out.pages[0].printed_size_mm, (50.0, 30.0));
    // The outline's corners land 50 mm and 30 mm apart on the page.
    let page = print.page_size.dimensions_mm(print.orientation);
    let frame = PageFrame::new(&board, &print, page, false);
    let (x0, y0) = frame.to_pt(0.0, 0.0);
    let (x1, y1) = frame.to_pt(50.0, 30.0);
    let mm = |pt: f32| f64::from(pt) / MM_TO_PT;
    assert!((mm(x1 - x0) - 50.0).abs() < 1e-3, "{}", mm(x1 - x0));
    assert!((mm(y0 - y1) - 30.0).abs() < 1e-3, "{}", mm(y0 - y1));
}

#[test]
fn fit_fills_the_page_and_mirror_swaps_left_and_right() {
    let print = options(&[BoardLayerSet::Bottom], BoardPrintPages::PerSet);
    let board = fixture();
    let page = print.page_size.dimensions_mm(print.orientation);
    let flat = PageFrame::new(&board, &print, page, false);
    let mirrored = PageFrame::new(&board, &print, page, true);
    assert!(flat.scale() > 1.0, "a 50 mm board grows to fill A4");
    assert!(flat.to_pt(0.0, 0.0).0 < flat.to_pt(50.0, 0.0).0);
    assert!(mirrored.to_pt(0.0, 0.0).0 > mirrored.to_pt(50.0, 0.0).0);
    assert_eq!(flat.to_pt(0.0, 0.0), mirrored.to_pt(50.0, 0.0));
}

#[test]
fn monochrome_draws_every_layer_in_black() {
    let mono = BoardPrintOptions {
        monochrome: true,
        title_block: false,
        ..options(&[BoardLayerSet::Top], BoardPrintPages::PerSet)
    };
    let board = fixture();
    let page = mono.page_size.dimensions_mm(mono.orientation);
    let frame = PageFrame::new(&board, &mono, page, false);
    let mut fonts = crate::pdf::embed::FontUsage::new();
    let mut surface = PdfSurface::new(&mut fonts);
    let fills = pcb_geom::zone_fills(&board);
    draw::page(
        &mut surface,
        &board,
        &fills,
        &mono,
        &frame,
        &[BoardLayerSet::Top],
    );
    let ops = String::from_utf8(surface.finish()).expect("ops");
    for line in ops.lines() {
        if line.ends_with(" rg") || line.ends_with(" RG") {
            let colour: Vec<&str> = line.split(' ').take(3).collect();
            assert!(
                colour == ["0", "0", "0"] || colour == ["1", "1", "1"],
                "only black ink and paper holes: {line}"
            );
        }
    }
    assert!(
        ops.contains(" re\n") || ops.contains(" l\n"),
        "something was drawn"
    );
}

#[test]
fn no_set_is_refused() {
    let none = options(&[], BoardPrintPages::PerSet);
    let result = board_pdf(&fixture(), &none, &BoardPrintText::default());
    assert!(matches!(result, Err(BoardPdfError::NoLayerSets)));
}

#[test]
fn the_scale_reads_as_a_ratio() {
    assert_eq!(draw::scale_text(1.0), "1:1");
    assert_eq!(draw::scale_text(0.4), "1:2.5");
    assert_eq!(draw::scale_text(2.0), "2:1");
}

#[test]
fn each_set_holds_its_layers() {
    use signex_types::pcb_layer::{CopperLayer, InnerCopper, TechnicalLayer};
    let top = PcbLayer::Copper(CopperLayer::Top);
    let inner = PcbLayer::Copper(CopperLayer::Inner(InnerCopper::new(1).expect("inner")));
    let silk_bottom = PcbLayer::Technical(TechnicalLayer::SilkscreenBottom);
    let edge = PcbLayer::Technical(TechnicalLayer::EdgeCuts);
    assert!(BoardLayerSet::Top.contains(top));
    assert!(!BoardLayerSet::Top.contains(inner));
    assert!(BoardLayerSet::Inner.contains(inner));
    assert!(BoardLayerSet::Bottom.contains(silk_bottom));
    assert!(BoardLayerSet::Mechanical.contains(edge));
    assert!(!BoardLayerSet::Mechanical.contains(top));
    for set in BoardLayerSet::ALL {
        assert_eq!(BoardLayerSet::from_id(set.id()), Some(set));
    }
}

fn zone(fill_type: &str, net: u32, from: (f64, f64), to: (f64, f64)) -> signex_types::pcb::Zone {
    serde_json::from_value(serde_json::json!({
        "uuid": uuid::Uuid::now_v7(),
        "net": net,
        "layer": "TopCopper",
        "fill_type": fill_type,
        "outline": [
            { "x": from.0, "y": from.1 },
            { "x": to.0, "y": from.1 },
            { "x": to.0, "y": to.1 },
            { "x": from.0, "y": to.1 },
        ],
    }))
    .expect("zone")
}

/// The operators the top set's zones of `board` draw.
fn zone_ops(board: &PcbBoard) -> String {
    let print = options(&[BoardLayerSet::Top], BoardPrintPages::PerSet);
    let page = print.page_size.dimensions_mm(print.orientation);
    let frame = PageFrame::new(board, &print, page, false);
    let fills = pcb_geom::zone_fills(board);
    let mut fonts = crate::pdf::embed::FontUsage::new();
    let mut surface = PdfSurface::new(&mut fonts);
    let black = (0.0, 0.0, 0.0);
    draw::draw_zones(
        &mut surface,
        board,
        &fills,
        &frame,
        BoardLayerSet::Top,
        black,
    );
    String::from_utf8(surface.finish()).expect("ops")
}

#[test]
fn a_pour_prints_its_fill_clear_of_other_nets() {
    // VCC pour over R10, whose GND pad must stay clear of it.
    let mut board = fixture();
    board.zones.push(zone("pour", 1, (25.0, 5.0), (35.0, 15.0)));
    let fills = pcb_geom::zone_fills(&board);
    let pieces = &fills.of(0).expect("the pour fills").pieces;
    assert!(
        pieces.iter().any(|p| !p.holes.is_empty()),
        "the GND pad is cut out"
    );
    let rings: usize = pieces.iter().map(|p| 1 + p.holes.len()).sum();
    let ops = zone_ops(&board);
    assert_eq!(ops.matches("f*\n").count(), pieces.len(), "{ops}");
    assert_eq!(
        ops.lines().filter(|l| l.ends_with(" m")).count(),
        rings + 1,
        "the fill's rings, then the outline stroked"
    );
}

#[test]
fn a_keepout_prints_its_outline_not_copper() {
    let mut board = fixture();
    board
        .zones
        .push(zone("keepout", 0, (40.0, 20.0), (45.0, 25.0)));
    let ops = zone_ops(&board);
    assert!(!ops.contains("f*"), "no copper: {ops}");
    assert!(ops.contains("S\n"), "the outline is stroked: {ops}");
}

#[test]
fn a_solid_zone_still_prints_filled() {
    let mut board = fixture();
    board
        .zones
        .push(zone("solid", 1, (40.0, 20.0), (45.0, 25.0)));
    let ops = zone_ops(&board);
    assert_eq!(ops.matches("f*\n").count(), 1, "{ops}");
}

/// #4266: a solid zone drawn as a five-pointed star (one self-crossing
/// ring) prints the area the Gerbers write: its ten-cornered outline, so
/// the even-odd fill covers the centre the ring encloses twice.
#[test]
fn a_self_crossing_solid_zone_prints_its_outline_as_drawn_copper() {
    let mut board = fixture();
    let mut star = zone("solid", 1, (0.0, 0.0), (1.0, 1.0));
    star.outline = (0..5)
        .map(|k| {
            let angle = (90.0 + 144.0 * f64::from(k)).to_radians();
            signex_types::pcb::Point::new(42.0 + 3.0 * angle.cos(), 22.0 + 3.0 * angle.sin())
        })
        .collect();
    board.zones.push(star);
    let ops = zone_ops(&board);
    assert_eq!(ops.matches("f*\n").count(), 1, "{ops}");
    assert_eq!(
        ops.lines().filter(|l| l.ends_with(" m")).count(),
        1,
        "{ops}"
    );
    assert_eq!(
        ops.lines().filter(|l| l.ends_with(" l")).count(),
        9,
        "ten corners: {ops}"
    );
}

/// The operators a top-set page of `board` draws.
fn top_page_ops(board: &PcbBoard) -> String {
    let print = options(&[BoardLayerSet::Top], BoardPrintPages::PerSet);
    let page = print.page_size.dimensions_mm(print.orientation);
    let frame = PageFrame::new(board, &print, page, false);
    let fills = pcb_geom::zone_fills(board);
    let mut fonts = crate::pdf::embed::FontUsage::new();
    let mut surface = PdfSurface::new(&mut fonts);
    draw::page(
        &mut surface,
        board,
        &fills,
        &print,
        &frame,
        &[BoardLayerSet::Top],
    );
    String::from_utf8(surface.finish()).expect("ops")
}

/// #2424: a text frame prints its box and one text per line.
#[test]
fn a_text_frame_prints_its_box_and_lines() {
    let board = fixture();
    let mut framed = board.clone();
    framed.graphics.push(
        serde_json::from_value(serde_json::json!({
            "uuid": uuid::Uuid::from_u128(0x2424),
            "graphic_type": "text_frame", "layer": "TopSilkscreen", "width": 0.1,
            "start": {"x": 5.0, "y": 5.0}, "end": {"x": 25.0, "y": 12.0},
            "text": "FIRST\nSECOND", "font_size": 1.5
        }))
        .expect("a text frame"),
    );
    let (before, after) = (top_page_ops(&board), top_page_ops(&framed));
    assert_eq!(
        after.matches("BT\n").count(),
        before.matches("BT\n").count() + 2,
        "one text per line"
    );
    assert_eq!(
        after.matches("S\n").count(),
        before.matches("S\n").count() + 1,
        "the box is stroked"
    );
}

/// #2368: a footprint's shown designator prints on its overlay; a hidden
/// one does not.
#[test]
fn a_designator_prints_on_its_overlay_unless_hidden() {
    let board = fixture();
    let designator = |hidden: bool| {
        let mut with = board.clone();
        let part = with
            .footprints
            .iter_mut()
            .find(|f| f.reference == "R1")
            .expect("R1");
        part.properties.push(signex_types::property::PcbProperty {
            key: "Reference".into(),
            value: "R1".into(),
            hidden,
            justify: signex_types::schematic::HAlign::Left,
            ..Default::default()
        });
        with
    };
    let before = top_page_ops(&board).matches("BT\n").count();
    let shown = top_page_ops(&designator(false)).matches("BT\n").count();
    let hidden = top_page_ops(&designator(true)).matches("BT\n").count();
    assert_eq!(shown, before + 1);
    assert_eq!(hidden, before);
}

/// #4383: an inverted designator whose margin the geometry refuses prints
/// nothing, as the canvas and the Gerber draw nothing: no stroke text in
/// its box's place.
#[test]
fn an_inverted_designator_with_a_refused_margin_prints_nothing() {
    let board = fixture();
    let inverted = |margin: f64| {
        let mut with = board.clone();
        let part = (with.footprints.iter_mut())
            .find(|f| f.reference == "R1")
            .expect("R1");
        part.properties.push(signex_types::property::PcbProperty {
            key: "Reference".into(),
            value: "R1".into(),
            justify: signex_types::schematic::HAlign::Left,
            face: signex_types::pcb_text_face::BoardTextFace {
                inverted: true,
                inverted_margin: Some(margin),
                ..Default::default()
            },
            ..Default::default()
        });
        top_page_ops(&with)
    };
    let before = top_page_ops(&board);
    assert_ne!(inverted(0.2), before, "a usable margin prints its box");
    assert_eq!(inverted(-1.0), before, "a refused margin prints nothing");
}

#[test]
fn a_one_to_one_board_larger_than_the_page_is_flagged() {
    let mut board = fixture();
    for point in board.outline.iter_mut() {
        point.x *= 8.0;
        point.y *= 10.0;
    }
    let mut print = options(&[BoardLayerSet::Top], BoardPrintPages::PerSet);
    let fitted = board_pdf(&board, &print, &BoardPrintText::default()).expect("pdf");
    assert!(
        !fitted.pages[0].overflows,
        "a fitted board stays on the page"
    );
    print.scale = BoardPrintScale::OneToOne;
    let full = board_pdf(&board, &print, &BoardPrintText::default()).expect("pdf");
    assert!(full.pages[0].overflows, "400 mm x 300 mm runs off A4");
    let small = board_pdf(&fixture(), &print, &BoardPrintText::default()).expect("pdf");
    assert!(!small.pages[0].overflows, "50 mm x 30 mm fits A4");
}

/// How far, in board mm, the copper a `set` page of `board` draws reaches
/// from `at` along x: drill marks and the outline left out.
fn copper_reach_mm(board: &PcbBoard, set: BoardLayerSet, at: (f64, f64)) -> f64 {
    let print = BoardPrintOptions {
        outline: false,
        drill_marks: false,
        ..options(&[set], BoardPrintPages::PerSet)
    };
    let page = print.page_size.dimensions_mm(print.orientation);
    let frame = PageFrame::new(board, &print, page, false);
    let fills = pcb_geom::zone_fills(board);
    let mut fonts = crate::pdf::embed::FontUsage::new();
    let mut surface = PdfSurface::new(&mut fonts);
    draw::page(&mut surface, board, &fills, &print, &frame, &[set]);
    let ops = String::from_utf8(surface.finish()).expect("ops");
    let center = frame.to_pt(at.0, at.1).0;
    let reach = ops
        .lines()
        .filter(|l| l.ends_with(" m") || l.ends_with(" l"))
        .filter_map(|l| l.split_whitespace().next()?.parse::<f32>().ok())
        .map(|x| (x - center).abs())
        .fold(0.0_f32, f32::max);
    f64::from(reach / frame.length_pt(1.0))
}

/// `fixture()`'s outline and nothing else on it.
fn bare_board() -> PcbBoard {
    let mut board = fixture();
    board.footprints.clear();
    board.segments.clear();
    board.vias.clear();
    board.zones.clear();
    board.graphics.clear();
    board.texts.clear();
    board.free = Default::default();
    board
}

/// #2451 review: a through pad and a via with a larger size on the inner
/// layers print at that size on the inner page, at the outer size on the
/// top page.
#[test]
fn pads_and_vias_print_at_their_size_on_each_page() {
    let sizes = |outer: f64, inner: f64| serde_json::json!({"mode": "top_middle_bottom", "top": outer, "middle": inner, "bottom": outer});
    let mut with_via = bare_board();
    with_via.vias.push(
        serde_json::from_value(serde_json::json!({
            "uuid": uuid::Uuid::from_u128(0x51), "position": {"x": 30.0, "y": 10.0},
            "diameter": 0.6, "drill": 0.3, "layers": ["TopCopper", "BottomCopper"], "net": 0,
            "layer_sizes": sizes(0.6, 1.2)
        }))
        .expect("a via"),
    );
    let mut with_pad = bare_board();
    let pad_size = |side: f64| serde_json::json!({"x": side, "y": side});
    with_pad.footprints.push(
        serde_json::from_value(serde_json::json!({
            "uuid": uuid::Uuid::from_u128(0x52), "reference": "J1", "value": "x",
            "footprint_id": "P1", "position": {"x": 30.0, "y": 10.0}, "rotation": 0.0,
            "layer": "TopCopper", "pads": [{
                "uuid": uuid::Uuid::from_u128(0x53), "number": "1", "pad_type": "thru",
                "shape": "rect", "position": {"x": 0.0, "y": 0.0}, "size": pad_size(1.6),
                "drill": null, "layers": ["TopCopper", "BottomCopper"], "net": null,
                "layer_sizes": {"mode": "top_middle_bottom", "top": pad_size(1.6),
                    "middle": pad_size(2.4), "bottom": pad_size(1.6)}
            }]
        }))
        .expect("a footprint"),
    );
    let reach = |board: &PcbBoard, set| copper_reach_mm(board, set, (30.0, 10.0));
    let near = |got: f64, want: f64| (got - want).abs() < 0.02;

    let (top, inner) = (
        reach(&with_via, BoardLayerSet::Top),
        reach(&with_via, BoardLayerSet::Inner),
    );
    assert!(near(top, 0.3) && near(inner, 0.6), "via: {top} {inner}");
    let (top, inner) = (
        reach(&with_pad, BoardLayerSet::Top),
        reach(&with_pad, BoardLayerSet::Inner),
    );
    assert!(near(top, 0.8) && near(inner, 1.2), "pad: {top} {inner}");
}

/// #2575: a Square track prints with PDF's projecting square cap and a
/// Flat one with the butt cap, each for that stroke alone; a Round track
/// keeps the page's round cap. A free arc prints with its cap too.
#[test]
fn a_track_prints_with_its_end_cap() {
    use signex_types::pcb_end_cap::EndCap;
    let track = |cap: EndCap| {
        let mut board = bare_board();
        board.segments.push(signex_types::pcb::Segment {
            uuid: uuid::Uuid::from_u128(0x61),
            start: signex_types::pcb::Point::new(10.0, 10.0),
            end: signex_types::pcb::Point::new(20.0, 10.0),
            width: 0.5,
            layer: "TopCopper".into(),
            net: 0,
            locked: false,
            attributes: signex_types::pcb::TrackAttributes {
                end_cap: cap,
                ..Default::default()
            },
            unknown_columns: Default::default(),
        });
        top_page_ops(&board)
    };
    let round = track(EndCap::Round);
    assert!(!round.contains("2 J") && !round.contains("0 J"), "{round}");
    let square = track(EndCap::Square);
    assert!(square.contains("2 J\n"), "{square}");
    assert!(square.contains("1 J\n"), "the round cap comes back");
    assert!(track(EndCap::Flat).contains("0 J\n"));

    let mut board = bare_board();
    board.free.arcs.push(signex_types::pcb_arc::TrackArc {
        uuid: uuid::Uuid::from_u128(0x62),
        start: signex_types::pcb::Point::new(10.0, 10.0),
        mid: signex_types::pcb::Point::new(15.0, 15.0),
        end: signex_types::pcb::Point::new(20.0, 10.0),
        width: 0.3,
        layer: "TopCopper".into(),
        net: 0,
        locked: false,
        end_cap: EndCap::Flat,
    });
    assert!(top_page_ops(&board).contains("0 J\n"));
}

/// #3331: the title block names each set's copper by its stack place, L1
/// the top and Ln the bottom, on a 2-, 4- and 6-layer board.
#[test]
fn the_title_block_names_the_copper_by_stack_place() {
    use signex_types::pcb_layer::{CopperLayer, InnerCopper};
    let text = BoardPrintText {
        title: "b".into(),
        sets: vec![
            (BoardLayerSet::Top, "Top Side".into()),
            (BoardLayerSet::Bottom, "Bottom Side".into()),
            (BoardLayerSet::Inner, "Inner Copper".into()),
            (BoardLayerSet::Mechanical, "Mechanical".into()),
        ],
        mirrored: "mirrored".into(),
    };
    let inner = |n: u8| CopperLayer::Inner(InnerCopper::new(n).unwrap());
    for count in [2u8, 4, 6] {
        let outer = [CopperLayer::Top, CopperLayer::Bottom];
        let order = CopperOrder::from_layers(outer.into_iter().chain((1..count - 1).map(inner)));
        assert_eq!(text.set_label(BoardLayerSet::Top, &order), "Top Side (L1)");
        assert_eq!(
            text.set_label(BoardLayerSet::Bottom, &order),
            format!("Bottom Side (L{count})")
        );
        let names: Vec<String> = (2..count).map(|n| format!("L{n}")).collect();
        let want = if names.is_empty() {
            "Inner Copper".to_string()
        } else {
            format!("Inner Copper ({})", names.join(", "))
        };
        assert_eq!(text.set_label(BoardLayerSet::Inner, &order), want);
        assert_eq!(
            text.set_label(BoardLayerSet::Mechanical, &order),
            "Mechanical"
        );
    }
}
