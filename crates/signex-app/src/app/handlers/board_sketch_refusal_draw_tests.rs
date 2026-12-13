//! #3403 (mockup row 110): the footprint canvas draws the ring around a
//! refused outline's gap. The canvas is drawn through `canvas::Program::draw`
//! on the headless software renderer, once with the marker the refusal set
//! and once without it; the ring is what the marker adds to the frame.

use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Size, Theme, mouse};

use super::refusal_tests::open_outline;
use super::tests::{send, sketching};
use crate::app::{BoardSketchMsg, Message, PcbMsg, Signex};
use crate::library::editor::footprint::{FootprintCanvas, FootprintCanvasState};
use crate::library::state::EditorAddress;

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;
const PX_PER_MM: f32 = 20.0;

/// The board sketch canvas with `at_mm` in the middle of the frame, drawn
/// and rendered; RGBA rows.
fn rendered(app: &Signex, at_mm: (f64, f64)) -> Vec<u8> {
    let session = app.interaction_state.board_sketch.as_ref().expect("on");
    let editor = &session.editor;
    let cache = canvas::Cache::new();
    let fpc = FootprintCanvas {
        state: &editor.gui.state,
        content: &editor.draft.content,
        address: EditorAddress::new(
            session.board_path.clone(),
            String::new(),
            signex_library::RowId::from_uuid(uuid::Uuid::nil()),
        ),
        bg_color: Color::BLACK,
        grid_color: Color::from_rgb(0.2, 0.2, 0.2),
        cache: &cache,
        sketch: editor.primitive().sketch.as_ref(),
        silk_f: &[],
        silk_b: &[],
        generated_silk: &[],
        layer_graphics: &[],
        zoom_step: 1.1,
        trackpad_pan: false,
        wheel_mode: Default::default(),
        mirror_card: None,
        body_3d: None,
        grid_visible: true,
    };
    let middle = Point::new(WIDTH as f32 / 2.0, HEIGHT as f32 / 2.0);
    let cstate = FootprintCanvasState::with_view(
        PX_PER_MM,
        Point::new(
            middle.x - at_mm.0 as f32 * PX_PER_MM,
            middle.y - at_mm.1 as f32 * PX_PER_MM,
        ),
    );
    let bounds = Rectangle::with_size(Size::new(WIDTH as f32, HEIGHT as f32));
    let mut renderer = crate::layout_probe::headless_renderer();
    let frames = canvas::Program::draw(
        &fpc,
        &cstate,
        &renderer,
        &Theme::Dark,
        bounds,
        mouse::Cursor::Unavailable,
    );
    for frame in frames {
        iced::advanced::graphics::geometry::Renderer::draw_geometry(&mut renderer, frame);
    }
    iced::advanced::renderer::Headless::screenshot(
        &mut renderer,
        Size::new(WIDTH, HEIGHT),
        1.0,
        Color::BLACK,
    )
}

/// The pixels of `with` that differ from `without`: offset from the frame's
/// middle, and their colour in `with`.
fn added(with: &[u8], without: &[u8]) -> Vec<((f32, f32), [u8; 4])> {
    assert_eq!(with.len(), without.len());
    with.as_chunks::<4>()
        .0
        .iter()
        .zip(without.as_chunks::<4>().0.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, _))| {
            let (x, y) = ((i as u32 % WIDTH) as f32, (i as u32 / WIDTH) as f32);
            let at = (x + 0.5 - WIDTH as f32 / 2.0, y + 0.5 - HEIGHT as f32 / 2.0);
            (at, [a[0], a[1], a[2], a[3]])
        })
        .collect()
}

#[test]
fn the_canvas_rings_the_refused_gap() {
    let (mut app, _tmp) = sketching();
    open_outline(&mut app);
    send(
        &mut app,
        Message::Pcb(PcbMsg::Sketch(BoardSketchMsg::BakeRequested)),
    );
    let marker = {
        let session = app.interaction_state.board_sketch.as_ref().expect("on");
        session
            .editor
            .gui
            .state
            .sketch_overlay
            .refusal_gap
            .expect("the refusal set the marker")
    };
    let gap_px = marker.gap_mm.expect("the line's two ends pair") as f32 * PX_PER_MM;

    let ringed = rendered(&app, marker.at);
    let session = app.interaction_state.board_sketch.as_mut().expect("on");
    session.editor.gui.state.sketch_overlay.refusal_gap = None;
    let plain = rendered(&app, marker.at);

    let ring = added(&ringed, &plain);
    assert!(!ring.is_empty(), "the marker drew nothing on the canvas");
    for ((dx, dy), _) in &ring {
        let r = dx.hypot(*dy);
        assert!(
            r > gap_px / 2.0 && r < gap_px / 2.0 + 20.0,
            "a pixel off a ring round both ends of the gap: ({dx}, {dy}), r {r}"
        );
    }
    for (sx, sy) in [(1.0_f32, 1.0_f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        assert!(
            ring.iter()
                .any(|((dx, dy), _)| *dx * sx > 0.0 && *dy * sy > 0.0),
            "the ring goes all round: none in quadrant ({sx}, {sy})"
        );
    }
    let reddish = |[r, g, b, _]: [u8; 4]| r > g.saturating_add(40) && r > b.saturating_add(40);
    assert!(
        ring.iter().any(|(_, px)| reddish(*px)),
        "the ring is in the error colour"
    );
}
