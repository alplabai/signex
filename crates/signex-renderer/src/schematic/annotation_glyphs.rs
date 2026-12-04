//! The kind glyphs drawn on an annotation flag's pennant (#3398, mockup row
//! 165): the same eight icons as the Annotations panel, drawn as overlay
//! strokes and dots on a 16-unit grid, so they follow the camera and never
//! reach a print or an export.
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: IPC-2612-1, IEEE 315, IEC 60617, wgpu/WGSL public docs.

use std::f32::consts::{PI, TAU};

use super::{OverlayInputs, OverlayLineInput, OverlayPolygonInput, SchematicSnapshot};

/// The glyph of one annotation kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlagGlyph {
    Note,
    Calculation,
    Measurement,
    Issue,
    Decision,
    Bug,
    Hazard,
    Warning,
}

/// One glyph to draw: its box's top-left corner and side in world mm, and
/// its ink.
#[derive(Clone, Debug, PartialEq)]
pub struct FlagGlyphInput {
    pub glyph: FlagGlyph,
    pub origin: [f32; 2],
    pub size_mm: f32,
    pub color: [f32; 4],
}

/// A stroke on the 16-unit grid: its points and its width in units.
struct Stroke {
    points: Vec<[f32; 2]>,
    width: f32,
}

/// A filled dot on the 16-unit grid: centre and radius in units.
struct Dot {
    centre: [f32; 2],
    radius: f32,
}

/// Sides of the polygon a circle, an ellipse or a dot is drawn as.
const ROUND_SIDES: usize = 20;

/// A polyline written as `"x y x y ..."` on the 16-unit grid.
fn stroke(width: f32, coords: &str) -> Stroke {
    let numbers: Vec<f32> = coords
        .split_whitespace()
        .filter_map(|n| n.parse().ok())
        .collect();
    let points = numbers
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| [p[0], p[1]])
        .collect();
    Stroke { points, width }
}

/// The part of an ellipse round `centre` from angle `from` to `to`
/// (radians, y down) as a stroke; a whole turn closes it.
fn round(width: f32, centre: [f32; 2], radii: [f32; 2], from: f32, to: f32) -> Stroke {
    let [cx, cy] = centre;
    let [rx, ry] = radii;
    let points = (0..=ROUND_SIDES)
        .map(|i| {
            let a = from + (to - from) * i as f32 / ROUND_SIDES as f32;
            [cx + rx * a.cos(), cy + ry * a.sin()]
        })
        .collect();
    Stroke { points, width }
}

fn dot(x: f32, y: f32, radius: f32) -> Dot {
    Dot {
        centre: [x, y],
        radius,
    }
}

/// The strokes and dots of `glyph`: the Annotations panel's icon of the
/// kind (`signex-app/assets/icons/annotations/`).
fn shapes(glyph: FlagGlyph) -> (Vec<Stroke>, Vec<Dot>) {
    match glyph {
        FlagGlyph::Note => (
            vec![
                stroke(1.6, "4 3 12 3 12 10 9 13 4 13 4 3"),
                stroke(1.4, "6 6 10 6"),
                stroke(1.4, "6 8.5 9 8.5"),
            ],
            Vec::new(),
        ),
        FlagGlyph::Calculation => (
            vec![
                stroke(1.6, "4 4.5 12 4.5"),
                stroke(1.6, "4 11.5 12 11.5"),
                stroke(1.6, "8 2.5 8 6.5"),
                stroke(1.6, "5 9.5 11 9.5"),
            ],
            Vec::new(),
        ),
        FlagGlyph::Measurement => (
            vec![
                stroke(1.5, "2 10.5 10.5 2 14 5.5 5.5 14 2 10.5"),
                stroke(1.4, "5 7.5 6.5 9"),
                stroke(1.4, "7.5 5 9 6.5"),
            ],
            Vec::new(),
        ),
        FlagGlyph::Issue => (
            vec![
                stroke(1.6, "4 14 4 2.5"),
                stroke(1.6, "4 3 12 3 10.2 6 12 9 4 9"),
            ],
            Vec::new(),
        ),
        FlagGlyph::Decision => (
            vec![
                stroke(1.5, "8 2 14 8 8 14 2 8 8 2"),
                stroke(1.5, "5.8 8.1 7.3 9.6 10.3 6.6"),
            ],
            Vec::new(),
        ),
        FlagGlyph::Bug => (
            vec![
                round(1.5, [8.0, 9.5], [3.2, 4.0], 0.0, TAU),
                round(1.3, [8.0, 5.8], [1.8, 1.8], PI, TAU),
                stroke(1.3, "8 6.5 8 13.5"),
                stroke(1.3, "3 8 4.8 8"),
                stroke(1.3, "11.2 8 13 8"),
                stroke(1.3, "3.3 12 5.1 11"),
                stroke(1.3, "12.7 12 10.9 11"),
                stroke(1.3, "3.8 4.5 5.4 5.9"),
                stroke(1.3, "12.2 4.5 10.6 5.9"),
            ],
            Vec::new(),
        ),
        FlagGlyph::Hazard => (
            vec![
                stroke(1.6, "8 2 14.5 13.5 1.5 13.5 8 2"),
                stroke(1.8, "8 6.3 8 9.9"),
            ],
            vec![dot(8.0, 11.8, 1.0)],
        ),
        FlagGlyph::Warning => (
            vec![
                round(1.5, [8.0, 8.0], [5.8, 5.8], 0.0, TAU),
                stroke(1.6, "8 4.8 8 8.6"),
            ],
            vec![dot(8.0, 11.0, 0.95)],
        ),
    }
}

/// The overlay lines and polygons that draw `glyphs`: each stroke as line
/// segments, each dot as a filled polygon. Draw it with the overlay pass,
/// after the pennants it sits on.
#[must_use]
pub fn flag_glyph_snapshot(glyphs: &[FlagGlyphInput]) -> SchematicSnapshot {
    let mut overlays = OverlayInputs::default();
    for input in glyphs {
        let unit = input.size_mm / 16.0;
        let [x0, y0] = input.origin;
        let at = |p: [f32; 2]| [x0 + p[0] * unit, y0 + p[1] * unit];
        let (strokes, dots) = shapes(input.glyph);
        for stroke in strokes {
            for pair in stroke.points.windows(2) {
                overlays.preview_lines.push(OverlayLineInput {
                    p0: at(pair[0]),
                    p1: at(pair[1]),
                    width_mm: stroke.width * unit,
                    color: input.color,
                });
            }
        }
        for dot in dots {
            let [cx, cy] = dot.centre;
            let r = dot.radius;
            let vertices = (0..ROUND_SIDES)
                .map(|i| {
                    let a = i as f32 / ROUND_SIDES as f32 * TAU;
                    at([cx + r * a.cos(), cy + r * a.sin()])
                })
                .collect();
            overlays.ghost_polygons.push(OverlayPolygonInput {
                vertices,
                fill_color: input.color,
                stroke_color: None,
                stroke_width_mm: 0.0,
            });
        }
    }
    SchematicSnapshot {
        overlays,
        ..SchematicSnapshot::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: [f32; 4] = [0.1, 0.1, 0.1, 1.0];
    const ALL: [FlagGlyph; 8] = [
        FlagGlyph::Note,
        FlagGlyph::Calculation,
        FlagGlyph::Measurement,
        FlagGlyph::Issue,
        FlagGlyph::Decision,
        FlagGlyph::Bug,
        FlagGlyph::Hazard,
        FlagGlyph::Warning,
    ];

    fn input(glyph: FlagGlyph) -> FlagGlyphInput {
        FlagGlyphInput {
            glyph,
            origin: [10.0, 20.0],
            size_mm: 4.0,
            color: INK,
        }
    }

    fn inside(p: [f32; 2]) -> bool {
        (10.0..=14.0).contains(&p[0]) && (20.0..=24.0).contains(&p[1])
    }

    #[test]
    fn every_glyph_stays_inside_its_box_in_its_ink() {
        for glyph in ALL {
            let snapshot = flag_glyph_snapshot(&[input(glyph)]);
            let lines = &snapshot.overlays.preview_lines;
            assert!(!lines.is_empty(), "{glyph:?} draws strokes");
            for line in lines {
                assert!(inside(line.p0) && inside(line.p1), "{glyph:?}: {line:?}");
                assert_eq!(line.color, INK);
                assert!(line.width_mm > 0.0 && line.width_mm < 0.5);
            }
            for dot in &snapshot.overlays.ghost_polygons {
                assert!(dot.vertices.iter().all(|&p| inside(p)), "{glyph:?}");
                assert_eq!(dot.fill_color, INK);
            }
        }
    }

    fn dots(glyph: FlagGlyph) -> usize {
        let snapshot = flag_glyph_snapshot(&[input(glyph)]);
        snapshot.overlays.ghost_polygons.len()
    }

    #[test]
    fn hazard_and_warning_carry_a_dot_and_the_others_none() {
        assert_eq!(dots(FlagGlyph::Hazard), 1);
        assert_eq!(dots(FlagGlyph::Warning), 1);
        assert_eq!(dots(FlagGlyph::Bug), 0);
        assert_eq!(dots(FlagGlyph::Issue), 0);
    }

    #[test]
    fn the_glyphs_scale_with_their_box() {
        let small = flag_glyph_snapshot(&[input(FlagGlyph::Issue)]);
        let big = flag_glyph_snapshot(&[FlagGlyphInput {
            size_mm: 8.0,
            ..input(FlagGlyph::Issue)
        }]);
        let pole = |s: &SchematicSnapshot| s.overlays.preview_lines[0].clone();
        assert_eq!(pole(&small).p0, [11.0, 23.5]);
        assert_eq!(pole(&big).p0, [12.0, 27.0]);
        assert!((pole(&big).width_mm - 2.0 * pole(&small).width_mm).abs() < 1e-6);
    }
}
