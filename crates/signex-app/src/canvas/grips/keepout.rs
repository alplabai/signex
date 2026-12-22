//! The grips of the picked sheet keepout (#4142). A keepout is a project
//! rule, not a sheet object: the canvas finds the picked one among its marks
//! (the keepout area in `PICKED_KEEPOUT_TONE`,
//! `app/schematic_layout/keepout_pick.rs`), drags it placed on the sheet and
//! drops its area; the app measures that from the inner border again.

use iced::Rectangle;
use iced::widget::canvas;
use signex_types::project::Keepout;
use signex_types::schematic::{Aabb, Point as SheetPoint, SchematicSheet, ShapeGrip};

use super::{GripDrag, GripDrop, GripMove, Grippable, Held};
use crate::app::schematic_layout::PICKED_KEEPOUT_TONE;
use crate::canvas::SchematicCanvas;
use crate::canvas_marks::{MarkInput, MarkKind};
use crate::extension::points::MarkAnchor;

/// The picked keepout placed on the sheet: `x`, `y` in sheet mm, not from
/// the inner border.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::canvas) struct PlacedKeepout(Keepout);

impl PlacedKeepout {
    /// The keepout `mark` shows, when it is the picked keepout's mark. Only
    /// the picked keepout is a host Area mark in the picked tone; the test
    /// `the_picked_keepout_is_the_only_area_mark_in_the_picked_tone` pins it.
    fn of_mark(mark: &MarkInput) -> Option<Self> {
        let (MarkAnchor::Point { x_mm, y_mm }, MarkKind::Area { w_mm, h_mm }) =
            (&mark.anchor, &mark.kind)
        else {
            return None;
        };
        (mark.tone == PICKED_KEEPOUT_TONE).then(|| {
            Self(Keepout {
                name: String::new(),
                x: *x_mm,
                y: *y_mm,
                w: *w_mm,
                h: *h_mm,
                unknown: Default::default(),
            })
        })
    }

    /// The keepout's mark, as the marks layer draws the picked one.
    fn mark(&self) -> MarkInput {
        let k = &self.0;
        MarkInput {
            anchor: MarkAnchor::Point {
                x_mm: k.x,
                y_mm: k.y,
            },
            kind: MarkKind::Area {
                w_mm: k.w,
                h_mm: k.h,
            },
            tone: PICKED_KEEPOUT_TONE,
        }
    }
}

impl Grippable for PlacedKeepout {
    type Grip = ShapeGrip;

    /// One keepout is picked at a time, so no id tells it apart.
    fn id(&self) -> uuid::Uuid {
        uuid::Uuid::nil()
    }

    fn grips(&self) -> Vec<(ShapeGrip, SheetPoint)> {
        self.0.grips()
    }

    fn dragged(&self, grip: ShapeGrip, to: SheetPoint, grid_mm: f64) -> Self {
        Self(self.0.resized_by_grip(grip, to, grid_mm))
    }

    /// Nothing of the sheet: the drag draws the keepout's mark instead
    /// (`draw_keepout_grips`).
    fn preview(&self) -> SchematicSheet {
        SchematicSheet::default()
    }

    /// The area as the drag left it: a keepout rule is written whole.
    fn dropped(moved: GripMove<Self>) -> GripDrop {
        let k = moved.now.0;
        GripDrop::Keepout(Aabb::new(k.x, k.y, k.x + k.w, k.y + k.h))
    }

    fn held(drag: &GripDrag) -> Option<&Held<Self>> {
        match drag {
            GripDrag::Keepout(held) => Some(held),
            _ => None,
        }
    }
}

impl SchematicCanvas<'_> {
    /// The picked keepout among this frame's marks.
    pub(in crate::canvas) fn picked_keepout(&self) -> Option<PlacedKeepout> {
        let layer = self.marks.as_ref()?;
        layer.inputs.iter().find_map(PlacedKeepout::of_mark)
    }

    /// The picked keepout's grips; while one is held, the keepout as the
    /// drag makes it, drawn as its mark, with its grips where they now sit.
    pub(in crate::canvas) fn draw_keepout_grips(
        &self,
        frame: &mut canvas::Frame,
        drag: Option<&GripDrag>,
        bounds: Rectangle,
    ) {
        let Some(picked) = self.picked_keepout() else {
            return;
        };
        let shown = match drag.and_then(PlacedKeepout::held) {
            Some(held) => {
                self.draw_keepout_mark(frame, &held.now, bounds);
                &held.now
            }
            None => &picked,
        };
        for (_, p) in shown.grips() {
            self.draw_grip_square(frame, (p.x, p.y), bounds);
        }
    }

    fn draw_keepout_mark(
        &self,
        frame: &mut canvas::Frame,
        keepout: &PlacedKeepout,
        bounds: Rectangle,
    ) {
        let Some(layer) = self.marks.as_ref() else {
            return;
        };
        let to_screen = |x: f64, y: f64| self.grip_screen(SheetPoint::new(x, y), bounds);
        let marks = [keepout.mark()];
        let placed = crate::canvas_marks::place(&marks, |_| None, to_screen, &layer.ink);
        crate::canvas_marks::draw(frame, &placed);
    }
}
