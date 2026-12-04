// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-over-under.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! Bars on a lane's high rail (`over`) and low rail (`under`). One
//! character per cycle: `1`…`8` start a bar in that colour (any other
//! character but `.` and `0` in the first), `.` continues it and `0` ends
//! it. An `over` bar ends in a small serif.

use crate::layout::Layout;
use crate::skin::translate;
use crate::source::Lane;
use crate::svg::{Element, number};
use crate::theme::{Color, Theme};

/// The gap left after a bar's start, as upstream.
const START_GAP: f64 = 12.0;
/// The size of an `over` bar's end serif.
const SERIF: f64 = 7.0;

/// Which rail a bar string marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rail {
    Over,
    Under,
}

fn colour(c: char, theme: &Theme) -> Color {
    let index = c.to_digit(10).filter(|digit| (1..=8).contains(digit));
    index
        .and_then(|digit| theme.bar_colours.get(digit as usize - 1))
        .copied()
        .unwrap_or(theme.bar_colours[0])
}

/// The bar groups of `lane`, in lane coordinates; a bar or serif wholly
/// outside the wave area is left out (one that straddles it is cut by the
/// waves clip in `render::mod`).
pub(super) fn over_under(lane: &Lane, layout: &Layout, theme: &Theme) -> Vec<Element> {
    [(Rail::Over, &lane.over), (Rail::Under, &lane.under)]
        .into_iter()
        .filter_map(|(rail, bars)| bar_group(rail, bars.as_deref()?, lane, layout, theme))
        .collect()
}

fn bar_group(
    rail: Rail,
    bars: &str,
    lane: &Lane,
    layout: &Layout,
    theme: &Theme,
) -> Option<Element> {
    // One cycle of this lane, and the shift its phase and `hbounds` give,
    // the same as the bricks and nodes.
    let cycle = 2.0 * layout.xs * lane.period * layout.hscale;
    let shift = -layout.xs * (lane.phase * 2.0 + layout.xmin);
    let y = if rail == Rail::Under { layout.ys } else { 0.0 };
    let mut group = Element::new("g")
        .attr("transform", translate(shift, y))
        .num("stroke-width", 3.0 * theme.stroke_width);
    // A bar from cycle `start` to cycle `end`, with an end serif on `over`
    // bars that a character closes.
    let push_bar = |group: &mut Element, start: usize, end: usize, colour: Color, closed: bool| {
        let (x1, x2) = (cycle * start as f64 + START_GAP, cycle * end as f64);
        if layout.in_waves(shift + x1.min(x2), shift + x1.max(x2)) {
            group.push(
                Element::new("line")
                    .num("x1", x1)
                    .num("x2", x2)
                    .paint("stroke", colour),
            );
        }
        let serif_shows = layout.in_waves(shift + x2 - SERIF, shift + x2);
        if closed && rail == Rail::Over && serif_shows {
            group.push(serif(x2, colour));
        }
    };
    let mut open: Option<(usize, Color)> = None;
    let mut count = 0usize;
    for (index, c) in bars.chars().enumerate() {
        count = index + 1;
        if c == '.' {
            continue;
        }
        if let Some((start, bar_colour)) = open {
            push_bar(&mut group, start, index, bar_colour, true);
        }
        open = (c != '0').then(|| (index, colour(c, theme)));
    }
    if let Some((start, bar_colour)) = open {
        push_bar(&mut group, start, count, bar_colour, false);
    }
    (!group.is_empty()).then_some(group)
}

fn serif(x: f64, colour: Color) -> Element {
    let d = format!(
        "m{} 0 l{} {} v-{} z",
        number(x - SERIF),
        number(SERIF),
        number(SERIF),
        number(SERIF)
    );
    Element::new("path")
        .attr("d", d)
        .attr("stroke", "none")
        .paint("fill", colour)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_pick_the_colour_and_others_the_first() {
        let theme = Theme::light();
        assert_eq!(colour('3', &theme), theme.bar_colours[2]);
        assert_eq!(colour('x', &theme), theme.bar_colours[0]);
        assert_eq!(colour('9', &theme), theme.bar_colours[0]);
    }
}
