//! #4446: a line, rectangle, polyline, circle or arc prints in its own line
//! colour, and in the palette's symbol ink when it has none, as the canvas
//! draws it. An outline fill takes the same colour as the line.

use std::collections::BTreeSet;

use signex_types::schematic::{FillType, Point, SchDrawing, SchematicDefaults, StrokeColor};
use uuid::Uuid;

use super::drawings::push_sch_drawing_path;
use super::*;
use crate::pdf::layout::PageTransform;
use crate::pdf::palette::SchematicPalette;

/// A colour nothing else in the palette uses.
const TAG: StrokeColor = StrokeColor {
    r: 1,
    g: 2,
    b: 3,
    a: 255,
};

fn tag_rgb() -> (f32, f32, f32) {
    (1.0 / 255.0, 2.0 / 255.0, 3.0 / 255.0)
}

/// Each of the five kinds, with `color` and, where it can have one, an
/// outline fill.
fn drawings(color: Option<StrokeColor>) -> Vec<(&'static str, SchDrawing)> {
    let (a, b, c) = (
        Point::new(0.0, 0.0),
        Point::new(10.0, 5.0),
        Point::new(5.0, 8.0),
    );
    let fill = FillType::Outline;
    vec![
        (
            "line",
            SchDrawing::Line {
                uuid: Uuid::now_v7(),
                start: a,
                end: b,
                width: 0.0,
                stroke_color: color,
                locked: false,
            },
        ),
        (
            "rectangle",
            SchDrawing::Rect {
                uuid: Uuid::now_v7(),
                start: a,
                end: b,
                width: 0.0,
                fill,
                stroke_color: color,
                locked: false,
            },
        ),
        (
            "polyline",
            SchDrawing::Polyline {
                uuid: Uuid::now_v7(),
                points: vec![a, b, c],
                width: 0.0,
                fill,
                stroke_color: color,
                locked: false,
            },
        ),
        (
            "circle",
            SchDrawing::Circle {
                uuid: Uuid::now_v7(),
                center: a,
                radius: 3.0,
                width: 0.0,
                fill,
                stroke_color: color,
                locked: false,
            },
        ),
        (
            "arc",
            SchDrawing::Arc {
                uuid: Uuid::now_v7(),
                start: a,
                mid: c,
                end: b,
                width: 0.0,
                fill,
                stroke_color: color,
                locked: false,
            },
        ),
    ]
}

/// The stroke and fill of every path `drawing` prints to.
fn printed(drawing: &SchDrawing, palette: &SchematicPalette) -> Vec<SvgStyle> {
    let xform = PageTransform {
        mm_to_unit: 1.0,
        translate_x: 0.0,
        translate_y: 0.0,
    };
    let mut out = Vec::new();
    push_sch_drawing_path(
        &mut out,
        drawing,
        &xform,
        palette,
        &SchematicDefaults::BUILT_IN,
        &BTreeSet::new(),
    );
    out.into_iter()
        .filter_map(|e| match e {
            SvgElement::Path { style, .. } => Some(style),
            _ => None,
        })
        .collect()
}

#[test]
fn each_drawing_prints_in_its_own_colour_or_else_the_symbol_ink() {
    let palette = SchematicPalette::classic();
    assert_ne!(
        palette.symbol_stroke,
        tag_rgb(),
        "setup: the tag is not the ink"
    );
    for (color, expected) in [(Some(TAG), tag_rgb()), (None, palette.symbol_stroke)] {
        for (kind, drawing) in drawings(color) {
            let styles = printed(&drawing, &palette);
            assert!(!styles.is_empty(), "{kind} printed nothing");
            for style in styles {
                assert_eq!(style.stroke_rgb, Some(expected), "{kind} line, {color:?}");
                if kind != "line" {
                    assert_eq!(
                        style.fill_rgb,
                        Some(expected),
                        "{kind} outline fill, {color:?}"
                    );
                }
            }
        }
    }
}
