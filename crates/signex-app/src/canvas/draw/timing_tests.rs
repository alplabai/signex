//! #3522 (mockup #m231): the timing diagram layer, read off a bare wgpu
//! frame (no adapter). The layer paints the drawing the app's task made, in
//! the palette it was drawn in, a dashed placeholder before it lands, and
//! the greyed last good drawing after an error. The layer is pushed after
//! the content and the images above it (`surface.rs`), and the content
//! scene holds nothing of a diagram
//! (`schematic_runtime::drawings_tests::a_timing_diagram_is_not_in_the_content_scene`),
//! so a diagram is always above the wires.

use std::path::Path;

use iced::advanced::graphics::Mesh;
use iced::advanced::graphics::color::pack;
use iced::{Rectangle, Size};
use iced_wgpu::Geometry;
use signex_output::timing::TimingPalette;
use signex_types::schematic::{Point, SchDrawing, SchTimingDiagram, SchematicSheet};

use super::super::grid_order_tests::MeshOnly;
use super::super::tests::test_prefs;
use super::super::*;
use crate::app::timing::{TimingRenders, shown_for_test};

const GOOD: &str = r#"{ "signal": [ { "name": "clk", "wave": "p..." } ] }"#;
/// The sheet file the canvas shows.
const SHEET: &str = "main.snxsch";

fn palette() -> TimingPalette {
    TimingPalette {
        paper: [250, 250, 245, 255],
        wave: [20, 60, 160, 255],
        ink: [20, 20, 20, 255],
        frame: [80, 80, 80, 255],
        ink3: [110, 110, 110, 255],
        ink4: [150, 150, 150, 255],
        grid: [200, 200, 200, 255],
        accent: [0, 90, 200, 255],
        error: [190, 30, 30, 255],
    }
}

fn sheet() -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".into(),
        drawings: vec![SchDrawing::TimingDiagram(SchTimingDiagram::new(
            uuid::Uuid::from_u128(0x3522),
            Point::new(10.0, 10.0),
            GOOD.to_string(),
            [40.0, 10.0],
        ))],
        ..Default::default()
    }
}

fn packed(c: [u8; 4]) -> [f32; 4] {
    pack(iced::Color::from_rgba8(
        c[0],
        c[1],
        c[2],
        f32::from(c[3]) / 255.0,
    ))
    .components()
}

/// The solid vertex colours the layer paints with `renders`, in order.
fn layer_colours(renders: &TimingRenders) -> Vec<[f32; 4]> {
    sheet_colours(renders, Path::new(SHEET))
}

/// The solid vertex colours the canvas of the sheet file `sheet` paints.
fn sheet_colours(renders: &TimingRenders, sheet_file: &Path) -> Vec<[f32; 4]> {
    let (overrides, filters) = Default::default();
    let mut prefs = test_prefs(&overrides, &filters);
    prefs.timing = Some(renders.of_sheet(sheet_file));
    let slot = CanvasSlot::new();
    *slot.camera_mut() = Camera {
        offset: iced::Point::new(0.0, 0.0),
        scale: 8.0,
    };
    let canvas = SchematicCanvas::new(&slot, prefs);
    let bounds = Rectangle::with_size(Size::new(800.0, 600.0));
    let mut frame = canvas::Frame::<MeshOnly>::new(&MeshOnly, bounds.size());
    canvas.paint_timing_diagrams(&mut frame, bounds, &sheet());
    let Geometry::Live { sections } = frame.into_geometry() else {
        panic!("a fresh frame is live geometry");
    };
    sections
        .iter()
        .flat_map(|section| section.meshes.iter())
        .filter_map(|mesh| match mesh {
            Mesh::Solid { buffers, .. } => Some(buffers.vertices.iter()),
            Mesh::Gradient { .. } => None,
        })
        .flatten()
        .map(|v| v.color.components())
        .collect()
}

fn renders_with(failed: Option<bool>) -> TimingRenders {
    let mut renders = TimingRenders::default();
    renders.set_palette(palette());
    if let Some(failed) = failed {
        renders.set(
            Path::new(SHEET),
            uuid::Uuid::from_u128(0x3522),
            shown_for_test(GOOD, palette(), failed),
        );
    }
    renders
}

/// #3522 review: a copied sheet holds the same diagram id; each sheet's
/// canvas draws what was drawn for its own file.
#[test]
fn each_sheet_draws_its_own_diagram_of_a_shared_id() {
    let mut renders = renders_with(Some(false));
    let copy = Path::new("copy.snxsch");
    renders.set(
        copy,
        uuid::Uuid::from_u128(0x3522),
        shown_for_test(GOOD, palette(), true),
    );
    let wave = packed(palette().wave);
    assert!(
        layer_colours(&renders).contains(&wave),
        "the sheet draws plain"
    );
    let greyed = sheet_colours(&renders, copy);
    assert!(!greyed.contains(&wave), "the copy draws its own, greyed");
    assert!(greyed.contains(&packed(palette().ink4)));
}

#[test]
fn a_drawn_diagram_paints_its_paper_frame_then_its_waves() {
    let colours = layer_colours(&renders_with(Some(false)));
    let paper = colours.iter().position(|c| *c == packed(palette().paper));
    let wave = colours.iter().position(|c| *c == packed(palette().wave));
    assert!(paper.is_some(), "the frame is filled with the paper");
    assert!(
        wave.is_some_and(|w| paper.is_some_and(|p| p < w)),
        "the waves are drawn over the frame: {paper:?} {wave:?}"
    );
}

#[test]
fn a_diagram_before_its_drawing_paints_a_dashed_placeholder() {
    let colours = layer_colours(&renders_with(None));
    assert!(!colours.is_empty(), "the placeholder is drawn");
    let ink4 = packed(palette().ink4);
    assert!(colours.iter().all(|c| *c == ink4), "only the quiet ink");
}

#[test]
fn a_failed_source_paints_the_last_good_drawing_greyed() {
    let colours = layer_colours(&renders_with(Some(true)));
    assert!(
        !colours.contains(&packed(palette().wave)),
        "no wave ink left"
    );
    assert!(colours.contains(&packed(palette().ink4)), "greyed");
    assert!(
        colours.contains(&packed(palette().paper)),
        "the frame stays"
    );
}
