//! Where an Active Bar sits across the window: centred on the canvas between
//! the docks, kept whole when wider than the canvas and kept inside the
//! window (#2843, #2854). The schematic, symbol, footprint and PCB bars and
//! their dropdowns all place through [`BarSpan`].

use signex_widgets::active_bar::{ActiveBarItem, Metrics};

/// Gap kept between a dropdown panel and the canvas's right edge.
pub(crate) const PANEL_EDGE_MARGIN: f32 = 4.0;

/// The horizontal run of the canvas between the docks, in window
/// coordinates, and the window it sits in. The bar centres on the canvas;
/// one wider than the canvas stays whole and is kept inside the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarSpan {
    pub x: f32,
    pub width: f32,
    pub window_width: f32,
}

impl BarSpan {
    /// A canvas that is the whole window, `width` wide.
    #[cfg(test)]
    pub(crate) fn window(width: f32) -> Self {
        Self {
            x: 0.0,
            width,
            window_width: width,
        }
    }

    /// Window x of a bar `bar_width` wide: centred on the canvas, then
    /// moved as little as keeps it inside the window.
    pub(crate) fn bar_left(self, bar_width: f32) -> f32 {
        let centred = self.x + (self.width - bar_width) / 2.0;
        centred.min(self.window_width - bar_width).max(0.0)
    }

    /// This span grown to cover `bar`, so a dropdown of a bar wider than
    /// the canvas can stay under its trigger.
    pub(crate) fn covering(self, bar: &PlacedBar) -> Self {
        let left = self.x.min(bar.left);
        let right = (self.x + self.width).max(bar.left + bar.width);
        Self {
            x: left,
            width: right - left,
            ..self
        }
    }

    /// Window x of a dropdown panel under a trigger at `trigger_x`, moved
    /// left when it would pass the span's right edge, and kept in the window.
    pub(crate) fn panel_x(self, trigger_x: f32, panel_width: f32) -> f32 {
        let right = self.x + self.width;
        let x = if trigger_x + panel_width + PANEL_EDGE_MARGIN > right {
            (right - panel_width - PANEL_EDGE_MARGIN).max(self.x)
        } else {
            trigger_x
        };
        x.min(self.window_width - panel_width - PANEL_EDGE_MARGIN)
            .max(0.0)
    }

    /// Where the whole bar `items` draw under `m` lands in this span, with
    /// the trigger `opens` picks out.
    pub(crate) fn place<M: 'static + Clone>(
        self,
        items: &[ActiveBarItem<M>],
        m: &Metrics,
        opens: impl Fn(&ActiveBarItem<M>) -> bool,
    ) -> PlacedBar {
        let (offsets, width) = signex_widgets::active_bar::slot_offsets(items, m);
        let left = self.bar_left(width);
        PlacedBar {
            left,
            width,
            trigger_x: items.iter().position(opens).map(|i| left + offsets[i]),
        }
    }

    /// Window x of the panel `panel_width` wide that `placed`'s trigger
    /// opens: under the trigger, on the canvas or under the bar.
    pub(crate) fn dropdown_x(self, placed: &PlacedBar, panel_width: f32) -> Option<f32> {
        let trigger_x = placed.trigger_x?;
        Some(self.covering(placed).panel_x(trigger_x, panel_width))
    }
}

/// The bar as drawn in a [`BarSpan`], in window coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedBar {
    pub left: f32,
    pub width: f32,
    /// Window x of the menu's trigger; `None` when the bar has none.
    pub trigger_x: Option<f32>,
}
