//! #4216: an item on a layer name this build does not know was left out of
//! the fabrication files with no word. An item whose copper the name could
//! carry now refuses a set that writes copper, naming the item and the name;
//! one whose copper is written anyway (a through via, a plated through pad,
//! a surface pad with a known copper name) and a drawing are named in a
//! note; an item on a known layer with no image (a mechanical layer) stays
//! quiet.

use signex_i18n_ids::ids;
use signex_types::output_job::GerberSettings;
use signex_types::pcb::{BoardGraphic, PcbBoard, ViaType};
use signex_types::pcb_panel::BoardPanel;
use signex_types::project::FabOutputKinds;
use uuid::Uuid;

use super::fixture::{fixture_board, p};
use super::{FabError, FabExtras, FabNote, FabOptions, FabSet, zone};
use crate::fab::{
    BuildProblem, BuildRequest, OdbForm, UnknownLayerItem, UnknownLayerKind, build_files, generate,
    refused_message,
};

fn drawing(id: u128, layer: &str) -> BoardGraphic {
    BoardGraphic {
        uuid: Uuid::from_u128(id),
        graphic_type: "line".into(),
        layer: layer.into(),
        width: 0.2,
        start: Some(p(1.0, 1.0)),
        end: Some(p(4.0, 3.0)),
        center: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        locked: false,
        end_cap: Default::default(),
        filled: false,
    }
}

fn item(kind: UnknownLayerKind, id: Uuid, layer: &str, refuses: bool) -> UnknownLayerItem {
    UnknownLayerItem {
        kind,
        id: id.to_string(),
        layer: layer.into(),
        refuses,
    }
}

fn note(item: UnknownLayerItem) -> FabNote {
    FabNote::UnknownLayer { item }
}

fn generated(board: &PcbBoard, options: &FabOptions) -> Result<FabSet, FabError> {
    generate(board, &FabExtras::of_board(board), options)
}

/// The fixture board with its track on `Inner01Copper` (not a name: the
/// name is `Inner1Copper`) and a solid zone on `Top Copper`.
fn copper_on_unknown_names() -> (PcbBoard, Vec<UnknownLayerItem>) {
    let mut board = fixture_board();
    board.segments[0].layer = "Inner01Copper".into();
    let mut odd = zone("Top Copper");
    odd.fill_type = "solid".into();
    let zone_id = odd.uuid;
    board.zones.push(odd);
    let listed = vec![
        item(
            UnknownLayerKind::Track,
            board.segments[0].uuid,
            "Inner01Copper",
            true,
        ),
        item(UnknownLayerKind::Zone, zone_id, "Top Copper", true),
    ];
    (board, listed)
}

fn only(pick: fn(&mut FabOptions)) -> FabOptions {
    let mut options = FabOptions {
        gerber: false,
        drill: false,
        centroid: false,
        test_netlist: false,
        ipc2581: false,
        odb: None,
        ..FabOptions::all("fab")
    };
    pick(&mut options);
    options
}

/// Only the Gerber images, of the layers `ids` names.
fn gerber_of(ids: &[&str]) -> FabOptions {
    let mut options = only(|o| o.gerber = true);
    options.gerber_settings = GerberSettings {
        layers: Some(ids.iter().map(|id| id.to_string()).collect()),
        ..GerberSettings::default()
    };
    options
}

#[test]
fn copper_on_an_unknown_layer_name_refuses_every_copper_output() {
    let (board, listed) = copper_on_unknown_names();
    let error = FabError::UnknownLayers(listed);
    let refusal = Err(error.clone());
    for options in [
        FabOptions::all("fab"),
        only(|o| o.gerber = true),
        only(|o| o.ipc2581 = true),
        only(|o| o.odb = Some(OdbForm::Archive)),
    ] {
        assert_eq!(generated(&board, &options), refusal, "{options:?}");
    }
    let message = refused_message(&error);
    assert_eq!(message.id(), ids::FAB_OUTPUTS_UNKNOWN_LAYERS);
}

/// A set that asks for none of the copper outputs is written: drill and
/// placement files read no such layer.
#[test]
fn a_set_that_asks_for_no_copper_output_is_written() {
    let (board, _) = copper_on_unknown_names();
    for options in [only(|o| o.drill = true), only(|o| o.centroid = true)] {
        let set = generated(&board, &options).expect("a set without copper is written");
        assert!(!set.files.is_empty(), "{options:?}");
    }
}

/// Images without copper (the top legend only) are written, and the copper
/// items are still named, in notes.
#[test]
fn images_without_copper_are_written_and_name_the_copper_items() {
    let (board, listed) = copper_on_unknown_names();
    let set = generated(&board, &gerber_of(&["legend-top"])).expect("written");
    for item in listed {
        assert!(set.notes.contains(&note(item)), "{:?}", set.notes);
    }
}

/// An inner layer the stack takes from the board's items, not from its
/// layer list, is copper the Gerber list can name.
#[test]
fn an_inner_layer_taken_from_the_items_is_copper_the_list_can_name() {
    let mut board = fixture_board();
    let mut inner = board.segments[0].clone();
    inner.uuid = Uuid::from_u128(31);
    inner.layer = "Inner3Copper".into();
    board.segments.push(inner);
    board.segments[0].layer = "Inner01Copper".into();
    let refusal = Err(FabError::UnknownLayers(vec![item(
        UnknownLayerKind::Track,
        board.segments[0].uuid,
        "Inner01Copper",
        true,
    )]));
    assert_eq!(generated(&board, &gerber_of(&["copper-inner3"])), refusal);
}

/// A through via and a plated through pad write every copper layer
/// whatever their list holds: an unknown extra name gets a note, and the
/// set is written.
#[test]
fn a_through_via_and_a_plated_pad_with_an_unknown_extra_name_are_noted() {
    let mut board = fixture_board();
    board.vias[0].layers.insert(1, "User Seven".into());
    board.footprints[1].pads[0].layers.push("User Seven".into());
    let via = board.vias[0].uuid;
    let pad = board.footprints[1].pads[0].uuid;
    let set = generated(&board, &FabOptions::all("fab")).expect("written");
    for item in [
        item(UnknownLayerKind::Via, via, "User Seven", false),
        item(UnknownLayerKind::Pad, pad, "User Seven", false),
    ] {
        assert!(set.notes.contains(&note(item)), "{:?}", set.notes);
    }
}

/// A blind via spans its known names only: an unknown name may cut its
/// copper short, so it refuses.
#[test]
fn a_blind_via_on_an_unknown_name_refuses() {
    let mut board = fixture_board();
    board.vias[0].via_type = ViaType::Blind;
    board.vias[0].layers = vec!["TopCopper".into(), "Inner01Copper".into()];
    let via = board.vias[0].uuid;
    let refusal = Err(FabError::UnknownLayers(vec![item(
        UnknownLayerKind::Via,
        via,
        "Inner01Copper",
        true,
    )]));
    assert_eq!(generated(&board, &FabOptions::all("fab")), refusal);
}

/// A surface pad with no known copper name falls back to its footprint's
/// side, which the name may not be: it refuses.
#[test]
fn a_surface_pad_with_no_known_copper_name_refuses() {
    let mut board = fixture_board();
    let pad = &mut board.footprints[0].pads[0];
    pad.uuid = Uuid::from_u128(4216);
    pad.layers = vec!["Top Copper".into()];
    let refusal = Err(FabError::UnknownLayers(vec![item(
        UnknownLayerKind::Pad,
        Uuid::from_u128(4216),
        "Top Copper",
        true,
    )]));
    assert_eq!(generated(&board, &FabOptions::all("fab")), refusal);
}

#[test]
fn a_drawing_on_an_unknown_layer_name_is_named_as_left_out() {
    let mut board = fixture_board();
    board.graphics.push(drawing(90, "Top Silk"));
    let set = generated(&board, &FabOptions::all("fab")).expect("written");
    let left_out = item(
        UnknownLayerKind::Drawing,
        Uuid::from_u128(90),
        "Top Silk",
        false,
    );
    assert!(set.notes.contains(&note(left_out)), "{:?}", set.notes);
}

/// A drawing on a mechanical layer, which has no fabrication image, is no
/// item left out by an unknown name: the notes are those of the board
/// without it.
#[test]
fn a_drawing_on_a_mechanical_layer_stays_quiet() {
    let plain = fixture_board();
    let mut board = plain.clone();
    board.graphics.push(drawing(91, "Mechanical3"));
    let options = FabOptions::all("fab");
    let set = generated(&board, &options).expect("written");
    let before = generated(&plain, &options).expect("written");
    assert_eq!(set.notes, before.notes);
}

/// A whole-panel set names the zone once, by the board's own id, not once
/// per copy (as a failed pour or an unbuildable pad is).
#[test]
fn a_panel_refusal_names_the_zone_of_the_board_once() {
    let (mut board, listed) = copper_on_unknown_names();
    board.options.panel = Some(BoardPanel::default());
    let kinds = FabOutputKinds::default();
    let gerber = GerberSettings::default();
    let request = BuildRequest {
        kinds: &kinds,
        name: "fab",
        whole_panel: true,
        designator_standard: None,
        gerber: &gerber,
        edge_gaps: &pcb_geom::EdgeGaps::none(),
        drc: &signex_types::output_job::DrcStatus::NotChecked,
    };
    let refused = build_files(board, &request).err();
    let want = FabError::UnknownLayers(listed);
    assert_eq!(refused, Some(BuildProblem::Refused(want)));
}

#[test]
fn rev4369_drill_only_names_unknown_copper_layers() {
    let (board, listed) = copper_on_unknown_names();
    let set = generated(&board, &only(|o| o.drill = true)).expect("written");
    for item in listed {
        assert!(set.notes.contains(&note(item)), "{:?}", set.notes);
    }
}

#[test]
fn rev4369_footprint_on_an_unknown_layer_is_named() {
    let mut board = fixture_board();
    board.footprints[0].layer = "Bottom Copper".into();
    match generated(&board, &only(|o| o.centroid = true)) {
        Err(FabError::UnknownLayers(_)) => {}
        Err(other) => panic!("another refusal: {other:?}"),
        Ok(set) => assert!(!set.notes.is_empty(), "written on the top with no word"),
    }
}

/// #4385: a footprint on an unknown layer name is placed on the top, which
/// may mirror its copper wrong: a set that writes copper refuses it by name,
/// and a placement set names it in a note.
#[test]
fn a_footprint_on_an_unknown_layer_refuses_copper_and_is_noted_elsewhere() {
    let mut board = fixture_board();
    board.footprints[0].layer = "Bottom Copper".into();
    let listed = item(
        UnknownLayerKind::Footprint,
        board.footprints[0].uuid,
        "Bottom Copper",
        true,
    );
    let refusal = Err(FabError::UnknownLayers(vec![listed.clone()]));
    assert_eq!(generated(&board, &FabOptions::all("fab")), refusal);
    let set = generated(&board, &only(|o| o.centroid = true)).expect("written");
    assert!(set.notes.contains(&note(listed)), "{:?}", set.notes);
}
