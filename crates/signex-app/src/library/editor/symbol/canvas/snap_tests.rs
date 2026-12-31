//! #3506 (Caner 2026-12-07, mockup row #226): the Snap ▾ targets pull a
//! dragged or drawn point, through the real input chain: iced event -> the
//! canvas the view builds (`standalone::symbol::symbol_canvas`, so the
//! editor's targets reach it) -> `CanvasAction` -> `SymbolEditorMsg` ->
//! `apply_symbol_primitive_edit`.

use super::*;
use crate::app::{Signex, SymbolDocument};
use crate::library::editor::standalone::symbol::{symbol_action_to_primitive_msg, symbol_canvas};
use crate::library::editor::symbol::state::{SymbolSnapKind, SymbolSnapTargets};
use crate::library::editor::symbol::updates::apply_symbol_primitive_edit;
use crate::library::messages::{SymbolEditorMsg, SymbolToolMsg};
use crate::library::state::LibraryDisplaySettings;
use iced::event::Event;
use iced::{Point, Rectangle, mouse};
use signex_i18n::I18n;
use signex_library::{PinOrientation, SymbolFile, SymbolGraphic};
use std::path::PathBuf;

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 900.0,
    height: 600.0,
};

/// Where every snap target of these tests sits: off the snap grid, so a
/// point on it cannot be a grid point.
const TARGET: [f64; 2] = [15.3, 5.2];
/// Where a drag or a click ends: 0.14 mm from [`TARGET`], inside the reach.
const DROP: (f64, f64) = (15.4, 5.3);
/// The grid point nearest [`DROP`]: where the point lands with no target.
const GRID: (f64, f64) = (15.24, 5.08);
/// The end of the selected line that is dragged.
const LINE_END: (f64, f64) = (0.0, 0.0);

struct Rig {
    app: Signex,
    editor: SymbolDocument,
    cstate: CanvasState,
}

impl Rig {
    /// An editor of `symbol` with its first graphic, the line, selected.
    fn new(symbol: Symbol) -> Self {
        let (app, _task) = Signex::new();
        let mut editor =
            SymbolDocument::new(PathBuf::from("t.snxsym"), SymbolFile::from_symbol(symbol));
        // A settled camera at the canvas's own size, so no measurement
        // moves the view under the test's coordinates.
        editor.gui.pending_view = None;
        editor.gui.fitted = None;
        editor.gui.viewport = BOUNDS.size();
        editor.gui.camera = crate::canvas::Camera::default();
        editor.gui.camera.offset = Point::new(BOUNDS.width * 0.5, BOUNDS.height * 0.5);
        editor.gui.selected = Some(SymbolSelection::Graphic(0));
        Self {
            app,
            editor,
            cstate: CanvasState::default(),
        }
    }

    fn screen(&self, (x, y): (f64, f64)) -> Point {
        let cam = &self.editor.gui.camera;
        Point::new(
            cam.offset.x + x as f32 * cam.scale,
            cam.offset.y - y as f32 * cam.scale,
        )
    }

    /// Feed one event at world `at` through the view's canvas and apply
    /// what it publishes.
    fn send(&mut self, event: Event, at: (f64, f64)) {
        let cursor = mouse::Cursor::Available(self.screen(at));
        let published = {
            let canvas = symbol_canvas(
                &self.editor,
                &self.app.document_view.panel_ctx,
                LibraryDisplaySettings::default(),
                1.0,
            );
            canvas::Program::update(&canvas, &mut self.cstate, &event, BOUNDS, cursor)
                .and_then(|action| action.into_inner().0)
        };
        if let Some(action) = published {
            apply_symbol_primitive_edit(&mut self.editor, symbol_action_to_primitive_msg(action));
        }
    }

    fn press(&mut self, at: (f64, f64)) {
        self.send(
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            at,
        );
    }

    fn moved(&mut self, at: (f64, f64)) {
        let position = self.screen(at);
        self.send(Event::Mouse(mouse::Event::CursorMoved { position }), at);
    }

    fn release(&mut self, at: (f64, f64)) {
        self.send(
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            at,
        );
    }

    /// Drag the selected line's end from [`LINE_END`] to `to`, by way of a
    /// point no target reaches.
    fn drag_line_end(&mut self, to: (f64, f64)) {
        self.press(LINE_END);
        self.moved((to.0 - 1.27, to.1 - 1.27));
        self.moved(to);
        self.release(to);
    }

    /// Click a Snap ▾ row: the message its row sends (pinned by the
    /// dropdown's `snap_tests`), through the editor's update.
    fn toggle(&mut self, kind: SymbolSnapKind) {
        apply_symbol_primitive_edit(&mut self.editor, SymbolEditorMsg::SnapTargetToggled(kind));
    }

    fn line_end(&self) -> [f64; 2] {
        match self.editor.primitive().graphics[0].kind {
            SymbolGraphicKind::Line { to, .. } => to,
            ref other => panic!("graphic 0 is the line, got {other:?}"),
        }
    }

    fn undo_depth(&self) -> usize {
        self.editor.draft.history.undo_len()
    }
}

fn graphic(kind: SymbolGraphicKind) -> SymbolGraphic {
    SymbolGraphic {
        body_style: 1,
        kind,
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    }
}

/// A line from (-10.16, 0) to [`LINE_END`], graphic 0.
fn line() -> SymbolGraphic {
    graphic(SymbolGraphicKind::Line {
        from: [-10.16, 0.0],
        to: [LINE_END.0, LINE_END.1],
    })
}

/// The line, and pin 1 "OUTA" with its tip on [`TARGET`].
fn with_pin_tip() -> Symbol {
    let mut symbol = Symbol::empty("T");
    symbol.graphics.push(line());
    let mut pin = signex_library::SymbolPin::new("1", "OUTA");
    pin.position = TARGET;
    pin.length = 2.54;
    pin.orientation = PinOrientation::Right;
    symbol.pins.push(pin);
    symbol
}

/// The line, and an arc centred on [`TARGET`].
fn with_arc_centre() -> Symbol {
    let mut symbol = Symbol::empty("T");
    symbol.graphics.push(line());
    symbol.graphics.push(graphic(SymbolGraphicKind::Arc {
        center: TARGET,
        radius: 2.54,
        start_deg: 0.0,
        end_deg: 90.0,
    }));
    symbol
}

/// The line, and a text anchored on [`TARGET`].
fn with_text_origin() -> Symbol {
    let mut symbol = Symbol::empty("T");
    symbol.graphics.push(line());
    symbol.graphics.push(graphic(SymbolGraphicKind::Text {
        position: TARGET,
        content: "T".into(),
        size: 1.27,
        font_family: None,
    }));
    symbol
}

fn assert_on_grid(end: [f64; 2], case: &str) {
    assert!(
        (end[0] - GRID.0).abs() < 1e-9 && (end[1] - GRID.1).abs() < 1e-9,
        "{case}: the end lands on the grid point {GRID:?}, got {end:?}"
    );
}

/// Each target, its kind, and the symbol that has it.
fn cases() -> [(SymbolSnapKind, Symbol); 3] {
    [
        (SymbolSnapKind::PinTip, with_pin_tip()),
        (SymbolSnapKind::ArcCentre, with_arc_centre()),
        (SymbolSnapKind::TextOrigin, with_text_origin()),
    ]
}

#[test]
fn a_dragged_line_end_lands_on_a_checked_target_in_reach() {
    for (kind, symbol) in cases() {
        let mut rig = Rig::new(symbol);
        assert!(
            rig.editor.gui.snap_targets.is_on(kind),
            "{kind:?} starts on"
        );

        rig.drag_line_end(DROP);

        assert_eq!(rig.line_end(), TARGET, "{kind:?} pulls the end onto it");
    }
}

#[test]
fn an_unchecked_target_leaves_the_dragged_end_on_the_grid() {
    for (kind, symbol) in cases() {
        let mut rig = Rig::new(symbol);
        rig.toggle(kind);
        assert!(!rig.editor.gui.snap_targets.is_on(kind));

        rig.drag_line_end(DROP);

        assert_on_grid(rig.line_end(), &format!("{kind:?} off"));
    }
}

/// Unchecking a target stops only its pull: with Pin Tips off, an arc
/// centre still takes the end.
#[test]
fn unchecking_one_target_leaves_the_others_pulling() {
    let mut rig = Rig::new(with_arc_centre());
    rig.toggle(SymbolSnapKind::PinTip);
    rig.toggle(SymbolSnapKind::TextOrigin);

    rig.drag_line_end(DROP);

    assert_eq!(rig.line_end(), TARGET);
}

/// A target out of reach does not pull: the grid takes the end.
#[test]
fn a_target_out_of_reach_leaves_the_end_on_the_grid() {
    let mut rig = Rig::new(with_pin_tip());
    let far = (GRID.0 - 1.27, GRID.1);

    rig.drag_line_end(far);

    let end = rig.line_end();
    assert!(
        (end[0] - far.0).abs() < 1e-9 && (end[1] - far.1).abs() < 1e-9,
        "the end lands on the grid point {far:?}, got {end:?}"
    );
}

/// An edit made while snapping is one undo step, and Undo takes the end
/// back where it was.
#[test]
fn a_snapped_drag_is_one_undo_step() {
    let mut rig = Rig::new(with_pin_tip());
    assert_eq!(rig.undo_depth(), 0);

    rig.drag_line_end(DROP);

    assert_eq!(rig.line_end(), TARGET);
    assert_eq!(rig.undo_depth(), 1, "the whole drag is one step");
    apply_symbol_primitive_edit(&mut rig.editor, SymbolEditorMsg::Undo);
    assert_eq!(rig.line_end(), [LINE_END.0, LINE_END.1]);
}

/// Toggling a target is no undo step and no edit, in any order.
#[test]
fn toggling_a_target_is_no_undo_step_and_no_edit() {
    let mut rig = Rig::new(with_pin_tip());
    for kind in SymbolSnapKind::ALL {
        rig.toggle(kind);
        rig.toggle(kind);
        rig.toggle(kind);
    }
    assert_eq!(rig.undo_depth(), 0);
    assert!(!rig.editor.is_dirty());
    assert_eq!(rig.editor.gui.snap_targets, SymbolSnapTargets::NONE);
}

/// While the drag is on a target, the canvas rings it and names it in the
/// tag ("Pin tip · pin 1 OUTA"); the release ends the mark.
#[test]
fn the_snap_point_is_named_while_the_drag_is_on_it() {
    let mut rig = Rig::new(with_pin_tip());
    rig.press(LINE_END);
    rig.moved(DROP);

    let hit = rig.cstate.snap_hit.expect("the drag is on the pin tip");
    assert_eq!(hit.kind, SymbolSnapKind::PinTip);
    assert_eq!(hit.at, (TARGET[0], TARGET[1]));
    let tag = hit
        .tag(rig.editor.primitive(), &I18n::en_us())
        .expect("the pin is there")
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(tag, "Pin tip · pin 1 OUTA");

    rig.release(DROP);
    assert!(rig.cstate.snap_hit.is_none(), "no mark after the drag");
}

/// Drawing snaps too: Place Line's second click near a pin tip ends the
/// new line on it, and on the grid with Pin Tips off.
#[test]
fn a_drawn_line_ends_on_a_checked_pin_tip() {
    for pin_tips in [true, false] {
        let mut rig = Rig::new(with_pin_tip());
        if !pin_tips {
            rig.toggle(SymbolSnapKind::PinTip);
        }
        apply_symbol_primitive_edit(
            &mut rig.editor,
            SymbolEditorMsg::SetTool(SymbolToolMsg::PlaceLine),
        );
        rig.press(LINE_END);
        rig.release(LINE_END);
        rig.moved(DROP);
        rig.press(DROP);
        rig.release(DROP);

        let drawn = rig
            .editor
            .primitive()
            .graphics
            .last()
            .map(|g| g.kind.clone());
        let Some(SymbolGraphicKind::Line { from, to }) = &drawn else {
            panic!("a line was drawn, got {drawn:?}");
        };
        assert_eq!(*from, [LINE_END.0, LINE_END.1]);
        if pin_tips {
            assert_eq!(*to, TARGET, "the drawn end is on the pin tip");
        } else {
            assert_on_grid(*to, "Pin Tips off");
        }
        assert_eq!(rig.undo_depth(), 1, "one drawn line, one step");
    }
}
