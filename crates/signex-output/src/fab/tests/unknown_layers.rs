//! #4216: an item on a layer name this build does not know was left out of
//! the fabrication files with no word. A copper item now refuses a set that
//! writes copper, naming the item and the name; a drawing is named in a
//! note as left out; an item on a known layer with no image (a mechanical
//! layer) stays quiet.

use signex_i18n_ids::ids;
use signex_types::pcb::{BoardGraphic, PcbBoard};
use uuid::Uuid;

use super::fixture::{fixture_board, p};
use super::{FabError, FabExtras, FabNote, FabOptions, zone};
use crate::fab::{OdbForm, UnknownLayerItem, UnknownLayerKind, generate, refused_message};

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
    }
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
        UnknownLayerItem {
            kind: UnknownLayerKind::Track,
            id: board.segments[0].uuid.to_string(),
            layer: "Inner01Copper".into(),
        },
        UnknownLayerItem {
            kind: UnknownLayerKind::Zone,
            id: zone_id.to_string(),
            layer: "Top Copper".into(),
        },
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

#[test]
fn copper_on_an_unknown_layer_name_refuses_every_copper_output() {
    let (board, listed) = copper_on_unknown_names();
    let refusal = Err(FabError::UnknownLayers(listed));
    for options in [
        FabOptions::all("fab"),
        only(|o| o.gerber = true),
        only(|o| o.ipc2581 = true),
        only(|o| o.odb = Some(OdbForm::Archive)),
    ] {
        let made = generate(&board, &FabExtras::of_board(&board), &options);
        assert_eq!(made, refusal, "{options:?}");
    }
    let message = refused_message(&refusal.expect_err("refused"));
    assert_eq!(message.id(), ids::FAB_OUTPUTS_UNKNOWN_LAYERS);
}

/// Drill and placement files read no such layer: they are still written.
#[test]
fn a_set_that_writes_no_copper_is_still_written() {
    let (board, _) = copper_on_unknown_names();
    for options in [only(|o| o.drill = true), only(|o| o.centroid = true)] {
        let set = generate(&board, &FabExtras::of_board(&board), &options)
            .expect("a set without copper is written");
        assert!(!set.files.is_empty(), "{options:?}");
    }
}

#[test]
fn a_drawing_on_an_unknown_layer_name_is_named_as_left_out() {
    let mut board = fixture_board();
    board.graphics.push(drawing(90, "Top Silk"));
    let set = generate(
        &board,
        &FabExtras::of_board(&board),
        &FabOptions::all("fab"),
    )
    .expect("written");
    let note = FabNote::UnknownLayer {
        item: UnknownLayerItem {
            kind: UnknownLayerKind::Drawing,
            id: Uuid::from_u128(90).to_string(),
            layer: "Top Silk".into(),
        },
    };
    assert!(set.notes.contains(&note), "{:?}", set.notes);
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
    let set = generate(&board, &FabExtras::of_board(&board), &options).expect("written");
    let before = generate(&plain, &FabExtras::of_board(&plain), &options).expect("written");
    assert_eq!(set.notes, before.notes);
}
