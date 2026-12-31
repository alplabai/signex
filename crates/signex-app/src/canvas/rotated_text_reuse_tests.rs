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

/// The fixture's 8 px/mm is the top of tolerance bucket 12 (`zoom_reuse`), so
/// a zoom in by x1.05 crosses into bucket 13.
#[test]
fn a_zoom_across_a_bucket_rebuilds_the_rotated_text_layer_once() {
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

/// A scale inside the quarter-octave tolerance bucket that ends at 8 px/mm
/// (`zoom_reuse::tolerance_bucket`), where these zoom tests start.
const BUCKET_START_SCALE: f32 = 7.0;

/// Zoom by `factor` about the middle of the viewport, as the wheel does.
fn zoom(slot: &CanvasSlot, factor: f32) {
    let centre = bounds().center();
    let mut camera = slot.camera_mut();
    camera.scale *= factor;
    camera.offset.x = centre.x - (centre.x - camera.offset.x) * factor;
    camera.offset.y = centre.y - (centre.y - camera.offset.y) * factor;
}

/// A zoom that stays inside one tolerance bucket draws the retained outline
/// layer scaled and moved (#2128): no rebuild, no text laid out, and a world
/// point of the layer lands where the live camera puts it.
#[test]
fn a_zoom_inside_one_bucket_scales_the_rotated_text_layer_without_a_rebuild() {
    let renderer = crate::layout_probe::headless_renderer();
    let slot = slot_with(&labelled_sheet(16));
    slot.camera_mut().scale = BUCKET_START_SCALE;
    draw_frame(&slot, &renderer);
    let built = slot.camera().clone();
    let laid_out = outline_texts(&slot);
    for (step, factor) in [1.04_f32, 1.04, 1.04, 0.97].into_iter().enumerate() {
        zoom(&slot, factor);
        let frame = draw_frame(&slot, &renderer);
        assert_eq!(text_layer_rebuilds(&slot), 1, "zoom step {step} rebuilt");
        let (at, scale) = frame.scaled.expect("the text layer is scaled");
        let (shifted, shift) = frame.text_shift.expect("and moved");
        assert_eq!(at, shifted, "the scale and the shift are of one layer");
        let live = slot.camera().clone();
        assert!((scale - live.scale / built.scale).abs() < 1e-5, "{scale}");
        let world = 37.0_f32;
        let placed = (built.offset.x + world * built.scale) * scale + shift.x;
        let wanted = live.offset.x + world * live.scale;
        assert!((placed - wanted).abs() < 1e-2, "{placed} vs {wanted}");
    }
    assert_eq!(
        outline_texts(&slot),
        laid_out,
        "a zoom laid out rotated text"
    );
    let idle = draw_frame(&slot, &renderer);
    assert_eq!(text_layer_rebuilds(&slot), 1, "the idle frame after it");
    assert!(
        idle.scaled.is_some(),
        "the idle frame keeps the reused layer"
    );
}

/// A zoom out of the bucket rebuilds the layer, in or out.
#[test]
fn a_zoom_past_the_bucket_rebuilds_the_rotated_text_layer() {
    let renderer = crate::layout_probe::headless_renderer();
    let slot = slot_with(&labelled_sheet(16));
    slot.camera_mut().scale = BUCKET_START_SCALE;
    draw_frame(&slot, &renderer);
    zoom(&slot, 1.25);
    let frame = draw_frame(&slot, &renderer);
    assert_eq!(
        text_layer_rebuilds(&slot),
        2,
        "8.75 px/mm is the next bucket"
    );
    assert_eq!(frame.scaled, None);
    assert_eq!(frame.text_shift, None);
    zoom(&slot, 0.7);
    let frame = draw_frame(&slot, &renderer);
    assert_eq!(text_layer_rebuilds(&slot), 3, "6.1 px/mm is a bucket lower");
    assert_eq!(frame.scaled, None);
}

/// A zoom inside the bucket with the text colours changed must not scale the
/// old geometry: the live scene holds other texts, so the layer rebuilds.
#[test]
fn a_zoom_after_a_theme_change_rebuilds_the_rotated_text_layer() {
    let renderer = crate::layout_probe::headless_renderer();
    let slot = slot_with(&labelled_sheet(16));
    slot.camera_mut().scale = BUCKET_START_SCALE;
    draw_frame(&slot, &renderer);
    zoom(&slot, 1.04);
    let frame = draw_in(&slot, &renderer, signex_types::theme::ThemeId::GraphiteDark);
    assert_eq!(text_layer_rebuilds(&slot), 2, "the old colours were scaled");
    assert_eq!(frame.scaled, None);
}

/// `n` labels turned 90 degrees whose names are straight strokes only, so a
/// glyph outline has no curve to flatten and the meshes at two scales of one
/// bucket differ by the scale alone.
fn straight_labelled_sheet(n: usize) -> SchematicSheet {
    const NAMES: [&str; 4] = ["VIEW", "HALT", "LIFT", "ZINK"];
    let mut sheet = SchematicSheet::default();
    for i in 0..n {
        let (x, y) = (5.0 + (i % 6) as f64 * 9.0, 5.0 + (i / 6) as f64 * 9.0);
        sheet.labels.push(Label {
            rotation: 90.0,
            ..Label::new(
                NAMES[i % NAMES.len()].to_string(),
                Point::new(x, y),
                LabelType::Net,
            )
        });
    }
    sheet
}

/// The zoom pixel criterion (#2128, approved by Caner 2026-12-06). The
/// per-pixel threshold stays `FRACTIONAL_PAN_TOLERANCE` (2/255), but a zoom
/// reuse may differ from a fresh build in single edge pixels: the 26.6 fixed
/// point the unhinted outlines are rounded to (alplabai/iced#157) flips the
/// coverage of an aliased mesh pixel now and then. A zoomed frame passes when:
/// (1) at most this share of the inked pixels is over 2/255. Approved by
/// Caner 2026-12-06: measured 2/904 = 0.22%, so 2.3x headroom; the flips come
/// from the 26.6 outline rounding;
const ZOOM_OVER_SHARE_MAX: f64 = 0.005;
/// (2) its ink mass is within this share of the fresh frame's;
const ZOOM_INK_MASS_SHARE_MAX: f64 = 0.005;
/// (3) and the whole-pixel shift, searched this far on each axis, that best
/// matches the fresh frame is none at all.
const ZOOM_SHIFT_SEARCH_PX: i32 = 3;

/// What [`zoom_criterion`] measured. "Ink" is the distance of a pixel from
/// the same camera's empty sheet, the sum of its three colour channels; a
/// pixel is inked when that distance passes 2/255 in a channel in either
/// frame.
pub(super) struct ZoomComparison {
    over: usize,
    inked: usize,
    zoomed_mass: f64,
    fresh_mass: f64,
    best_shift: (i32, i32),
}

impl ZoomComparison {
    /// The conditions of the zoom pixel criterion this comparison fails.
    fn tripped(&self) -> Vec<String> {
        let tolerance = FRACTIONAL_PAN_TOLERANCE;
        let mut tripped = Vec::new();
        if self.over as f64 > ZOOM_OVER_SHARE_MAX * self.inked as f64 {
            tripped.push(format!(
                "(1) {} pixels over {tolerance}/255 of {} inked, more than {:.1}%",
                self.over,
                self.inked,
                ZOOM_OVER_SHARE_MAX * 100.0
            ));
        }
        if (self.zoomed_mass - self.fresh_mass).abs() > ZOOM_INK_MASS_SHARE_MAX * self.fresh_mass {
            tripped.push(format!(
                "(2) ink mass {:.0} against {:.0}, more than {:.1}% apart",
                self.zoomed_mass,
                self.fresh_mass,
                ZOOM_INK_MASS_SHARE_MAX * 100.0
            ));
        }
        if self.best_shift != (0, 0) {
            tripped.push(format!(
                "(3) best-matching shift {:?}, not (0, 0)",
                self.best_shift
            ));
        }
        tripped
    }

    /// The measurements, for the test output.
    pub(super) fn summary(&self) -> String {
        let share = if self.inked == 0 {
            0.0
        } else {
            100.0 * self.over as f64 / self.inked as f64
        };
        format!(
            "{} pixels over {}/255 of {} inked ({share:.2}%), ink mass {:.0} vs {:.0}, \
             best shift {:?}",
            self.over,
            FRACTIONAL_PAN_TOLERANCE,
            self.inked,
            self.zoomed_mass,
            self.fresh_mass,
            self.best_shift
        )
    }
}

/// Compare `zoomed` with `fresh` by the zoom pixel criterion, `blank` being
/// the empty sheet at the same camera. `Err` names every condition that
/// tripped, with the measurements.
pub(super) fn zoom_criterion(
    zoomed: &super::gpu_mount_tests::Frame,
    fresh: &super::gpu_mount_tests::Frame,
    blank: &super::gpu_mount_tests::Frame,
) -> Result<ZoomComparison, String> {
    let tolerance = FRACTIONAL_PAN_TOLERANCE;
    let ink = |p: [u8; 4], b: [u8; 4]| -> (bool, f64) {
        let inked = (0..3).any(|c| p[c].abs_diff(b[c]) > tolerance);
        let mass = (0..3).map(|c| f64::from(p[c].abs_diff(b[c]))).sum();
        (inked, mass)
    };
    let (mut over, mut inked) = (0_usize, 0_usize);
    let (mut zoomed_mass, mut fresh_mass) = (0.0_f64, 0.0_f64);
    let (mut min, mut max) = ((u32::MAX, u32::MAX), (0_u32, 0_u32));
    for y in 0..fresh.height {
        for x in 0..fresh.width {
            let (p, q, b) = (zoomed.px(x, y), fresh.px(x, y), blank.px(x, y));
            if (0..4).any(|c| p[c].abs_diff(q[c]) > tolerance) {
                over += 1;
            }
            let ((zi, zm), (fi, fm)) = (ink(p, b), ink(q, b));
            zoomed_mass += zm;
            fresh_mass += fm;
            if zi || fi {
                inked += 1;
                min = (min.0.min(x), min.1.min(y));
                max = (max.0.max(x), max.1.max(y));
            }
        }
    }
    let mismatch = |dx: i32, dy: i32| -> f64 {
        (min.1..=max.1)
            .flat_map(|y| (min.0..=max.0).map(move |x| (x, y)))
            .map(|(x, y)| {
                let (sx, sy) = (x as i32 - dx, y as i32 - dy);
                let inside =
                    sx >= 0 && sy >= 0 && (sx as u32) < zoomed.width && (sy as u32) < zoomed.height;
                let p = if inside {
                    zoomed.px(sx as u32, sy as u32)
                } else {
                    blank.px(x, y)
                };
                let q = fresh.px(x, y);
                (0..3).map(|c| f64::from(p[c].abs_diff(q[c]))).sum::<f64>()
            })
            .sum()
    };
    let mut best = (0, 0, f64::INFINITY);
    if inked > 0 {
        best.2 = mismatch(0, 0);
        let reach = ZOOM_SHIFT_SEARCH_PX;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let m = mismatch(dx, dy);
                if m < best.2 {
                    best = (dx, dy, m);
                }
            }
        }
    }
    let measured = ZoomComparison {
        over,
        inked,
        zoomed_mass,
        fresh_mass,
        best_shift: (best.0, best.1),
    };
    let tripped = measured.tripped();
    if tripped.is_empty() {
        Ok(measured)
    } else {
        Err(format!("{}\n{}", tripped.join("; "), measured.summary()))
    }
}

/// `frame` moved by `dx` whole pixels to the right, `blank` showing where
/// nothing moved in.
fn shifted_frame(
    frame: &super::gpu_mount_tests::Frame,
    dx: u32,
    blank: &super::gpu_mount_tests::Frame,
) -> super::gpu_mount_tests::Frame {
    let mut data = Vec::with_capacity(frame.data.len());
    for y in 0..frame.height {
        for x in 0..frame.width {
            let p = if x >= dx {
                frame.px(x - dx, y)
            } else {
                blank.px(x, y)
            };
            data.extend_from_slice(&p);
        }
    }
    super::gpu_mount_tests::Frame {
        data,
        width: frame.width,
        height: frame.height,
    }
}

/// After zooms inside one bucket that reused the retained outline layer, the
/// frame reads like one built fresh at the same camera (#2128), by the zoom
/// pixel criterion above. Measured: 2 pixels over 2/255 of 904 inked
/// (0.22%), ink mass 364812 vs 364812, best shift (0,0) — 2026-12-06, gw2,
/// iced at alplabai/iced#157. The criterion is checked against itself first:
/// a frame moved by one pixel, and one missing a label, must fail it.
#[test]
fn a_zoomed_text_layer_renders_like_a_fresh_one() {
    let mut gpu = gpu();
    let sheet = straight_labelled_sheet(12);
    let render = |gpu: &mut Gpu, slot: &CanvasSlot| {
        let overrides = Box::leak(Box::new(std::collections::HashMap::new()));
        let filters = Box::leak(Box::new(std::collections::HashSet::new()));
        let mut prefs = test_prefs(overrides, filters);
        prefs.grid_visible = false;
        let element = SchematicSurface::new(SchematicCanvas::new(slot, prefs)).boxed();
        render_in(gpu, DOCKED, element)
    };
    let zoomed = slot_with(&sheet);
    zoomed.camera_mut().scale = BUCKET_START_SCALE;
    render(&mut gpu, &zoomed);
    for _ in 0..3 {
        zoom(&zoomed, 1.04);
        render(&mut gpu, &zoomed);
    }
    let zoomed_frame = render(&mut gpu, &zoomed);
    assert_eq!(
        text_layer_rebuilds(&zoomed),
        1,
        "the zooms rebuilt the text layer"
    );

    let fresh = slot_with(&sheet);
    *fresh.camera_mut() = zoomed.camera().clone();
    let fresh_frame = render(&mut gpu, &fresh);
    assert_eq!(text_layer_rebuilds(&fresh), 1);

    let at_camera = |gpu: &mut Gpu, sheet: &SchematicSheet| {
        let slot = slot_with(sheet);
        *slot.camera_mut() = zoomed.camera().clone();
        render(gpu, &slot)
    };
    let blank = at_camera(&mut gpu, &SchematicSheet::default());
    let mut one_less = sheet.clone();
    one_less.labels.pop();
    let missing = at_camera(&mut gpu, &one_less);

    // The criterion catches a misplaced layer and a missing label.
    let moved = shifted_frame(&zoomed_frame, 1, &blank);
    let caught = match zoom_criterion(&moved, &fresh_frame, &blank) {
        Ok(passed) => panic!(
            "a frame moved by one pixel passed the criterion: {}",
            passed.summary()
        ),
        Err(tripped) => tripped,
    };
    assert!(caught.contains("(3)"), "the one-pixel move: {caught}");
    let caught = match zoom_criterion(&zoomed_frame, &missing, &blank) {
        Ok(passed) => panic!(
            "a frame missing a label passed the criterion: {}",
            passed.summary()
        ),
        Err(tripped) => tripped,
    };
    assert!(caught.contains("(2)"), "the missing label: {caught}");

    match zoom_criterion(&zoomed_frame, &fresh_frame, &blank) {
        Ok(measured) => eprintln!("zoom pixel criterion passed: {}", measured.summary()),
        Err(tripped) => panic!(
            "the zoomed layer differs from a fresh one: {tripped}\n\
             camera: built scale {BUCKET_START_SCALE}, live {:?}\n{}",
            zoomed.camera(),
            diff_report(&zoomed_frame, &fresh_frame, FRACTIONAL_PAN_TOLERANCE)
        ),
    }
}

/// Where and how two frames differ, for a failed pixel comparison (#2128):
/// the pixels off by more than `tolerance`, their bounding box, and in that
/// box grown by 16 px the ink of each frame (distance from the commonest
/// colour there, the paper): its mass and centroid. An equal mass and a
/// centroid shift well under a pixel is rasterisation; a shift is a
/// misplaced layer; a mass gap is text missing from one frame.
fn diff_report(
    zoomed: &super::gpu_mount_tests::Frame,
    fresh: &super::gpu_mount_tests::Frame,
    tolerance: u8,
) -> String {
    let (mut count, mut min, mut max) = (0_usize, (u32::MAX, u32::MAX), (0_u32, 0_u32));
    for y in 0..zoomed.height {
        for x in 0..zoomed.width {
            let (p, q) = (zoomed.px(x, y), fresh.px(x, y));
            if (0..4).any(|c| p[c].abs_diff(q[c]) > tolerance) {
                count += 1;
                min = (min.0.min(x), min.1.min(y));
                max = (max.0.max(x), max.1.max(y));
            }
        }
    }
    if count == 0 {
        return "no pixel differs past the tolerance".into();
    }
    let window = (
        min.0.saturating_sub(16),
        min.1.saturating_sub(16),
        (max.0 + 16).min(zoomed.width - 1),
        (max.1 + 16).min(zoomed.height - 1),
    );
    let (x0, y0, x1, y1) = window;
    let pixels = move || (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (x, y)));
    let mut histogram = std::collections::HashMap::<[u8; 4], usize>::new();
    for (x, y) in pixels() {
        *histogram.entry(fresh.px(x, y)).or_default() += 1;
    }
    let paper = histogram
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|(colour, _)| colour)
        .unwrap_or_default();
    let ink = |frame: &super::gpu_mount_tests::Frame| {
        let (mut mass, mut sx, mut sy) = (0.0_f64, 0.0_f64, 0.0_f64);
        for (x, y) in pixels() {
            let p = frame.px(x, y);
            let w: f64 = (0..3).map(|c| f64::from(p[c].abs_diff(paper[c]))).sum();
            mass += w;
            sx += w * f64::from(x);
            sy += w * f64::from(y);
        }
        let centre = if mass > 0.0 {
            (sx / mass, sy / mass)
        } else {
            (f64::NAN, f64::NAN)
        };
        (mass, centre)
    };
    let ((zoomed_mass, zc), (fresh_mass, fc)) = (ink(zoomed), ink(fresh));
    // The centroid moves with ink gained or lost on one side as much as with
    // a translation, so also find the whole-pixel shift of the zoomed frame
    // that best matches the fresh one (sum of channel differences over the
    // box), and refine it to a sub-pixel estimate on each axis.
    let mismatch = |dx: i32, dy: i32| -> f64 {
        pixels()
            .map(|(x, y)| {
                let (sx, sy) = (x as i32 - dx, y as i32 - dy);
                let inside =
                    sx >= 0 && sy >= 0 && (sx as u32) < zoomed.width && (sy as u32) < zoomed.height;
                let p = if inside {
                    zoomed.px(sx as u32, sy as u32)
                } else {
                    paper
                };
                let q = fresh.px(x, y);
                (0..3).map(|c| f64::from(p[c].abs_diff(q[c]))).sum::<f64>()
            })
            .sum()
    };
    let mut best = (0, 0, mismatch(0, 0));
    let at_zero = best.2;
    for dy in -3..=3 {
        for dx in -3..=3 {
            let m = mismatch(dx, dy);
            if m < best.2 {
                best = (dx, dy, m);
            }
        }
    }
    let refine = |minus: f64, here: f64, plus: f64| {
        let curve = minus - 2.0 * here + plus;
        if curve > 0.0 {
            0.5 * (minus - plus) / curve
        } else {
            0.0
        }
    };
    let (bx, by, bm) = best;
    let sub_x = f64::from(bx) + refine(mismatch(bx - 1, by), bm, mismatch(bx + 1, by));
    let sub_y = f64::from(by) + refine(mismatch(bx, by - 1), bm, mismatch(bx, by + 1));
    format!(
        "{count} pixels differ by more than {tolerance}/255, box x {}..={}, y {}..={} \
         (frame {}x{}); max {}/255\n\
         ink in the box +16 px (paper {paper:?}): zoomed mass {zoomed_mass:.0} centroid \
         ({:.2}, {:.2}); fresh mass {fresh_mass:.0} centroid ({:.2}, {:.2}); \
         centroid shift ({:+.3}, {:+.3}) px\n\
         best-matching shift of the zoomed frame: ({bx}, {by}) px, mismatch {bm:.0} \
         against {at_zero:.0} unshifted; sub-pixel estimate ({sub_x:+.2}, {sub_y:+.2}) px",
        min.0,
        max.0,
        min.1,
        max.1,
        zoomed.width,
        zoomed.height,
        max_channel_diff(zoomed, fresh),
        zc.0,
        zc.1,
        fc.0,
        fc.1,
        zc.0 - fc.0,
        zc.1 - fc.1,
    )
}

/// The rotated labels of [`labelled_sheet`] and a part with no library
/// symbol whose designator field is turned 90 degrees, left and bottom
/// justified: the field carries mirroring, visibility and not-fitted state.
fn digest_sheet() -> SchematicSheet {
    let mut sheet = labelled_sheet(4);
    sheet.symbols.push(signex_types::schematic::Symbol {
        lib_id: "NO_SUCH_PART".into(),
        reference: "R7".into(),
        position: Point::new(40.0, 20.0),
        ref_text: Some(signex_types::schematic::TextProp {
            position: Point::new(40.0, 15.0),
            rotation: 90.0,
            font_size: 1.27,
            font_family: None,
            style: Default::default(),
            justify_h: signex_types::schematic::HAlign::Left,
            justify_v: signex_types::schematic::VAlign::Bottom,
            hidden: false,
        }),
        ..signex_types::schematic::Symbol::default()
    });
    sheet
}

/// One change to what the outline layer draws, made on the sheet, the slot
/// or the view preferences.
struct TextChange {
    field: &'static str,
    apply: fn(&mut SchematicSheet, &mut CanvasSlot, &mut CanvasViewPrefs<'_>),
}

fn rotated_label(sheet: &mut SchematicSheet) -> &mut Label {
    &mut sheet.labels[1]
}

fn designator(sheet: &mut SchematicSheet) -> &mut signex_types::schematic::TextProp {
    sheet.symbols[0].ref_text.as_mut().expect("the field")
}

/// Every input that changes drawn outline text, one per row.
const TEXT_CHANGES: &[TextChange] = &[
    TextChange {
        field: "string",
        apply: |sheet, _, _| rotated_label(sheet).text = "VX".into(),
    },
    TextChange {
        field: "font face",
        apply: |sheet, _, _| rotated_label(sheet).font_family = Some("Roboto".into()),
    },
    TextChange {
        field: "size",
        apply: |sheet, _, _| {
            let label = rotated_label(sheet);
            label.font_size = label.font_size * 1.5 + 0.5;
        },
    },
    TextChange {
        field: "colour (theme token)",
        apply: |_, _, prefs| {
            prefs.canvas_colors =
                signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
        },
    },
    TextChange {
        field: "rotation",
        apply: |sheet, _, _| rotated_label(sheet).rotation = 45.0,
    },
    TextChange {
        field: "anchor",
        apply: |sheet, _, _| rotated_label(sheet).position.x += 0.5,
    },
    TextChange {
        field: "alignment",
        apply: |sheet, _, _| designator(sheet).justify_h = signex_types::schematic::HAlign::Right,
    },
    TextChange {
        field: "mirror x",
        apply: |sheet, _, _| sheet.symbols[0].mirror_x = true,
    },
    TextChange {
        field: "mirror y",
        apply: |sheet, _, _| sheet.symbols[0].mirror_y = true,
    },
    TextChange {
        field: "hidden",
        apply: |sheet, _, _| designator(sheet).hidden = true,
    },
    TextChange {
        field: "not fitted, hidden style",
        apply: |sheet, slot, _| {
            slot.not_fitted.insert(sheet.symbols[0].uuid);
            slot.not_fitted_style = signex_types::schematic::NotFittedStyle::Hidden;
        },
    },
    TextChange {
        field: "focus dimming",
        apply: |sheet, slot, prefs| {
            prefs.auto_focus = true;
            slot.selected = vec![SelectedItem::new(sheet.labels[0].uuid, SelectedKind::Label)];
        },
    },
];

/// How the camera moves after the change: a pan of a fraction of a pixel, or
/// a zoom inside the tolerance bucket. Either reuses an unchanged layer.
#[derive(Debug, Clone, Copy)]
enum Motion {
    Pan,
    Zoom,
}

/// Text layer builds of `sheet` after one frame, `change`, a scene rebuild
/// for an unrelated reason (the render cache swapped without
/// `clear_content_cache`) and `motion`.
fn builds_after(mut sheet: SchematicSheet, change: Option<&TextChange>, motion: Motion) -> u32 {
    let renderer = crate::layout_probe::headless_renderer();
    let mut slot = slot_with(&sheet);
    slot.camera_mut().scale = BUCKET_START_SCALE;
    let (overrides, filters) = (Default::default(), Default::default());
    let mut prefs = test_prefs(&overrides, &filters);
    let draw = |slot: &CanvasSlot, prefs| {
        SchematicCanvas::new(slot, prefs).draw_surface(
            &CanvasState::default(),
            &renderer,
            bounds(),
            mouse::Cursor::Unavailable,
            true,
        )
    };
    draw(&slot, prefs);
    assert_eq!(text_layer_rebuilds(&slot), 1, "the first frame builds");
    if let Some(change) = change {
        (change.apply)(&mut sheet, &mut slot, &mut prefs);
    }
    slot.set_render_cache(Some(
        crate::schematic_runtime::SchematicRenderCache::from_sheet_at(&sheet, 2),
    ));
    match motion {
        Motion::Pan => pan(&slot, 0.37, 0.21),
        Motion::Zoom => zoom(&slot, 1.04),
    }
    draw(&slot, prefs);
    text_layer_rebuilds(&slot)
}

/// A pan or an in-bucket zoom after a scene rebuild reuses the outline layer
/// only while nothing it draws changed: each input that changes drawn text,
/// alone on an otherwise unchanged sheet, forces a rebuild (#2128).
#[test]
fn every_change_to_drawn_text_rebuilds_the_layer_after_a_pan_or_a_zoom() {
    let mut wrong = Vec::new();
    for motion in [Motion::Pan, Motion::Zoom] {
        if builds_after(digest_sheet(), None, motion) != 1 {
            wrong.push(format!(
                "no change, {motion:?}: rebuilt, so nothing below is tested"
            ));
        }
        for change in TEXT_CHANGES {
            if builds_after(digest_sheet(), Some(change), motion) != 2 {
                wrong.push(format!(
                    "{}, {motion:?}: the old layer was reused",
                    change.field
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A layer with oversize text is never reused across a zoom or after a scene
/// rebuild: what of it is drawn depends on the camera (#2128). The label is
/// far past the atlas limit at `BUCKET_START_SCALE` and nothing else changes.
#[test]
fn a_layer_with_oversize_text_rebuilds_after_an_in_bucket_zoom_or_a_rebuilt_scene() {
    let mut sheet = labelled_sheet(4);
    sheet.labels.push(Label {
        rotation: 90.0,
        font_size: 200.0,
        ..Label::new("BIG", Point::new(30.0, 20.0), LabelType::Net)
    });
    for motion in [Motion::Pan, Motion::Zoom] {
        assert_eq!(
            builds_after(sheet.clone(), None, motion),
            2,
            "oversize text, {motion:?}: the old layer was reused"
        );
    }
}

/// A long rotated label anchored above the compared region whose text reaches
/// down into the viewport: centred, 40 characters of a 10 mm text span far
/// more than the distance from its anchor to the view. It is the only
/// outline text on the sheet.
fn long_label_sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    sheet.labels.push(Label {
        rotation: 90.0,
        font_size: 10.0,
        justify: signex_types::schematic::HAlign::Center,
        ..Label::new("V".repeat(40), Point::new(30.0, -95.0), LabelType::Net)
    });
    sheet
}

/// A text is compared by how far it reaches, not by its anchor alone: the
/// long label recoloured by a theme change rebuilds the layer after a pan or
/// an in-bucket zoom, while unchanged it is reused.
#[test]
fn a_long_text_anchored_outside_the_compared_region_still_rebuilds_on_a_change() {
    let recolour = TEXT_CHANGES
        .iter()
        .find(|change| change.field == "colour (theme token)")
        .expect("the theme row");
    for motion in [Motion::Pan, Motion::Zoom] {
        assert_eq!(
            builds_after(long_label_sheet(), None, motion),
            1,
            "unchanged, {motion:?}: rebuilt, so the case below is not tested"
        );
        assert_eq!(
            builds_after(long_label_sheet(), Some(recolour), motion),
            2,
            "recoloured long text, {motion:?}: the old colour was reused"
        );
    }
}

/// Swap the document under `slot` without `clear_content_cache`, so only the
/// scene, not the retained layers, is dropped.
fn swap_document(slot: &mut CanvasSlot, sheet: &SchematicSheet, revision: u64) {
    slot.set_render_cache(Some(
        crate::schematic_runtime::SchematicRenderCache::from_sheet_at(sheet, revision),
    ));
}

/// #3592: at the build camera, a rebuilt scene is checked too. With its
/// outline texts unchanged the layer is reused, and the next idle frame skips
/// the check; with a rotated text changed (and no `clear_content_cache`) the
/// layer is rebuilt and lays the texts out again.
#[test]
fn a_rebuilt_scene_at_the_build_camera_rebuilds_the_text_layer_only_when_its_texts_changed() {
    let renderer = crate::layout_probe::headless_renderer();
    let mut sheet = labelled_sheet(4);
    let mut slot = slot_with(&sheet);
    draw_frame(&slot, &renderer);
    let laid_out = outline_texts(&slot);
    assert_eq!(laid_out, 4, "the first frame lays out each rotated label");

    swap_document(&mut slot, &sheet, 2);
    let frame = draw_frame(&slot, &renderer);
    assert_eq!(
        text_layer_rebuilds(&slot),
        1,
        "an unchanged scene rebuilt the layer"
    );
    assert_eq!(frame.text_shift, None, "drawn where it was built");
    draw_frame(&slot, &renderer);
    assert_eq!(text_layer_rebuilds(&slot), 1, "the idle frame after it");

    sheet.labels[1].text = "VCHANGED".into();
    swap_document(&mut slot, &sheet, 3);
    draw_frame(&slot, &renderer);
    assert_eq!(text_layer_rebuilds(&slot), 2, "the stale text was kept");
    assert_eq!(
        outline_texts(&slot),
        2 * laid_out,
        "the rebuild laid the rotated texts out again"
    );
}

/// #3592: the rebuilt layer draws the new string: the frame after a changed
/// rotated text at the same camera is the frame of a slot opened on the
/// changed sheet.
#[test]
fn a_changed_rotated_text_at_the_build_camera_renders_like_a_fresh_sheet() {
    let mut gpu = gpu();
    let mut sheet = labelled_sheet(4);
    let render = |gpu: &mut Gpu, slot: &CanvasSlot| {
        let overrides = Box::leak(Box::new(std::collections::HashMap::new()));
        let filters = Box::leak(Box::new(std::collections::HashSet::new()));
        let mut prefs = test_prefs(overrides, filters);
        prefs.grid_visible = false;
        let element = SchematicSurface::new(SchematicCanvas::new(slot, prefs)).boxed();
        render_in(gpu, DOCKED, element)
    };
    let mut edited = slot_with(&sheet);
    render(&mut gpu, &edited);
    sheet.labels[1].text = "VCHANGED".into();
    swap_document(&mut edited, &sheet, 2);
    let edited_frame = render(&mut gpu, &edited);

    let fresh = slot_with(&sheet);
    let fresh_frame = render(&mut gpu, &fresh);
    let off = differing(&edited_frame, &fresh_frame);
    assert!(
        off.is_empty(),
        "{} pixels differ from the changed sheet (max channel diff {}): the old text stayed",
        off.len(),
        max_channel_diff(&edited_frame, &fresh_frame)
    );
}
