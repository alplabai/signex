//! Notebook badges, rendered to pixels (#3088): every badge shows its block
//! count in the count ink inside its pennant, at fit zoom and zoomed in, in
//! Light and Dark. Drawn through iced's real wgpu renderer (the harness of
//! `gpu_mount_tests`) and read back.
//!
//! A pixel counts as the digit when it is nearer the count ink than the
//! pennant fill and far from the fill, so the check holds on any adapter
//! and colour pipeline. Before the fix the pennant covered the number and
//! no pixel inside it passed.

use iced::widget::Widget as _;
use iced::widget::canvas;
use iced::{Color, Rectangle, Renderer, Theme, mouse};
use signex_notebook::{AnnotationKind, BadgeTone};
use signex_types::schematic::{Point, SchematicSheet, Symbol, UNSCALED_DEVICE_PX_PER_LOGICAL_PX};
use signex_types::theme::{ThemeId, canvas_colors, theme_tokens};

use super::gpu_mount_tests::{Frame, HEIGHT, WIDTH, gpu, render};
use crate::schematic_runtime::notebook_badges::{
    BadgeMark, NotebookBadgeInk, NotebookBadgeView, NotebookBadges, draw_notebook_badges, metrics,
    placed_badges,
};
use crate::schematic_runtime::{Designators, ScreenTransform};

/// A badge pixel this far from the fill (summed over RGB) is not fill.
const NOT_FILL: u32 = 90;
/// Fewest digit pixels for a legible number.
const MIN_DIGIT_PX: usize = 6;

struct Badges {
    sheet: SchematicSheet,
    marks: NotebookBadges,
    ink: NotebookBadgeInk,
    theme: ThemeId,
    transform: ScreenTransform,
}

impl canvas::Program<crate::app::Message> for Badges {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let view = NotebookBadgeView {
            badges: Some(&self.marks),
            ink: self.ink,
        };
        draw_notebook_badges(
            &mut frame,
            &self.sheet,
            &view,
            &self.transform,
            &canvas_colors(self.theme),
            &Designators::new(),
        );
        vec![frame.into_geometry()]
    }
}

fn sheet() -> SchematicSheet {
    SchematicSheet {
        symbols: vec![Symbol {
            uuid: uuid::Uuid::from_u128(1),
            lib_id: "Device:C".into(),
            reference: "C2".into(),
            position: Point::new(0.0, 0.0),
            ..Symbol::default()
        }],
        ..SchematicSheet::default()
    }
}

fn rgb(color: Color) -> [u8; 3] {
    [color.r, color.g, color.b].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn distance(a: [u8; 4], b: [u8; 3]) -> u32 {
    (0..3).map(|c| u32::from(a[c].abs_diff(b[c]))).sum()
}

/// The digit pixels and the fill pixels inside the pennant, 2 px in from
/// its edges and clear of the notch.
fn inside_pennant(
    frame: &Frame,
    foot: iced::Point,
    scale: f32,
    fill: [u8; 3],
    ink: [u8; 3],
) -> (usize, usize) {
    let m = metrics(scale);
    let px = |mm: f32| mm * scale;
    let top = foot.y - px(m.pole_mm);
    let (x0, x1) = (
        foot.x + 2.0,
        foot.x + px(m.pennant_width_mm - m.notch_mm) - 2.0,
    );
    let (y0, y1) = (top + 2.0, top + px(m.pennant_height_mm) - 2.0);
    let (mut digit, mut filled) = (0, 0);
    for y in y0.max(0.0) as u32..(y1 as u32).min(frame.height) {
        for x in x0.max(0.0) as u32..(x1 as u32).min(frame.width) {
            let p = frame.px(x, y);
            let from_fill = distance(p, fill);
            if from_fill < NOT_FILL / 3 {
                filled += 1;
            } else if from_fill > NOT_FILL && distance(p, ink) < from_fill {
                digit += 1;
            }
        }
    }
    (digit, filled)
}

#[test]
fn every_badge_shows_its_count_at_fit_zoom_and_zoomed_in_in_light_and_dark() {
    let mut gpu = gpu();
    let sheet = sheet();
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let ink = NotebookBadgeInk::from_tokens(&theme_tokens(theme));
        for tone in [BadgeTone::Pass, BadgeTone::Failing] {
            // Three measurements of C2: one flag, whose count shows.
            let mark = BadgeMark {
                kind: AnnotationKind::Measurement,
                tone,
                count: 3,
            };
            let mut marks = NotebookBadges::default();
            marks.parts.insert("C2".into(), vec![mark]);
            // The only part: its flag is at the top-right corner, whose
            // foot is the same at any zoom.
            let foot = placed_badges(&sheet, &marks, &Designators::new(), 3.0)[0].foot;
            // Fit zoom, then about ten times closer.
            for scale in [3.0_f32, 30.0] {
                // The pole's foot at the middle-left of the window.
                let at = iced::Point::new(WIDTH as f32 / 2.0 - 20.0, HEIGHT as f32 / 2.0 + 20.0);
                let transform = ScreenTransform {
                    offset_x: at.x - foot[0] * scale,
                    offset_y: at.y - foot[1] * scale,
                    scale,
                    device_px_per_logical_px: UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
                };
                let program = Badges {
                    sheet: sheet.clone(),
                    marks: marks.clone(),
                    ink,
                    theme,
                    transform,
                };
                let element = canvas(program)
                    .width(iced::Length::Fill)
                    .height(iced::Length::Fill)
                    .boxed();
                let frame = render(&mut gpu, element);
                let (digit, filled) =
                    inside_pennant(&frame, at, scale, rgb(ink.of(&mark)), rgb(ink.count));
                let case = format!("{theme:?} {tone:?} at {scale} px/mm");
                assert!(filled > 20, "{case}: no pennant drawn ({filled} px)");
                assert!(
                    digit >= MIN_DIGIT_PX,
                    "{case}: no digit in the pennant ({digit} px)"
                );
            }
        }
    }
}
