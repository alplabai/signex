//! Rotated text on the CPU canvas is laid out once and reused (#2128): an idle
//! frame lays out no rotated text and draws it in a constant number of runs,
//! however many rotated labels the sheet has. The rotated and oversize texts
//! have a retained layer of their own above the content, which a whole-pixel
//! pan moves instead of rebuilding.
//!
//! The counters need no GPU: they count what the retained layers hand to the
//! frame when they build (`RetainedContent::outline_texts`, `text_runs`). The
//! pixel test renders through iced's wgpu renderer (the harness of
//! `gpu_mount_tests`).

use iced::widget::Widget as _;
use signex_types::schematic::{
    Label, LabelType, Point, SchematicSheet, SelectedItem, SelectedKind,
};

use super::gpu_mount_tests::{Gpu, gpu, slot_with};
use super::pan_reuse_pixel_tests::{DOCKED, differing, max_channel_diff, render_in};
use super::surface::SurfaceLayers;
use super::tests::test_prefs;
use super::*;

fn bounds() -> Rectangle {
    Rectangle::with_size(iced::Size::new(800.0, 600.0))
}

/// `n` horizontal and `n` vertical net labels in a grid on screen. Each
/// vertical label crosses the end of a horizontal one, so the two kinds
/// overlap.
fn labelled_sheet(n: usize) -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    for i in 0..n {
        let (x, y) = (5.0 + (i % 10) as f64 * 9.0, 5.0 + (i / 10) as f64 * 6.0);
        sheet.labels.push(Label::new(
            format!("H{i}"),
            Point::new(x, y),
            LabelType::Net,
        ));
        sheet.labels.push(Label {
            rotation: 90.0,
            ..Label::new(format!("V{i}"), Point::new(x + 2.0, y), LabelType::Net)
        });
    }
    sheet
}

/// One frame of `slot`, drawn as the widget draws it, in `theme`.
fn draw_in(
    slot: &CanvasSlot,
    renderer: &iced::Renderer,
    theme: signex_types::theme::ThemeId,
) -> SurfaceLayers {
    let (overrides, filters) = (Default::default(), Default::default());
    let mut prefs = test_prefs(&overrides, &filters);
    prefs.canvas_colors = signex_types::theme::canvas_colors(theme);
    SchematicCanvas::new(slot, prefs).draw_surface(
        &CanvasState::default(),
        renderer,
        bounds(),
        mouse::Cursor::Unavailable,
        true,
    )
}

fn draw_frame(slot: &CanvasSlot, renderer: &iced::Renderer) -> SurfaceLayers {
    draw_in(slot, renderer, signex_types::theme::ThemeId::GraphiteLight)
}

/// The retained layers that draw scene text on the CPU canvas.
fn text_layers(slot: &CanvasSlot) -> [std::cell::Ref<'_, draw::RetainedContent>; 2] {
    [
        slot.content_surface.borrow(),
        slot.outline_text_surface.borrow(),
    ]
}

/// Rotated texts laid out so far, over every layer.
fn outline_texts(slot: &CanvasSlot) -> u32 {
    text_layers(slot).iter().map(|l| l.outline_texts()).sum()
}

/// Runs of one text kind in the last build of every layer.
fn text_runs(slot: &CanvasSlot) -> u32 {
    text_layers(slot).iter().map(|l| l.text_runs()).sum()
}

/// How often the layers were built.
fn rebuilds(slot: &CanvasSlot) -> u32 {
    text_layers(slot).iter().map(|l| l.rebuilds()).sum()
}

fn text_layer_rebuilds(slot: &CanvasSlot) -> u32 {
    slot.outline_text_surface.borrow().rebuilds()
}

fn pan(slot: &CanvasSlot, dx: f32, dy: f32) {
    let mut camera = slot.camera_mut();
    camera.offset.x += dx;
    camera.offset.y += dy;
}

/// The measurement #2128 asks for first: the second of two identical idle
/// frames does no rotated-text work, and the runs (renderer sections) of text
/// do not grow with the number of rotated labels. This held before the text
/// layer too (one content layer, #2166); it pins that the split keeps it. The
/// layer itself is pinned by the tests below.
#[test]
fn an_idle_frame_lays_out_no_rotated_text_and_its_text_runs_do_not_grow() {
    let renderer = crate::layout_probe::headless_renderer();
    let mut runs = Vec::new();
    for n in [8_usize, 64] {
        let slot = slot_with(&labelled_sheet(n));
        draw_frame(&slot, &renderer);
        let (built, laid_out) = (rebuilds(&slot), outline_texts(&slot));
        assert_eq!(
            laid_out, n as u32,
            "{n} labels: the first frame lays out each"
        );
        draw_frame(&slot, &renderer);
        assert_eq!(rebuilds(&slot), built, "{n} labels: the idle frame rebuilt");
        assert_eq!(
            outline_texts(&slot),
            laid_out,
            "{n} labels: the idle frame laid out rotated text again"
        );
        runs.push(text_runs(&slot));
    }
    assert_eq!(
        runs[0], runs[1],
        "the text runs grow with the rotated labels"
    );
    assert_eq!(
        runs[0], 2,
        "atlas texts in one run, rotated texts in one more"
    );
}

/// The content layer draws the atlas texts and the text layer every rotated
/// one, each in a single run.
#[test]
fn the_rotated_texts_are_on_their_own_layer_in_one_run() {
    let renderer = crate::layout_probe::headless_renderer();
    let slot = slot_with(&labelled_sheet(16));
    draw_frame(&slot, &renderer);
    let content = slot.content_surface.borrow();
    let texts = slot.outline_text_surface.borrow();
    assert_eq!(
        content.outline_texts(),
        0,
        "the content laid out rotated text"
    );
    assert_eq!(content.text_runs(), 1, "the content's atlas texts");
    assert_eq!(texts.outline_texts(), 16);
    assert_eq!(texts.text_runs(), 1);
}

#[test]
fn a_whole_pixel_pan_moves_the_rotated_text_layer_with_the_content() {
    let renderer = crate::layout_probe::headless_renderer();
    let slot = slot_with(&labelled_sheet(16));
    draw_frame(&slot, &renderer);
    assert_eq!(text_layer_rebuilds(&slot), 1, "the first frame builds");
    for step in 1..=10 {
        pan(&slot, 3.0, 2.0);
        let frame = draw_frame(&slot, &renderer);
        assert_eq!(text_layer_rebuilds(&slot), 1, "pan step {step} rebuilt");
        let (at, shift) = frame.text_shift.expect("the text layer is moved");
        assert_eq!(
            frame.content_shift.map(|(content, s)| (content + 1, s)),
            Some((at, shift)),
            "the text layer sits right above the content, moved as far"
        );
        assert!((shift.x - 3.0 * step as f32).abs() < 1e-3, "{shift:?}");
        assert!((shift.y - 2.0 * step as f32).abs() < 1e-3, "{shift:?}");
    }
    assert_eq!(outline_texts(&slot), 16, "a pan laid out rotated text");
}

/// Outline text is vector meshes, so a pan of any fraction moves the layer
/// (#2128): no rebuild, no text laid out, and the shift is the pan itself.
#[test]
fn a_fractional_pan_moves_the_rotated_text_layer_without_laying_out_text() {
    let renderer = crate::layout_probe::headless_renderer();
    let slot = slot_with(&labelled_sheet(16));
    draw_frame(&slot, &renderer);
    let laid_out = outline_texts(&slot);
    for step in 1..=10 {
        pan(&slot, 0.37, 0.21);
        let frame = draw_frame(&slot, &renderer);
        assert_eq!(text_layer_rebuilds(&slot), 1, "pan step {step} rebuilt");
        let (_, shift) = frame.text_shift.expect("the text layer is moved");
        assert!((shift.x - 0.37 * step as f32).abs() < 1e-3, "{shift:?}");
        assert!((shift.y - 0.21 * step as f32).abs() < 1e-3, "{shift:?}");
    }
    assert_eq!(
        outline_texts(&slot),
        laid_out,
        "a fractional pan laid out rotated text"
    );
}

/// The whole-pixel rule is unchanged for the layer with atlas (bitmap) text:
/// the content layer rebuilds on a fractional pan, the text layer does not.
#[test]
fn a_fractional_pan_still_rebuilds_the_atlas_text_layer() {
    let renderer = crate::layout_probe::headless_renderer();
    let slot = slot_with(&labelled_sheet(16));
    draw_frame(&slot, &renderer);
    let content_builds = || slot.content_surface.borrow().rebuilds();
    assert_eq!(content_builds(), 1, "the first frame builds");
    pan(&slot, 0.5, 0.0);
    let frame = draw_frame(&slot, &renderer);
    assert_eq!(
        content_builds(),
        2,
        "the atlas layer slid off the pixel grid"
    );
    assert_eq!(frame.content_shift, None);
    assert_eq!(text_layer_rebuilds(&slot), 1);
}

/// A pan past the clip margin still rebuilds the outline layer, fractional
/// or not.
#[test]
fn a_pan_past_the_margin_rebuilds_the_rotated_text_layer() {
    let renderer = crate::layout_probe::headless_renderer();
    let slot = slot_with(&labelled_sheet(16));
    draw_frame(&slot, &renderer);
    pan(&slot, bounds().width + 40.5, 0.0);
    let frame = draw_frame(&slot, &renderer);
    assert_eq!(text_layer_rebuilds(&slot), 2);
    assert_eq!(frame.text_shift, None);
    pan(&slot, -5.25, 0.0);
    draw_frame(&slot, &renderer);
    assert_eq!(text_layer_rebuilds(&slot), 2, "the rebuilt layer is reused");
}

#[test]
fn a_zoom_rebuilds_the_rotated_text_layer_once() {
    let renderer = crate::layout_probe::headless_renderer();
    let slot = slot_with(&labelled_sheet(16));
    draw_frame(&slot, &renderer);
    slot.camera_mut().scale *= 1.05;
    let frame = draw_frame(&slot, &renderer);
    assert_eq!(text_layer_rebuilds(&slot), 2);
    assert_eq!(frame.text_shift, None);
    draw_frame(&slot, &renderer);
    assert_eq!(text_layer_rebuilds(&slot), 2, "the idle frame after it");
}

/// A pan after the text colours changed must not slide the old geometry: the
/// scene behind it is another generation, so the layer rebuilds.
#[test]
fn a_pan_after_a_theme_change_rebuilds_the_rotated_text_layer() {
    let renderer = crate::layout_probe::headless_renderer();
    let slot = slot_with(&labelled_sheet(16));
    draw_frame(&slot, &renderer);
    pan(&slot, 3.0, 2.0);
    let frame = draw_in(&slot, &renderer, signex_types::theme::ThemeId::GraphiteDark);
    assert_eq!(text_layer_rebuilds(&slot), 2, "the old colours slid along");
    assert_eq!(frame.text_shift, None);
}

/// A document change clears the content cache, and the text layer with it.
#[test]
fn clear_content_cache_drops_the_rotated_text_layer() {
    let renderer = crate::layout_probe::headless_renderer();
    let mut slot = slot_with(&labelled_sheet(16));
    draw_frame(&slot, &renderer);
    slot.clear_content_cache();
    draw_frame(&slot, &renderer);
    assert_eq!(text_layer_rebuilds(&slot), 2);
    assert_eq!(outline_texts(&slot), 32);
}

/// A move-drag draws the content live or from its drag layers, rotated texts
/// included, so the text layer is left out (or the rotated texts would be
/// drawn twice) and not rebuilt.
#[test]
fn a_move_drag_leaves_the_rotated_text_layer_out() {
    let renderer = crate::layout_probe::headless_renderer();
    let sheet = labelled_sheet(4);
    let mut slot = slot_with(&sheet);
    let (overrides, filters) = (Default::default(), Default::default());
    let prefs = test_prefs(&overrides, &filters);
    let mut state = CanvasState::default();
    let draw = |slot: &CanvasSlot, state: &CanvasState| {
        SchematicCanvas::new(slot, prefs).draw_surface(
            state,
            &renderer,
            bounds(),
            mouse::Cursor::Unavailable,
            true,
        )
    };
    let idle = draw(&slot, &state).layers.len();
    state.move_dragging = true;
    state.move_origin = Some((0.0, 0.0));
    state.move_current = Some((3.0, 0.0));

    // Nothing selected: the content draws live, shifted by the drag.
    let live = draw(&slot, &state);
    assert_eq!(live.layers.len() + 1, idle, "the text layer was drawn");
    assert_eq!(live.text_shift, None);

    // Something selected: the drag layers take over.
    slot.selected = vec![SelectedItem::new(sheet.labels[1].uuid, SelectedKind::Label)];
    assert_eq!(draw(&slot, &state).text_shift, None);
    assert_eq!(text_layer_rebuilds(&slot), 1);
}

/// The text layer is split off only where nothing is drawn after the texts;
/// overlay or ERC marker items keep the rotated texts in the scene's own
/// paint order.
#[test]
fn rotated_texts_leave_the_scene_only_when_nothing_follows_them() {
    use crate::renderer_scene_canvas::rotated_text::scene_ends_with_texts;
    let line = signex_gfx::primitive::line::LineSegment {
        p0: [0.0, 0.0],
        p1: [1.0, 0.0],
        width: 0.15,
        color: [1.0; 4],
        style: 0,
        _pad: 0,
    };
    let mut scene = signex_gfx::scene::Scene::default();
    assert!(scene_ends_with_texts(&scene));
    scene.lines.push(line);
    assert!(
        scene_ends_with_texts(&scene),
        "a wire is drawn before the texts"
    );
    scene.overlay_lines.push(line);
    assert!(!scene_ends_with_texts(&scene));
    scene.overlay_lines.clear();
    scene.erc_marker_lines.push(line);
    assert!(!scene_ends_with_texts(&scene));
}

/// The content with its rotated texts on a layer of their own renders like
/// the content drawn in one frame, with a selection over it: the same z-order
/// against the atlas text and the selection. The rotated labels are
/// hierarchical, so where they cross a horizontal net label the two colours
/// differ and a swapped order would show.
#[test]
fn the_rotated_text_layer_renders_like_one_frame() {
    let mut gpu = gpu();
    let mut sheet = labelled_sheet(12);
    for label in sheet.labels.iter_mut().filter(|l| l.rotation != 0.0) {
        label.label_type = LabelType::Hierarchical;
    }
    let mut frame = |reference: bool| {
        let mut slot = slot_with(&sheet);
        slot.selected = vec![SelectedItem::new(sheet.labels[1].uuid, SelectedKind::Label)];
        slot.trunk_content.set(reference);
        let overrides = Box::leak(Box::new(std::collections::HashMap::new()));
        let filters = Box::leak(Box::new(std::collections::HashSet::new()));
        let mut prefs = test_prefs(overrides, filters);
        prefs.grid_visible = false;
        let program = SchematicCanvas::new(&slot, prefs);
        let element = if reference {
            iced::widget::canvas(program)
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
                .boxed()
        } else {
            SchematicSurface::new(program).boxed()
        };
        let rendered = render_in(&mut gpu, DOCKED, element);
        let laid_out = slot.outline_text_surface.borrow().outline_texts();
        (rendered, laid_out)
    };
    let (reference, none) = frame(true);
    let (layered, laid_out) = frame(false);
    assert_eq!(
        none, 0,
        "the reference draws the rotated texts in its content"
    );
    assert_eq!(laid_out, 12, "the text layer drew the rotated texts");
    let off = differing(&layered, &reference);
    assert!(
        off.is_empty(),
        "{} pixels differ from one frame (max channel diff {}), first at {:?}",
        off.len(),
        max_channel_diff(&layered, &reference),
        off.first()
    );
}

/// Per-channel tolerance (of 255) between a reused, sub-pixel-shifted text
/// layer and one built fresh at the same camera. The meshes are the same;
/// only where the rasteriser's anti-aliasing samples fall differs. A starting
/// value: 2/255, to be tightened or widened by what the first run measures.
const FRACTIONAL_PAN_TOLERANCE: u8 = 2;

/// After fractional pans that reused the retained outline layer, the frame
/// reads like one built fresh at the same camera (#2128): rotated text looks
/// the same however the layer got to its place. The device pixel ratio of
/// `test_prefs` is 1, so these pans are fractions of a device pixel.
#[test]
fn a_fractionally_panned_text_layer_renders_like_a_fresh_one() {
    let mut gpu = gpu();
    let sheet = labelled_sheet(12);
    let render = |gpu: &mut Gpu, slot: &CanvasSlot| {
        let overrides = Box::leak(Box::new(std::collections::HashMap::new()));
        let filters = Box::leak(Box::new(std::collections::HashSet::new()));
        let mut prefs = test_prefs(overrides, filters);
        prefs.grid_visible = false;
        let element = SchematicSurface::new(SchematicCanvas::new(slot, prefs)).boxed();
        render_in(gpu, DOCKED, element)
    };
    let panned = slot_with(&sheet);
    render(&mut gpu, &panned);
    for _ in 0..4 {
        pan(&panned, 0.37, 0.21);
        render(&mut gpu, &panned);
    }
    let panned_frame = render(&mut gpu, &panned);
    assert_eq!(
        text_layer_rebuilds(&panned),
        1,
        "the fractional pans rebuilt the text layer"
    );

    let fresh = slot_with(&sheet);
    fresh.camera_mut().offset = panned.camera().offset;
    let fresh_frame = render(&mut gpu, &fresh);
    assert_eq!(text_layer_rebuilds(&fresh), 1);

    let diff = max_channel_diff(&panned_frame, &fresh_frame);
    assert!(
        diff <= FRACTIONAL_PAN_TOLERANCE,
        "the reused layer differs from a fresh one by {diff}/255 per channel"
    );
}
