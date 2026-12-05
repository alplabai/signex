//! Timing diagrams on the canvas (#3522, mockup #m231): a layer of their
//! own over the circuit and the images above it, so a diagram is always
//! above the circuit (Q-S6) whatever its place in the drawing list. Each is
//! the drawing the app's timing slice made in a task (`app/timing/`), placed
//! by `signex_output::timing::TimingPlacement`, the export's own placement:
//! the frame, the diagram, and the caption in the band at its foot. Until
//! the first drawing lands a dashed placeholder stands in; a source that no
//! longer reads shows its last good drawing greyed. The prefs hand over the
//! drawings of this canvas's own sheet only (`SheetTimings`): a copied sheet
//! holds the same diagram ids. Drawn every frame, as the images are; a
//! diagram off screen is skipped.

use iced::advanced::graphics::geometry::Renderer as GeometryRenderer;
use signex_notebook::note::{NoteDrawing, NotePaint, NoteShapeKind};
use signex_output::timing::{CAPTION_BAND_EM, TimingDrawing, TimingPlacement};
use signex_types::schematic::SchTimingDiagram;

use super::super::*;

/// Dash and gap of the placeholder's outline, screen px.
const PLACEHOLDER_DASH_PX: [f32; 2] = [6.0, 4.0];
/// The placeholder's outline, screen px.
const PLACEHOLDER_LINE_PX: f32 = 1.2;
/// The placeholder of a diagram with no stored size, mm at 100 %.
const PLACEHOLDER_MM: (f64, f64) = (40.0, 12.0);
/// The caption's text size, in text ems.
const CAPTION_EM: f64 = 0.8;
/// A caption smaller than this on screen is not drawn, px.
const CAPTION_MIN_PX: f32 = 5.0;
/// The thinnest line a diagram draws, screen px.
const MIN_LINE_PX: f32 = 0.6;

/// Where one diagram sits and how high its caption band is, mm at 100 %.
struct Placed {
    placement: TimingPlacement,
    band_mm: f64,
}

impl SchematicCanvas<'_> {
    /// The timing diagrams of `sheet`; `None` when it has none.
    pub(in crate::canvas) fn draw_timing_diagrams(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        sheet: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
    ) -> Option<canvas::Geometry> {
        let sheet = sheet?;
        sheet.timing_diagrams().next()?;
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        self.paint_timing_diagrams(&mut frame, bounds, sheet);
        Some(frame.into_geometry())
    }

    /// The diagrams' draw calls. Generic over the renderer so a test can
    /// read the meshes back without a GPU.
    pub(in crate::canvas) fn paint_timing_diagrams<R: GeometryRenderer>(
        &self,
        frame: &mut canvas::Frame<R>,
        bounds: Rectangle,
        sheet: &crate::schematic_runtime::SchematicRenderSnapshot,
    ) {
        let cam = self.camera().clone();
        let renders = self.prefs.timing;
        let quiet = renders
            .and_then(|r| r.palette())
            .map_or(self.prefs.graphite.line_strong, |p| rgba(p.ink4));
        let em_mm = self.prefs.schematic_defaults.placed_text_mm();
        for diagram in sheet.timing_diagrams() {
            let shown = self.shown_timing(diagram);
            let placed = Placed {
                placement: self.timing_placement(diagram),
                band_mm: shown.map_or(CAPTION_BAND_EM * em_mm, |drawn| drawn.band_mm),
            };
            if !on_screen(&cam, bounds, &placed.placement) {
                continue;
            }
            match shown {
                Some(drawn) => {
                    paint_drawing(frame, &cam, bounds, &placed.placement, &drawn.drawing);
                    if let Some(renders) = renders {
                        let at = (&cam, bounds, &placed.placement);
                        let id = diagram.uuid;
                        super::timing_lanes::paint_lane_marks(frame, at, drawn, renders, id);
                    }
                }
                None => paint_placeholder(frame, &cam, bounds, &placed.placement, quiet),
            }
            if let Some(caption) = renders.and_then(|r| r.caption(diagram.uuid)) {
                paint_caption(frame, &cam, bounds, &placed, caption, quiet);
            }
        }
    }

    /// The drawing the canvas shows for `diagram`, once one landed.
    fn shown_timing(&self, diagram: &SchTimingDiagram) -> Option<&TimingDrawing> {
        self.prefs.timing?.get(diagram.uuid)?.drawing()
    }

    /// Where `diagram` is drawn: at its drawing's size once one landed,
    /// else at its placeholder's. The grip sits on this box's corner.
    pub(in crate::canvas) fn timing_placement(
        &self,
        diagram: &SchTimingDiagram,
    ) -> TimingPlacement {
        let size = self.shown_timing(diagram).map_or_else(
            || placeholder_size(diagram),
            |drawn| size_of(&drawn.drawing),
        );
        TimingPlacement::of(diagram, size)
    }
}

/// A drawing's straight RGBA bytes: the palette the app's task drew in, so
/// no colour is chosen here.
pub(super) fn rgba(c: [u8; 4]) -> Color {
    let [r, g, b, a] = c.map(|v| f32::from(v) / 255.0);
    Color { r, g, b, a }
}

fn size_of(drawing: &NoteDrawing) -> (f64, f64) {
    (drawing.width_mm, drawing.height_mm)
}

/// The stored size, or a default box when none is stored yet.
fn placeholder_size(diagram: &SchTimingDiagram) -> (f64, f64) {
    let [w, h] = diagram.size_mm;
    if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
        (w, h)
    } else {
        PLACEHOLDER_MM
    }
}

pub(super) fn to_screen(
    cam: &Camera,
    bounds: Rectangle,
    placement: &TimingPlacement,
    p: [f64; 2],
) -> iced::Point {
    let [x, y] = placement.to_sheet(p);
    cam.world_to_screen(iced::Point::new(x as f32, y as f32), bounds)
}

/// Whether the placed box meets the canvas.
fn on_screen(cam: &Camera, bounds: Rectangle, placement: &TimingPlacement) -> bool {
    let (lo, hi) = placement.bounds();
    let a = cam.world_to_screen(iced::Point::new(lo[0] as f32, lo[1] as f32), bounds);
    let b = cam.world_to_screen(iced::Point::new(hi[0] as f32, hi[1] as f32), bounds);
    let rect = Rectangle::new(a, iced::Size::new((b.x - a.x).abs(), (b.y - a.y).abs()));
    rect.intersects(&Rectangle::with_size(bounds.size()))
}

/// Every shape of `drawing`: a fill as one path of all its contours, a
/// stroke as its polylines.
fn paint_drawing<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    cam: &Camera,
    bounds: Rectangle,
    placement: &TimingPlacement,
    drawing: &NoteDrawing,
) {
    for shape in &drawing.shapes {
        let color = match shape.paint {
            NotePaint::Rgba(c) => rgba(c),
            NotePaint::Ink => Color::BLACK,
        };
        let contours = shape.contours();
        let path = canvas::Path::new(|b| {
            for contour in &contours {
                let mut points = contour
                    .iter()
                    .map(|p| to_screen(cam, bounds, placement, *p));
                if let Some(first) = points.next() {
                    b.move_to(first);
                    points.for_each(|p| b.line_to(p));
                }
                if matches!(shape.kind, NoteShapeKind::Fill { .. }) {
                    b.close();
                }
            }
        });
        match shape.kind {
            NoteShapeKind::Fill { even_odd } => {
                let mut fill = canvas::Fill::from(color);
                if even_odd {
                    fill.rule = canvas::fill::Rule::EvenOdd;
                }
                frame.fill(&path, fill);
            }
            NoteShapeKind::Stroke { width_mm } => {
                let px = (width_mm * placement.scale()) as f32 * cam.scale;
                frame.stroke(
                    &path,
                    canvas::Stroke::default()
                        .with_color(color)
                        .with_width(px.max(MIN_LINE_PX)),
                );
            }
        }
    }
}

/// A dashed box at the diagram's place, before its first drawing lands.
fn paint_placeholder<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    cam: &Camera,
    bounds: Rectangle,
    placement: &TimingPlacement,
    ink: Color,
) {
    let (lo, hi) = placement.bounds();
    let a = cam.world_to_screen(iced::Point::new(lo[0] as f32, lo[1] as f32), bounds);
    let b = cam.world_to_screen(iced::Point::new(hi[0] as f32, hi[1] as f32), bounds);
    let mut outline = canvas::Stroke::default()
        .with_color(ink)
        .with_width(PLACEHOLDER_LINE_PX);
    outline.line_dash = canvas::LineDash {
        segments: &PLACEHOLDER_DASH_PX,
        offset: 0,
    };
    let rect = canvas::Path::rectangle(a, iced::Size::new(b.x - a.x, b.y - a.y));
    frame.stroke(&rect, outline);
}

/// The caption in the band at the foot of the frame, turned with it.
fn paint_caption<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    cam: &Camera,
    bounds: Rectangle,
    placed: &Placed,
    caption: &str,
    ink: Color,
) {
    let placement = &placed.placement;
    let em_mm = placed.band_mm / CAPTION_BAND_EM;
    let size_px = (CAPTION_EM * em_mm * placement.scale()) as f32 * cam.scale;
    if size_px < CAPTION_MIN_PX {
        return;
    }
    let local = band_anchor(placement, placed.band_mm, em_mm);
    let at = to_screen(cam, bounds, placement, local);
    let angle = f32::from(placement.rotation()) * std::f32::consts::FRAC_PI_2;
    frame.with_save(|frame| {
        frame.translate(iced::Vector::new(at.x, at.y));
        frame.rotate(angle);
        frame.fill_text(canvas::Text {
            content: caption.to_string(),
            position: iced::Point::ORIGIN,
            color: ink,
            size: iced::Pixels(size_px),
            align_y: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });
    });
}

/// The caption's anchor in drawing mm: half an em in from the frame's left
/// edge, half way down the band.
fn band_anchor(placement: &TimingPlacement, band_mm: f64, em_mm: f64) -> [f64; 2] {
    let (lo, hi) = placement.bounds();
    let k = placement.scale().max(f64::MIN_POSITIVE);
    let (w, h) = ((hi[0] - lo[0]) / k, (hi[1] - lo[1]) / k);
    let height = if placement.rotation() % 2 == 1 { w } else { h };
    [0.5 * em_mm, height - band_mm / 2.0]
}
