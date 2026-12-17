//! Where auto-pan stops on a sheet (#3845; DECISIONS 2026-12-11, refining
//! the #3496 row): one paper width beyond the inner border on the left and
//! right, one paper height above and below it. Per axis, so the other axis
//! keeps panning; a view already past the limit (a hand pan took it there)
//! pans only back toward the sheet. Hand pan and zoom are not limited, and
//! the board, footprint and symbol canvases are not either.

use signex_types::schematic::Aabb;

use crate::app::Signex;
use crate::canvas::CanvasSlot;

/// The rectangle auto-pan keeps the view inside: `border` grown by the
/// paper's width (`paper.0`) left and right and its height (`paper.1`)
/// above and below, in sheet mm.
#[must_use]
pub(crate) fn pan_limit(border: &Aabb, paper: (f64, f64)) -> Aabb {
    Aabb {
        min_x: border.min_x - paper.0,
        min_y: border.min_y - paper.1,
        max_x: border.max_x + paper.0,
        max_y: border.max_y + paper.1,
    }
}

/// The edge pan step `step` (canvas px the sheet moves by on screen, as
/// `CanvasSlot::pan_view` takes it) cut so the view `view` (sheet mm) does
/// not pass `limit` at `scale` px per mm.
#[must_use]
pub(crate) fn limit_sheet_pan(
    view: &Aabb,
    limit: &Aabb,
    scale: f32,
    (dx, dy): (f32, f32),
) -> (f32, f32) {
    let scale = f64::from(scale);
    (
        limit_axis(
            (view.min_x, view.max_x),
            (limit.min_x, limit.max_x),
            scale,
            dx,
        ),
        limit_axis(
            (view.min_y, view.max_y),
            (limit.min_y, limit.max_y),
            scale,
            dy,
        ),
    )
}

/// One axis of [`limit_sheet_pan`]. A step of `step` px moves the view by
/// `-step / scale` mm, so a negative step shows more of the high side.
fn limit_axis((lo, hi): (f64, f64), (min, max): (f64, f64), scale: f64, step: f32) -> f32 {
    if step == 0.0 || scale <= 0.0 {
        return step;
    }
    let travel = -f64::from(step) / scale;
    let allowed = if travel > 0.0 {
        travel.min((max - hi).max(0.0))
    } else {
        travel.max((min - lo).min(0.0))
    };
    (-allowed * scale) as f32
}

/// What `canvas`, `size` canvas px, shows of its sheet, in sheet mm.
#[must_use]
pub(crate) fn sheet_view(canvas: &CanvasSlot, size: iced::Size) -> Aabb {
    let top_left = canvas.screen_to_world(iced::Point::ORIGIN);
    let bottom_right = canvas.screen_to_world(iced::Point::new(size.width, size.height));
    Aabb::new(
        f64::from(top_left.x),
        f64::from(top_left.y),
        f64::from(bottom_right.x),
        f64::from(bottom_right.y),
    )
}

impl Signex {
    /// The auto-pan limit of the active sheet; `None` without one. A sheet
    /// that draws no border is limited around its paper.
    pub(crate) fn sheet_pan_limit(&self) -> Option<Aabb> {
        let path = self.document_state.active_path.as_deref()?;
        let paper = self.document_state.engines.get(path)?.document().paper_mm();
        // The border measured with the sheet's cue, else read now.
        let border = match self.measured_sheet_border(path) {
            Some(measured) => measured,
            None => self.sheet_inner_border(path),
        };
        let border = border.unwrap_or(Aabb::new(0.0, 0.0, paper.0, paper.1));
        Some(pan_limit(&border, paper))
    }

    /// The edge pan step `step` (toward the edge the pointer is at, as
    /// `edge_step` gives it) on the active sheet, a canvas `size` px big,
    /// cut at its pan limit; `None` when nothing of it is left to pan.
    pub(super) fn sheet_limited_step(
        &self,
        size: iced::Size,
        (x, y): (f32, f32),
    ) -> Option<(f32, f32)> {
        let Some(limit) = self.sheet_pan_limit() else {
            return Some((x, y));
        };
        let canvas = self.interaction_state.active_canvas();
        let view = sheet_view(canvas, size);
        let (_, _, scale) = canvas.live_camera();
        // The view moves the other way: at the right edge the sheet moves
        // left on screen.
        let (dx, dy) = limit_sheet_pan(&view, &limit, scale, (-x, -y));
        ((dx, dy) != (0.0, 0.0)).then_some((-dx, -dy))
    }
}
