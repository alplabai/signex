//! The Bezier and dimension tools' live preview (#1267): the clicked points,
//! the curve or the dimension through the cursor, the measured value in an
//! accent tag set off above the dimension line (so it clears text beside
//! the line; DECISIONS 2026-11-19), and the hint bar at the canvas's bottom-left.

use super::super::*;
use signex_types::schematic::{
    CurveShape, CurveTool, DimensionArrows, DimensionDirection, DimensionUnits, Point, SchBezier,
    SchDimension,
};

/// Which tool the draft belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnotationDraftKind {
    Bezier,
    LinearDimension,
    AlignedDimension,
    /// An ellipse, elliptical arc or round rectangle (#1267).
    Curve(CurveTool),
}

/// The colours of the hint bar, from the UI theme tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HintInk {
    pub background: Color,
    pub border: Color,
    pub title: Color,
    pub caption: Color,
    pub accent: Color,
    pub on_accent: Color,
}

/// The annotation being placed, mirrored from the app for the overlay.
#[derive(Debug, Clone, PartialEq)]
pub struct AnnotationDraft {
    pub kind: AnnotationDraftKind,
    /// The points clicked so far.
    pub points: Vec<Point>,
    /// The hint bar's bold tool name, already in the user's language.
    pub title: String,
    /// The hint bar's caption: what the next click does.
    pub hint: String,
    /// The text the dimension will be placed with.
    pub units: DimensionUnits,
    pub precision: u8,
    pub arrows: DimensionArrows,
    /// A direction picked in Properties.
    pub direction: Option<DimensionDirection>,
    pub override_text: Option<String>,
    /// The line goes on the far side of the measured points from the cursor.
    pub flipped: bool,
    pub ink: HintInk,
}

/// Default distance of a dimension line from its points before the third
/// click sets it (mm, above the points).
const DRAFT_OFFSET_MM: f64 = -2.54;
/// Gap between the dimension line and the live tag (px).
const TAG_GAP_PX: f32 = 8.0;
const TAG_HEIGHT_PX: f32 = 16.0;
const TAG_CHAR_PX: f32 = 6.6;
const TAG_PAD_PX: f32 = 8.0;
const HINT_MARGIN_PX: f32 = 10.0;
const HINT_PAD_PX: f32 = 8.0;
const HINT_HEIGHT_PX: f32 = 26.0;
const HINT_FONT_PX: f32 = 12.0;

impl AnnotationDraft {
    /// The dimension the cursor at `cursor` would place, for a dimension
    /// draft with at least one point.
    pub fn dimension_at(&self, cursor: Point) -> Option<SchDimension> {
        let from = *self.points.first()?;
        let to = self.points.get(1).copied().unwrap_or(cursor);
        let direction = match self.kind {
            AnnotationDraftKind::Bezier | AnnotationDraftKind::Curve(_) => return None,
            AnnotationDraftKind::LinearDimension => SchDimension::linear_direction(from, to),
            AnnotationDraftKind::AlignedDimension => DimensionDirection::Aligned,
        };
        let direction = self.direction.unwrap_or(direction);
        let first_offset = if self.flipped {
            -DRAFT_OFFSET_MM
        } else {
            DRAFT_OFFSET_MM
        };
        let mut d = SchDimension::new(uuid::Uuid::nil(), from, to, first_offset, direction);
        d.units = self.units;
        d.precision = self.precision;
        d.arrows = self.arrows;
        d.override_text = self.override_text.clone();
        if self.points.len() >= 2 {
            d.offset = d.offset_on_side(cursor, self.flipped);
        }
        Some(d)
    }

    /// The curve the cursor at `cursor` would close, for a Bezier draft:
    /// the clicked points, then the cursor for every point still missing.
    pub fn bezier_at(&self, cursor: Point) -> Option<SchBezier> {
        if self.kind != AnnotationDraftKind::Bezier || self.points.is_empty() {
            return None;
        }
        let at = |i: usize| self.points.get(i).copied().unwrap_or(cursor);
        Some(SchBezier::new(
            uuid::Uuid::nil(),
            at(0),
            at(1),
            at(2),
            cursor,
        ))
    }

    /// The curve the cursor at `cursor` would lead to, for a curve draft
    /// with at least one point (the shared `CurveTool::shape`).
    pub fn curve_at(&self, cursor: Point) -> Option<CurveShape> {
        let AnnotationDraftKind::Curve(tool) = self.kind else {
            return None;
        };
        tool.shape(&self.points, cursor)
    }
}

impl SchematicCanvas<'_> {
    /// The draft's preview, drawn while its tool is armed.
    pub(in crate::canvas) fn draw_annotation_preview(
        &self,
        frame: &mut canvas::Frame,
        bounds: Rectangle,
        cursor_pos: iced::Point,
    ) {
        let Some(draft) = &self.annotation_draft else {
            return;
        };
        let cam = self.camera();
        let world = cam.screen_to_world(cursor_pos, bounds);
        let cursor = Point::new(f64::from(world.x), f64::from(world.y));
        let to_screen =
            |p: Point| cam.world_to_screen(iced::Point::new(p.x as f32, p.y as f32), bounds);
        let accent = draft.ink.accent;
        let stroke = canvas::Stroke::default().with_color(accent).with_width(1.4);
        let guide = canvas::Stroke::default()
            .with_color(Color { a: 0.5, ..accent })
            .with_width(1.0);
        for p in &draft.points {
            frame.stroke(&canvas::Path::circle(to_screen(*p), 4.0), stroke);
        }
        // Paused, nothing follows the cursor, as with the other ghosts.
        let is_dimension = matches!(
            draft.kind,
            AnnotationDraftKind::LinearDimension | AnnotationDraftKind::AlignedDimension
        );
        if self.placement_paused && is_dimension {
            draw_hint_bar(frame, bounds, draft);
            return;
        }
        if let Some(b) = draft.bezier_at(cursor) {
            let [s, c1, c2, e] = b.points().map(to_screen);
            frame.stroke(&canvas::Path::line(s, c1), guide);
            frame.stroke(&canvas::Path::line(e, c2), guide);
            let curve = canvas::Path::new(|path| {
                path.move_to(s);
                path.bezier_curve_to(c1, c2, e);
            });
            frame.stroke(&curve, stroke);
        } else if let Some(shape) = draft.curve_at(cursor) {
            let outline = shape.flatten();
            let path = canvas::Path::new(|path| {
                for (i, p) in outline.iter().enumerate() {
                    if i == 0 {
                        path.move_to(to_screen(*p));
                    } else {
                        path.line_to(to_screen(*p));
                    }
                }
                if shape.is_closed() {
                    path.close();
                }
            });
            frame.stroke(&path, stroke);
        } else if let Some(d) = draft.dimension_at(cursor) {
            self.draw_dimension_draft(frame, &d, &to_screen, draft);
        }
        draw_hint_bar(frame, bounds, draft);
    }

    fn draw_dimension_draft(
        &self,
        frame: &mut canvas::Frame,
        d: &SchDimension,
        to_screen: &dyn Fn(Point) -> iced::Point,
        draft: &AnnotationDraft,
    ) {
        let accent = draft.ink.accent;
        let stroke = canvas::Stroke::default().with_color(accent).with_width(1.4);
        let g = d.geometry();
        for [a, b] in [g.line, g.extensions[0], g.extensions[1]] {
            frame.stroke(&canvas::Path::line(to_screen(a), to_screen(b)), stroke);
        }
        for head in &g.arrows {
            let tri = canvas::Path::new(|path| {
                path.move_to(to_screen(head[0]));
                path.line_to(to_screen(head[1]));
                path.line_to(to_screen(head[2]));
                path.close();
            });
            frame.fill(&tri, accent);
        }
        // The tag sits off the line on its outer side, never on it.
        let (a, b) = (to_screen(g.line[0]), to_screen(g.line[1]));
        let mid = iced::Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let at = to_screen(g.text_at);
        let (dx, dy) = (at.x - mid.x, at.y - mid.y);
        let len = dx.hypot(dy).max(1e-3);
        let reach = TAG_GAP_PX + TAG_HEIGHT_PX / 2.0;
        let centre = iced::Point::new(mid.x + dx / len * reach, mid.y + dy / len * reach);
        let label = d.label();
        let width = label.chars().count() as f32 * TAG_CHAR_PX + 2.0 * TAG_PAD_PX;
        let chip = canvas::Path::rounded_rectangle(
            iced::Point::new(centre.x - width / 2.0, centre.y - TAG_HEIGHT_PX / 2.0),
            iced::Size::new(width, TAG_HEIGHT_PX),
            3.0_f32.into(),
        );
        frame.fill(&chip, accent);
        frame.fill_text(canvas::Text {
            content: label,
            position: centre,
            color: draft.ink.on_accent,
            size: iced::Pixels(10.0),
            font: crate::render_config::IOSEVKA,
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });
    }
}

fn hint_title_font() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Bold,
        ..signex_widgets::ui_font::regular()
    }
}

/// The hint bar's horizontal layout, from the measured text widths, so the
/// gap after the bold tool name is one pad whatever the name (#3165).
#[derive(Debug, Clone, Copy, PartialEq)]
struct HintBarLayout {
    /// Bar width (px).
    width: f32,
    /// The caption's left edge, from the bar's left edge (px).
    hint_x: f32,
}

fn hint_bar_layout(title: &str, hint: &str) -> HintBarLayout {
    use crate::dock::measure::text_width_in;
    let title_w = text_width_in(title, HINT_FONT_PX, hint_title_font());
    let hint_w = text_width_in(hint, HINT_FONT_PX, signex_widgets::ui_font::regular());
    HintBarLayout {
        width: title_w + hint_w + 3.0 * HINT_PAD_PX,
        hint_x: 2.0 * HINT_PAD_PX + title_w,
    }
}

/// The bar at the canvas's bottom-left: the tool's name, then what the next
/// click does.
fn draw_hint_bar(frame: &mut canvas::Frame, bounds: Rectangle, draft: &AnnotationDraft) {
    let HintBarLayout { width, hint_x } = hint_bar_layout(&draft.title, &draft.hint);
    let top_left = iced::Point::new(
        HINT_MARGIN_PX,
        bounds.height - HINT_MARGIN_PX - HINT_HEIGHT_PX,
    );
    let bar = canvas::Path::rounded_rectangle(
        top_left,
        iced::Size::new(width, HINT_HEIGHT_PX),
        4.0_f32.into(),
    );
    frame.fill(&bar, draft.ink.background);
    frame.stroke(
        &bar,
        canvas::Stroke::default()
            .with_color(draft.ink.border)
            .with_width(1.0),
    );
    let y = top_left.y + HINT_HEIGHT_PX / 2.0;
    frame.fill_text(canvas::Text {
        content: draft.title.clone(),
        position: iced::Point::new(top_left.x + HINT_PAD_PX, y),
        color: draft.ink.title,
        size: iced::Pixels(HINT_FONT_PX),
        font: hint_title_font(),
        align_y: iced::alignment::Vertical::Center,
        ..canvas::Text::default()
    });
    frame.fill_text(canvas::Text {
        content: draft.hint.clone(),
        position: iced::Point::new(top_left.x + hint_x, y),
        color: draft.ink.caption,
        size: iced::Pixels(HINT_FONT_PX),
        font: signex_widgets::ui_font::regular(),
        align_y: iced::alignment::Vertical::Center,
        ..canvas::Text::default()
    });
}

#[cfg(test)]
mod hint_bar_tests {
    use super::*;
    use crate::dock::measure::text_width_in;

    const HINT: &str = "click the second point · Esc cancels";

    /// #3165: the caption starts one pad after the bold tool name as drawn,
    /// for short and long names alike. The layout reads no theme colour, so
    /// the gap is the same in Light and Dark.
    #[test]
    fn the_hint_starts_one_pad_after_the_bold_title() {
        for title in [
            "Linear dimension",
            "Aligned dimension",
            "Bezier",
            "WWWWMMMM",
            "iiii",
        ] {
            let layout = hint_bar_layout(title, HINT);
            let title_end = HINT_PAD_PX + text_width_in(title, HINT_FONT_PX, hint_title_font());
            let gap = layout.hint_x - title_end;
            assert!((gap - HINT_PAD_PX).abs() < 0.01, "{title}: gap {gap}");
            let hint_w = text_width_in(HINT, HINT_FONT_PX, signex_widgets::ui_font::regular());
            let right_pad = layout.width - layout.hint_x - hint_w;
            assert!(
                (right_pad - HINT_PAD_PX).abs() < 0.01,
                "{title}: right pad {right_pad}"
            );
        }
    }

    /// The title is measured in its bold face, which is wider than the
    /// regular face the caption uses.
    #[test]
    fn the_title_is_measured_bold() {
        let title = "Linear dimension";
        let bold = text_width_in(title, HINT_FONT_PX, hint_title_font());
        let regular = text_width_in(title, HINT_FONT_PX, signex_widgets::ui_font::regular());
        assert!(bold > regular, "bold {bold} vs regular {regular}");
        assert_eq!(
            hint_bar_layout(title, HINT).hint_x,
            2.0 * HINT_PAD_PX + bold
        );
    }
}
