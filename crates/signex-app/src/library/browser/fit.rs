//! Library Browser — what gives way as the tab narrows (#2701, decided
//! 2026-11-29).
//!
//! Wide, every pane takes its own width. Narrower, the preview pane folds
//! first, into a rail whose toggle shows it again (as a collapsed dock panel
//! does). Narrower still, the sidebar folds into an icon rail. The grid's
//! columns never shrink: a grid with less room than its columns scrolls
//! sideways. Under [`MIN_BROWSER_W`](super::MIN_BROWSER_W), the smallest
//! width supported, the whole tab scrolls sideways inside its frame.

use super::preview::PREVIEW_W;
use super::sidebar::SIDEBAR_W;

const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// Width of the rails the sidebar and the preview pane fold into: the
/// collapsed dock rail, with a hairline gap each side.
pub(super) const RAIL_W: f32 = crate::styles::ChromeMetrics::DEFAULT.rail + 2.0 * SP.xs;

/// Room the grid keeps before a pane gives way: the default columns from
/// the Internal PN through the Lifecycle pill and the always-shown Updated
/// column (856 px) and the row insets (864 px), rounded up.
pub(super) const GRID_MIN_W: f32 = 880.0;

/// Under this width the preview pane folds into its rail: the sidebar, the
/// grid's room and the pane no longer fit side by side.
pub(super) const PREVIEW_FOLD_W: f32 = SIDEBAR_W + GRID_MIN_W + PREVIEW_W;

/// Under this width the sidebar folds into its icon rail as well: the
/// sidebar, the grid's room and the folded preview's rail no longer fit.
pub(super) const SIDEBAR_FOLD_W: f32 = SIDEBAR_W + GRID_MIN_W + RAIL_W;

/// How the tab lays out at a width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fit {
    /// Sidebar, grid and preview pane, each at its own width.
    Full,
    /// The preview pane folded into its rail.
    PreviewFolded,
    /// The preview pane and the sidebar both folded into rails.
    SidebarFolded,
}

impl Fit {
    /// The fit of a tab `width` wide.
    pub(super) fn at(width: f32) -> Self {
        if width >= PREVIEW_FOLD_W {
            Fit::Full
        } else if width >= SIDEBAR_FOLD_W {
            Fit::PreviewFolded
        } else {
            Fit::SidebarFolded
        }
    }

    /// The preview pane is folded into its rail.
    pub(super) fn preview_folded(self) -> bool {
        self != Fit::Full
    }

    /// The sidebar is folded into its icon rail.
    pub(super) fn sidebar_folded(self) -> bool {
        self == Fit::SidebarFolded
    }

    /// Width the left column takes: the sidebar or its rail.
    #[cfg(test)]
    pub(super) fn sidebar_w(self) -> f32 {
        if self.sidebar_folded() {
            RAIL_W
        } else {
            SIDEBAR_W
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The breakpoints come from the panes' own widths, in order: the
    /// preview folds before the sidebar, and the smallest supported width
    /// is past both folds. There (Caner, 2026-11-29) the grid gets the room
    /// left between the two rails, and its columns keep their widths and
    /// scroll sideways; `grid_scroll_tests` lays that out.
    #[test]
    #[expect(
        clippy::assertions_on_constants,
        reason = "the breakpoints are derived constants; this pins their order if a pane width changes"
    )]
    fn the_preview_folds_before_the_sidebar_and_the_smallest_width_folds_both() {
        assert!(PREVIEW_FOLD_W > SIDEBAR_FOLD_W);
        assert!(SIDEBAR_FOLD_W > super::super::MIN_BROWSER_W);
        assert!(super::super::MIN_BROWSER_W > RAIL_W + RAIL_W);
        assert_eq!(Fit::at(PREVIEW_FOLD_W), Fit::Full);
        assert_eq!(Fit::at(PREVIEW_FOLD_W - 1.0), Fit::PreviewFolded);
        assert_eq!(Fit::at(SIDEBAR_FOLD_W), Fit::PreviewFolded);
        assert_eq!(Fit::at(SIDEBAR_FOLD_W - 1.0), Fit::SidebarFolded);
        assert_eq!(Fit::at(super::super::MIN_BROWSER_W), Fit::SidebarFolded);
        assert_eq!(Fit::at(f32::INFINITY), Fit::Full);
    }

    /// Review of #3316: the grid's room holds the default columns side by
    /// side, the always-shown Updated column and the row insets included, so
    /// a grid that keeps its room never scrolls sideways with the default
    /// columns.
    #[test]
    fn the_grids_room_holds_the_default_columns_with_updated() {
        use super::super::columns::{ColumnKind, GridColumn};
        use super::super::layout;
        let browser = crate::library::state::LibraryBrowserState::new("lib.snxlib".into());
        let derived: Vec<GridColumn> = [
            ColumnKind::InternalPn,
            ColumnKind::Manufacturer,
            ColumnKind::Mpn,
            ColumnKind::Description,
            ColumnKind::Rev,
            ColumnKind::Symbol,
            ColumnKind::Footprint,
            ColumnKind::Updated,
            ColumnKind::Parameter("value".into()),
        ]
        .into_iter()
        .map(|kind| GridColumn {
            label: String::new(),
            kind,
            width: 120.0,
        })
        .collect();
        let shown =
            layout::graphite_columns(&derived, |kind| browser.column_shown(&kind.sort_key()));
        assert!(
            shown.iter().any(|c| matches!(c.kind, ColumnKind::Updated)),
            "Updated shows by default"
        );
        let natural = super::super::grid::columns_width(&layout::slots(&shown, true), false);
        assert!(natural <= GRID_MIN_W, "{natural} > {GRID_MIN_W}");
        assert!(
            GRID_MIN_W - natural < 20.0,
            "the room is the columns rounded up: {natural} vs {GRID_MIN_W}"
        );
    }
}
