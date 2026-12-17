//! The rotated-text layer of a GPU-mounted sheet is retained across pans like
//! the CPU content layer (#2128): a whole-pixel pan moves it by a translation
//! instead of laying out and tessellating every rotated text again.

use iced::Vector;
use iced::widget::Widget as _;

use super::gpu_mount_tests::{HEIGHT, WIDTH, fixture, gpu, render, slot_with};
use super::gpu_text_layer::SchematicStaticTextLayer;
use super::tests::test_prefs;
use super::*;

fn bounds() -> Rectangle {
    Rectangle::with_size(iced::Size::new(WIDTH as f32, HEIGHT as f32))
}

fn pan(slot: &CanvasSlot, dx: f32, dy: f32) {
    let mut camera = slot.camera_mut();
    camera.offset.x += dx;
    camera.offset.y += dy;
}

#[test]
fn a_whole_pixel_pan_moves_the_gpu_text_layer_instead_of_rebuilding_it() {
    let slot = slot_with(&fixture());
    let renderer = crate::layout_probe::headless_renderer();
    let (overrides, filters) = (Default::default(), Default::default());
    let prefs = test_prefs(&overrides, &filters);
    let layer = || {
        SchematicCanvas::new(&slot, prefs)
            .gpu_overlay()
            .static_text_layer(&renderer, bounds())
    };
    let rebuilds = || slot.gpu_text_surface.borrow().rebuilds();

    assert_eq!(layer().shift, Vector::ZERO);
    assert_eq!(rebuilds(), 1, "the first frame builds");
    for step in 1..=10 {
        pan(&slot, 3.0, 2.0);
        let shift = layer().shift;
        assert_eq!(rebuilds(), 1, "pan step {step} rebuilt the text layer");
        assert!((shift.x - 3.0 * step as f32).abs() < 1e-3, "{shift:?}");
        assert!((shift.y - 2.0 * step as f32).abs() < 1e-3, "{shift:?}");
    }
}

/// The GPU text layer holds outline texts only, so a fractional pan moves it
/// too (#2128); past the clip margin it rebuilds.
#[test]
fn a_fractional_pan_moves_the_gpu_text_layer_and_a_far_pan_rebuilds_it() {
    let slot = slot_with(&fixture());
    let renderer = crate::layout_probe::headless_renderer();
    let (overrides, filters) = (Default::default(), Default::default());
    let prefs = test_prefs(&overrides, &filters);
    let layer = || {
        SchematicCanvas::new(&slot, prefs)
            .gpu_overlay()
            .static_text_layer(&renderer, bounds())
    };
    let rebuilds = || slot.gpu_text_surface.borrow().rebuilds();
    layer();
    assert_eq!(rebuilds(), 1, "the first frame builds");
    for step in 1..=10 {
        pan(&slot, 0.37, 0.21);
        let shift = layer().shift;
        assert_eq!(rebuilds(), 1, "pan step {step} rebuilt the text layer");
        assert!((shift.x - 0.37 * step as f32).abs() < 1e-3, "{shift:?}");
        assert!((shift.y - 0.21 * step as f32).abs() < 1e-3, "{shift:?}");
    }
    pan(&slot, WIDTH as f32 + 40.5, 0.0);
    assert_eq!(layer().shift, Vector::ZERO);
    assert_eq!(rebuilds(), 2, "a pan past the margin did not rebuild");
}

/// Zoom by `factor` about the middle of the viewport, as the wheel does.
fn zoom(slot: &CanvasSlot, factor: f32) {
    let centre = bounds().center();
    let mut camera = slot.camera_mut();
    camera.scale *= factor;
    camera.offset.x = centre.x - (centre.x - camera.offset.x) * factor;
    camera.offset.y = centre.y - (centre.y - camera.offset.y) * factor;
}

/// The GPU text layer is reused across a zoom inside one tolerance bucket
/// like the CPU one (#2128), drawn scaled; a zoom past the bucket rebuilds.
/// The fixture's 8 px/mm is the top of its bucket, so the in-bucket zoom is out.
#[test]
fn a_zoom_inside_one_bucket_scales_the_gpu_text_layer_and_one_past_it_rebuilds() {
    let slot = slot_with(&fixture());
    let renderer = crate::layout_probe::headless_renderer();
    let (overrides, filters) = (Default::default(), Default::default());
    let prefs = test_prefs(&overrides, &filters);
    let layer = || {
        SchematicCanvas::new(&slot, prefs)
            .gpu_overlay()
            .static_text_layer(&renderer, bounds())
    };
    let rebuilds = || slot.gpu_text_surface.borrow().rebuilds();
    layer();
    assert_eq!(rebuilds(), 1, "the first frame builds");
    let built = slot.camera().clone();
    zoom(&slot, 0.9);
    let zoomed = layer();
    assert_eq!(rebuilds(), 1, "a zoom inside the bucket rebuilt");
    assert!((zoomed.scale - 0.9).abs() < 1e-5, "{}", zoomed.scale);
    assert!(zoomed.is_moved());
    // A world point of the layer lands where the live camera puts it.
    let live = slot.camera().clone();
    for world in [5.0_f32, 27.0] {
        let placed_x = (built.offset.x + world * built.scale) * zoomed.scale + zoomed.shift.x;
        let placed_y = (built.offset.y + world * built.scale) * zoomed.scale + zoomed.shift.y;
        let wanted_x = live.offset.x + world * live.scale;
        let wanted_y = live.offset.y + world * live.scale;
        assert!(
            (placed_x - wanted_x).abs() < 1e-2,
            "{placed_x} vs {wanted_x}"
        );
        assert!(
            (placed_y - wanted_y).abs() < 1e-2,
            "{placed_y} vs {wanted_y}"
        );
    }
    zoom(&slot, 1.25);
    let past = layer();
    assert_eq!(rebuilds(), 2, "9 px/mm is the next bucket");
    assert_eq!(past.scale, 1.0);
    assert_eq!(past.shift, Vector::ZERO);
}

fn text_layer(slot: &CanvasSlot) -> iced::Element<'_, crate::app::Message> {
    let overrides = Box::leak(Box::new(std::collections::HashMap::new()));
    let filters = Box::leak(Box::new(std::collections::HashSet::new()));
    SchematicStaticTextLayer::new(slot, test_prefs(overrides, filters)).boxed()
}

/// After whole-pixel pans the shifted, retained text layer reads like one laid
/// out fresh at that camera: the translation lands where the camera went.
#[test]
fn a_panned_gpu_text_layer_matches_a_fresh_one() {
    let mut gpu = gpu();
    let panned = slot_with(&fixture());
    let _ = render(&mut gpu, text_layer(&panned));
    for _ in 0..5 {
        pan(&panned, 3.0, 2.0);
        let _ = render(&mut gpu, text_layer(&panned));
    }
    let panned_frame = render(&mut gpu, text_layer(&panned));
    assert_eq!(
        panned.gpu_text_surface.borrow().rebuilds(),
        1,
        "the pan rebuilt"
    );

    let fresh = slot_with(&fixture());
    let (x, y) = (panned.camera().offset.x, panned.camera().offset.y);
    fresh.camera_mut().offset = iced::Point::new(x, y);
    let fresh_frame = render(&mut gpu, text_layer(&fresh));

    let drawn = fresh_frame.data.chunks(4).filter(|px| px[3] != 0).count();
    assert!(drawn > 20, "the fixture's rotated text is not in the frame");
    let diff = panned_frame
        .data
        .iter()
        .zip(&fresh_frame.data)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    assert_eq!(
        diff, 0,
        "the panned layer differs from a fresh one at the same camera"
    );
}

/// A pan after the text colours changed must not slide the old geometry: the
/// scene behind it is another generation, so the layer rebuilds.
#[test]
fn a_pan_after_a_theme_change_rebuilds_the_gpu_text_layer() {
    let slot = slot_with(&fixture());
    let renderer = crate::layout_probe::headless_renderer();
    let (overrides, filters) = (Default::default(), Default::default());
    let prefs = test_prefs(&overrides, &filters);
    SchematicCanvas::new(&slot, prefs)
        .gpu_overlay()
        .static_text_layer(&renderer, bounds());
    let mut themed = prefs;
    themed.canvas_colors =
        signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    pan(&slot, 3.0, 2.0);
    let layer = SchematicCanvas::new(&slot, themed)
        .gpu_overlay()
        .static_text_layer(&renderer, bounds());
    assert_eq!(
        slot.gpu_text_surface.borrow().rebuilds(),
        2,
        "the old colours slid along"
    );
    assert_eq!(layer.shift, Vector::ZERO);
}

#[test]
fn clear_content_cache_drops_the_gpu_text_layer() {
    let mut slot = slot_with(&fixture());
    let renderer = crate::layout_probe::headless_renderer();
    let (overrides, filters) = (Default::default(), Default::default());
    let prefs = test_prefs(&overrides, &filters);
    SchematicCanvas::new(&slot, prefs)
        .gpu_overlay()
        .static_text_layer(&renderer, bounds());
    slot.clear_content_cache();
    SchematicCanvas::new(&slot, prefs)
        .gpu_overlay()
        .static_text_layer(&renderer, bounds());
    assert_eq!(slot.gpu_text_surface.borrow().rebuilds(), 2);
}

/// The CPU content layer and the GPU text layer draw different things from the
/// same slot; one must never be reused as the other.
#[test]
fn the_cpu_content_layer_and_the_gpu_text_layer_are_retained_apart() {
    let slot = slot_with(&fixture());
    let renderer = crate::layout_probe::headless_renderer();
    let (overrides, filters) = (Default::default(), Default::default());
    let prefs = test_prefs(&overrides, &filters);
    SchematicCanvas::new(&slot, prefs).draw_surface(
        &CanvasState::default(),
        &renderer,
        bounds(),
        mouse::Cursor::Unavailable,
        true,
    );
    SchematicCanvas::new(&slot, prefs)
        .gpu_overlay()
        .static_text_layer(&renderer, bounds());
    assert_eq!(slot.content_surface.borrow().rebuilds(), 1);
    assert_eq!(slot.gpu_text_surface.borrow().rebuilds(), 1);
}

/// #3592: the GPU text layer checks a rebuilt scene at the build camera too.
/// The document is swapped without `clear_content_cache`: unchanged, the
/// layer is reused; with the rotated label's text changed, it is rebuilt.
#[test]
fn a_rebuilt_scene_in_place_rebuilds_the_gpu_text_layer_only_when_its_texts_change() {
    let mut sheet = fixture();
    let mut slot = slot_with(&sheet);
    let renderer = crate::layout_probe::headless_renderer();
    let (overrides, filters) = (Default::default(), Default::default());
    let prefs = test_prefs(&overrides, &filters);
    let draw = |slot: &CanvasSlot| {
        SchematicCanvas::new(slot, prefs)
            .gpu_overlay()
            .static_text_layer(&renderer, bounds())
    };
    let swap =
        |slot: &mut CanvasSlot, sheet: &signex_types::schematic::SchematicSheet, revision: u64| {
            slot.set_render_cache(Some(
                crate::schematic_runtime::SchematicRenderCache::from_sheet_at(sheet, revision),
            ));
        };
    draw(&slot);
    assert_eq!(slot.gpu_text_surface.borrow().rebuilds(), 1);

    swap(&mut slot, &sheet, 2);
    let layer = draw(&slot);
    assert_eq!(
        slot.gpu_text_surface.borrow().rebuilds(),
        1,
        "an unchanged scene rebuilt the layer"
    );
    assert!(!layer.is_moved(), "drawn where it was built");

    assert_eq!(
        sheet.labels[1].rotation, 90.0,
        "the fixture's rotated label"
    );
    sheet.labels[1].text = "NETCHANGED".into();
    swap(&mut slot, &sheet, 3);
    draw(&slot);
    assert_eq!(
        slot.gpu_text_surface.borrow().rebuilds(),
        2,
        "the stale text was kept"
    );
}
