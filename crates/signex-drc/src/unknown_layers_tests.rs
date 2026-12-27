//! #4341: an item on a layer name this build does not know was left out of
//! the copper checks with no word, so the run read as clean. Each item whose
//! copper falls out of the check is now listed as not checked, by kind, id
//! and layer name, and the run is not clean; a through via or plated
//! through pad with an extra unknown name is still checked, so it is not
//! listed, and a known layer with no copper stays quiet.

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
