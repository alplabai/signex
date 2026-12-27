use super::*;
use signex_gfx::primitive::text::{TextHAlign, TextVAlign};
use std::f32::consts::FRAC_PI_2;

fn item(rotation: f32) -> TextItem {
    TextItem {
        content: "PIN1".to_string(),
        position: [0.0, 0.0],
        size_mm: 1.0,
        color: [1.0, 1.0, 1.0, 1.0],
        bold: false,
        italic: false,
        rotation,
        h_align: TextHAlign::Right,
        v_align: TextVAlign::Bottom,
        family: None,
        overbars: Vec::new(),
    }
}

fn sized(content: &str, size_mm: f32, rotation: f32) -> TextItem {
    TextItem {
        content: content.to_string(),
        size_mm,
        color: [1.0; 4],
        rotation,
        ..Default::default()
    }
}

fn options() -> SceneDrawOptions {
    SceneDrawOptions {
        scale_px_per_mm: 30.0,
        device_px_per_logical_px: 1.0,
        text_min_px: 0.0,
        text_max_px: f32::INFINITY,
        frame_origin: Point::ORIGIN,
    }
}

/// The GPU stages what the atlas can draw and the canvas draws the rest,
/// so a text that is drawn at all is never lost and never drawn twice
/// (#199 S1), over the real predicates: rotated, oversize and tiny items
/// included.
#[test]
fn gpu_staged_plus_canvas_is_exactly_the_drawn_texts() {
    let options = options();
    let texts = [
        sized("horizontal", 1.27, 0.0),
        sized("negative-zero", 1.27, -0.0),
        sized("vertical", 1.27, std::f32::consts::FRAC_PI_2),
        sized("arbitrary", 1.27, 0.61),
        sized("vertical-down", 1.27, -std::f32::consts::FRAC_PI_2),
        sized("flipped", 1.27, std::f32::consts::PI),
        sized("oversize", 40.0, 0.0),
        sized("oversize-rotated", 40.0, 0.61),
        sized("invisible", f32::NAN, 0.0),
    ];
    let staged: Vec<&str> = texts
        .iter()
        .filter(|t| gpu_stages_text(t, options))
        .map(|t| t.content.as_str())
        .collect();
    let canvas: Vec<&str> = texts
        .iter()
        .filter(|t| cpu_draws_beside_gpu(t, options))
        .map(|t| t.content.as_str())
        .collect();
    assert_eq!(staged, ["horizontal", "negative-zero"]);
    assert_eq!(
        canvas,
        [
            "vertical",
            "arbitrary",
            "vertical-down",
            "flipped",
            "oversize",
            "oversize-rotated"
        ]
    );
    assert!(staged.iter().all(|c| !canvas.contains(c)), "disjoint");
    let mut union: Vec<&str> = staged.iter().chain(&canvas).copied().collect();
    let mut drawn: Vec<&str> = texts
        .iter()
        .map(|t| t.content.as_str())
        .filter(|c| *c != "invisible")
        .collect();
    union.sort_unstable();
    drawn.sort_unstable();
    assert_eq!(union, drawn, "nothing missed, nothing duplicated");
    assert!(
        !staged.contains(&"invisible") && !canvas.contains(&"invisible"),
        "an invisible text is drawn by neither"
    );
}

/// iced opens a new layer at every switch between atlas text and outline
/// meshes, cache hit or not (#2128), so a bucket switches exactly once.
#[test]
fn atlas_texts_draw_before_outline_texts_each_in_scene_order() {
    let texts = [
        sized("a", 1.27, 0.0),
        sized("r1", 1.27, FRAC_PI_2),
        sized("b", 1.27, 0.0),
        sized("big", 40.0, 0.0),
        sized("r2", 1.27, 0.61),
        sized("c", 1.27, -0.0),
    ];
    let order: Vec<&str> = text_draw_order(&texts, options())
        .iter()
        .map(|t| t.content.as_str())
        .collect();
    assert_eq!(order, ["a", "b", "c", "r1", "big", "r2"]);
}

#[test]
fn quarter_turn_labels_pivot_on_the_anchor_with_their_own_sign() {
    let anchor = Point::new(100.0, 50.0);
    for angle in [FRAC_PI_2, -FRAC_PI_2, 3.0 * FRAC_PI_2] {
        let (shift, rot) = rotated_text_transform(&item(angle), anchor).expect("rotated");
        assert_eq!((shift.x, shift.y), (100.0, 50.0));
        assert_eq!(rot.0, angle);
    }
}

#[test]
fn axis_aligned_labels_are_placed_directly() {
    assert!(rotated_text_transform(&item(0.0), Point::ORIGIN).is_none());
}

/// Options that draw every text at an em of exactly `px` logical pixels.
fn options_at(px: f32, dpr: f32) -> SceneDrawOptions {
    SceneDrawOptions {
        device_px_per_logical_px: dpr,
        text_min_px: px,
        text_max_px: px,
        ..options()
    }
}

/// Rotations in radians with whether the atlas draws text at them.
fn rotations() -> Vec<(f32, bool)> {
    let mut table = vec![
        (0.0, true),
        (-0.0, true),
        (f32::EPSILON * 0.5, true),
        (f32::EPSILON, false),
        (-1.0e-6, false),
        (f32::NAN, false),
        (f32::INFINITY, false),
    ];
    let degrees = [
        90.0_f32, 180.0, 270.0, 37.0, 89.999, -37.0, -90.0, 360.0, 397.0,
    ];
    table.extend(degrees.map(|angle| (angle.to_radians(), false)));
    table
}

/// What draws a text: the GPU, the canvas, both or neither.
type Drawn = (bool, bool);
const GPU: Drawn = (true, false);
const CANVAS: Drawn = (false, true);
const NEITHER: Drawn = (false, false);

/// Em in logical pixels, then who draws an unrotated and a rotated text.
const DRAWN_AT: [(f32, Drawn, Drawn); 5] = [
    (0.1, NEITHER, NEITHER),
    (12.0, GPU, CANVAS),
    (ATLAS_TEXT_LIMIT_PX, GPU, CANVAS),
    (ATLAS_TEXT_LIMIT_PX.next_up(), CANVAS, CANVAS),
    (f32::INFINITY, NEITHER, NEITHER),
];

/// Nothing draws glyph meshes on the GPU yet (#3590): every rotated text that
/// is drawn is the canvas's, once.
#[test]
fn the_canvas_draws_every_rotated_text_while_the_glyph_switch_is_off() {
    for dpr in [1.0, 2.0, 3.0] {
        for (rotation, aligned) in rotations() {
            for (px, unrotated, rotated) in DRAWN_AT {
                let options = options_at(px, dpr);
                let text = item(rotation);
                let drawn = (
                    gpu_stages_text(&text, options),
                    cpu_draws_beside_gpu(&text, options),
                );
                let expected = if aligned { unrotated } else { rotated };
                assert_eq!(drawn, expected, "{rotation} rad, {px} px, {dpr}x");
                assert_eq!(
                    rotated_text_transform(&text, Point::ORIGIN).is_none(),
                    aligned,
                    "{rotation} rad"
                );
            }
        }
    }
}

#[test]
fn every_drawn_text_is_drawn_once_with_the_glyph_switch_off_and_on() {
    use signex_gfx::primitive::text::GlyphMeshDrawer;
    for dpr in [1.0, 2.0, 3.0] {
        for (rotation, aligned) in rotations() {
            for (px, unrotated, rotated) in DRAWN_AT {
                let route = rotated_text::text_route(&item(rotation), options_at(px, dpr));
                let drawn = |by| (route.gpu_draws(by), route.canvas_draws(by));
                let off = if aligned { unrotated } else { rotated };
                // On, the canvas keeps only the oversize texts.
                let on = if px <= ATLAS_TEXT_LIMIT_PX && off == CANVAS {
                    GPU
                } else {
                    off
                };
                let at = format!("{rotation} rad, {px} px, {dpr}x");
                assert_eq!(drawn(GlyphMeshDrawer::Canvas), off, "off: {at}");
                assert_eq!(drawn(GlyphMeshDrawer::Gpu), on, "on: {at}");
            }
        }
    }
}
