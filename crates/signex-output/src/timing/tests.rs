//! #3522: the timing diagram's theme, drawing and placement.

use signex_notebook::note::{NotePaint, NoteShapeKind};
use signex_types::schematic::{Point, SchTimingDiagram};
use signex_wavedrom::Color;

use super::*;

const SOURCE: &str = r#"{ "signal": [
  { "name": "clk", "wave": "p..." },
  { "name": "cs", "wave": "10.1" }
] }"#;

fn palette() -> TimingPalette {
    TimingPalette {
        paper: [250, 250, 245, 255],
        wave: [20, 60, 160, 255],
        ink: [20, 20, 20, 255],
        frame: [80, 80, 80, 255],
        ink3: [110, 110, 110, 255],
        ink4: [150, 150, 150, 255],
        grid: [200, 200, 200, 255],
        accent: [0, 90, 200, 255],
        error: [190, 30, 30, 255],
    }
}

fn colour(rgba: Rgba) -> Color {
    Color::rgba(rgba[0], rgba[1], rgba[2], rgba[3])
}

#[test]
fn the_theme_takes_its_colours_from_the_palette() {
    let p = palette();
    let theme = timing_theme(&p, false);
    assert_eq!(theme.background, None, "the frame is the paper");
    assert_eq!(theme.surface, colour(p.paper));
    assert_eq!(theme.foreground, colour(p.wave));
    assert_eq!(theme.muted, colour(p.ink3));
    assert_eq!(theme.hatch, colour(p.ink4));
    assert_eq!(theme.grid, colour(p.grid));
    assert_eq!(theme.accent, colour(p.accent));
    assert_eq!(theme.node_label, colour(p.ink));
    assert_eq!(theme.error, colour(p.error));
    assert_eq!(theme.data_fills[0], colour(p.paper));
    assert_eq!(theme.font, signex_wavedrom::Font::dejavu_sans_mono());
}

#[test]
fn the_greyed_theme_draws_every_ink_in_ink4_and_keeps_the_fills() {
    let p = palette();
    let (plain, greyed) = (timing_theme(&p, false), timing_theme(&p, true));
    let ink4 = colour(p.ink4);
    let inks = [
        greyed.foreground,
        greyed.hatch,
        greyed.muted,
        greyed.accent,
        greyed.node_label,
        greyed.info,
        greyed.success,
        greyed.warning,
        greyed.error,
        greyed.threshold_high,
        greyed.threshold_low,
        greyed.clock_arrow,
    ];
    assert!(inks.iter().all(|c| *c == ink4), "{inks:?}");
    assert!(greyed.bar_colours.iter().all(|c| *c == ink4));
    assert_eq!(greyed.data_fills, plain.data_fills);
    assert_eq!(greyed.reg_fills, plain.reg_fills);
    assert_eq!(greyed.surface, plain.surface);
    assert_eq!(greyed.grid, plain.grid);
}

#[test]
fn the_print_palette_reads_the_export_palette() {
    let print = TimingPalette::print(&crate::SchematicPalette::classic());
    let classic = crate::SchematicPalette::classic();
    assert_eq!(print.paper, opaque(classic.paper));
    assert_eq!(print.wave, opaque(classic.wire));
    assert_eq!(print.ink, opaque(classic.note_text));
    assert_eq!(print.ink4, mix(print.paper, print.ink, 0.45));
}

#[test]
fn a_drawing_is_framed_on_the_paper_with_a_caption_band() {
    let p = palette();
    let drawn = draw_timing(SOURCE, &p, false, 1.27).expect("it draws");
    let shapes = &drawn.drawing.shapes;
    assert_eq!(
        shapes[0].paint,
        NotePaint::Rgba(p.paper),
        "the frame fill first"
    );
    assert!(matches!(shapes[0].kind, NoteShapeKind::Fill { .. }));
    assert_eq!(shapes[1].paint, NotePaint::Rgba(p.frame));
    assert!((drawn.band_mm - CAPTION_BAND_EM * 1.27).abs() < 1e-9);
    let [_, _, height_x, height_y] = shapes[0].bounds().expect("a box");
    assert!((height_x - drawn.drawing.width_mm).abs() < 1e-9);
    assert!((height_y - drawn.drawing.height_mm).abs() < 1e-9);
    let waves = shapes
        .iter()
        .filter(|s| s.paint == NotePaint::Rgba(p.wave))
        .count();
    assert!(waves > 0, "the waves are in the wire colour");
    assert_eq!(drawn.head, None);
}

/// Q-S2: at 100 % the text em is the sheet's default text size, so a sheet
/// with twice the text size draws the diagram twice as large.
#[test]
fn the_text_em_is_the_sheets_default_text_size() {
    let p = palette();
    let small = draw_timing(SOURCE, &p, false, 1.27).expect("it draws");
    let large = draw_timing(SOURCE, &p, false, 2.54).expect("it draws");
    let ratio = large.drawing.width_mm / small.drawing.width_mm;
    assert!((ratio - 2.0).abs() < 1e-9, "{ratio}");
    let em_px = signex_wavedrom::Font::dejavu_sans_mono().size_pt * 4.0 / 3.0;
    assert!((timing_unit_mm(1.27) * em_px - 1.27).abs() < 1e-12);
}

/// #3522 R6: the size a sheet stores is the drawn size exactly, in every
/// palette and greyed or not, so the selection box is the drawing's box.
#[test]
fn the_stored_size_is_the_drawn_size_in_every_palette() {
    let size = timing_size_mm(SOURCE, 1.27).expect("it reads");
    let print = TimingPalette::print(&crate::SchematicPalette::classic());
    for (palette, greyed) in [(palette(), false), (palette(), true), (print, false)] {
        let drawn = draw_timing(SOURCE, &palette, greyed, 1.27).expect("it draws");
        assert_eq!(size, [drawn.drawing.width_mm, drawn.drawing.height_mm]);
    }
    let error = timing_size_mm("{ \"signal\": [ { \"name\" } ] }", 1.27).expect_err("no size");
    assert!(error.to_string().starts_with("line 1, column "), "{error}");
}

/// #3623: the frame is the source laid out at the text size, whatever size
/// is stored; a source that does not read keeps the stored size.
#[test]
fn the_frame_is_laid_out_and_the_stored_size_is_the_fallback() {
    let mut diagram = SchTimingDiagram::new(
        uuid::Uuid::from_u128(0x3623),
        Point::new(0.0, 0.0),
        SOURCE.to_string(),
        [40.0, 10.0],
    );
    for text_mm in [1.27, 2.54] {
        let laid = timing_size_mm(SOURCE, text_mm).expect("it reads");
        assert_eq!(timing_frame_mm(&diagram, text_mm), laid);
    }
    diagram.source = "{ \"signal\": [ { \"name\" } ] }".to_string();
    assert_eq!(timing_frame_mm(&diagram, 2.54), [40.0, 10.0]);
}

#[test]
fn a_greyed_drawing_draws_its_inks_in_ink4() {
    let p = palette();
    let greyed = draw_timing(SOURCE, &p, true, 1.27).expect("it draws");
    let paints: Vec<NotePaint> = greyed.drawing.shapes.iter().map(|s| s.paint).collect();
    assert!(
        !paints.contains(&NotePaint::Rgba(p.wave)),
        "no wave ink left"
    );
    assert!(paints.contains(&NotePaint::Rgba(p.ink4)));
    assert_eq!(paints[0], NotePaint::Rgba(p.paper), "the frame stays paper");
}

#[test]
fn a_source_that_does_not_read_names_its_line_and_column() {
    let error = draw_timing("{ \"signal\": [ { \"name\" } ] }", &palette(), false, 1.27)
        .expect_err("it does not read");
    assert!(matches!(error, TimingDrawError::Source(_)));
    assert!(error.to_string().starts_with("line 1, column "), "{error}");
}

fn diagram(rotation: u8, scale_percent: u16) -> SchTimingDiagram {
    SchTimingDiagram {
        rotation,
        scale_percent,
        ..SchTimingDiagram::new(
            uuid::Uuid::from_u128(1),
            Point::new(10.0, 20.0),
            String::new(),
            [40.0, 10.0],
        )
    }
}

#[test]
fn the_placement_scales_from_the_top_left_corner() {
    let at_one = TimingPlacement::of(&diagram(0, 100), (40.0, 10.0));
    let at_two = TimingPlacement::of(&diagram(0, 200), (40.0, 10.0));
    assert_eq!(at_one.to_sheet([0.0, 0.0]), [10.0, 20.0]);
    assert_eq!(at_one.to_sheet([40.0, 10.0]), [50.0, 30.0]);
    assert_eq!(at_two.to_sheet([40.0, 10.0]), [90.0, 40.0]);
    assert_eq!(at_two.bounds(), ([10.0, 20.0], [90.0, 40.0]));
}

/// A quarter turn clockwise on screen: the top-left corner goes to the
/// top-right, the box's sides swap and it keeps its top-left at the
/// position.
#[test]
fn the_placement_turns_clockwise_inside_the_turned_box() {
    let corners = |rotation| {
        let placed = TimingPlacement::of(&diagram(rotation, 100), (40.0, 10.0));
        (
            placed.to_sheet([0.0, 0.0]),
            placed.to_sheet([40.0, 0.0]),
            placed.bounds(),
        )
    };
    assert_eq!(
        corners(1),
        ([20.0, 20.0], [20.0, 60.0], ([10.0, 20.0], [20.0, 60.0]))
    );
    assert_eq!(
        corners(2),
        ([50.0, 30.0], [10.0, 30.0], ([10.0, 20.0], [50.0, 30.0]))
    );
    assert_eq!(
        corners(3),
        ([10.0, 60.0], [10.0, 20.0], ([10.0, 20.0], [20.0, 60.0]))
    );
}

/// #3522 W6: a sheet point maps back to the drawing point it came from, in
/// every turn and at any scale.
#[test]
fn from_sheet_undoes_to_sheet_in_every_turn() {
    for rotation in 0..4 {
        for scale in [50, 100, 250] {
            let placed = TimingPlacement::of(&diagram(rotation, scale), (40.0, 10.0));
            for p in [[0.0, 0.0], [40.0, 0.0], [12.5, 7.5]] {
                let back = placed.from_sheet(placed.to_sheet(p)).expect("a scale");
                assert!(
                    (back[0] - p[0]).abs() < 1e-9 && (back[1] - p[1]).abs() < 1e-9,
                    "{rotation} {scale} {p:?} -> {back:?}"
                );
            }
        }
    }
}

/// #3522 W6: the drawing keeps one band per lane, top to bottom, inside
/// the frame, for the cross-probe's hit test.
#[test]
fn a_drawing_keeps_its_lane_bands_in_mm() {
    let drawn = draw_timing(SOURCE, &palette(), false, 2.0).expect("draws");
    let names: Vec<&str> = drawn.lanes.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["clk", "cs"]);
    let (clk, cs) = (&drawn.lanes[0], &drawn.lanes[1]);
    assert!(clk.band[1] < cs.band[1], "top to bottom");
    assert!(clk.band[2] > 0.0 && clk.band[3] > 0.0);
    assert!(clk.contains(clk.centre()) && !cs.contains(clk.centre()));
    let [x, y, w, h] = cs.band;
    assert!(x + w <= drawn.drawing.width_mm + 1e-6 && y + h <= drawn.drawing.height_mm);
}
