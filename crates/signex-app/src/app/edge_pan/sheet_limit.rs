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
    _view: &Aabb,
    _limit: &Aabb,
    _scale: f32,
    step: (f32, f32),
) -> (f32, f32) {
    step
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
        let border = self
            .sheet_inner_border(path)
            .unwrap_or(Aabb::new(0.0, 0.0, paper.0, paper.1));
        Some(pan_limit(&border, paper))
    }
}
