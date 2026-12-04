use super::*;
use crate::document::parse;

/// Every feature and upstream input, and every timing template.
fn sources() -> Vec<(String, String)> {
    let mut sources = Vec::new();
    for suite in ["features", "upstream"] {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("testdata")
            .join(suite);
        let entries = std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "json5") {
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                sources.push((path.display().to_string(), text));
            }
        }
    }
    for template in crate::templates::templates() {
        sources.push((
            format!("template {}", template.id),
            template.source.to_string(),
        ));
    }
    sources
}

fn laid_out(source: &str, theme: &Theme) -> (Document, Layout) {
    let document = match parse(source) {
        Ok(document) => document,
        Err(error) => panic!("{error}"),
    };
    let layout = layout(&document, theme);
    (document, layout)
}

#[test]
fn every_shown_piece_wise_path_fits_the_svg_height() {
    for theme in [Theme::light(), Theme::dark()] {
        let half_stroke = theme.stroke_width / 2.0;
        for (name, source) in sources() {
            let (document, layout) = laid_out(&source, &theme);
            let origin = layout.top() + 0.5;
            for (index, lane) in document.source.lanes.iter().enumerate() {
                let Some(b) = layout.path_box(lane, index) else {
                    continue;
                };
                if !layout.in_waves(b.min_x, b.max_x) {
                    continue;
                }
                let (top, bottom) = (
                    origin + b.min_y - half_stroke,
                    origin + b.max_y + half_stroke,
                );
                assert!(
                    top >= -0.01 && bottom <= layout.height + 0.01,
                    "{name}: lane {index} path {top}..{bottom} outside 0..{}",
                    layout.height
                );
            }
        }
    }
}

fn one_lane(d: &str, extra: &str) -> Layout {
    let source = format!("{{signal: [{{name: 'a', wave: ['pw', {{d: '{d}'}}]{extra}}}]}}");
    laid_out(&source, &Theme::light()).1
}

#[test]
fn an_arc_below_the_lane_grows_the_svg_downwards_only() {
    let flat = one_lane("m 0 0 l 2 0", "");
    let dipping = one_lane("m 0 0 a 1 1 0 0 1 2 0", "");
    assert_eq!(dipping.pad_top, 0.0);
    // Radius 1 cycle across, so the arc dips one brick height (y in lane
    // heights is scaled by the brick height) below the low rail.
    assert!(dipping.height > flat.height);
    let low_rail = dipping.y0 + dipping.ys;
    assert!(dipping.height >= dipping.top() + 0.5 + low_rail + dipping.ys);
}

#[test]
fn a_path_above_the_top_moves_everything_down() {
    let tall = one_lane("m 0 0 l 1 3", "");
    assert!(tall.pad_top > 0.0);
    // The path's top (3 brick heights over the low rail) meets the SVG top.
    let path_top = tall.top() + 0.5 + tall.y0 + tall.ys - 3.0 * tall.ys - 0.5;
    assert!(path_top.abs() < 0.01, "path top at {path_top}");
}

#[test]
fn a_path_wholly_left_of_the_waves_does_not_grow_the_svg() {
    let flat = one_lane("m 0 0 l 2 0", "");
    // Phase 3 shifts the path left by 3 cycles: it ends at -1 cycle.
    let hidden = one_lane("m 0 0 l 2 -5", ", phase: 3");
    assert_eq!(hidden.pad_top, 0.0);
    assert!(hidden.height <= flat.height);
}

#[test]
fn growth_is_capped() {
    let huge = one_lane("m 0 0 l 1 -1000", "");
    let base = one_lane("m 0 0 l 1 0", "");
    assert!(huge.height <= base.height + PATH_GROWTH_MAX + 0.01);
}
