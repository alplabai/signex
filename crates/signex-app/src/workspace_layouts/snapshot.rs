//! The whole workspace as one unit (#3069): the dock exactly as it is (every
//! region's panels, tab order, front tab, collapsed flag and offset, the
//! floating panels, the side docks' widths), the bottom dock's height, the
//! document-area split, the order of the document tabs and the focused one.
//! A named layout (`model`) arranges panels only; a snapshot puts the whole
//! arrangement back. Plain data and pure rules; the capture and the restore
//! are `app/handlers/workspace_snapshot.rs`. Design: docs/WORKSPACE_LAYOUTS.md,
//! "Workspace snapshot".

use std::fmt;
use std::mem::Discriminant;
use std::path::PathBuf;

use crate::app::{TabInfo, TabKind, TileLayout};
use crate::dock::{DockArea, DockLayoutSnapshot};
use crate::panels::PanelKind;

/// Which document tab: its path and the kind of tab, since a board's Layer
/// Stack tab shares the board's path.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TabKey {
    pub path: PathBuf,
    kind: Discriminant<TabKind>,
}

impl TabKey {
    pub fn of(tab: &TabInfo) -> Self {
        Self {
            path: tab.path.clone(),
            kind: std::mem::discriminant(&tab.kind),
        }
    }
}

/// One saved workspace.
#[derive(Clone, PartialEq)]
pub struct WorkspaceSnapshot {
    /// The dock, settled: no drag, hover, drop preview or tab menu. It holds
    /// the side docks' chosen widths; the shown ones are those fitted to
    /// the window, as after any change of the dock.
    pub dock: DockArea,
    /// The bottom dock's height, px.
    pub bottom_height: f32,
    /// How the document area was split (View ▸ Window ▸ Tile).
    pub tiling: Option<TileLayout>,
    /// The document tabs, in strip order.
    pub tabs: Vec<TabKey>,
    /// The tab in front of the main window.
    pub focused: Option<TabKey>,
    /// The panels in a window of their own. A restore leaves one the user
    /// has docked since where it is.
    pub detached: Vec<PanelKind>,
}

impl fmt::Debug for WorkspaceSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WorkspaceSnapshot")
            .field("dock", &DockLayoutSnapshot::capture(&self.dock))
            .field("floating", &self.dock.floating)
            .field("bottom_height", &self.bottom_height)
            .field("tiling", &self.tiling)
            .field("tabs", &self.tabs)
            .field("focused", &self.focused)
            .field("detached", &self.detached)
            .finish()
    }
}

/// `dock` without what only lasts while the pointer is down or a menu is
/// open, so a snapshot never brings back a half-finished gesture, and with
/// no editor's default dock owed: the arrangement is the user's own.
pub fn settled_dock(dock: &DockArea) -> DockArea {
    let mut settled = dock.clone();
    settled.drop_owed_seeds();
    settled.tab_drag = None;
    settled.hovered_tab = None;
    settled.drop_preview = None;
    settled.tab_menu = None;
    for floating in &mut settled.floating {
        floating.dragging = false;
    }
    settled
}

impl WorkspaceSnapshot {
    /// This snapshot as it reads once the tabs it names but `open` lacks are
    /// gone: what a restore gives after documents closed in between. A
    /// focused tab that closed leaves the focus to the restore.
    pub fn without_closed(&self, open: &[TabKey]) -> Self {
        let mut kept = self.clone();
        kept.tabs.retain(|tab| open.contains(tab));
        if kept.focused.as_ref().is_some_and(|tab| !open.contains(tab)) {
            kept.focused = None;
        }
        kept
    }
}

/// The order to put the `current` tabs in for a snapshot that saved
/// `saved`: indices into `current`. The tabs the snapshot names come first,
/// in its order; tabs opened since keep their own order after them. A
/// saved tab that closed in between is skipped.
pub fn restored_tab_order(current: &[TabKey], saved: &[TabKey]) -> Vec<usize> {
    let rank = |tab: &TabKey| saved.iter().position(|s| s == tab).unwrap_or(saved.len());
    let mut order: Vec<usize> = (0..current.len()).collect();
    // Stable: tabs of one rank (the new ones) keep their order.
    order.sort_by_key(|&index| rank(&current[index]));
    order
}
