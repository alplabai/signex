//! #3997 — the symbol editor's Select, Deselect and Add Pin releases reach
//! the edge pan's link and are left uncaptured, so the app's pointer
//! listener sends no second update for them, as for the sheet (#3976).
//! The real chain: iced event -> `Program::update` -> `CanvasAction` ->
//! `SymbolEditorMsg` -> `apply_symbol_primitive_edit`.

use super::*;
use crate::app::SymbolDocument;
use crate::canvas::EdgePanLink;
use crate::library::editor::standalone::symbol::symbol_action_to_primitive_msg;
use crate::library::editor::symbol::updates::apply_symbol_primitive_edit;
use iced::event::{Event, Status};
use iced::{Point, Rectangle, mouse};
use signex_library::{Symbol, SymbolFile};
use std::path::PathBuf;

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 900.0,
    height: 600.0,
};

struct Rig {
    editor: SymbolDocument,
    cstate: CanvasState,
    link: EdgePanLink,
}

impl Rig {
    fn new(tool: SymbolTool) -> Self {
        let mut editor = SymbolDocument::new(
            PathBuf::from("t.snxsym"),
            SymbolFile::from_symbol(Symbol::empty("T")),
        );
        editor.gui.pending_view = None;
        editor.gui.camera = crate::canvas::Camera::default();
        editor.gui.camera.offset = Point::new(
            SymbolDocument::DEFAULT_SYMBOL_VIEWPORT_WIDTH * 0.5,
            SymbolDocument::DEFAULT_SYMBOL_VIEWPORT_HEIGHT * 0.5,
        );
        editor.gui.tool = tool;
        Self {
            editor,
            cstate: CanvasState::default(),
            link: EdgePanLink::default(),
        }
    }

    fn screen(&self, x: f64, y: f64) -> Point {
        let cam = &self.editor.gui.camera;
        Point::new(
            cam.offset.x + x as f32 * cam.scale,
            cam.offset.y - y as f32 * cam.scale,
        )
    }

    /// Feed one event at world `at` through the canvas, apply what it
    /// publishes, and return the status it left the event with.
    fn send(&mut self, event: Event, at: (f64, f64)) -> Status {
        let cursor = mouse::Cursor::Available(self.screen(at.0, at.1));
        let editor = &self.editor;
        let canvas = SymbolCanvas::new(
            editor.primitive(),
            editor.gui.selected.clone(),
            editor.gui.tool,
            &editor.gui.polygon_vertices,
            editor.view(),
            false,
            &editor.gui.camera,
            1.27,
            true,
            crate::render_config::GridStyle::default(),
            true,
            Color::WHITE,
            Color::from_rgb(0.2, 0.4, 0.9),
            Color::BLACK,
            Color::BLACK,
            Color::BLACK,
        )
        .with_selection_filter(editor.gui.selection_filter)
        .with_tool_epoch(editor.gui.tool_epoch)
        .with_edge_pan(&self.link);
        let action = canvas::Program::update(&canvas, &mut self.cstate, &event, BOUNDS, cursor);
        let ignored = (None, iced::window::RedrawRequest::Wait, Status::Ignored);
        let (message, _, status) = action.map_or(ignored, canvas::Action::into_inner);
        if let Some(published) = message {
            apply_symbol_primitive_edit(
                &mut self.editor,
                symbol_action_to_primitive_msg(published),
            );
        }
        status
    }

    /// A left press at `from`, the pointer at `to` and the release there;
    /// the status the canvas left the release with.
    fn gesture(&mut self, from: (f64, f64), to: (f64, f64)) -> Status {
        let moved = |p: Point| Event::Mouse(mouse::Event::CursorMoved { position: p });
        self.send(moved(self.screen(from.0, from.1)), from);
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        self.send(press, from);
        self.send(moved(self.screen(to.0, to.1)), to);
        let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        self.send(release, to)
    }

    /// A pin placed at the origin with Add Pin, then the Select tool.
    fn with_a_pin() -> Self {
        let mut rig = Self::new(SymbolTool::AddPin);
        rig.gesture((0.0, 0.0), (0.0, 0.0));
        assert_eq!(rig.editor.primitive().pins.len(), 1, "precondition");
        rig.editor.gui.tool = SymbolTool::Select;
        rig
    }
}

#[test]
fn an_add_pin_release_places_the_pin_uncaptured() {
    let mut rig = Rig::new(SymbolTool::AddPin);
    let status = rig.gesture((0.0, 0.0), (0.0, 0.0));
    assert_eq!(rig.editor.primitive().pins.len(), 1, "the pin is placed");
    assert_ne!(status, Status::Captured, "the listener would update again");
    assert!(!rig.link.drag_held(true), "the link saw the release");
}

#[test]
fn a_box_select_release_selects_uncaptured() {
    let mut rig = Rig::with_a_pin();
    let status = rig.gesture((-15.0, 15.0), (15.0, -15.0));
    assert!(rig.editor.gui.selected.is_some(), "the box selects the pin");
    assert_ne!(status, Status::Captured, "the listener would update again");
    assert!(!rig.link.drag_held(true), "the link saw the release");
}

#[test]
fn an_empty_box_release_deselects_uncaptured() {
    let mut rig = Rig::with_a_pin();
    rig.gesture((-15.0, 15.0), (15.0, -15.0));
    assert!(rig.editor.gui.selected.is_some(), "precondition: selected");
    let status = rig.gesture((20.0, 20.0), (25.0, 25.0));
    assert!(rig.editor.gui.selected.is_none(), "the empty box deselects");
    assert_ne!(status, Status::Captured, "the listener would update again");
}

#[test]
fn a_click_on_empty_space_deselects_uncaptured() {
    let mut rig = Rig::with_a_pin();
    rig.gesture((-15.0, 15.0), (15.0, -15.0));
    assert!(rig.editor.gui.selected.is_some(), "precondition: selected");
    let status = rig.gesture((20.0, 20.0), (20.0, 20.0));
    assert!(rig.editor.gui.selected.is_none(), "the click deselects");
    assert_ne!(status, Status::Captured, "the listener would update again");
}
