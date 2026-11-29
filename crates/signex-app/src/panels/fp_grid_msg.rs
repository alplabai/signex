//! The Grid Manager messages of the footprint editor's Properties panel,
//! split out of `PanelMsg` (`PanelMsg::FpEditorGrid`) so that enum keeps
//! under the file-size cap. Rows are named by their index in the list: the
//! order is the priority, top highest, and the last row is the base grid
//! (#3284).

/// What the Grid Manager table of the footprint editor sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FpGridMsg {
    /// The `Add` button: a new grid at the top of the priority, active.
    Added,
    /// A row's first column: make the row the active grid; its step,
    /// displays and multiplier go onto the snap options the canvas and the
    /// snap read.
    ActiveSet(usize),
    /// A row's ⋯ button: open or close its menu.
    MenuToggled(usize),
    /// The menu's Color: the row's swatch steps to the next color.
    ColorStepped(usize),
    /// The menu's Origin: show or hide the row's Origin X and Y.
    OriginToggled(usize),
    /// The menu's Properties: show or hide the row's Name and Origin.
    PropertiesToggled(usize),
    /// The menu's Move Up or Move Down (`true`: up), one place in priority.
    Moved {
        idx: usize,
        up: bool,
    },
    /// The menu's Delete.
    Deleted(usize),
    NameTyped(usize, String),
    OriginXTyped(usize, String),
    OriginYTyped(usize, String),
    /// Properties' Display and multiplier: the Ctrl+G dialog of the row.
    DisplayDialogOpened(usize),
    /// A row's handle was pressed: a drag began.
    DragStarted(usize),
    /// The pointer entered or left a row.
    RowEntered(usize),
    RowLeft(usize),
    /// The button was released anywhere: the drag ends, nothing moves.
    DragEnded,
    /// The drag was released over row `to`: row `from` takes its place in
    /// the priority, one undo step.
    Dropped {
        from: usize,
        to: usize,
    },
}
