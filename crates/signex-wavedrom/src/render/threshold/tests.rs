use super::*;
use crate::layout::layout;

fn drawn(source: &str) -> (Document, Layout, String) {
    let Ok(document) = crate::parse(source) else {
        panic!("{source:?} did not parse");
    };
    let theme = Theme::light();
    let layout = layout(&document, &theme);
    let svg = thresholds(&document, &layout, &theme)
        .map(|group| group.write())
        .unwrap_or_default();
    (document, layout, svg)
}

fn placed(source: &str) -> (Layout, Vec<Placed>) {
    let Ok(document) = crate::parse(source) else {
        panic!("{source:?} did not parse");
    };
    let theme = Theme::light();
    let layout = layout(&document, &theme);
    let placed = place(&document, &layout, &theme);
    (layout, placed)
}

/// Width of `chars` label characters at 11 px.
fn chars(count: usize) -> f64 {
    count as f64 * 1233.0 / 2048.0 * 11.0
}

/// Whether two label boxes overlap (boxes `LABEL_HEIGHT` sizes tall,
/// centred on their lines).
fn overlap(a: &Placed, b: &Placed) -> bool {
    let height = LABEL_HEIGHT * 11.0;
    a.x < b.x + b.width && b.x < a.x + a.width && (a.y - b.y).abs() < height
}

fn assert_no_overlap(labels: &[Placed]) {
    for (i, a) in labels.iter().enumerate() {
        for b in labels.iter().skip(i + 1) {
            assert!(!overlap(a, b), "{a:?} overlaps {b:?}");
        }
    }
}

const TWO_LANES: &str = "{signal: [{name: 'a', wave: '0101'}, {name: 'b', wave: '1010'}],
    edge: [{edge: 'b:0~>b:2', thresholdHigh: 100, thresholdLow: 0},
           {edge: 'b:1~>b:3', thresholdHigh: 50}]}";

#[test]
fn levels_sit_on_the_rails_and_between() {
    let (_, layout, svg) = drawn(TWO_LANES);
    // Lane 1 at vscale 1: high rail at 5 + 30, low rail 20 below.
    assert_eq!(level_y(&layout, 1, 100.0), 35.0);
    assert_eq!(level_y(&layout, 1, 0.0), 55.0);
    assert_eq!(level_y(&layout, 1, 50.0), 45.0);
    assert_eq!(level_y(&layout, 0, 100.0), 5.0);
    // Four cycles: eight half-cycle bricks of 20.
    assert!(svg.contains(r##"<line x1="0" y1="35" x2="160" y2="35" stroke="#3b82f6""##));
    assert!(svg.contains(r##"<line x1="0" y1="55" x2="160" y2="55" stroke="#f59e0b""##));
    assert!(svg.contains(r##"y1="45""##));
}

#[test]
fn rails_match_the_level_bricks() {
    // The `1` brick's line is at y 0 and the `0` brick's at y 20 (skin),
    // in a lane group moved down by y0 + lane * yo.
    let (_, layout, _) = drawn(TWO_LANES);
    assert_eq!(level_y(&layout, 1, 100.0), layout.y0 + layout.yo);
    assert_eq!(level_y(&layout, 1, 0.0), layout.y0 + layout.yo + 20.0);
}

#[test]
fn direction_picks_dash_colour_and_arrow() {
    let (_, _, svg) = drawn(TWO_LANES);
    assert!(svg.contains(r##"stroke="#3b82f6" stroke-width="1" stroke-dasharray="6,3""##));
    assert!(svg.contains(r##"stroke="#f59e0b" stroke-width="1" stroke-dasharray="3,4""##));
    assert!(svg.contains(">TH↑100%</text>"));
    assert!(svg.contains(">TH↓0%</text>"));
    assert!(svg.contains(">TH↑50%</text>"));
}

#[test]
fn labels_sit_right_of_the_waves_on_their_line() {
    let (_, _, svg) = drawn(TWO_LANES);
    // Waves end at 8 bricks * 20; the label starts 4 later, its baseline
    // 3 (0.3 * 11, rounded) below the line.
    assert!(svg.contains(r##"<text x="164" y="38" font-size="11" fill="#3b82f6">TH↑100%</text>"##));
    assert!(svg.contains(r##"<text x="164" y="58" font-size="11" fill="#f59e0b">TH↓0%</text>"##));
}

#[test]
fn a_label_too_close_to_another_moves_to_the_next_column() {
    // 100 % (y 35) and 0 % (y 55) are 20 apart and share column one; 50 %
    // (y 45) is 10 from both, under one box height (13.2), so it goes to
    // column two, after the widest label of column one ("TH↑100%").
    let (_, labels) = placed(TWO_LANES);
    let x_of = |text: &str| labels.iter().find(|label| label.text == text).map(|l| l.x);
    assert_eq!(x_of("TH↑100%"), Some(164.0));
    assert_eq!(x_of("TH↓0%"), Some(164.0));
    let second = x_of("TH↑50%").unwrap_or_default();
    assert!((second - (164.0 + chars(7) + 4.0)).abs() < 1e-9);
    assert_no_overlap(&labels);
}

#[test]
fn many_close_levels_never_overlap() {
    let labels = placed(
        "{signal: [{name: 'v', wave: '0101'}, {name: 'w', wave: '1010'}],
          edge: [{edge: 'v:0~>w:1', thresholdHigh: 60, thresholdLow: 40},
                 {edge: 'v:1~>v:2', thresholdHigh: 55, thresholdLow: 45},
                 {edge: 'w:2~>w:3', thresholdHigh: 50, thresholdLow: 52.5}]}",
    );
    let (layout, labels) = labels;
    assert_eq!(labels.len(), 8);
    assert_no_overlap(&labels);
    // Each label stays level with its own line.
    for label in &labels {
        assert_eq!(label.y, level_y(&layout, label.line.lane, label.line.level));
    }
}

#[test]
fn labels_start_past_an_edge_label_beyond_the_waves() {
    // Waves end at 80 (two cycles); the 25-character edge label is centred
    // at x 26 (between the nodes at 6 and 46), its box 25 chars + 2 wide,
    // so it reaches past the waves.
    let (_, labels) = placed(
        "{signal: [{name: 'v', wave: '01'}],
          edge: [{edge: 'v:0->v:1 alongedgelabelthatoverrun', thresholdHigh: 90}]}",
    );
    let width = chars(25) + 2.0;
    let box_right = width - ((width.trunc() as i64) >> 1) as f64;
    let expected = 26.0 + box_right + 4.0;
    assert_eq!(labels.len(), 1);
    assert!((labels[0].x - expected).abs() < 1e-9, "{labels:?}");
}

#[test]
fn labels_start_past_the_node_letters() {
    // Waves end at 80; a node written past the wave sits at x 86
    // (position 2 * 40 + 6), and its letter box reaches further.
    let (_, labels) = placed(
        "{signal: [{name: 'v', wave: '01', node: '..a'}],
          edge: [{edge: 'a->a', thresholdLow: 10}]}",
    );
    let width = chars(1) + 2.0;
    let box_right = width - ((width.trunc() as i64) >> 1) as f64;
    assert_eq!(labels.len(), 1);
    assert!(
        (labels[0].x - (86.0 + box_right + 4.0)).abs() < 1e-9,
        "{labels:?}"
    );
}

#[test]
fn vscale_stretches_the_distance_between_rails() {
    let (_, layout, svg) = drawn(
        "{signal: [{name: 'v', wave: '01'}, {name: 'w', wave: '10'}], config: {vscale: 2},
          edge: [{edge: 'w:0->w:1', thresholdHigh: 90, thresholdLow: 10}]}",
    );
    // Lane 1 at vscale 2: high rail at 10 + 60, low rail 40 below.
    assert_eq!(level_y(&layout, 1, 100.0), 70.0);
    assert_eq!(level_y(&layout, 1, 0.0), 110.0);
    assert!(svg.contains(r##"y1="74""##));
    assert!(svg.contains(r##"y1="106""##));
}

#[test]
fn decimals_are_kept_in_the_label() {
    let (_, _, svg) = drawn(
        "{signal: [{name: 'v', wave: '01'}],
          edge: [{edge: 'v:0->v:1', thresholdLow: 12.5}]}",
    );
    assert!(svg.contains(">TH↓12.5%</text>"));
    assert!(svg.contains(r##"y1="22.5""##));
}

#[test]
fn the_diagram_widens_to_fit_the_last_column() {
    let (document, layout, _) = drawn(TWO_LANES);
    let theme = Theme::light();
    // Column two ends at 164 + "TH↑100%" + 4 + "TH↑50%"; then 4 more,
    // past the waves group's offset xg + 0.5.
    let right = 164.0 + chars(7) + 4.0 + chars(6);
    let extra = extra_width(&document, &layout, &theme);
    assert!((extra - (layout.xg + 0.5 + right + 4.0 - layout.width)).abs() < 1e-9);
    let rendered = crate::render_document(&document, &theme, &Default::default());
    assert!((rendered.width - (layout.width + extra)).abs() < 1e-9);
}

#[test]
fn no_thresholds_draw_nothing_and_widen_nothing() {
    let (document, layout, svg) =
        drawn("{signal: [{name: 'a', wave: '01'}], edge: [{edge: 'a:0~>a:1'}]}");
    assert!(svg.is_empty());
    assert_eq!(extra_width(&document, &layout, &Theme::light()), 0.0);
}
