use std::collections::BTreeSet;

use iced::{Point, Rectangle, Size, Widget as _};
use signex_renderer::pcb::{FootprintTextInput, PcbSnapshot};
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
use uuid::Uuid;

use super::*;

const VIEW: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 800.0,
    height: 600.0,
};

fn text(content: &str, at: [f32; 2]) -> FootprintTextInput {
    FootprintTextInput {
        content: content.into(),
        position: at,
        rotation_deg: 0.0,
        size_mm: 1.0,
        mirrored: false,
        layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
        justify: HAlign::Center,
        designator: false,
        face: signex_renderer::pcb::TextFace::PLAIN,
    }
}

/// #2821: Show only unrouted fades the board's texts with the rest of it.
#[test]
fn a_dimmed_board_draws_its_texts_faint() {
    let layer = PcbLayer::Technical(TechnicalLayer::SilkscreenTop);
    let plain = BoardPaint::default();
    let dimmed = BoardPaint::default().with_board_dimmed(true);
    assert_eq!(
        text_colour(&plain, layer),
        painted_layer_colour(&plain, layer)
    );
    let faint = text_colour(&dimmed, layer);
    let full = painted_layer_colour(&plain, layer);
    assert!((faint.a - full.a * DIMMED_ALPHA).abs() < 1e-6);
    assert_eq!((faint.r, faint.g, faint.b), (full.r, full.g, full.b));
}

#[test]
fn the_line_is_anchored_at_its_justified_end() {
    use iced::advanced::text::Alignment;
    assert_eq!(align_of(HAlign::Left), Alignment::Left);
    assert_eq!(align_of(HAlign::Center), Alignment::Center);
    assert_eq!(align_of(HAlign::Right), Alignment::Right);
}

#[test]
fn a_text_is_placed_at_its_anchor_at_true_size() {
    let camera = BoardCamera::default();
    let r1 = text("R1", [10.0, 21.0]);
    let placed = place(&r1, &camera, VIEW).expect("in view");
    assert_eq!(
        placed.anchor,
        camera.world_to_screen(Point::new(10.0, 21.0))
    );
    let em_mm = 1.0 / signex_types::font::mm_per_em(None);
    assert!((placed.size_px - em_mm * camera.scale()).abs() < 1e-4);
}

#[test]
fn a_text_out_of_view_is_left_out() {
    let camera = BoardCamera::default();
    let far = camera.screen_to_world(Point::new(5_000.0, 5_000.0));
    assert!(place(&text("R1", [far.x, far.y]), &camera, VIEW).is_none());
}

#[test]
fn a_text_too_small_to_see_is_left_out() {
    let mut camera = BoardCamera::default();
    camera.zoom_by_factor(Point::ORIGIN, 1e-4);
    let at = camera.screen_to_world(Point::new(100.0, 100.0));
    // 0.1 mm at the widest zoom is about a tenth of a pixel.
    let tiny = FootprintTextInput {
        size_mm: 0.1,
        ..text("R1", [at.x, at.y])
    };
    assert!(place(&tiny, &camera, VIEW).is_none());
    let readable = text("R1", [at.x, at.y]);
    assert!(place(&readable, &camera, VIEW).is_some());
}

/// The canvas a texts test draws: one designator, a camera on whole pixels.
fn texts_canvas() -> PcbCanvas {
    let mut canvas = PcbCanvas::new();
    canvas.set_renderer_snapshot(Some(PcbSnapshot {
        texts: vec![text("R1", [1.0, 1.0])],
        ..PcbSnapshot::default()
    }));
    canvas
}

/// What the retained texts were last built at, after drawing them once
/// into a `VIEW`-sized layer at 1 device pixel per logical pixel; and the
/// shift they were drawn under.
fn texts_built(
    canvas: &PcbCanvas,
    renderer: &iced::Renderer,
) -> (Option<super::super::content::BuiltAt>, iced::Vector) {
    let (_, shift) = canvas.board_texts(renderer, VIEW.size(), 1.0);
    (canvas.texts.borrow().as_ref().map(|r| r.built), shift)
}

/// #3946: the texts are kept until the camera or the board changes; a pan
/// that stays inside the reach moves them, past it they are painted again.
#[test]
fn the_text_layer_is_retained_until_the_camera_or_the_board_changes() {
    let renderer = crate::layout_probe::headless_renderer();
    let mut canvas = texts_canvas();
    let (built, _) = texts_built(&canvas, &renderer);
    assert!(built.is_some(), "drawn once");
    // The first build covers the viewport; a pan builds with the reach.
    canvas.camera.borrow_mut().pan(3.0, 0.0);
    let (reach_built, _) = texts_built(&canvas, &renderer);
    assert_ne!(
        built, reach_built,
        "a pan past the first build's cover paints again"
    );

    canvas.camera.borrow_mut().pan(5.0, -2.0);
    let (again, shift) = texts_built(&canvas, &renderer);
    assert_eq!(again, reach_built, "a pan inside the reach reuses");
    assert_eq!(shift, iced::Vector::new(5.0, -2.0), "and moves them");

    canvas.camera.borrow_mut().pan(5000.0, 0.0);
    let (past, _) = texts_built(&canvas, &renderer);
    assert_ne!(past, reach_built, "a pan past the reach paints again");

    canvas.clear_content_cache();
    let (edited, _) = texts_built(&canvas, &renderer);
    assert_ne!(edited, past, "a board edit paints again");
}

/// #3946: whatever changes the texts' picture paints them again; a pan
/// alone does not.
#[test]
fn each_input_of_the_texts_paints_them_again() {
    let renderer = crate::layout_probe::headless_renderer();
    type Change = fn(&mut PcbCanvas);
    let changes: [(&str, Change); 6] = [
        (
            "a new snapshot: text, visibility, hidden layer, colour",
            |c| {
                c.set_renderer_snapshot(Some(PcbSnapshot {
                    texts: vec![text("R2", [1.0, 1.0])],
                    ..PcbSnapshot::default()
                }));
            },
        ),
        ("the theme (clear_content_cache)", |c| {
            c.clear_content_cache()
        }),
        ("a zoom", |c| {
            let _ = c.camera.borrow_mut().zoom_by_factor(Point::ORIGIN, 1.25);
        }),
        ("a turn", |c| {
            let _ = c.set_view_rotation(90.0);
        }),
        ("a mirror", |c| {
            let _ = c.set_view_flipped(true);
        }),
        ("no change", |_| {}),
    ];
    for (name, change) in changes {
        let mut canvas = texts_canvas();
        let (before, _) = texts_built(&canvas, &renderer);
        change(&mut canvas);
        let (after, _) = texts_built(&canvas, &renderer);
        if name == "no change" {
            assert_eq!(after, before, "{name}");
        } else {
            assert_ne!(after, before, "{name} paints the texts again");
        }
    }
    // The viewport and the display's pixel density are part of the build.
    let canvas = texts_canvas();
    let (before, _) = texts_built(&canvas, &renderer);
    let _ = canvas.board_texts(&renderer, Size::new(VIEW.width + 10.0, VIEW.height), 1.0);
    let after = canvas.texts.borrow().as_ref().map(|r| r.built);
    assert_ne!(after, before, "a new viewport paints the texts again");
    let _ = canvas.board_texts(&renderer, VIEW.size(), 2.0);
    let denser = canvas.texts.borrow().as_ref().map(|r| r.built);
    assert_ne!(denser, after, "a new pixel density paints the texts again");
}

#[test]
fn the_carried_texts_move_with_the_drag_preview() {
    let mut canvas = PcbCanvas::new();
    canvas.set_renderer_snapshot(Some(PcbSnapshot::default()));
    let carried: BTreeSet<Uuid> = [Uuid::from_u128(1)].into();
    canvas.begin_drag_preview(carried, false, Vec::new(), PcbSnapshot::default());
    assert!(canvas.drag_preview_texts().is_empty());
    let moved = signex_types::pcb::Point::new(2.0, 0.0);
    canvas.move_drag_preview(moved, || PcbSnapshot {
        texts: vec![text("R1", [3.0, 1.0])],
        ..PcbSnapshot::default()
    });
    assert_eq!(canvas.drag_preview_texts(), [text("R1", [3.0, 1.0])]);
    canvas.end_drag_preview();
    assert!(canvas.drag_preview_texts().is_empty());
}

#[test]
fn the_view_size_does_not_change_a_placement() {
    let camera = BoardCamera::default();
    let r1 = text("R1", [10.0, 21.0]);
    let small = Rectangle::with_size(Size::new(2_000.0, 2_000.0));
    assert_eq!(place(&r1, &camera, VIEW), place(&r1, &camera, small));
}

/// #2728: a flood of board texts past the glyph atlas limit spends the
/// per-frame oversize budget, as sheet text does: at most the per-frame count
/// is drawn as outlines, each cut to the length bound, and every text the
/// atlas draws is still painted.
#[test]
fn board_text_past_the_atlas_spends_the_oversize_budget() {
    use crate::oversize_text::MAX_OVERSIZE_TEXTS_PER_FRAME;

    let camera = BoardCamera::default();
    let at = camera.screen_to_world(Point::new(100.0, 100.0));
    let em_px = 2.0 * ATLAS_TEXT_LIMIT_PX;
    let large = FootprintTextInput {
        size_mm: em_px * signex_types::font::mm_per_em(None) / camera.scale(),
        ..text(&"W".repeat(1_000), [at.x, at.y])
    };
    let placed = place(&large, &camera, VIEW).expect("in view");
    assert_eq!(
        text_raster(placed.size_px, ATLAS_TEXT_LIMIT_PX),
        TextRaster::Oversize,
        "the large text is past the atlas and drawn"
    );
    let small = text("R1", [at.x, at.y]);
    let texts: Vec<FootprintTextInput> = (0..200)
        .map(|_| large.clone())
        .chain((0..100).map(|_| small.clone()))
        .collect();

    let drawn = drawn_texts(&texts, &camera, VIEW);
    let outlines: Vec<&str> = drawn
        .iter()
        .filter(|(text, ..)| text.content == large.content)
        .map(|&(_, _, content)| content)
        .collect();
    assert_eq!(outlines.len(), MAX_OVERSIZE_TEXTS_PER_FRAME);
    assert!(
        outlines
            .iter()
            .all(|content| content.chars().count() < large.content.chars().count()),
        "each outline text is cut to the length bound"
    );
    let atlas = drawn.iter().filter(|(text, ..)| text.content == "R1");
    assert_eq!(atlas.count(), 100, "atlas text is not held to the budget");
}

/// A one-letter text `em_px` tall at `screen`, the content naming it.
fn text_on_screen(
    camera: &BoardCamera,
    content: &str,
    screen: Point,
    em_px: f32,
) -> FootprintTextInput {
    let at = camera.screen_to_world(screen);
    FootprintTextInput {
        size_mm: em_px * signex_types::font::mm_per_em(None) / camera.scale(),
        ..text(content, [at.x, at.y])
    }
}

/// #2728: in a layer that reaches past the viewport, the oversize texts in
/// the viewport claim the per-frame count before those in the pan margin,
/// whatever their document order; the margin gets what is left, in order.
#[test]
fn board_texts_in_the_viewport_are_admitted_before_the_margin() {
    use crate::oversize_text::MAX_OVERSIZE_TEXTS_PER_FRAME;

    let camera = BoardCamera::default();
    let em_px = 2.0 * ATLAS_TEXT_LIMIT_PX;
    // How far a one-letter text's box reaches past its anchor (`extent`).
    let reach = 2.0 * em_px;
    let margin = 4.0 * reach;
    let layer = Rectangle::new(
        Point::new(-margin, -margin),
        Size::new(VIEW.width + 2.0 * margin, VIEW.height + 2.0 * margin),
    );
    let in_margin = text_on_screen(&camera, "M", Point::new(-2.5 * reach, 300.0), em_px);
    let in_view = text_on_screen(&camera, "V", Point::new(400.0, 300.0), em_px);
    for text in [&in_margin, &in_view] {
        let placed = place(text, &camera, layer).expect("in the layer");
        assert_eq!(
            text_raster(placed.size_px, ATLAS_TEXT_LIMIT_PX),
            TextRaster::Oversize
        );
    }
    let margin_count = MAX_OVERSIZE_TEXTS_PER_FRAME + 6;
    let texts: Vec<FootprintTextInput> = std::iter::repeat_n(in_margin, margin_count)
        .chain(std::iter::repeat_n(in_view, 3))
        .collect();

    let drawn = drawn_texts(&texts, &camera, layer);
    let index_of = |drawn: &FootprintTextInput| {
        texts
            .iter()
            .position(|text| std::ptr::eq(text, drawn))
            .expect("a text of the list")
    };
    let views: Vec<usize> = drawn
        .iter()
        .filter(|(text, ..)| text.content == "V")
        .map(|(text, ..)| index_of(text))
        .collect();
    assert_eq!(
        views,
        [margin_count, margin_count + 1, margin_count + 2],
        "every text in the viewport is drawn"
    );
    let margins: Vec<usize> = drawn
        .iter()
        .filter(|(text, ..)| text.content == "M")
        .map(|(text, ..)| index_of(text))
        .collect();
    let expected: Vec<usize> = (0..MAX_OVERSIZE_TEXTS_PER_FRAME - 3).collect();
    assert_eq!(margins, expected, "the margin's first texts take the rest");
}

/// More oversize texts at the canvas's camera than one frame draws.
fn oversize_flood(canvas: &PcbCanvas) -> Vec<FootprintTextInput> {
    let camera = canvas.camera_ref();
    let em_px = 2.0 * ATLAS_TEXT_LIMIT_PX;
    let flood = text_on_screen(&camera, "W", Point::new(100.0, 100.0), em_px);
    vec![flood; crate::oversize_text::MAX_OVERSIZE_TEXTS_PER_FRAME + 1]
}

/// Paint a flood of oversize texts on the main window's board, then paint
/// it again at a new zoom; the Messages lines each paint added.
fn flood_warnings(app: &mut crate::app::Signex, renderer: &iced::Renderer) -> [usize; 2] {
    const SAID: &str = "oversize text than can be drawn";
    let canvas = &mut app.interaction_state.pcb_canvas;
    let texts = oversize_flood(canvas);
    canvas.set_renderer_snapshot(Some(PcbSnapshot {
        texts,
        ..PcbSnapshot::default()
    }));
    let before = crate::diagnostics::logged_count(SAID);
    let _ = canvas.board_texts(renderer, VIEW.size(), 1.0);
    let first = crate::diagnostics::logged_count(SAID) - before;
    let _ = canvas
        .camera
        .borrow_mut()
        .zoom_by_factor(Point::ORIGIN, 1.05);
    let before = crate::diagnostics::logged_count(SAID);
    let _ = canvas.board_texts(renderer, VIEW.size(), 1.0);
    [first, crate::diagnostics::logged_count(SAID) - before]
}

/// #2728: the oversize warning goes out once, not on every paint, and
/// opening a board re-arms it as opening a sheet does: a flooded board
/// opened after an earlier warning warns again.
#[test]
fn a_flooded_board_opened_after_a_warning_warns_again() {
    let renderer = crate::layout_probe::headless_renderer();
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &[],
    );
    for name in ["first.snxpcb", "second.snxpcb"] {
        let board: signex_types::pcb::PcbBoard =
            serde_json::from_value(serde_json::json!({ "uuid": Uuid::now_v7() })).expect("a board");
        app.open_pcb_tab(dir.path().join(name), name.into(), board);
        assert_eq!(
            flood_warnings(&mut app, &renderer),
            [1, 0],
            "{name}: one warning on its first capped paint, none on the next"
        );
    }
}

/// Trunk's texts: painted at the live camera into one frame of the canvas
/// size, never kept.
struct FreshTexts<'a>(&'a PcbCanvas);

impl iced::widget::canvas::Program<crate::app::Message> for FreshTexts<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        let pcb = self.0;
        let Some(snapshot) = pcb.renderer_snapshot.as_ref() else {
            return Vec::new();
        };
        let mut frame = iced::widget::canvas::Frame::new(renderer, bounds.size());
        let view = Rectangle::with_size(bounds.size());
        paint_texts(
            &mut frame,
            &snapshot.texts,
            &snapshot.paint,
            &pcb.camera_ref(),
            view,
        );
        vec![frame.into_geometry()]
    }
}

/// Texts in the atlas and as outlines (turned, mirrored, large), spread
/// over the view at 10 px/mm.
fn many_texts_canvas() -> PcbCanvas {
    let mut texts = Vec::new();
    for (n, (rotation_deg, mirrored, size_mm)) in [
        (0.0, false, 1.2),
        (90.0, false, 1.0),
        (33.0, false, 1.5),
        (0.0, true, 1.2),
        (0.0, false, 6.0),
    ]
    .into_iter()
    .enumerate()
    {
        for k in 0..4 {
            texts.push(FootprintTextInput {
                rotation_deg,
                mirrored,
                size_mm,
                ..text(
                    &format!("U{n}{k}"),
                    [8.0 + k as f32 * 16.0, 6.0 + n as f32 * 11.0],
                )
            });
        }
    }
    let mut canvas = PcbCanvas::new();
    canvas.set_renderer_snapshot(Some(PcbSnapshot {
        texts,
        ..PcbSnapshot::default()
    }));
    let factor = 10.0 / canvas.camera_ref().scale();
    let _ = canvas
        .camera
        .borrow_mut()
        .zoom_by_factor(Point::ORIGIN, factor);
    canvas
}

/// Pans of whole pixels inside the reach: the texts drawn moved.
const PANS: [(f32, f32); 3] = [(17.0, -9.0), (-40.0, 23.0), (61.0, 5.0)];

/// The layer, panned, draws what trunk draws at the last camera, on the
/// GPU renderer; within the pan-reuse tolerance bar a few edge pixels.
#[test]
fn panned_texts_match_a_fresh_build_on_the_gpu() {
    use crate::canvas::gpu_mount_tests::gpu;
    use crate::canvas::pan_reuse_pixel_tests::{DOCKED, differing, max_channel_diff, render_in};
    use iced::widget::canvas;
    let mut gpu = gpu();
    let pcb = many_texts_canvas();
    let layer = |pcb| -> iced::Element<'_, crate::app::Message> {
        BoardTextLayer::new(pcb, DOCKED.dpi).into()
    };
    let _ = render_in(&mut gpu, DOCKED, layer(&pcb));
    // The pan that builds with the reach; the rest reuse it.
    pcb.camera.borrow_mut().pan(3.0, 2.0);
    let _ = render_in(&mut gpu, DOCKED, layer(&pcb));
    let built = pcb.texts.borrow().as_ref().map(|r| r.built);
    let mut moved = None;
    for (dx, dy) in PANS {
        pcb.camera.borrow_mut().pan(dx, dy);
        moved = Some(render_in(&mut gpu, DOCKED, layer(&pcb)));
    }
    assert_eq!(
        pcb.texts.borrow().as_ref().map(|r| r.built),
        built,
        "reused"
    );
    let moved = moved.expect("drawn");
    let fresh: iced::Element<'_, crate::app::Message> = canvas(FreshTexts(&pcb))
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .boxed();
    let fresh = render_in(&mut gpu, DOCKED, fresh);
    assert!(
        fresh.data.chunks(4).any(|p| p[..3] != fresh.data[..3]),
        "the texts are drawn"
    );
    let off = differing(&moved, &fresh);
    eprintln!(
        "gpu: {} pixels differ, max channel diff {}",
        off.len(),
        max_channel_diff(&moved, &fresh)
    );
    assert!(
        off.len() <= 4,
        "{} pixels differ, first at {:?}",
        off.len(),
        off.first()
    );
}

/// The software renderer's picture of `element` on a `VIEW`-sized window.
fn software_pixels(element: iced::Element<'_, crate::app::Message>) -> Vec<u8> {
    use iced::advanced::Renderer as _;
    use iced::advanced::renderer::Headless as _;
    use iced_runtime::UserInterface;
    use iced_runtime::user_interface::Cache;
    let window = VIEW.size();
    let mut renderer = crate::layout_probe::headless_renderer();
    let mut ui = UserInterface::build(element, window, Cache::default(), &mut renderer);
    renderer.reset(Rectangle::with_size(window));
    ui.draw(
        &mut renderer,
        &iced::Theme::Dark,
        &iced::advanced::renderer::Style {
            text_color: iced::Color::WHITE,
        },
        iced::mouse::Cursor::Unavailable,
    );
    let iced::Renderer::Secondary(software) = &mut renderer else {
        panic!("the probe renderer is the software one");
    };
    software.screenshot(
        iced::Size::new(window.width as u32, window.height as u32),
        1.0,
        iced::Color::BLACK,
    )
}

/// The same check on the software renderer, the fallback without a GPU.
#[test]
fn panned_texts_match_a_fresh_build_on_the_software_renderer() {
    use iced::widget::canvas;
    let pcb = many_texts_canvas();
    let layer =
        |pcb| -> iced::Element<'_, crate::app::Message> { BoardTextLayer::new(pcb, 1.0).into() };
    let _ = software_pixels(layer(&pcb));
    pcb.camera.borrow_mut().pan(3.0, 2.0);
    let _ = software_pixels(layer(&pcb));
    let built = pcb.texts.borrow().as_ref().map(|r| r.built);
    let mut moved = Vec::new();
    for (dx, dy) in PANS {
        pcb.camera.borrow_mut().pan(dx, dy);
        moved = software_pixels(layer(&pcb));
    }
    assert_eq!(
        pcb.texts.borrow().as_ref().map(|r| r.built),
        built,
        "reused"
    );
    let fresh: iced::Element<'_, crate::app::Message> = canvas(FreshTexts(&pcb))
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .boxed();
    let fresh = software_pixels(fresh);
    assert!(
        fresh.chunks(4).any(|p| p[..3] != fresh[..3]),
        "the texts are drawn"
    );
    let off = moved
        .chunks(4)
        .zip(fresh.chunks(4))
        .filter(|(a, b)| (0..3).any(|c| a[c].abs_diff(b[c]) > 24))
        .count();
    eprintln!("software: {off} pixels differ");
    assert!(off <= 4, "{off} pixels differ");
}
