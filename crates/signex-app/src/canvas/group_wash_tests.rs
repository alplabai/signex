//! #4189 on the schematic editor canvas: a `Group` mark's wash lies under
//! the content and its dashed line over it, and the group marks of one ink
//! whose boxes meet are one area. Drawn on the software renderer and read
//! back; the fixtures and probes are the document viewer's
//! (`document_viewer::group_wash_tests`), so both pictures share one
//! geometry.

use signex_types::schematic::SchematicSheet;
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::canvas::surface::draw_layers;
use crate::canvas::tests::test_prefs;
use crate::canvas_marks::{MarkInk, MarkInput, MarkKind};
use crate::document_viewer::group_wash_tests::{
    A_BOX, B_BOX, IN_SMALL_BODY, PROBE, SMALL_BODY_TOP_BAND, VIEW, changed, gap, inked,
    nested_parts_sheet, px,
};
use crate::extension::points::{MarkAnchor, MarkTone};
use crate::layout_probe::software_picture;

/// The small part's body, mm: the group box the body checks mark.
const SMALL_BODY: [f64; 4] = [45.0, 47.0, 55.0, 53.0];

/// A group mark of `tone` on the box `b` (mm).
fn group(b: [f64; 4], tone: MarkTone) -> MarkInput {
    MarkInput {
        anchor: MarkAnchor::Ghost {
            min_x_mm: b[0],
            min_y_mm: b[1],
            max_x_mm: b[2],
            max_y_mm: b[3],
        },
        kind: MarkKind::Group,
        tone,
    }
}

/// A slot holding `sheet` at 4 px per mm with the origin at (0, `top`) px.
fn slot_of(sheet: &SchematicSheet, top: f32) -> CanvasSlot {
    let mut slot = CanvasSlot::new();
    let cache = crate::schematic_runtime::SchematicRenderCache::from_sheet(sheet);
    slot.set_render_cache(Some(cache));
    *slot.camera_mut() = Camera {
        offset: iced::Point::new(0.0, top),
        scale: 4.0,
    };
    slot
}

/// The mark layer of `marks` in the Graphite Light inks; none for none.
fn layer_of(marks: Vec<MarkInput>) -> Option<MarkLayer> {
    (!marks.is_empty()).then(|| MarkLayer {
        inputs: marks,
        ink: MarkInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight)),
        pending: None,
    })
}

/// The software renderer's picture of what `canvas` draws.
fn surface_picture(canvas: &SchematicCanvas<'_>) -> Vec<u8> {
    let bounds = Rectangle::with_size(VIEW);
    software_picture(VIEW, |renderer| {
        let layers = canvas.draw_surface(
            &CanvasState::default(),
            renderer,
            bounds,
            mouse::Cursor::Unavailable,
            false,
        );
        draw_layers(renderer, bounds, layers);
    })
}

/// The canvas's picture of `sheet` with `marks`, the grid off, at 4 px per
/// mm with the origin at (0, `top`) px.
fn drawn(sheet: &SchematicSheet, marks: Vec<MarkInput>, top: f32) -> Vec<u8> {
    let slot = slot_of(sheet, top);
    let (overrides, filters) = Default::default();
    let mut prefs = test_prefs(&overrides, &filters);
    prefs.grid_visible = false;
    let layer = layer_of(marks);
    surface_picture(&SchematicCanvas::new(&slot, prefs).with_marks(layer))
}

/// The nested parts with (50, 50) mm at (200, 150) px, the small body under
/// a group mark when `marked`.
fn nested(marked: bool) -> Vec<u8> {
    let marks = if marked {
        vec![group(SMALL_BODY, MarkTone::Warning)]
    } else {
        Vec::new()
    };
    drawn(&nested_parts_sheet(), marks, -50.0)
}

#[test]
fn a_group_mark_leaves_a_body_fill_in_its_own_colour() {
    let (marked, plain) = (nested(true), nested(false));
    let washed = changed(&marked, &plain, IN_SMALL_BODY, 3);
    assert_eq!(washed, 0, "body pixels washed over by the group");
}

#[test]
fn a_group_marks_dashed_line_is_drawn_over_the_drawing() {
    let (marked, plain) = (nested(true), nested(false));
    let inked = changed(&marked, &plain, SMALL_BODY_TOP_BAND, 90);
    assert!(inked >= 6, "{inked} line pixels over the big body");
}

/// [`A_BOX`] in `tones.0` and [`B_BOX`] in `tones.1` on an empty sheet.
fn overlapping(tones: (MarkTone, MarkTone)) -> Vec<u8> {
    let marks = vec![group(A_BOX, tones.0), group(B_BOX, tones.1)];
    drawn(&SchematicSheet::default(), marks, 0.0)
}

#[test]
fn group_marks_of_one_ink_that_meet_are_one_wash_in_one_outline() {
    let picture = overlapping((MarkTone::Warning, MarkTone::Warning));
    let empty = drawn(&SchematicSheet::default(), Vec::new(), 0.0);
    let paper = px(&empty, PROBE.a_alone);
    let (alone, overlap) = (px(&picture, PROBE.a_alone), px(&picture, PROBE.overlap));
    assert!(gap(alone, paper) > 10, "A is washed: {alone:?}");
    assert!(
        gap(overlap, alone) <= 3,
        "the overlap {overlap:?} is washed twice, A alone {alone:?}"
    );
    assert_eq!(inked(&picture, PROBE.a_edge_in_b), 0, "A's edge inside B");
    assert_eq!(inked(&picture, PROBE.b_edge_in_a), 0, "B's edge inside A");
    assert!(inked(&picture, PROBE.a_outer) > 0, "A's outer edge");
    assert!(inked(&picture, PROBE.b_outer) > 0, "B's outer edge");
}

#[test]
fn group_marks_of_two_inks_keep_their_own_wash_and_outline() {
    let picture = overlapping((MarkTone::Warning, MarkTone::Info));
    let (alone, overlap) = (px(&picture, PROBE.a_alone), px(&picture, PROBE.overlap));
    assert!(gap(overlap, alone) > 5, "both washes lie on the overlap");
    assert!(inked(&picture, PROBE.a_edge_in_b) > 0, "A's warning edge");
    assert!(inked(&picture, PROBE.b_edge_in_a) > 0, "B's info edge");
}

/// The GPU-mounted canvas's backdrop and overlay (`gpu_mount`) on an empty
/// sheet, the grid off, with [`A_BOX`] under a group mark when `marked`:
/// the number of layers the backdrop draws, its picture, and the overlay's.
fn gpu_mount_drawn(marked: bool) -> (usize, Vec<u8>, Vec<u8>) {
    use iced::advanced::graphics::geometry::Renderer as _;
    use iced::advanced::renderer::Renderer as _;
    use iced::widget::canvas::Program as _;

    use crate::canvas::gpu_mount::SchematicBackdrop;
    let marks = || marked.then(|| vec![group(A_BOX, MarkTone::Warning)]);
    let slot = slot_of(&SchematicSheet::default(), 0.0);
    let (overrides, filters) = Default::default();
    let mut prefs = test_prefs(&overrides, &filters);
    prefs.grid_visible = false;
    let washes = marks().and_then(layer_of);
    let backdrop = SchematicBackdrop::new(&slot, prefs).with_marks(washes);
    let bounds = Rectangle::with_size(VIEW);
    let mut layer_count = 0;
    let under = software_picture(VIEW, |renderer| {
        let cursor = mouse::Cursor::Unavailable;
        let layers = backdrop.draw(&(), renderer, &iced::Theme::Dark, bounds, cursor);
        layer_count = layers.len();
        renderer.with_layer(bounds, |renderer| {
            for layer in layers {
                renderer.draw_geometry(layer);
            }
        });
    });
    let overlay = SchematicCanvas::new(&slot, prefs)
        .gpu_overlay()
        .with_marks(marks().and_then(layer_of));
    (layer_count, under, surface_picture(&overlay))
}

/// #4189 on the GPU-mounted canvas: the backdrop under the shader washes a
/// group mark, in one layer of its own.
#[test]
fn the_gpu_backdrop_washes_a_group_mark_under_the_content() {
    let (bare_layers, bare, _) = gpu_mount_drawn(false);
    let (layers, washed, _) = gpu_mount_drawn(true);
    assert_eq!(layers, bare_layers + 1, "one wash layer");
    let (alone, paper) = (px(&washed, PROBE.a_alone), px(&bare, PROBE.a_alone));
    assert!(gap(alone, paper) > 10, "A is washed: {alone:?}");
}

/// The overlay over the GPU content strokes the group mark's line but adds
/// no second wash: inside the box it leaves the picture as it was.
#[test]
fn the_gpu_overlay_strokes_a_group_mark_without_a_second_wash() {
    let (_, _, bare) = gpu_mount_drawn(false);
    let (_, _, overlay) = gpu_mount_drawn(true);
    let (inside, empty) = (px(&overlay, PROBE.a_alone), px(&bare, PROBE.a_alone));
    assert!(gap(inside, empty) <= 1, "washed again: {inside:?}");
    assert!(inked(&overlay, PROBE.a_outer) > 0, "A's dashed line");
}
