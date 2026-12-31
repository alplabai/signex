//! Where an Active Bar sits across the window: centred on the canvas between
//! the docks (#2843, #2854). The schematic, symbol and PCB bars fit the
//! canvas, the tools that do not fit moving into an overflow menu (#4183);
//! the footprint bar scrolls one run of slots instead. All of them and their
//! dropdowns place through [`BarSpan`].

use signex_widgets::active_bar::{ActiveBarItem, Metrics};

/// Gap kept between a dropdown panel and the canvas's right edge.
pub(crate) const PANEL_EDGE_MARGIN: f32 = 4.0;

/// The horizontal run of the canvas between the docks, in window
/// coordinates, and the window it sits in. The bar centres on the canvas;
/// one still wider than the canvas (the footprint bar's least width) is
/// kept inside the window.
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

    /// The widest a bar that fits this canvas is drawn: the canvas between
    /// the docks (#4183). A bar exactly as wide as the canvas keeps every
    /// tool.
    pub(crate) fn max_bar_width(self) -> f32 {
        self.width.max(0.0)
    }

    /// `items` fitted to this canvas under `m` (#4183): the slots that fit,
    /// then the more button `more` builds from how many stayed and the slots
    /// that did not; and those slots, in their order. `items` unchanged and
    /// nothing hidden when every slot fits.
    pub(crate) fn fit<M: 'static + Clone>(
        self,
        items: Vec<ActiveBarItem<M>>,
        m: &Metrics,
        more: impl FnOnce(usize, &[ActiveBarItem<M>]) -> ActiveBarItem<M>,
    ) -> (Vec<ActiveBarItem<M>>, Vec<ActiveBarItem<M>>) {
        use signex_widgets::active_bar::overflow;
        let Some(kept) = overflow::kept_slots(&items, self.max_bar_width(), m) else {
            return (items, Vec::new());
        };
        let (mut shown, hidden) = overflow::split_kept(items, kept);
        shown.push(more(kept, &hidden));
        (shown, hidden)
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
