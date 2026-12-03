//! v0.26 — right-click canvas context menu state.

use super::pad::AlignOp;

/// `(x, y)` are **window-absolute** screen coords (already include
/// menu-bar + tab-bar offsets). `target` records what the cursor was
/// over at right-click time so the renderer can pick between the
/// empty-canvas variant and the on-pad variant. `submenu` tracks
/// which submenu (if any) is expanded in place.
#[derive(Debug, Clone)]
pub struct FootprintContextMenuState {
    pub x: f32,
    pub y: f32,
    pub target: FootprintContextTarget,
    pub submenu: Option<FootprintContextSubmenu>,
}

/// One instance of a sketch pattern, as the canvas right-click found it
/// (mockup rows 221 and 126): which pattern, which slot, and whether the
/// pattern's suppression list holds it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatternInstance {
    pub array_id: signex_sketch::array::ArrayId,
    pub i: u32,
    pub j: u32,
    pub is_suppressed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FootprintContextTarget {
    /// Right-clicked on bare canvas (no pad / silk / sketch hit).
    Empty,
    /// Right-clicked on pad index `idx` in `content.pads`.
    Pad(usize),
    /// Right-clicked on pad index `pad`, which is an instance of a pattern:
    /// the pad menu, with Suppress instance on top.
    PatternPad {
        pad: usize,
        instance: PatternInstance,
    },
    /// Right-clicked on a pattern slot that holds no pad: a suppressed
    /// instance (Restore instance), or a kept one without a pad.
    PatternSlot(PatternInstance),
    /// Right-clicked on silk-front graphic index `idx` in `silk_f`.
    SilkF(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FootprintContextSubmenu {
    Place,
    View,
    /// Pad operations (rotate, flip layer, the planned custom-pad rows).
    PadActions,
    /// The align and distribute operations on the pad selection.
    Align,
}

impl FootprintContextSubmenu {
    /// Every submenu, for tests that open each in turn.
    #[cfg(test)]
    pub const ALL: [Self; 4] = [Self::Place, Self::View, Self::PadActions, Self::Align];
}

/// v0.26 — actions issued from the context menu that don't already
/// have a dedicated `FootprintEditorMsg` variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FootprintContextAction {
    SelectAllPads,
    DeselectAll,
    FitToWindow,
    /// One zoom pill step in, about the canvas centre.
    ZoomIn,
    /// One zoom pill step out, about the canvas centre.
    ZoomOut,
    /// Open the grid step list on this editor at the menu's place. The
    /// list lives beside the editors, so the dispatcher answers it
    /// (`handle_footprint_primitive_edit`); the editor only closes the menu.
    OpenGridPicker,
    /// Show the Properties panel, where the selected pad or silk graphic
    /// is edited. The dispatcher answers it, as `OpenGridPicker`.
    OpenProperties,
    /// A Cut, Copy or Paste row: the dispatcher closes the menu, then runs
    /// the clipboard op. The keys send the bare op, which leaves the menu.
    Clipboard(PadClipboardOp),
    /// A row of the menu on a pad: closes the menu, then runs the action.
    OnSelection(SelectionAction),
    /// Suppress instance or Restore instance (mockup row 221): the
    /// dispatcher closes the menu, then flips the instance in one undo
    /// step, as its Suppressed chip does.
    ToggleInstance(PatternInstance),
}

/// The pad clipboard ops a menu row runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadClipboardOp {
    Cut,
    Copy,
    Paste,
}

/// The rows of the menu on a pad that act on the selection. Each runs the
/// same message as its active-bar row; the menu closes first so a dialog
/// it opens is not drawn under the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionAction {
    /// Open the Move Selection By dialog.
    MoveBy,
    /// Open the Align Selection dialog.
    AlignDialog,
    /// One align or distribute operation.
    Align(AlignOp),
    /// Snap the selection to the grid.
    AlignToGrid,
    /// Rotate the selection 90° counter-clockwise.
    Rotate,
    /// Flip the selection to the other side.
    Flip,
    /// Arm the sketch's Rectangular Pattern tool.
    RectangularPattern,
    /// Switch the editor to Sketch mode.
    EditSketch,
    /// Pad Actions ▸ Custom Pad (mockup row 219): Sketch mode with pad
    /// `n`'s source profile selected. A custom outline is edited there only.
    EditPadInSketch(usize),
    /// Pad Actions ▸ Renumber Pads… (mockup row 220): start the tool.
    RenumberPads,
}
