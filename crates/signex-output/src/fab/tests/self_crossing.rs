//! #4155: a zone's copper is written as the area its outline encloses
//! under the non-zero rule, the copper the design rule check sees. A
//! five-pointed star drawn as one self-crossing ring encloses its centre
//! twice; written raw, a reader counting crossings leaves the centre bare.
//! A plain outline is written as drawn, vertex for vertex, unless it has
//! repeated or collinear corners.

use pcb_geom::{PointNm, Polygon};
use serde_json::json;
use signex_types::pcb::{NetDef, PcbBoard, Zone};

use super::fixture::{empty_board, p};
use super::{FabExtras, FabOptions, file, generate};

/// The corners of a five-pointed star of radius `radius` mm round the
/// origin, in drawing order: each corner joined to the second one on.
fn star_corners(radius: f64) -> Vec<(f64, f64)> {
    (0..5)
        .map(|k| {
            let angle = (90.0 + 144.0 * f64::from(k)).to_radians();
            (radius * angle.cos(), radius * angle.sin())
        })
        .collect()
}

/// A Solid Region `n` on top of the net `net` (`(0, "")` for none) with
/// the outline `corners` and the holes `holes`.
fn region(n: u128, net: (u32, &str), corners: &[(f64, f64)], holes: &[&[(f64, f64)]]) -> Zone {
    let ring = |points: &[(f64, f64)]| -> Vec<serde_json::Value> {
        (points.iter())
            .map(|&(x, y)| json!({"x": x, "y": y}))
            .collect()
    };
    let holes: Vec<_> = holes.iter().map(|h| ring(h)).collect();
    serde_json::from_value(json!({
        "uuid": uuid::Uuid::from_u128(n), "net": net.0, "net_name": net.1,
        "layer": "TopCopper", "fill_type": "solid",
        "outline": ring(corners), "holes": holes,
    }))
    .expect("a solid region")
}

/// A Fill (an upright rectangle) of GND over `(x0, y0)..(x1, y1)` mm.
fn gnd_fill(n: u128, rect: (f64, f64, f64, f64)) -> Zone {
    let (x0, y0, x1, y1) = rect;
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    region(n, (1, "GND"), &corners, &[])
}

/// A board with nets GND and VCC, an outline round (-15, -15)..(30, 30)
/// mm, and the zones `zones`.
fn board_with(zones: Vec<Zone>) -> PcbBoard {
    let mut board = empty_board();
    board.outline = vec![
        p(-15.0, -15.0),
        p(30.0, -15.0),
        p(30.0, 30.0),
        p(-15.0, 30.0),
    ];
    board.nets = [(1, "GND"), (2, "VCC")]
        .into_iter()
        .map(|(number, name)| NetDef {
            number,
            name: name.into(),
        })
        .collect();
    board.zones = zones;
    board
}

/// The top copper Gerber of `board`.
fn top_copper(board: &PcbBoard) -> String {
    let extras = FabExtras::of_board(board);
    let set = generate(board, &extras, &FabOptions::all("fab")).expect("generates");
    file(&set, "fab-copper-l1-top.gbr")
        .expect("top copper")
        .to_string()
}

/// One `X<x>Y<y>D0<n>*` line's point, in the file's numbers.
fn point_of(line: &str) -> Option<PointNm> {
    let (x, rest) = line.strip_prefix('X')?.split_once('Y')?;
    let (y, _) = rest.split_once('D')?;
    Some(PointNm::new(x.parse().ok()?, y.parse().ok()?))
}

/// Each region contour of `gerber` (`G36*` to `G37*`), with whether it is
/// drawn dark (`true`) or cleared under `%LPC*%`.
fn contours(gerber: &str) -> Vec<(bool, Polygon)> {
    let (mut found, mut dark, mut ring) = (Vec::new(), true, None::<Vec<PointNm>>);
    for line in gerber.lines() {
        match line {
            "%LPC*%" => dark = false,
            "%LPD*%" => dark = true,
            "G36*" => ring = Some(Vec::new()),
            "G37*" => found.extend(ring.take().map(|r| (dark, Polygon::new(r, Vec::new())))),
            _ => {
                if let (Some(ring), Some(at)) = (ring.as_mut(), point_of(line)) {
                    ring.push(at);
                }
            }
        }
    }
    found
}

/// Whether the copper `gerber` writes covers the board origin.
fn covers_the_origin(gerber: &str) -> bool {
    covers(gerber, (0.0, 0.0))
}

/// Whether the copper `gerber` writes covers the board point `at` (mm): a
/// dark contour holds it and no cleared one does. The file's numbers are
/// nm, y up from the origin.
fn covers(gerber: &str, at: (f64, f64)) -> bool {
    let nm = |mm: f64| (mm * 1_000_000.0).round() as i64;
    let point = PointNm::new(nm(at.0), nm(-at.1));
    let holding = contours(gerber)
        .into_iter()
        .filter(|(_, ring)| ring.contains_point(point))
        .map(|(dark, _)| dark)
        .collect::<Vec<_>>();
    !holding.is_empty() && holding.iter().all(|&dark| dark)
}

/// The Gerber half of the design rule check's
/// `a_gnd_star_with_a_second_gnd_fill_shorts_a_vcc_via_at_its_centre`: the
/// two GND zones are merged, and the star's centre, where the via is, is
/// copper.
#[test]
fn a_gnd_star_with_a_second_gnd_fill_is_written_with_its_centre_filled() {
    let star = region(0x81, (1, "GND"), &star_corners(10.0), &[]);
    let fill = gnd_fill(0x82, (20.0, 20.0, 24.0, 24.0));
    let top = top_copper(&board_with(vec![star, fill]));
    assert!(covers_the_origin(&top), "{top}");
}

#[test]
fn a_gnd_star_alone_is_written_with_its_centre_filled() {
    let star = region(0x81, (1, "GND"), &star_corners(10.0), &[]);
    let top = top_copper(&board_with(vec![star]));
    assert!(covers_the_origin(&top), "{top}");
    assert_eq!(top.matches("G36*").count(), 1, "one region: {top}");
}

/// A region of no net is normalised on its own, as one of a net is.
#[test]
fn a_star_with_no_net_is_written_with_its_centre_filled() {
    let star = region(0x81, (0, ""), &star_corners(10.0), &[]);
    let top = top_copper(&board_with(vec![star]));
    assert!(covers_the_origin(&top), "{top}");
}

/// A plain outline with a hole comes out exactly as drawn: the lines the
/// writer wrote before regions were normalised.
#[test]
fn a_gnd_region_with_a_hole_is_written_vertex_for_vertex_as_drawn() {
    let hole: &[(f64, f64)] = &[(4.0, 4.0), (6.0, 4.0), (6.0, 6.0), (4.0, 6.0)];
    let outline = [(1.0, 1.0), (9.0, 1.0), (9.0, 9.0), (1.0, 9.0)];
    let gnd = region(0x81, (1, "GND"), &outline, &[hole]);
    let top = top_copper(&board_with(vec![gnd]));
    let expected = "%TO.N,GND*%\nG36*\nG01*\nX1000000Y-1000000D02*\n\
                    X9000000Y-1000000D01*\nX9000000Y-9000000D01*\n\
                    X1000000Y-9000000D01*\nX1000000Y-1000000D01*\nG37*\n\
                    %LPC*%\nG36*\nX4000000Y-4000000D02*\nX6000000Y-4000000D01*\n\
                    X6000000Y-6000000D01*\nX4000000Y-6000000D01*\n\
                    X4000000Y-4000000D01*\nG37*\n%LPD*%\n%TD*%\n";
    assert!(top.contains(expected), "{top}");
}

/// A region whose corners lie on one line encloses no copper: it is not
/// written, and the outputs are not refused for it.
#[test]
fn a_region_whose_corners_lie_on_one_line_is_not_written() {
    let corners = [(0.0, 0.0), (5.0, 0.0), (10.0, 0.0)];
    let line = region(0x81, (2, "VCC"), &corners, &[]);
    let fill = gnd_fill(0x82, (20.0, 20.0, 24.0, 24.0));
    let top = top_copper(&board_with(vec![line, fill]));
    assert!(!top.contains("%TO.N,VCC*%"), "{top}");
    assert_eq!(top.matches("G36*").count(), 1, "the GND Fill only: {top}");
}

/// An uneven figure-eight, (0, 0), (10, 8), (10, 0), (0, 4) mm, crossing
/// near (3.33, 2.67): wound by its total area, its smaller left lobe counts
/// -1.
const FIGURE_EIGHT: [(f64, f64); 4] = [(0.0, 0.0), (10.0, 8.0), (10.0, 0.0), (0.0, 4.0)];

/// #4155 review: a hole drawn in the smaller lobe is a cut-out, not copper
/// counted -2; where the via of the design rule check's
/// `a_hole_in_the_smaller_lobe_of_a_figure_eight_zone_stays_open` sits,
/// the file writes no copper.
#[test]
fn a_hole_in_the_smaller_lobe_of_a_figure_eight_region_stays_open() {
    let hole: &[(f64, f64)] = &[(0.3, 1.2), (1.3, 1.2), (1.3, 2.4), (0.3, 2.4)];
    let gnd = region(0x81, (1, "GND"), &FIGURE_EIGHT, &[hole]);
    let top = top_copper(&board_with(vec![gnd]));
    assert!(!covers(&top, (0.8, 1.8)), "the hole: {top}");
    assert!(covers(&top, (0.1, 1.0)), "the left lobe: {top}");
    assert!(covers(&top, (8.0, 3.0)), "the right lobe: {top}");
}

/// #4155 review: a GND Fill over the smaller lobe is copper where the two
/// overlap; a winding count of zero there would leave an open circuit the
/// design rule check, zone by zone, does not see.
#[test]
fn a_gnd_fill_over_the_smaller_lobe_of_a_figure_eight_region_is_copper_where_they_overlap() {
    let gnd = region(0x81, (1, "GND"), &FIGURE_EIGHT, &[]);
    let fill = gnd_fill(0x82, (-5.0, 1.0, 1.0, 3.0));
    let top = top_copper(&board_with(vec![gnd, fill]));
    assert!(covers(&top, (0.5, 2.0)), "the overlap: {top}");
    assert!(covers(&top, (-2.0, 2.0)), "the Fill: {top}");
}

/// The rings of `region` as the file writes them: nm, y up, each from its
/// first corner.
fn written_rings(region: &super::FilledRegion) -> Vec<Vec<PointNm>> {
    let nm = |mm: f64| (mm * 1_000_000.0).round() as i64;
    std::iter::once(&region.outline)
        .chain(&region.holes)
        .map(|ring| {
            ring.iter()
                .map(|q| PointNm::new(nm(q.x), nm(-q.y)))
                .collect()
        })
        .collect()
}

/// #4267: a hatched pour fills as one region with a hole per gap, and the
/// file writes it ring for ring, vertex for vertex, as filled: the outer
/// ring drawn dark and every hole cleared.
#[test]
fn a_hatched_pour_is_written_ring_for_ring_as_filled() {
    let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
    let mut pour = region(0x81, (1, "GND"), &square, &[]);
    pour.fill_type = signex_types::zone_pour::POUR_FILL.into();
    pour.fill_mode = signex_types::zone_pour_shape::PourFillMode::Hatched;
    (pour.hatch_width, pour.hatch_gap) = (0.25, 0.25);
    let board = board_with(vec![pour]);
    let extras = FabExtras::of_board(&board);
    let [filled] = extras.zone_fills.as_slice() else {
        panic!("one filled region: {:?}", extras.zone_fills.len());
    };
    assert!(filled.holes.len() > 100, "{} gaps", filled.holes.len());
    let set = generate(&board, &extras, &FabOptions::all("fab")).expect("generates");
    let top = file(&set, "fab-copper-l1-top.gbr").expect("top copper");
    let mut written: Vec<(bool, Vec<PointNm>)> = (contours(top).into_iter())
        .map(|(dark, mut ring)| {
            // The file closes each contour back at its first corner.
            ring.outer.pop();
            (dark, ring.outer)
        })
        .collect();
    let rings = written_rings(filled);
    let mut expected: Vec<(bool, Vec<PointNm>)> = (rings.into_iter().enumerate())
        .map(|(i, ring)| (i == 0, ring))
        .collect();
    written.sort();
    expected.sort();
    assert_eq!(written, expected);
}
