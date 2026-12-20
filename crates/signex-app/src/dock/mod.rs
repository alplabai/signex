//! Panel docking system — wraps PaneGrid regions with tabbed panels.
//!
//! Signex has 3 dock regions (left, right, bottom) plus a center canvas.
//! The side docks run the full height; the bottom dock sits under the canvas.
//! Each region can hold multiple panels as tabs.

mod first_run;
mod graphite;
mod kept_panels;
mod layout_sync;
pub(crate) mod measure;
mod placement;
mod side_width;
mod state;
mod tab_fit;
mod types;
mod view;

pub use first_run::{GRAPHITE_BOTTOM_HEIGHT, graphite_first_run};
pub use layout_sync::{
    DOCK_LAYOUT_SAVE_DEBOUNCE, DockLayoutBarrier, DockLayoutMsg, DockLayoutSnapshot,
    DockLayoutStore, DockLayoutSync, DockLayoutWrite, KeptPanelKey, RegionLayout,
};
pub use placement::{DropGeometry, RegionExtent, drop_target};
pub use side_width::{
    DEFAULT_LEFT_DOCK_WIDTH, DEFAULT_RIGHT_DOCK_WIDTH, DOCK_HANDLE, MIN_CANVAS_WIDTH,
    MIN_SIDE_DOCK_WIDTH,
};
pub use types::{
    DockArea, DockMenuRows, DockMessage, DockTabAction, DockTabMenu, EditorContext, FloatingPanel,
    PanelPosition, PanelSite, PanelTitleRow,
};
#[cfg(test)]
pub(crate) use view::{has_own_header, panel_body};
pub(crate) use view::{panel_body_with, title_actions};
