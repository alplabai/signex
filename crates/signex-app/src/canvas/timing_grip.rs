//! The scale grip of a selected timing diagram (#3522, mockup #m231): one
//! accent square at the bottom-right corner of its box. A drag scales the
//! diagram about its top-left corner, which stays; the drop is one edit and
//! one undo step (`TimingMsg::ScaleDropped`), as an image handle's is
//! (`image_grip.rs`). A locked diagram has no grip.

use super::*;
use signex_types::schematic::{
    SchDrawing, SchTimingDiagram, SelectedKind, TIMING_SCALE_MAX_PERCENT, TIMING_SCALE_MIN_PERCENT,
};

/// How near (screen px) a press must land to the grip to take it.
pub(in crate::canvas) const TIMING_GRIP_HIT_PX: f32 = 7.0;
/// Half the side of the grip square, screen px.
const GRIP_HALF_PX: f32 = 6.0;
/// The outline of the box a drag would give, screen px.
const DRAG_LINE_PX: f32 = 1.2;

/// A grip drag in flight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimingScaleDrag {
    pub diagram: uuid::Uuid,
    /// The box's top-left corner, which stays, world mm.
    anchor: (f64, f64),
    /// The drawn box's width and height when the drag began, mm.
    from_size: (f64, f64),
    from_percent: u16,
    /// The scale the drag has now.
    pub percent: u16,
}

impl TimingScaleDrag {
    /// Follow the cursor at `world` (mm).
    pub(in crate::canvas) fn follow(&mut self, world: (f64, f64)) {
        self.percent = scale_at(self.anchor, self.from_size, self.from_percent, world);
    }

    /// The box the drag gives: top-left and bottom-right, world mm.
    pub(in crate::canvas) fn now_box(&self) -> ((f64, f64), (f64, f64)) {
        let k = f64::from(self.percent) / f64::from(self.from_percent.max(1));
        let (w, h) = (self.from_size.0 * k, self.from_size.1 * k);
        (self.anchor, (self.anchor.0 + w, self.anchor.1 + h))
    }

    /// What the release does: one edit when the scale changed, else
    /// nothing.
    pub(in crate::canvas) fn dropped(self) -> canvas::Action<Message> {
        if self.percent == self.from_percent {
            return canvas::Action::capture();
        }
        canvas::Action::publish(Message::from(crate::app::TimingMsg::ScaleDropped {
            id: self.diagram,
            scale_percent: self.percent,
        }))
    }
}

/// The scale that puts the box's bottom-right corner at `world`: the
/// cursor's reach along the box's diagonal, from its top-left `anchor`,
/// times `from_percent`, in whole percent within the scale range.
pub(in crate::canvas) fn scale_at(
    anchor: (f64, f64),
    from_size: (f64, f64),
    from_percent: u16,
    world: (f64, f64),
) -> u16 {
    let (w, h) = from_size;
    let diagonal = w * w + h * h;
    if !(diagonal.is_finite() && diagonal > 0.0) {
        return from_percent;
    }
    let reach = ((world.0 - anchor.0) * w + (world.1 - anchor.1) * h) / diagonal;
    let percent = (f64::from(from_percent) * reach).round();
    let (lo, hi) = (
        f64::from(TIMING_SCALE_MIN_PERCENT),
        f64::from(TIMING_SCALE_MAX_PERCENT),
    );
    if percent.is_finite() {
        percent.clamp(lo, hi) as u16
    } else {
        from_percent
    }
}

/// The selected, unlocked timing diagrams of `sheet`.
pub(in crate::canvas) fn selected_timing_diagrams<'s>(
    sheet: &'s signex_types::schematic::SchematicSheet,
    selected: &'s [signex_types::schematic::SelectedItem],
) -> impl Iterator<Item = &'s SchTimingDiagram> {
    selected
        .iter()
        .filter(|item| item.kind == SelectedKind::Drawing)
        .filter_map(|item| sheet.drawings.iter().find(|d| d.uuid() == item.uuid))
        .filter_map(|drawing| match drawing {
            SchDrawing::TimingDiagram(diagram) if !diagram.locked => Some(diagram),
            _ => None,
        })
}

impl SchematicCanvas<'_> {
    /// The drawn box of `diagram`, top-left and bottom-right, world mm.
    fn timing_box(&self, diagram: &SchTimingDiagram) -> ((f64, f64), (f64, f64)) {
        let (lo, hi) = self.timing_placement(diagram).bounds();
        ((lo[0], lo[1]), (hi[0], hi[1]))
    }

    /// The drag a press at the screen point `at` starts, if it lands on the
    /// grip of a selected diagram; the nearest grip wins.
    pub(in crate::canvas) fn timing_grip_at(
        &self,
        at: iced::Point,
        bounds: Rectangle,
    ) -> Option<TimingScaleDrag> {
        let sheet = self.active_snapshot()?;
        let camera = self.camera();
        let mut best: Option<(f32, TimingScaleDrag)> = None;
        for diagram in selected_timing_diagrams(sheet, &self.selected) {
            let (lo, hi) = self.timing_box(diagram);
            let grip = camera.world_to_screen(iced::Point::new(hi.0 as f32, hi.1 as f32), bounds);
            let distance = (grip.x - at.x).hypot(grip.y - at.y);
            if distance <= TIMING_GRIP_HIT_PX && best.is_none_or(|(d, _)| distance < d) {
                let drag = TimingScaleDrag {
                    diagram: diagram.uuid,
                    anchor: lo,
                    from_size: (hi.0 - lo.0, hi.1 - lo.1),
                    from_percent: diagram.scale_percent,
                    percent: diagram.scale_percent,
                };
                best = Some((distance, drag));
            }
        }
        best.map(|(_, drag)| drag)
    }

    /// Follow the cursor while the grip is held.
    pub(in crate::canvas) fn update_timing_drag(
        &self,
        state: &mut CanvasState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let drag = state.timing_drag.as_mut()?;
        let at = cursor.position_in(bounds)?;
        let world = self.camera().screen_to_world(at, bounds);
        drag.follow((f64::from(world.x), f64::from(world.y)));
        let event = CanvasEvent::CursorAt {
            x: world.x,
            y: world.y,
            zoom_pct: self.camera().zoom_percent(),
        };
        Some(canvas::Action::publish(Message::CanvasEvent(event)).and_capture())
    }

    /// The grip of every selected, unlocked diagram, and the box a held
    /// grip gives.
    pub(in crate::canvas) fn draw_timing_grips(
        &self,
        frame: &mut canvas::Frame,
        state: &CanvasState,
        sheet: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
        bounds: Rectangle,
    ) {
        let Some(sheet) = sheet else {
            return;
        };
        let held = state.timing_drag;
        for diagram in selected_timing_diagrams(sheet, &self.selected) {
            let corner = match held.filter(|drag| drag.diagram == diagram.uuid) {
                Some(drag) => {
                    let (lo, hi) = drag.now_box();
                    self.draw_timing_drag_box(frame, lo, hi, bounds);
                    hi
                }
                None => self.timing_box(diagram).1,
            };
            self.draw_timing_grip(frame, corner, bounds);
        }
    }

    fn draw_timing_drag_box(
        &self,
        frame: &mut canvas::Frame,
        lo: (f64, f64),
        hi: (f64, f64),
        bounds: Rectangle,
    ) {
        let cam = self.camera();
        let a = cam.world_to_screen(iced::Point::new(lo.0 as f32, lo.1 as f32), bounds);
        let b = cam.world_to_screen(iced::Point::new(hi.0 as f32, hi.1 as f32), bounds);
        let rect = canvas::Path::rectangle(a, iced::Size::new(b.x - a.x, b.y - a.y));
        frame.stroke(
            &rect,
            canvas::Stroke::default()
                .with_color(self.handle_ink())
                .with_width(DRAG_LINE_PX),
        );
    }

    /// The accent square with the paper outline, as #m231 draws it.
    fn draw_timing_grip(&self, frame: &mut canvas::Frame, corner: (f64, f64), bounds: Rectangle) {
        let at = self
            .camera()
            .world_to_screen(iced::Point::new(corner.0 as f32, corner.1 as f32), bounds);
        let square = canvas::Path::rectangle(
            iced::Point::new(at.x - GRIP_HALF_PX, at.y - GRIP_HALF_PX),
            iced::Size::new(2.0 * GRIP_HALF_PX, 2.0 * GRIP_HALF_PX),
        );
        frame.fill(&square, self.handle_ink());
        let paper = crate::render_config::to_iced(&self.prefs.canvas_colors.paper);
        frame.stroke(
            &square,
            canvas::Stroke::default().with_color(paper).with_width(1.0),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drag() -> TimingScaleDrag {
        TimingScaleDrag {
            diagram: uuid::Uuid::from_u128(0x3522),
            anchor: (10.0, 20.0),
            from_size: (40.0, 10.0),
            from_percent: 100,
            percent: 100,
        }
    }

    #[test]
    fn the_scale_follows_the_corner_along_the_diagonal() {
        let mut held = drag();
        held.follow((70.0, 35.0));
        assert_eq!(held.percent, 150, "the corner at 1.5 times the box");
        assert_eq!(held.now_box(), ((10.0, 20.0), (70.0, 35.0)));
        held.follow((70.0, 20.0));
        assert_eq!(held.percent, 141, "projected on the diagonal");
        held.follow((-100.0, -100.0));
        assert_eq!(held.percent, TIMING_SCALE_MIN_PERCENT);
        held.follow((1e6, 1e6));
        assert_eq!(held.percent, TIMING_SCALE_MAX_PERCENT);
        assert_eq!(scale_at((0.0, 0.0), (0.0, 0.0), 120, (5.0, 5.0)), 120);
    }

    /// The release is one edit, `TimingMsg::ScaleDropped`; a release at the
    /// scale the drag began with sends nothing.
    #[test]
    fn the_release_sends_one_edit_only_when_the_scale_moved() {
        let still = drag().dropped().into_inner().0;
        assert!(still.is_none(), "{still:?}");
        let mut held = drag();
        held.follow((90.0, 40.0));
        let sent = held.dropped().into_inner().0;
        assert!(
            matches!(
                sent,
                Some(Message::Edit(crate::app::EditMsg::Timing(
                    crate::app::TimingMsg::ScaleDropped {
                        scale_percent: 200,
                        ..
                    }
                )))
            ),
            "{sent:?}"
        );
    }
}
