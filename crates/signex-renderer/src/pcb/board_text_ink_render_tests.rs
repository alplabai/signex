//! #4383: a board string whose ink is filled (TrueType glyphs or an
//! inverted box) is drawn as filled areas with their holes, the areas the
//! Gerber writes, not as stroke-font text.

use super::*;
use crate::pcb::{PcbRenderer, PcbSnapshot};
use crate::schematic::ViewRenderer;
use signex_gfx::scene::DirtyFlags;
use signex_types::pcb_layer::TechnicalLayer;
use signex_types::pcb_text_face::BoardTextFace;

const TOP_OVERLAY: PcbLayer = PcbLayer::Technical(TechnicalLayer::SilkscreenTop);

fn board_with(face: BoardTextFace) -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_str(
        r#"{
          "uuid": "8d15b2f9-8f86-41d7-9ec4-0f54a4f3a651",
          "layers": [{ "id": 0, "name": "TopCopper", "layer_type": "signal" }],
          "texts": [
            { "uuid": "2f7e4c1a-0d3b-4c55-9a51-6c3f0e8b7d21", "text": "IO",
              "position": { "x": 10.0, "y": 5.0 }, "layer": "TopSilkscreen",
              "font_size": 1.0, "rotation": 0.0 }
          ]
        }"#,
    )
    .expect("valid board");
    board.texts[0].face = face;
    board
}

fn inverted() -> BoardTextFace {
    BoardTextFace {
        inverted: true,
        ..Default::default()
    }
}

fn areas(snapshot: &PcbSnapshot) -> Vec<&GraphicInput> {
    (snapshot.graphics.iter())
        .filter(|g| g.layer == TOP_OVERLAY)
        .filter(|g| matches!(g.shape, GraphicShapeInput::Area { .. }))
        .collect()
}

#[test]
fn a_plain_string_is_still_stroke_text() {
    let shown =
        PcbSnapshot::from_board_with_view(&board_with(Default::default()), &Default::default());
    assert!(shown.texts.iter().any(|t| t.content == "IO"));
    assert!(areas(&shown).is_empty());
}

#[test]
fn an_inverted_string_is_its_filled_box_with_the_glyphs_cut_out() {
    let board = board_with(inverted());
    let shown = PcbSnapshot::from_board_with_view(&board, &Default::default());
    assert!(
        shown.texts.iter().all(|t| t.content != "IO"),
        "no stroke text"
    );
    let areas = areas(&shown);
    assert!(!areas.is_empty());
    assert!(areas.iter().all(|a| a.filled));
    // "I" and "O" are cut out of the box (the O's counter, when it closes,
    // is an area of its own): the box holds the two glyph holes.
    let most_holes = (areas.iter())
        .filter_map(|a| match &a.shape {
            GraphicShapeInput::Area { holes, .. } => Some(holes.len()),
            _ => None,
        })
        .max();
    assert_eq!(most_holes, Some(2), "{areas:?}");

    let mut scene = Scene::default();
    let theme = ResolvedTheme::builtin_default();
    PcbRenderer::build_scene(&shown, &theme, DirtyFlags::OVERLAY, &mut scene);
    let drawn = scene
        .overlay_polygons
        .iter()
        .find(|p| !p.holes.is_empty())
        .expect("the box is a filled polygon with holes");
    assert_eq!(drawn.stroke_color, None, "no pen round the box");
}

/// The filled areas are the shared ink, placed where the string sits.
#[test]
fn the_areas_are_the_shared_ink() {
    let board = board_with(inverted());
    let shown = PcbSnapshot::from_board_with_view(&board, &Default::default());
    let pcb_geom::BoardTextInk::Filled(ink) = pcb_geom::board_text_ink(&board.texts[0]).unwrap()
    else {
        panic!("filled ink");
    };
    let drawn = areas(&shown);
    assert_eq!(drawn.len(), ink.len());
    let GraphicShapeInput::Area { outline, .. } = &drawn[0].shape else {
        unreachable!();
    };
    let ring: Vec<[f32; 2]> = ink[0].outer.iter().map(|&p| xy(p)).collect();
    assert_eq!(outline, &ring);
}
