//! Compare with board (mockup row 193d): a package Signex wrote for a board, read
//! back and compared with that board, then with edited copies of it.

use pcb_geom::{EdgeGaps, PointNm};
use serde_json::{Value, json};
use signex_gerber::{
    CompareOptions, Comparison, CopperSide, DifferenceKind, FileFunction, Package, assemble,
    compare_with_board, read_file,
};
use signex_output::fab::{FabExtras, FabFileKind, FabFrame, FabOptions, generate};
use signex_types::pcb::{PcbBoard, Point};

/// No pour keeps a board-edge gap: the boards here have no edge rule.
const NONE: EdgeGaps = EdgeGaps::none();

fn id(n: u32) -> String {
    format!("00000000-0000-0000-0000-{n:012}")
}

fn pt(x: f64, y: f64) -> Value {
    json!({ "x": x, "y": y })
}

const THRU: [&str; 4] = [
    "TopCopper",
    "BottomCopper",
    "TopSolderMask",
    "BottomSolderMask",
];

fn thru_part(
    n: u32,
    reference: &str,
    at: (f64, f64),
    size: f64,
    drill: f64,
    net: (u32, &str),
) -> Value {
    json!({
        "uuid": id(n),
        "reference": reference,
        "position": pt(at.0, at.1),
        "layer": "TopCopper",
        "pads": [{
            "uuid": id(n + 1),
            "number": "1",
            "pad_type": "thru",
            "shape": "circle",
            "position": pt(0.0, 0.0),
            "size": pt(size, size),
            "drill": { "diameter": drill },
            "layers": THRU,
            "net": { "number": net.0, "name": net.1 },
        }],
    })
}

fn track(n: u32, from: (f64, f64), to: (f64, f64), width: f64, layer: &str, net: u32) -> Value {
    json!({
        "uuid": id(n),
        "start": pt(from.0, from.1),
        "end": pt(to.0, to.1),
        "width": width,
        "layer": layer,
        "net": net,
    })
}

/// The board the package was written from: 30 x 20 mm, two layers, J1
/// (drill 0.8) and J2 (drill 1.1), a VCC track on top and an unnamed
/// track on the bottom.
fn written_board() -> Value {
    json!({
        "uuid": id(1),
        "thickness": 1.6,
        "outline": [pt(0.0, 0.0), pt(30.0, 0.0), pt(30.0, 20.0), pt(0.0, 20.0)],
        "layers": [
            { "id": 0, "name": "TopCopper", "layer_type": "signal" },
            { "id": 31, "name": "BottomCopper", "layer_type": "signal" },
        ],
        "nets": [
            { "number": 1, "name": "GND" },
            { "number": 2, "name": "VCC" },
            { "number": 3, "name": "FB" },
        ],
        "footprints": [
            thru_part(10, "J1", (5.0, 10.0), 1.6, 0.8, (1, "GND")),
            thru_part(20, "J2", (25.0, 10.0), 2.0, 1.1, (2, "VCC")),
        ],
        "segments": [
            track(30, (16.0, 10.0), (24.0, 10.0), 0.25, "TopCopper", 2),
            track(31, (8.0, 15.0), (12.0, 15.0), 0.5, "BottomCopper", 0),
        ],
    })
}

fn board(value: Value) -> PcbBoard {
    serde_json::from_value(value).expect("the test board")
}

/// The board edited after the package was written: a new FB track on
/// top, the bottom track removed under a new keep-out, J2 drilled 1.0.
fn edited_board() -> PcbBoard {
    let mut value = written_board();
    value["footprints"][1]["pads"][0]["drill"]["diameter"] = json!(1.0);
    value["segments"] = json!([
        track(30, (16.0, 10.0), (24.0, 10.0), 0.25, "TopCopper", 2),
        track(32, (6.0, 3.0), (10.0, 3.0), 0.25, "TopCopper", 3),
    ]);
    value["zones"] = json!([{
        "uuid": id(40),
        "layer": "BottomCopper",
        "fill_type": "keepout",
        "outline": [pt(7.0, 14.0), pt(13.0, 14.0), pt(13.0, 16.0), pt(7.0, 16.0)],
    }]);
    board(value)
}

/// #4349: extra copper wholly inside a keep-out's hole is not inside the
/// keep-out ("a hole is a hole", Caner, 2026-12-27); the overlay still
/// draws the keep-out's outline. The bottom track, gone from the board,
/// lies in the hole (7..13, 14..16) of a keep-out over (5..15, 12..18).
/// Before, the hole was dropped and the track was flagged inside it.
#[test]
fn extra_copper_in_a_keepouts_hole_is_not_inside_the_keepout() {
    let package = read_back(&written_files(&board(written_board())));
    let mut value = written_board();
    value["segments"] = json!([track(30, (16.0, 10.0), (24.0, 10.0), 0.25, "TopCopper", 2)]);
    value["zones"] = json!([{
        "uuid": id(41),
        "layer": "BottomCopper",
        "fill_type": "keepout",
        "outline": [pt(5.0, 12.0), pt(15.0, 12.0), pt(15.0, 18.0), pt(5.0, 18.0)],
        "holes": [[pt(7.0, 14.0), pt(13.0, 14.0), pt(13.0, 16.0), pt(7.0, 16.0)]],
    }]);
    let comparison = compare_with_board(
        &package,
        &board(value),
        &NONE,
        &CompareOptions::default(),
        &[],
    )
    .expect("compared");

    let extra = of_kind(&comparison, DifferenceKind::ExtraCopper);
    assert_eq!(extra.len(), 1, "{extra:#?}");
    assert!(!extra[0].inside_keepout, "{:#?}", extra[0]);
    assert_eq!(comparison.overlay.keepouts.len(), 1);
    assert_eq!(
        comparison.overlay.keepouts[0].ring.len(),
        4,
        "the outline drawn"
    );
}

/// The Gerber, drill and job files Signex writes for `board`.
fn written_files(board: &PcbBoard) -> Vec<(String, String)> {
    written_files_keeping(board, &NONE)
}

/// The files Signex writes for `board` when its pours keep `gaps` from
/// the board edge (#4299).
fn written_files_keeping(board: &PcbBoard, gaps: &EdgeGaps) -> Vec<(String, String)> {
    let mut options = FabOptions::all("dcdc-buck");
    options.centroid = false;
    options.test_netlist = false;
    options.ipc2581 = false;
    options.odb = None;
    generate(
        board,
        &FabExtras::of_board_keeping_edges(board, gaps),
        &options,
    )
    .expect("the board has an outline")
    .files
    .into_iter()
    .filter(|file| {
        matches!(
            file.kind,
            FabFileKind::Gerber { .. } | FabFileKind::Drill { .. } | FabFileKind::Job
        )
    })
    .map(|file| (file.name, file.contents))
    .collect()
}

fn read_back(files: &[(String, String)]) -> Package {
    assemble(
        files
            .iter()
            .map(|(name, contents)| read_file(name, contents.as_bytes()))
            .collect(),
    )
}

/// A drawing with no X2 file function, as a fab adds to a package.
const FAB_NOTES: &str = "G04 fab notes*\n%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.120000*%\nD10*\n\
X0Y-21000000D02*\nX30000000Y-21000000D01*\nM02*\n";

/// `contents` with the aperture defined as `template` turned into the
/// undefined macro THERMAL80, so its flashes cannot be built.
fn break_aperture(contents: &str, template: &str) -> String {
    let suffix = format!("{template}*%");
    let mut broken = 0;
    let lines: Vec<String> = contents
        .lines()
        .map(|line| {
            let code = line
                .strip_prefix("%ADD")
                .and_then(|rest| rest.strip_suffix(suffix.as_str()))
                .filter(|code| !code.is_empty() && code.bytes().all(|b| b.is_ascii_digit()));
            match code {
                Some(code) => {
                    broken += 1;
                    format!("%ADD{code}THERMAL80*%")
                }
                None => line.to_string(),
            }
        })
        .collect();
    assert_eq!(broken, 1, "one aperture {template} in the file");
    lines.join("\n") + "\n"
}

fn layer_of(package: &Package, function: &FileFunction) -> usize {
    package
        .layers
        .iter()
        .position(|layer| layer.function.as_ref() == Some(function))
        .unwrap_or_else(|| panic!("no {function:?} layer"))
}

fn top() -> FileFunction {
    FileFunction::Copper {
        number: 1,
        side: CopperSide::Top,
    }
}

fn bottom() -> FileFunction {
    FileFunction::Copper {
        number: 2,
        side: CopperSide::Bottom,
    }
}

fn of_kind(comparison: &Comparison, kind: DifferenceKind) -> Vec<&signex_gerber::Difference> {
    comparison
        .differences
        .iter()
        .filter(|d| d.kind == kind)
        .collect()
}

#[test]
fn a_package_compared_with_its_own_board_has_no_differences() {
    let board = board(written_board());
    let package = read_back(&written_files(&board));
    assert!(package.problems().is_empty(), "{:#?}", package.problems());
    let comparison = compare_with_board(&package, &board, &NONE, &CompareOptions::default(), &[])
        .expect("compared");
    assert_eq!(comparison.differences, Vec::new());
    assert_eq!(comparison.matching.len(), package.layers.len());
    for (index, found) in comparison.matching.iter().enumerate() {
        assert_eq!(found.layer, index);
        assert!(!found.by_hand);
        assert_eq!(
            found.board, package.layers[index].function,
            "{} is matched with its own layer",
            package.layers[index].image.file
        );
    }
}

/// #4299: a package whose pour keeps the board-edge gap, compared with
/// its board and the same gaps, has no differences; the board side drawn
/// without the gap would differ along the whole edge.
#[test]
fn a_package_whose_pour_keeps_the_edge_gap_matches_its_board_with_that_gap() {
    let mut value = written_board();
    value["zones"] = json!([{
        "uuid": id(4299), "net": 1, "layer": "TopCopper", "fill_type": "pour",
        "outline": [pt(-5.0, -5.0), pt(35.0, -5.0), pt(35.0, 25.0), pt(-5.0, 25.0)],
    }]);
    let board = board(value);
    let gaps = EdgeGaps::of_pours(&board, |_, _| 300_000);
    assert!(!gaps.is_empty(), "the pour keeps a gap");
    let package = read_back(&written_files_keeping(&board, &gaps));
    assert!(package.problems().is_empty(), "{:#?}", package.problems());
    let kept = compare_with_board(&package, &board, &gaps, &CompareOptions::default(), &[])
        .expect("compared");
    assert_eq!(kept.differences, Vec::new());
    let gapless = compare_with_board(&package, &board, &NONE, &CompareOptions::default(), &[])
        .expect("compared");
    assert!(
        gapless
            .differences
            .iter()
            .any(|d| d.layer == layer_of(&package, &top())),
        "a board side filled to the edge is not the package's L1"
    );
}

#[test]
fn the_overlay_is_the_board_in_the_exporter_frame() {
    let board = edited_board();
    let package = read_back(&written_files(&board));
    let comparison = compare_with_board(&package, &board, &NONE, &CompareOptions::default(), &[])
        .expect("compared");
    let frame = FabFrame::of(&board);
    let outline: Vec<PointNm> = board
        .outline
        .iter()
        .map(|p| frame.of_mm(*p, "outline").expect("a finite outline"))
        .collect();
    assert_eq!(comparison.overlay.outline, vec![outline]);
    let keepout: Vec<PointNm> = [(7.0, 14.0), (13.0, 14.0), (13.0, 16.0), (7.0, 16.0)]
        .iter()
        .map(|&(x, y)| frame.of_mm(Point::new(x, y), "keepout").expect("finite"))
        .collect();
    let rings: Vec<&Vec<PointNm>> = comparison
        .overlay
        .keepouts
        .iter()
        .map(|k| &k.ring)
        .collect();
    assert_eq!(rings, vec![&keepout]);
    // The keep-out names the copper it keeps clear, for its board label.
    assert_eq!(
        comparison.overlay.keepouts[0].layers,
        vec![signex_types::pcb_layer::CopperLayer::Bottom]
    );
    let layers: Vec<&FileFunction> = comparison.overlay.copper.iter().map(|(f, _)| f).collect();
    assert_eq!(layers, vec![&top(), &bottom()]);
    assert!(
        comparison
            .overlay
            .copper
            .iter()
            .all(|(_, shapes)| !shapes.is_empty())
    );
}

#[test]
fn an_edited_board_lists_each_difference_once() {
    let mut files = written_files(&board(written_board()));
    let l1 = files
        .iter_mut()
        .find(|(name, _)| name.ends_with("-copper-l1-top.gbr"))
        .expect("the L1 file");
    l1.1 = break_aperture(&l1.1, "C,1.6");
    files.push(("fab-notes.gbr".to_string(), FAB_NOTES.to_string()));
    let package = read_back(&files);
    let comparison = compare_with_board(
        &package,
        &edited_board(),
        &NONE,
        &CompareOptions::default(),
        &[],
    )
    .expect("compared");
    let top_layer = layer_of(&package, &top());
    let bottom_layer = layer_of(&package, &bottom());

    let missing = of_kind(&comparison, DifferenceKind::MissingCopper);
    assert_eq!(missing.len(), 1, "{missing:#?}");
    assert_eq!(missing[0].layer, top_layer);
    assert_eq!(missing[0].board_layer, Some(top()));
    assert_eq!(missing[0].net.as_deref(), Some("FB"));
    assert_eq!(missing[0].source, None, "only the board has it");
    // The detail and the board draw the track itself: 0.25 wide, 4 long,
    // its shapes carried, and no pad at either end.
    assert_eq!(
        missing[0].figure,
        Some(signex_gerber::Figure::Track {
            width_nm: Some(250_000),
            length_nm: 4_000_000
        })
    );
    assert!(!missing[0].shapes.is_empty());
    assert_eq!(missing[0].ends, [None, None]);

    let extra = of_kind(&comparison, DifferenceKind::ExtraCopper);
    assert_eq!(extra.len(), 1, "{extra:#?}");
    assert_eq!(extra[0].layer, bottom_layer);
    assert!(extra[0].inside_keepout);
    assert_eq!(extra[0].net, None);
    let source = extra[0].source.as_ref().expect("the package line");
    assert!(source.file.ends_with("-copper-l2-bottom.gbr"), "{source:?}");

    let drills = of_kind(&comparison, DifferenceKind::DrillSizeMismatch);
    assert_eq!(drills.len(), 1, "{drills:#?}");
    assert_eq!(drills[0].size_in_file_nm, Some(1_100_000));
    assert_eq!(drills[0].size_on_board_nm, Some(1_000_000));
    assert_eq!(drills[0].pin, Some(("J2".to_string(), "1".to_string())));
    assert_eq!(drills[0].net.as_deref(), Some("VCC"));

    let unmatched = of_kind(&comparison, DifferenceKind::UnmatchedLayer);
    assert_eq!(unmatched.len(), 1, "{unmatched:#?}");
    let notes = &package.layers[unmatched[0].layer];
    assert_eq!(notes.image.file, "fab-notes.gbr");
    assert_eq!(notes.file_label.as_deref(), Some("Fab notes"));

    // The J1 pad on L1 cannot be built: it is Not readable, never missing.
    let unreadable = of_kind(&comparison, DifferenceKind::NotReadable);
    assert_eq!(unreadable.len(), 1, "{unreadable:#?}");
    assert_eq!(unreadable[0].layer, top_layer);
    assert_eq!(unreadable[0].pin, Some(("J1".to_string(), "1".to_string())));
    assert!(unreadable[0].source.is_some());
    assert!(
        missing
            .iter()
            .all(|d| d.pin.as_ref().map(|p| p.0.as_str()) != Some("J1")),
        "the unreadable pad is not missing copper"
    );

    assert_eq!(
        comparison.differences.len(),
        5,
        "{:#?}",
        comparison.differences
    );
    let order: Vec<(usize, DifferenceKind)> = comparison
        .differences
        .iter()
        .map(|d| (d.layer, d.kind))
        .collect();
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(order, sorted, "by layer, then kind");
}

#[test]
fn a_shift_within_the_tolerance_is_not_a_difference() {
    let package = read_back(&written_files(&board(written_board())));
    let mut shifted = written_board();
    shifted["segments"][0] = track(30, (16.0, 10.005), (24.0, 10.005), 0.25, "TopCopper", 2);
    let shifted = board(shifted);
    let default = compare_with_board(&package, &shifted, &NONE, &CompareOptions::default(), &[])
        .expect("compared");
    assert_eq!(default.differences, Vec::new(), "5 µm is within 0.010 mm");
    let tight = CompareOptions {
        tolerance_nm: 1_000,
    };
    let strict = compare_with_board(&package, &shifted, &NONE, &tight, &[]).expect("compared");
    let kinds: Vec<DifferenceKind> = strict.differences.iter().map(|d| d.kind).collect();
    assert_eq!(
        kinds,
        vec![DifferenceKind::MissingCopper, DifferenceKind::ExtraCopper]
    );
    assert!(
        strict
            .differences
            .iter()
            .all(|d| d.net.as_deref() == Some("VCC"))
    );
}

#[test]
fn a_layer_matched_by_hand_overrides_its_function() {
    let mut files = written_files(&board(written_board()));
    files.push(("fab-notes.gbr".to_string(), FAB_NOTES.to_string()));
    let package = read_back(&files);
    let notes = package
        .layers
        .iter()
        .position(|layer| layer.image.file == "fab-notes.gbr")
        .expect("the drawing");
    let top_layer = layer_of(&package, &top());
    let by_hand = [(notes, Some(top())), (top_layer, None)];
    let comparison = compare_with_board(
        &package,
        &board(written_board()),
        &NONE,
        &CompareOptions::default(),
        &by_hand,
    )
    .expect("compared");
    assert_eq!(comparison.matching[notes].board, Some(top()));
    assert!(comparison.matching[notes].by_hand);
    assert_eq!(comparison.matching[top_layer].board, None);
    assert!(comparison.matching[top_layer].by_hand);
    let unmatched: Vec<usize> = of_kind(&comparison, DifferenceKind::UnmatchedLayer)
        .iter()
        .map(|d| d.layer)
        .collect();
    assert_eq!(unmatched, vec![top_layer]);
    assert!(
        of_kind(&comparison, DifferenceKind::ExtraCopper)
            .iter()
            .any(|d| d.layer == notes),
        "the notes' line is not on the board's L1"
    );
}

#[test]
fn a_board_with_no_outline_leaves_every_layer_unmatched() {
    let package = read_back(&written_files(&board(written_board())));
    let mut value = written_board();
    value["outline"] = json!([]);
    let comparison = compare_with_board(
        &package,
        &board(value),
        &NONE,
        &CompareOptions::default(),
        &[],
    )
    .expect("compared");
    assert_eq!(comparison.matching.len(), package.layers.len());
    assert!(comparison.matching.iter().all(|m| m.board.is_none()));
    assert_eq!(comparison.differences.len(), package.layers.len());
    assert!(
        comparison
            .differences
            .iter()
            .all(|d| d.kind == DifferenceKind::UnmatchedLayer)
    );
    assert!(comparison.overlay.outline.is_empty());
}

#[test]
fn the_board_layers_are_the_ones_the_exporter_writes() {
    let layers = signex_gerber::board_layers(&board(written_board()));
    assert!(layers.contains(&top()));
    assert!(layers.contains(&bottom()));
    assert!(
        layers
            .iter()
            .any(|f| matches!(f, FileFunction::Profile { .. }))
    );
    let mut sorted = layers.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(layers, sorted, "sorted, each layer once");
    let mut value = written_board();
    value["outline"] = json!([]);
    assert!(signex_gerber::board_layers(&board(value)).is_empty());
}

/// #4211: the same for a solid zone the geometry cannot hold.
#[test]
fn a_board_with_an_unconvertible_solid_zone_is_refused_naming_it() {
    let package = read_back(&written_files(&board(written_board())));
    let mut value = written_board();
    value["zones"] = json!([{
        "uuid": id(4211), "net": 1, "layer": "TopCopper", "fill_type": "solid",
        "outline": [pt(1.0, 1.0), pt(9.0, 1.0), pt(2_000_000.0, 9.0)],
    }]);
    let failed = board(value);
    let refused = compare_with_board(&package, &failed, &NONE, &CompareOptions::default(), &[]);
    let zone = signex_output::fab::FailedZone {
        zone: failed.zones[0].uuid,
        copper: signex_types::pcb_layer::CopperLayer::Top,
        number: 1,
    };
    assert_eq!(
        refused,
        Err(signex_gerber::CompareRefusal::ZoneOutlinesFailed(vec![
            zone
        ]))
    );
}

/// #4012 review: a board with a pour whose fill could not be computed is
/// refused by name, never compared against images missing that copper.
#[test]
fn a_board_with_a_failed_fill_is_refused_naming_the_pour() {
    let package = read_back(&written_files(&board(written_board())));
    let mut value = written_board();
    value["zones"] = json!([{
        "uuid": id(4012), "net": 1, "layer": "TopCopper", "fill_type": "pour",
        "fill_mode": "hatched", "hatch_width": 0.000_001, "hatch_gap": 0.000_001,
        "outline": [pt(1.0, 1.0), pt(9.0, 1.0), pt(9.0, 9.0)],
    }]);
    let failed = board(value);
    let refused = compare_with_board(&package, &failed, &NONE, &CompareOptions::default(), &[]);
    let pour = pcb_geom::FailedFill {
        zone: failed.zones[0].uuid,
        why: pcb_geom::Unfilled::Hatch,
    };
    assert_eq!(
        refused,
        Err(signex_gerber::CompareRefusal::PourFillsFailed(vec![pour]))
    );
}

/// #4216 review: a board with copper on a layer name this build does not
/// know is refused by name, never compared against images missing it.
#[test]
fn a_board_with_copper_on_an_unknown_layer_name_is_refused_naming_it() {
    let package = read_back(&written_files(&board(written_board())));
    let mut value = written_board();
    value["segments"][0]["layer"] = json!("Top Copper");
    let odd = board(value);
    let refused = compare_with_board(&package, &odd, &NONE, &CompareOptions::default(), &[]);
    let item = signex_output::fab::UnknownLayerItem {
        kind: signex_output::fab::UnknownLayerKind::Track,
        id: odd.segments[0].uuid.to_string(),
        layer: "Top Copper".into(),
        refuses: true,
    };
    assert_eq!(
        refused,
        Err(signex_gerber::CompareRefusal::UnknownLayers(vec![item]))
    );
}
