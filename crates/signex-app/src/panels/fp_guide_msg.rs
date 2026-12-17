//! The Guides section's + of the footprint editor's Properties panel, on
//! the Snap & Grid page and the board sketch body (#2727, Caner
//! 2026-12-16): + opens a menu of Vertical and Horizontal; a pick arms the
//! next canvas click to place that guide.

/// What the Guides header's + and its menu send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpGuideMsg {
    /// The + was pressed: open or close the menu.
    MenuToggled,
    /// A press outside the open menu: it closes.
    MenuClosed,
    /// Vertical was picked: the next canvas click places a vertical guide.
    VerticalPicked,
    /// Horizontal was picked: the next canvas click places a horizontal
    /// guide.
    HorizontalPicked,
}
