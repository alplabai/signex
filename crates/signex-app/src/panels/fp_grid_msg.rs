//! The Grid Manager messages of the footprint editor's Properties panel,
//! split out of `PanelMsg` (`PanelMsg::FpEditorGrid`) so that enum keeps
//! under the file-size cap.

/// What the Grid Manager table of the footprint editor sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FpGridMsg {
    /// The `Add` button: a new grid, active at once.
    Added,
    /// A row's first column: make the row at this index the active grid; its
    /// step, displays and multiplier go onto the snap options the canvas and
    /// the snap read.
    ActiveSet(usize),
    /// The `Properties` button: the Ctrl+G Cartesian Grid Editor modal for
    /// the active grid.
    PropertiesOpened,
    /// The `Delete` button: the active grid goes (one always stays).
    Deleted,
}
