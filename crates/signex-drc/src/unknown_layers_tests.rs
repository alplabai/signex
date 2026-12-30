//! #4341: an item on a layer name this build does not know was left out of
//! the checks with no word, so the run read as clean. Each item no check
//! runs for on that name is now listed as not checked, one note per name,
//! and the run is not clean; a through via, a plated through pad or a
//! surface pad with known copper and an extra unknown name is still
//! checked, so it is not listed, and a known layer with no copper stays
//! quiet.

use std::path::Path;

use signex_types::format::SnxPcb;
use signex_types::pcb::{PadType, PcbBoard, ViaType};
use uuid::Uuid;

use super::findings::{run_is_complete, run_notes};
use super::tests::{board, en_us, footprint, id, pad, track, via};
use super::*;

fn report_of(b: &PcbBoard) -> DrcReport {
    run(b, &DrcRules::new(200_000))
}

fn listed(kind: UnknownLayerKind, id: Uuid, layer: &str) -> UnknownLayerItem {
    UnknownLayerItem {
        kind,
        id,
        index: None,
        layer: layer.into(),
    }
}

#[test]
fn a_track_on_an_unknown_layer_name_is_not_checked_and_the_run_is_not_clean() {
    let b = board(
        vec![],
        vec![track(1, (0.0, 0.0), (5.0, 0.0), 1, "Inner01Copper")],
        vec![],
    );

    let report = report_of(&b);

    assert_eq!(
        report.unknown_layers,
        [listed(UnknownLayerKind::Track, id(2001), "Inner01Copper")]
    );
    assert!(!report.is_clean());
    assert!(!run_is_complete(&report));
    assert_eq!(report.items_not_checked(), 1);
    let notes = en_us(&run_notes(&report));
    assert!(
        notes
            .iter()
            .any(|note| note.contains("Inner01Copper") && note.contains("not checked")),
        "{notes:?}"
    );
}

/// `check_drc` (and Validate) report the item as a coverage gap, coded by
/// the note's catalog id.
#[test]
fn check_drc_reports_the_item_as_a_gap() {
    let b = board(
        vec![],
        vec![track(1, (0.0, 0.0), (5.0, 0.0), 1, "Top Copper")],
        vec![],
    );
    let check = super::findings::check_report(
        &report_of(&b),
        &b,
        &std::collections::BTreeMap::new(),
        "/p/board.snxpcb",
        Vec::new(),
        serde_json::Map::new(),
        &*signex_i18n::I18n::en_us(),
    );
    let gap = (check.gaps.iter()).find(|gap| gap.code == "drc-note-unknown-layer");
    assert!(
        gap.is_some_and(|gap| gap.message.contains("Top Copper")),
        "{:?}",
        check.gaps
    );
}

/// A through via reaches every copper layer and a plated through pad too:
/// an unknown extra name leaves their copper checked, so neither is listed.
#[test]
fn a_through_via_and_a_plated_pad_with_an_unknown_extra_name_are_not_listed() {
    let mut through = via(1, (5.0, 5.0), 1);
    through.layers.insert(1, "User.7".into());
    let mut plated = pad(1, (0.0, 0.0), 1, PadType::Thru, "TopCopper");
    plated.layers.push("User.7".into());

    let report = report_of(&board(
        vec![footprint(1, vec![plated])],
        vec![],
        vec![through],
    ));

    assert!(
        report.unknown_layers.is_empty(),
        "{:?}",
        report.unknown_layers
    );
}

/// A blind via spans its known names only, and a surface pad with no known
/// copper name is checked on its footprint's side: each on an unknown name
/// is listed.
#[test]
fn a_blind_via_and_a_surface_pad_on_an_unknown_name_are_listed() {
    let mut blind = via(1, (5.0, 5.0), 1);
    blind.via_type = ViaType::Blind;
    blind.layers = vec!["TopCopper".into(), "Inner01Copper".into()];
    let surface = pad(1, (0.0, 0.0), 1, PadType::Smd, "Top Copper");

    let report = report_of(&board(
        vec![footprint(1, vec![surface])],
        vec![],
        vec![blind],
    ));

    assert_eq!(
        report.unknown_layers,
        [
            listed(UnknownLayerKind::Via, id(3001), "Inner01Copper"),
            listed(UnknownLayerKind::Pad, id(1), "Top Copper"),
        ]
    );
}

/// A known layer with no copper (a mechanical layer) and an empty name are
/// no unknown name: a board with known names only lists nothing.
#[test]
fn known_names_and_an_empty_name_list_nothing() {
    let b = board(
        vec![footprint(
            1,
            vec![pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper")],
        )],
        vec![
            track(1, (0.0, 0.0), (5.0, 0.0), 1, "TopCopper"),
            track(2, (0.0, 2.0), (5.0, 2.0), 0, "Mechanical3"),
            track(3, (0.0, 4.0), (5.0, 4.0), 0, ""),
        ],
        vec![via(1, (5.0, 0.0), 1)],
    );

    let report = report_of(&b);

    assert!(
        report.unknown_layers.is_empty(),
        "{:?}",
        report.unknown_layers
    );
}

/// The corpus board of unknown names: each of its twelve tracks is listed,
/// in board order; its through via, whose list holds two unknown names
/// beside the outer copper, is not.
#[test]
fn the_unknown_names_corpus_board_lists_every_track_and_not_its_via() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../signex-types/tests/corpus/pcb/layers-unknown-names.snxpcb");
    let text = std::fs::read_to_string(path).expect("the corpus board");
    let b = SnxPcb::parse(&text).expect("the board parses").board;

    let report = report_of(&b);

    let want: Vec<UnknownLayerItem> = (b.segments.iter())
        .map(|segment| listed(UnknownLayerKind::Track, segment.uuid, &segment.layer))
        .collect();
    assert_eq!(want.len(), 12);
    assert_eq!(report.unknown_layers, want);
    assert!(!report.is_clean());
}

/// A surface pad with a known copper name is checked there: an unknown
/// extra name leaves it unlisted. A non-plated hole's pad has the copper
/// its list names, so one naming an unknown layer is listed.
#[test]
fn a_surface_pad_with_known_copper_stays_and_an_unplated_pad_is_listed() {
    let mut surface = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    surface.layers.push("Top Paste Old".into());
    let unplated = pad(2, (3.0, 0.0), 0, PadType::NpThru, "Inner01Copper");

    let report = report_of(&board(
        vec![footprint(1, vec![surface, unplated])],
        vec![],
        vec![],
    ));

    assert_eq!(
        report.unknown_layers,
        [listed(UnknownLayerKind::Pad, id(2), "Inner01Copper")]
    );
}

/// #4431: a footprint on an unknown layer name is checked as placed on the
/// top side; it is listed, the run is not clean, and its own note says so
/// apart from the per-name counts. The fabrication outputs refuse it for
/// copper (#4385).
#[test]
fn a_footprint_on_an_unknown_layer_name_is_noted_as_checked_on_the_top() {
    let mut part = footprint(1, vec![pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper")]);
    part.layer = "Bottom Copper".into();
    let b = board(
        vec![part],
        vec![track(2, (5.0, 0.0), (8.0, 0.0), 1, "Bottom Copper")],
        vec![],
    );
    let report = report_of(&b);

    assert_eq!(
        report.unknown_layers,
        [
            listed(UnknownLayerKind::Track, id(2002), "Bottom Copper"),
            listed(UnknownLayerKind::Footprint, id(1001), "Bottom Copper"),
        ]
    );
    // `check_drc` reports it as a gap under its own code.
    let check = super::findings::check_report(
        &report,
        &b,
        &std::collections::BTreeMap::new(),
        "/p/board.snxpcb",
        Vec::new(),
        serde_json::Map::new(),
        &*signex_i18n::I18n::en_us(),
    );
    let gap = (check.gaps.iter()).find(|gap| gap.code == "drc-note-unknown-layer-footprint");
    assert!(
        gap.is_some_and(|gap| gap.message.contains("Bottom Copper")),
        "{:?}",
        check.gaps
    );
    assert!(!report.is_clean());
    let notes = en_us(&unknown_layer_notes(&report.unknown_layers));
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].contains("one track on layer"), "{notes:?}");
    assert!(!notes[0].contains("footprint"), "{notes:?}");
    let own = &notes[1];
    assert!(own.contains(&id(1001).to_string()), "{notes:?}");
    assert!(own.contains("\"Bottom Copper\""), "{notes:?}");
    assert!(own.contains("top side"), "{notes:?}");
}

/// A footprint on an empty layer name, or a known one, is not listed.
#[test]
fn a_footprint_on_an_empty_or_known_layer_is_not_listed() {
    let mut empty = footprint(1, vec![]);
    empty.layer = String::new();
    let mut bottom = footprint(2, vec![]);
    bottom.layer = "BottomCopper".into();
    let report = report_of(&board(vec![empty, bottom], vec![], vec![]));
    assert!(
        report.unknown_layers.is_empty(),
        "{:?}",
        report.unknown_layers
    );
}

/// A copper arc and a copper pour on an unknown name are listed.
#[test]
fn an_arc_and_a_pour_on_an_unknown_name_are_listed() {
    let mut b = board(vec![], vec![], vec![]);
    b.free.arcs = serde_json::from_value(serde_json::json!([{
        "uuid": id(6000), "start": {"x": 0.0, "y": 0.0}, "mid": {"x": 2.0, "y": 2.0},
        "end": {"x": 4.0, "y": 0.0}, "width": 0.25, "layer": "Inner01Copper", "net": 1
    }]))
    .expect("an arc");
    b.zones = vec![zone(1, "pour", "Top Copper")];

    let report = report_of(&b);

    assert_eq!(
        report.unknown_layers,
        [
            listed(UnknownLayerKind::Arc, id(6000), "Inner01Copper"),
            listed(UnknownLayerKind::Zone, id(4001), "Top Copper"),
        ]
    );
}

/// A keepout on an unknown name is never checked as a keepout: listed. One
/// on a known layer without copper keeps nothing clear and is quiet.
#[test]
fn a_keepout_on_an_unknown_name_is_listed_and_one_on_a_mechanical_layer_is_not() {
    let mut b = board(vec![], vec![], vec![]);
    b.zones = vec![
        zone(1, "keepout", "Top Keepout"),
        zone(2, "keepout", "Mechanical3"),
    ];

    let report = report_of(&b);

    assert_eq!(
        report.unknown_layers,
        [listed(UnknownLayerKind::Keepout, id(4001), "Top Keepout")]
    );
}

/// A board drawing, a string and a footprint drawing on an unknown name are
/// left out of the copper checks: listed, the footprint drawing by its
/// footprint and place.
#[test]
fn drawings_and_strings_on_an_unknown_name_are_listed() {
    let mut fp = footprint(1, vec![]);
    fp.graphics = serde_json::from_value(serde_json::json!([
        {"graphic_type": "line", "layer": "TopSilkscreen", "width": 0.1,
         "start": {"x": 0.0, "y": 0.0}, "end": {"x": 1.0, "y": 0.0}},
        {"graphic_type": "line", "layer": "Top Copper", "width": 0.1,
         "start": {"x": 0.0, "y": 1.0}, "end": {"x": 1.0, "y": 1.0}}
    ]))
    .expect("drawings");
    let mut b = board(vec![fp], vec![], vec![]);
    b.graphics = serde_json::from_value(serde_json::json!([{
        "uuid": id(7000), "graphic_type": "line", "layer": "Inner01Copper", "width": 0.2,
        "start": {"x": 0.0, "y": 5.0}, "end": {"x": 4.0, "y": 5.0}
    }]))
    .expect("a drawing");
    b.texts = serde_json::from_value(serde_json::json!([{
        "uuid": id(7001), "text": "REV", "position": {"x": 0.0, "y": 8.0},
        "layer": "Inner01Copper", "font_size": 1.0
    }]))
    .expect("a string");

    let report = report_of(&b);

    let mut on_footprint = listed(UnknownLayerKind::FootprintDrawing, id(1001), "Top Copper");
    on_footprint.index = Some(1);
    assert_eq!(
        report.unknown_layers,
        [
            listed(UnknownLayerKind::Drawing, id(7000), "Inner01Copper"),
            listed(UnknownLayerKind::String, id(7001), "Inner01Copper"),
            on_footprint,
        ]
    );
}

/// One note per unknown layer name, counting its items by kind, however
/// many items are on it.
#[test]
fn the_notes_are_one_per_unknown_name_with_counts_by_kind() {
    let mut blind = via(1, (5.0, 5.0), 1);
    blind.via_type = ViaType::Blind;
    blind.layers = vec!["TopCopper".into(), "Inner01Copper".into()];
    let b = board(
        vec![footprint(
            1,
            vec![pad(1, (0.0, 0.0), 1, PadType::Smd, "Top Copper")],
        )],
        vec![
            track(1, (0.0, 0.0), (5.0, 0.0), 1, "Inner01Copper"),
            track(2, (0.0, 2.0), (5.0, 2.0), 1, "Inner01Copper"),
            track(3, (0.0, 4.0), (5.0, 4.0), 1, "Top Copper"),
        ],
        vec![blind],
    );

    let notes = en_us(&unknown_layer_notes(&report_of(&b).unknown_layers));

    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].contains("2 tracks, one via"), "{notes:?}");
    assert!(notes[0].contains("\"Inner01Copper\""), "{notes:?}");
    assert!(!notes[0].contains("footprint's side"), "{notes:?}");
    assert!(notes[1].contains("one track, one pad"), "{notes:?}");
    assert!(notes[1].contains("\"Top Copper\""), "{notes:?}");
    assert!(notes[1].contains("footprint's side"), "{notes:?}");
}

/// A zone `n` of `fill` on `layer`: a 4 mm square.
fn zone(n: u128, fill: &str, layer: &str) -> signex_types::pcb::Zone {
    serde_json::from_value(serde_json::json!({
        "uuid": id(4000 + n), "net": 1, "layer": layer, "fill_type": fill,
        "outline": [{"x": 0.0, "y": 0.0}, {"x": 4.0, "y": 0.0},
                    {"x": 4.0, "y": 4.0}, {"x": 0.0, "y": 4.0}],
    }))
    .expect("a zone")
}
