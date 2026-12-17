//! Symbol editor — pan / zoom / fit / cursor camera update logic.

use super::SymEditor;
use crate::app::SymbolViewRequest;
use crate::library::editor::symbol::state::symbol_bbox;
use crate::library::messages::SymbolEditorMsg;

pub(super) fn apply_symbol_camera(editor: &mut SymEditor, msg: SymbolEditorMsg) {
    match msg {
        SymbolEditorMsg::Pan { dx, dy } => {
            editor.gui.camera.pan(dx, dy);
            editor.gui.canvas_cache.clear();
        }
        SymbolEditorMsg::Zoom { sx, sy, delta } => {
            let viewport = iced::Rectangle {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            };
            if editor.gui.camera.zoom_at(
                iced::Point::new(sx, sy),
                delta,
                editor.gui.zoom_step,
                viewport,
            ) {
                editor.gui.canvas_cache.clear();
            }
        }
        SymbolEditorMsg::ZoomFactor { sx, sy, factor } => {
            if editor
                .gui
                .camera
                .zoom_by_factor(iced::Point::new(sx, sy), factor)
            {
                editor.gui.canvas_cache.clear();
            }
        }
        // Queue only: the canvas reports its real size next event and
        // `ViewportMeasured` does the fit against it.
        SymbolEditorMsg::Fit => {
            editor.gui.pending_view = Some(SymbolViewRequest::Fit);
            editor.gui.canvas_cache.clear();
        }
        SymbolEditorMsg::ViewportMeasured { width, height, .. } => {
            let size = iced::Size::new(width, height);
            if editor.gui.pending_view.is_some() {
                apply_pending_view(editor, width, height);
            } else {
                follow_resize(editor, size);
            }
            editor.gui.viewport = size;
        }
        SymbolEditorMsg::CursorAt { x_mm, y_mm } => {
            editor.gui.cursor_mm = match (x_mm, y_mm) {
                (Some(x), Some(y)) => Some((x, y)),
                _ => None,
            };
        }
        _ => {}
    }
}

impl SymEditor {
    /// A tool is armed or a drag is in flight: the pointer at a canvas edge
    /// pans the view (#2872).
    pub(crate) fn edge_pan_armed(&self) -> bool {
        self.gui.tool != crate::library::editor::symbol::canvas::SymbolTool::Select
            || self.draft.is_moving()
    }

    /// An edge pan moved the view by `(dx, dy)` canvas pixels under the
    /// pointer at `at`: the readout shows the symbol point now under it.
    pub(crate) fn edge_panned(&mut self, dx: f32, dy: f32, at: iced::Point) {
        self.gui.camera.pan(dx, dy);
        self.gui.canvas_cache.clear();
        let world = self
            .gui
            .camera
            .screen_to_world(at, iced::Rectangle::default());
        // Symbol y points up.
        self.gui.cursor_mm = Some((f64::from(world.x), -f64::from(world.y)));
    }
}

/// Apply the queued camera request against the canvas's measured size.
/// A no-op when nothing is queued (a second measurement can arrive
/// before the first one's message clears the canvas flag).
fn apply_pending_view(editor: &mut SymEditor, width: f32, height: f32) {
    let Some(request) = editor.gui.pending_view.take() else {
        return;
    };
    let viewport = iced::Rectangle {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    match request {
        SymbolViewRequest::Fit => fit_symbol(editor, viewport),
        // A fresh tab of a symbol that has content opens fitted, not as a
        // speck at 100% around the origin; an empty symbol keeps the origin.
        SymbolViewRequest::CenterOrigin if has_content(editor.primitive()) => {
            fit_symbol(editor, viewport);
        }
        SymbolViewRequest::CenterOrigin => {
            editor.gui.camera = crate::canvas::Camera::default();
            editor.gui.fitted = None;
            editor.gui.camera.offset = iced::Point::new(width * 0.5, height * 0.5);
        }
    }
    editor.gui.canvas_cache.clear();
}

/// The canvas is now `after` instead of the last measured size (#2345): a
/// view still at its last fit is fitted again, any other keeps the world
/// point at its centre in the centre, and its zoom.
fn follow_resize(editor: &mut SymEditor, after: iced::Size) {
    let camera = &editor.gui.camera;
    let follow = crate::canvas::resize_follow(
        editor.gui.viewport,
        after,
        editor.gui.fitted,
        camera.offset,
        camera.scale,
    );
    match follow {
        crate::canvas::ResizeFollow::Stay => return,
        crate::canvas::ResizeFollow::Refit(target) => {
            fit_target(editor, target, iced::Rectangle::with_size(after));
        }
        crate::canvas::ResizeFollow::Shift { dx, dy } => editor.gui.camera.pan(dx, dy),
    }
    editor.gui.canvas_cache.clear();
}

/// Fit a symbol that has content into a placeholder `width` x `height`
/// viewport. The canvas replaces it with the measured size on its first
/// redraw, so the tab opens fitted even before (or without) a measurement.
pub(crate) fn fit_to_viewport(editor: &mut SymEditor, width: f32, height: f32) {
    if has_content(editor.primitive()) {
        let viewport = iced::Rectangle {
            x: 0.0,
            y: 0.0,
            width,
            height,
        };
        fit_symbol(editor, viewport);
    }
}

/// Whether the symbol has anything to fit.
fn has_content(sym: &signex_library::Symbol) -> bool {
    !sym.pins.is_empty() || !sym.graphics.is_empty()
}

/// Largest scale a fit may pick: 400%, so a one-pin symbol stays a symbol.
const FIT_MAX_SCALE: f32 = signex_types::schematic::SCHEMATIC_ZOOM_100_SCALE * 4.0;
/// Margin kept clear on every side of a fit.
const FIT_MARGIN: f32 = 72.0;
/// Extra room kept clear at the top for the floating Active Bar.
pub(crate) const FIT_TOP_CLEARANCE: f32 = 56.0;

/// Fit the symbol's bounding box into `viewport`, capped at 400% and
/// centred below the floating Active Bar.
fn fit_symbol(editor: &mut SymEditor, viewport: iced::Rectangle) {
    let (min_x, min_y, max_x, max_y) = symbol_bbox(editor.primitive());
    let world_w = (max_x - min_x).max(1.0) as f32;
    let world_h = (max_y - min_y).max(1.0) as f32;
    // Symbol y points up: the box ends at `max_y`, `world_h` below it.
    let target = iced::Rectangle::new(
        iced::Point::new(min_x as f32, max_y as f32 - world_h),
        iced::Size::new(world_w, world_h),
    );
    fit_target(editor, target, viewport);
}

/// Fit the symbol-space box `target` into `viewport` and remember the fit.
fn fit_target(editor: &mut SymEditor, target: iced::Rectangle, viewport: iced::Rectangle) {
    let avail_w = (viewport.width - FIT_MARGIN * 2.0).max(1.0);
    let avail_h = (viewport.height - FIT_MARGIN * 2.0 - FIT_TOP_CLEARANCE).max(1.0);
    let camera = &mut editor.gui.camera;
    camera.scale = (avail_w / target.width)
        .min(avail_h / target.height)
        .clamp(crate::canvas::Camera::MIN_SCALE, FIT_MAX_SCALE);
    let centre_x = (target.x + target.width / 2.0) * camera.scale;
    let centre_y = (-(target.y + target.height) + target.height / 2.0) * camera.scale;
    camera.offset.x = viewport.width / 2.0 - centre_x;
    camera.offset.y = (viewport.height + FIT_TOP_CLEARANCE) / 2.0 - centre_y;
    editor.gui.fitted = Some(crate::canvas::FittedView::new(
        target,
        camera.offset,
        camera.scale,
    ));
}
