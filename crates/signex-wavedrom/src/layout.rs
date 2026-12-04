// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/lane.js, lib/render-signal.js, lib/render-wave-lane.js, lib/insert-svg-template.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! Sizes and offsets of a timing diagram. `vscale` (a Signex extension)
//! scales the lane pitch and brick height; text sizes and the head and
//! foot rows do not scale.

use crate::document::Document;
use crate::limits::MAX_BRICKS_PER_LANE;
use crate::path_extent::{Extent, extent};
use crate::render::text::{caption_extra, caption_width, width};
use crate::skin::{BRICK_HEIGHT, BRICK_WIDTH};
use crate::source::text::RichText;
use crate::source::{Config, Lane};
use crate::theme::Theme;

/// Where everything goes, in SVG user units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Layout {
    /// Width of a half-cycle brick.
    pub xs: f64,
    /// Height of a brick.
    pub ys: f64,
    /// Top of the first lane's bricks.
    pub y0: f64,
    /// Lane pitch.
    pub yo: f64,
    /// Lane names end here, left of the waves.
    pub name_x: f64,
    /// Text baseline inside a lane.
    pub ym: f64,
    /// A data label's x inside its brick; also a node's.
    pub xlabel: f64,
    pub hscale: f64,
    pub xmin: f64,
    /// Bricks shown.
    pub xmax: f64,
    /// Left edge of the waves.
    pub xg: f64,
    /// Head tick row and head text row heights; foot likewise.
    pub yh0: f64,
    pub yh1: f64,
    pub yf0: f64,
    pub yf1: f64,
    /// Centre of the head and foot text, from the left edge of the waves.
    pub head_x: f64,
    pub foot_x: f64,
    /// Room added above everything for a piece-wise path that rises past
    /// the top.
    pub pad_top: f64,
    pub lanes: usize,
    pub width: f64,
    pub height: f64,
}

/// Space kept between a caption and the left and right edges of the SVG.
pub(crate) const CAPTION_MARGIN: f64 = 4.0;
/// Most the SVG grows above or below for piece-wise paths; a path past it
/// is cut by the SVG edge.
pub(crate) const PATH_GROWTH_MAX: f64 = 1000.0;

/// Where a piece-wise lane's path is placed in the waves group: x scale
/// (one unit is one cycle of the lane), x shift (phase and `hbounds`) and
/// the low rail's y. The same rule as the lane's bricks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PathPlacement {
    pub sx: f64,
    pub shift: f64,
    pub low_rail: f64,
}

impl Layout {
    /// Top of the lane area.
    pub fn top(&self) -> f64 {
        self.pad_top + self.yh0 + self.yh1
    }

    /// Width of the wave area, from the waves' left edge: bars, gap marks
    /// and piece-wise paths are clipped to `0..wave_width()`.
    pub fn wave_width(&self) -> f64 {
        self.xmax * self.xs
    }

    /// Whether something spanning `left..right` (waves coordinates) shows in
    /// the wave area at all.
    pub fn in_waves(&self, left: f64, right: f64) -> bool {
        right > 0.0 && left < self.wave_width()
    }

    /// How lane `index`'s piece-wise path is placed.
    pub fn path_placement(&self, lane: &Lane, index: usize) -> PathPlacement {
        PathPlacement {
            sx: 2.0 * self.xs * self.hscale * lane.period,
            shift: -self.xs * (lane.phase * 2.0 + self.xmin),
            low_rail: self.yo * index as f64 + self.ys + self.y0,
        }
    }

    /// The box lane `index`'s piece-wise path covers, in waves coordinates;
    /// `None` when it has no path or the box is not finite.
    pub fn path_box(&self, lane: &Lane, index: usize) -> Option<Extent> {
        let e = extent(lane.piece_wise.as_ref()?)?;
        let at = self.path_placement(lane, index);
        let placed = Extent {
            min_x: at.shift + at.sx * e.min_x,
            max_x: at.shift + at.sx * e.max_x,
            min_y: at.low_rail - self.ys * e.max_y,
            max_y: at.low_rail - self.ys * e.min_y,
        };
        let finite = [placed.min_x, placed.max_x, placed.min_y, placed.max_y]
            .iter()
            .all(|value| value.is_finite());
        finite.then_some(placed)
    }

    /// Height of all the lanes.
    pub fn lanes_height(&self) -> f64 {
        self.lanes as f64 * self.yo
    }

    /// Left edge of the waves group in the SVG.
    pub fn waves_left(&self) -> f64 {
        self.xg + 0.5
    }

    /// Centres a caption `width` wide over the waves when it fits, else
    /// moves it right so it starts `CAPTION_MARGIN` inside the SVG. Gives
    /// the centre (from the left edge of the waves) and the SVG width the
    /// caption needs on its right.
    fn place_caption(&self, width: f64) -> (f64, f64) {
        let left = self.waves_left();
        let centred = left + self.xmax * self.xs / 2.0;
        if width <= 0.0 {
            return (centred - left, 0.0);
        }
        let centre = centred.max(CAPTION_MARGIN + width / 2.0);
        (centre - left, centre + width / 2.0 + CAPTION_MARGIN)
    }
}

/// The caption text row's height: 46, plus a muted subtitle line.
fn caption_height(text: Option<&RichText>, theme: &Theme) -> f64 {
    if text.is_some_and(|text| !text.is_empty()) {
        46.0 + caption_extra(text, theme)
    } else {
        0.0
    }
}

/// How far right, in bricks, a lane's piece-wise path reaches, so the
/// diagram is wide enough for it; whole bricks, at most the per-lane cap.
fn piece_wise_reach(lane: &Lane, config: &Config) -> f64 {
    let Some(e) = lane.piece_wise.as_deref().and_then(extent) else {
        return 0.0;
    };
    let reach = 2.0 * config.hscale * lane.period * e.max_x - (lane.phase * 2.0 + config.xmin);
    if reach.is_finite() {
        reach.ceil().clamp(0.0, MAX_BRICKS_PER_LANE as f64)
    } else {
        0.0
    }
}

/// Lays out `document` with `theme`'s font metrics.
pub(crate) fn layout(document: &Document, theme: &Theme) -> Layout {
    let config = &document.source.config;
    let vscale = config.vscale;
    let xs = BRICK_WIDTH;
    let ys = BRICK_HEIGHT * vscale;
    let name_x = -10.0;
    let longest = document
        .lanes
        .iter()
        .map(|lane| lane.bricks.len() as f64)
        .chain(
            document
                .source
                .lanes
                .iter()
                .map(|lane| piece_wise_reach(lane, config)),
        )
        .fold(0.0, f64::max);
    let xmax = longest.min(config.xmax - config.xmin).max(0.0);
    let size = theme.font.size_px();
    let names_right = document
        .source
        .lanes
        .iter()
        .map(|lane| {
            let name = lane.name.as_ref().map_or_else(
                || theme.font.width(" ", size),
                |name| width(name, size, theme),
            );
            name + lane.indent
        })
        .fold(0.0, f64::max);
    let xg = ((names_right - name_x) / xs).ceil() * xs;
    let head = &document.source.head;
    let foot = &document.source.foot;
    let lanes = document.source.lanes.len();
    let mut layout = Layout {
        xs,
        ys,
        y0: 5.0 * vscale,
        yo: 30.0 * vscale,
        name_x,
        ym: ys / 2.0 + 5.0,
        xlabel: 6.0,
        hscale: config.hscale,
        xmin: config.xmin,
        xmax,
        xg,
        yh0: if head.has_ticks() { 20.0 } else { 0.0 },
        yh1: caption_height(head.text.as_ref(), theme),
        yf0: if foot.has_ticks() { 20.0 } else { 0.0 },
        yf1: caption_height(foot.text.as_ref(), theme),
        head_x: 0.0,
        foot_x: 0.0,
        pad_top: 0.0,
        lanes,
        width: 0.0,
        height: 0.0,
    };
    let (head_x, head_right) = layout.place_caption(caption_width(head.text.as_ref(), theme));
    let (foot_x, foot_right) = layout.place_caption(caption_width(foot.text.as_ref(), theme));
    layout.head_x = head_x;
    layout.foot_x = foot_x;
    layout.width = (xg + xs * (xmax + 1.0)).max(head_right).max(foot_right);
    layout.height = layout.lanes_height() + layout.yh0 + layout.yh1 + layout.yf0 + layout.yf1;
    grow_for_paths(&mut layout, document, theme);
    layout
}

/// Grows the SVG above and below so every piece-wise path that shows in
/// the wave area fits, by at most `PATH_GROWTH_MAX` each way. Lanes keep
/// their place relative to each other; growth above moves everything down.
fn grow_for_paths(layout: &mut Layout, document: &Document, theme: &Theme) {
    let half_stroke = theme.stroke_width / 2.0;
    let (top, bottom) = document
        .source
        .lanes
        .iter()
        .enumerate()
        .filter_map(|(index, lane)| layout.path_box(lane, index))
        .filter(|b| layout.in_waves(b.min_x, b.max_x))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(top, bottom), b| {
            (
                top.min(b.min_y - half_stroke),
                bottom.max(b.max_y + half_stroke),
            )
        });
    if !top.is_finite() || !bottom.is_finite() {
        return;
    }
    // The waves group sits at `top() + 0.5`.
    let origin = layout.top() + 0.5;
    layout.pad_top = (-(origin + top)).clamp(0.0, PATH_GROWTH_MAX);
    layout.height += layout.pad_top;
    let lowest = layout.pad_top + origin + bottom;
    let below = (lowest - layout.height).clamp(0.0, PATH_GROWTH_MAX);
    layout.height += below;
}

#[cfg(test)]
mod tests;
