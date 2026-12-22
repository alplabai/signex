//! A real left click on the footprint canvas, for tests: a press and release
//! through `canvas::Program::update`, each message the canvas publishes fed
//! back to the app before the next event (#3232, #2727). A footprint tab and
//! a board sketch alike: the caller names the editor and how a published
//! message reaches the app. A key press goes the same way ([`press_key`]).

use std::path::Path;

use iced::event::Event;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, mouse};

use crate::app::{FootprintDocument, Signex};
use crate::library::editor::footprint::{FootprintCanvas, FootprintCanvasState};
use crate::library::messages::{EditorMsg, FootprintEditorMsg, LibraryMessage};
use crate::library::state::EditorAddress;

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 800.0,
    height: 600.0,
};

/// The canvas's scale; model mm (0, 0) sits mid-canvas. A clicked point
/// stays within about 18 mm left or right and 13 mm up or down of it.
pub(super) const PX_PER_MM: f32 = 20.0;

/// The editor the canvas draws.
pub(super) type EditorOf = for<'a> fn(&'a Signex, &Path) -> &'a FootprintDocument;

/// How a message the canvas published reaches the app.
pub(super) type Feed = fn(&mut Signex, &Path, FootprintEditorMsg);

/// Press and release the left button at `at_mm` on the canvas of
/// `editor_of`, feeding each message the canvas publishes through `feed`
/// before the next event. Two cursor moves first let the camera settle (a
/// resize or fit takes the event it happens on). The messages published,
/// in order.
pub(super) fn click_canvas(
    app: &mut Signex,
    path: &Path,
    editor_of: EditorOf,
    feed: Feed,
    at_mm: (f64, f64),
) -> Vec<FootprintEditorMsg> {
    // Mid-canvas, clear of the edge pan's margin.
    let middle = Point::new(400.0, 300.0);
    let mut cstate = FootprintCanvasState::with_view(PX_PER_MM, middle);
    let mut published = Vec::new();
    let mut step =
        |app: &mut Signex, cstate: &mut FootprintCanvasState, event: mouse::Event, at: Point| {
            if let Some(msg) = deliver(app, path, editor_of, cstate, &Event::Mouse(event), at) {
                published.push(msg.clone());
                feed(app, path, msg);
            }
        };
    let warm_up = mouse::Event::CursorMoved { position: middle };
    step(app, &mut cstate, warm_up, middle);
    step(app, &mut cstate, warm_up, middle);
    let at = cstate.world_to_screen(at_mm);
    let moved = mouse::Event::CursorMoved { position: at };
    step(app, &mut cstate, moved, at);
    let pressed = mouse::Event::ButtonPressed(mouse::Button::Left);
    step(app, &mut cstate, pressed, at);
    let released = mouse::Event::ButtonReleased(mouse::Button::Left);
    step(app, &mut cstate, released, at);
    published
}

/// A key press `event` through the canvas of `editor_of`, after the same
/// two settling cursor moves as [`click_canvas`]; each message the canvas
/// publishes is fed through `feed`. The message the key published, if any.
pub(super) fn press_key(
    app: &mut Signex,
    path: &Path,
    editor_of: EditorOf,
    feed: Feed,
    event: &Event,
) -> Option<FootprintEditorMsg> {
    let middle = Point::new(400.0, 300.0);
    let mut cstate = FootprintCanvasState::with_view(PX_PER_MM, middle);
    let warm_up = Event::Mouse(mouse::Event::CursorMoved { position: middle });
    let mut published = None;
    for event in [&warm_up, &warm_up, event] {
        published = deliver(app, path, editor_of, &mut cstate, event, middle);
        if let Some(msg) = published.clone() {
            feed(app, path, msg);
        }
    }
    published
}

/// One event through the canvas of the editor, and the footprint message
/// it publishes, if any.
fn deliver(
    app: &Signex,
    path: &Path,
    editor_of: EditorOf,
    cstate: &mut FootprintCanvasState,
    event: &Event,
    at: Point,
) -> Option<FootprintEditorMsg> {
    let doc = editor_of(app, path);
    let cache = canvas::Cache::new();
    let fpc = FootprintCanvas {
        state: &doc.gui.state,
        content: &doc.draft.content,
        address: EditorAddress::new(
            path.to_path_buf(),
            String::new(),
            signex_library::RowId::from_uuid(uuid::Uuid::nil()),
        ),
        bg_color: Color::WHITE,
        grid_color: Color::BLACK,
        cache: &cache,
        sketch: doc.primitive().sketch.as_ref(),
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
    let cursor = mouse::Cursor::Available(at);
    let published = canvas::Program::update(&fpc, cstate, event, BOUNDS, cursor)
        .and_then(|action| action.into_inner().0);
    match published {
        None => None,
        Some(LibraryMessage::EditorEvent {
            msg: EditorMsg::Footprint(msg),
            ..
        }) => Some(msg),
        Some(other) => panic!("unexpected canvas message {other:?}"),
    }
}
