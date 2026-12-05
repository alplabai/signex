//! The Renumber Pads overlay (mockup row 220). Click mode: pads not done
//! are dimmed, done pads are ticked, the pad under the cursor gets a dashed
//! outline and a "next: N" tag follows the cursor. Re-enumerate: each pad
//! that changes is tagged "old → new" and the order is a dashed path through
//! the pads.

use iced::widget::canvas::{self, LineDash, Path, Stroke};
use iced::{Color, Point, Size};

use super::super::{FootprintCanvas, FootprintCanvasState};
use super::graphite::board_ink;
use crate::library::editor::footprint::renumber::RenumberMode;
use crate::library::editor::footprint::state::EditorPad;

const DASHES: &[f32] = &[5.0, 3.0];
const TAG_TEXT_PX: f32 = 11.0;

fn dashed(colour: Color) -> Stroke<'static> {
    Stroke {
        line_dash: LineDash {
            segments: DASHES,
            offset: 0,
        },
        ..Stroke::default().with_width(1.5).with_color(colour)
    }
}

impl FootprintCanvas<'_> {
    pub(in crate::library::editor::footprint::canvas) fn draw_renumber_overlay(
        &self,
        frame: &mut canvas::Frame,
        cstate: &FootprintCanvasState,
    ) {
        let Some(session) = self.state.renumber.as_deref() else {
            return;
        };
        match session.mode {
            RenumberMode::Click => self.draw_click_overlay(frame, cstate),
            RenumberMode::Reenumerate => {
                let selected = self.state.selected_pad_indices(self.content);
                let preview = session.preview(&self.content.pads, &selected);
                let centres: Vec<Point> = preview
                    .path
                    .iter()
                    .filter_map(|&i| self.content.pads.get(i))
                    .map(|p| cstate.world_to_screen(p.position_mm))
                    .collect();
                let done = board_ink().renumber_done;
                for pair in centres.windows(2) {
                    frame.stroke(&Path::line(pair[0], pair[1]), dashed(done));
                }
                for row in &preview.rows {
                    if let Some(pad) = self.content.pads.get(row.pad) {
                        let at = cstate.world_to_screen(pad.position_mm);
                        let text = format!("{} \u{2192} {}", row.before, row.after);
                        draw_tag(frame, Point::new(at.x, at.y + 12.0), &text, true);
                    }
                }
            }
        }
    }

    fn draw_click_overlay(&self, frame: &mut canvas::Frame, cstate: &FootprintCanvasState) {
        let Some(session) = self.state.renumber.as_deref() else {
            return;
        };
        let hovered = self
            .state
            .cursor_mm
            .and_then(|(x, y)| self.state.pad_at(self.content, x, y));
        let ink = board_ink();
        for (idx, pad) in self.content.pads.iter().enumerate() {
            let rect = pad_rect(cstate, pad);
            if session.is_done_at(pad.position_mm) {
                draw_tick(frame, rect);
            } else {
                frame.fill_rectangle(rect.0, rect.1, ink.renumber_dim);
                if hovered == Some(idx) {
                    frame.stroke(
                        &Path::rectangle(rect.0, rect.1),
                        dashed(ink.renumber_ink),
                    );
                }
            }
        }
        if let (Some(next), Some(cursor)) = (session.next_label(), self.state.cursor_mm) {
            let at = cstate.world_to_screen(cursor);
            let text = format!("next: {next}");
            draw_tag(frame, Point::new(at.x + 14.0, at.y + 18.0), &text, false);
        }
    }
}

/// The pad's bounding box on screen: top-left corner and size.
fn pad_rect(cstate: &FootprintCanvasState, pad: &EditorPad) -> (Point, Size) {
    let (x0, y0, x1, y1) = pad.rotated_aabb_mm();
    let a = cstate.world_to_screen((x0, y0));
    let b = cstate.world_to_screen((x1, y1));
    (
        Point::new(a.x.min(b.x), a.y.min(b.y)),
        Size::new((b.x - a.x).abs(), (b.y - a.y).abs()),
    )
}

/// A check mark at the top-right corner of a pad.
fn draw_tick(frame: &mut canvas::Frame, rect: (Point, Size)) {
    let (corner, size) = rect;
    let unit = (size.width.min(size.height) * 0.3).clamp(3.0, 8.0);
    let from = Point::new(corner.x + size.width - unit * 1.8, corner.y + unit);
    let mid = Point::new(from.x + unit * 0.6, from.y + unit * 0.7);
    let to = Point::new(mid.x + unit * 1.1, mid.y - unit * 1.2);
    let path = Path::new(|b| {
        b.move_to(from);
        b.line_to(mid);
        b.line_to(to);
    });
    let done = board_ink().renumber_done;
    frame.stroke(&path, Stroke::default().with_width(2.0).with_color(done));
}

/// A small label box with its top-left corner at `at` (centred when `centred`).
fn draw_tag(frame: &mut canvas::Frame, at: Point, text: &str, centred: bool) {
    let width = text.chars().count() as f32 * TAG_TEXT_PX * 0.62 + 8.0;
    let height = TAG_TEXT_PX + 6.0;
    let left = if centred { at.x - width / 2.0 } else { at.x };
    let ink = board_ink();
    frame.fill_rectangle(
        Point::new(left, at.y),
        Size::new(width, height),
        ink.renumber_tag_fill,
    );
    frame.stroke_rectangle(
        Point::new(left, at.y),
        Size::new(width, height),
        Stroke::default()
            .with_width(1.0)
            .with_color(ink.renumber_ink),
    );
    frame.fill_text(canvas::Text {
        content: text.to_string(),
        position: Point::new(left + 4.0, at.y + 3.0),
        size: TAG_TEXT_PX.into(),
        color: ink.renumber_ink,
        ..canvas::Text::default()
    });
}
