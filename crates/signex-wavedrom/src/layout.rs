// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/lane.js, lib/render-signal.js, lib/render-wave-lane.js, lib/insert-svg-template.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! Sizes and offsets of a timing diagram. `vscale` (a Signex extension)
//! scales the lane pitch and brick height; text sizes and the head and
//! foot rows do not scale.

use crate::document::Document;
use crate::render::text::{caption_extra, caption_width, width};
use crate::skin::{BRICK_HEIGHT, BRICK_WIDTH};
use crate::source::text::RichText;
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
    pub lanes: usize,
    pub width: f64,
    pub height: f64,
}

/// Space kept between a caption and the left and right edges of the SVG.
pub(crate) const CAPTION_MARGIN: f64 = 4.0;

impl Layout {
    /// Top of the lane area.
    pub fn top(&self) -> f64 {
        self.yh0 + self.yh1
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
        .map(|lane| lane.bricks.len())
        .max()
        .unwrap_or(0);
    let xmax = (longest as f64).min(config.xmax - config.xmin).max(0.0);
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
    layout
}
