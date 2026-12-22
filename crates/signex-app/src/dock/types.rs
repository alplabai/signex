//! Dock data model — panel positions, messages, and region/area state.

use crate::panels::{PanelKind, PanelMsg};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelPosition {
    Left,
    Right,
    Bottom,
}

#[derive(Debug, Clone)]
pub enum DockMessage {
    SelectTab(PanelPosition, usize),
    ToggleCollapse(PanelPosition),
    ClosePanel(PanelPosition, usize),
    /// Undock a panel to floating (drag tab out).
    UndockPanel(PanelPosition, usize),
    /// Mouse down on a tab — arms drag-to-undock detection.
    TabDragStart(PanelPosition, usize),
    /// Mouse released on a tab — if no undock happened, treat as click → select.
    TabClick(PanelPosition, usize),
    /// Scroll tabs left/right when they overflow the panel width.
    /// Pointer entered a dock tab — feeds the hover highlight on
    /// inactive tabs. Container-style tabs can't read `button::Status`,
    /// so we track the hovered tab in `DockArea::hovered_tab` via
    /// `mouse_area::on_enter` / `on_exit`.
    TabHoverEnter(PanelPosition, usize),
    /// Pointer left the named dock tab. Carries the tab's coords so we
    /// only clear `hovered_tab` when the exit matches the currently
    /// hovered tab — otherwise a fast move from A to B where iced
    /// fires `on_enter(B)` before `on_exit(A)` would blow the new
    /// hover away and leave the highlight stuck off.
    TabHoverExit(PanelPosition, usize),
    /// Move a floating panel by delta.
    MoveFloating(usize, f32, f32),
    /// Start dragging a floating panel.
    StartDragFloating(usize),
    /// Mouse released after dragging a floating panel — try to dock at mouse pos.
    FloatingDragEnd(usize),
    /// Re-dock a floating panel (close floating → add to right dock).
    DockFloating(usize),
    /// Re-dock a floating panel to a specific region.
    DockFloatingTo(usize, PanelPosition),
    /// Right-click on a dock tab: open its context menu at the cursor.
    TabContextMenuRequested(PanelPosition, usize),
    /// The dock tab context menu was dismissed (click outside, Esc).
    TabMenuDismissed,
    /// A row of the open dock tab context menu was picked.
    TabMenuActionPicked(DockTabAction),
    /// The ⋯ of a panel's title bar was pressed: open its menu at the cursor.
    TitleMenuRequested(PanelKind),
    /// A row of the open title-bar ⋯ menu was picked.
    TitleMenuRowPicked(PanelTitleRow),
    Panel(PanelMsg),
    /// A dock message sent from an undocked document window; it runs against
    /// the sheet that window shows (#1966).
    ScopedToWindow(iced::window::Id, Box<DockMessage>),
    /// v0.9 Library panel message — wraps `crate::library::LibraryMessage`
    /// when the Library panel is active inside a dock region. The
    /// dispatcher unwraps this back into `Message::Library(_)`.
    Library(crate::library::LibraryMessage),
    /// A message an extension panel's view sent (#2495). The dispatcher
    /// unwraps it into `Message::Extension(_)`.
    Extension(crate::extension::ExtensionMsg),
    /// The pointer entered the body of the extension panel with this key
    /// (#4151): keys go to that panel's view.
    ExtensionPanelPointerEntered(&'static str),
    /// The pointer left the body of the extension panel with this key.
    ExtensionPanelPointerLeft(&'static str),
}

/// What a dock tab's right-click menu can do to its panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockTabAction {
    /// Close the panel (same as the region's close button).
    Close,
    /// Pull the panel out into a floating panel.
    Float,
    /// Move the panel into another dock region.
    MoveTo(PanelPosition),
}

/// The open dock panel menu: which panel it is for, which rows it lists
/// and where it opened.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockTabMenu {
    /// The panel the menu acts on; its tab index is resolved at pick time.
    pub kind: PanelKind,
    pub x: f32,
    pub y: f32,
    pub rows: DockMenuRows,
    /// The undocked window it opened in (`x`, `y` are in its coordinates);
    /// `None` for the main window. Only that window paints it.
    pub window: Option<iced::window::Id>,
}

/// What a dock panel menu lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockMenuRows {
    /// The tab's right-click rows, for a tab in this region.
    Tab(PanelPosition),
    /// The panel's title-bar ⋯ rows (mockup rows 154 and 158).
    Title,
}

/// A row of a panel's title-bar ⋯ menu; the panel is the menu's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTitleRow {
    /// Compiled Design: Compile Project (`compile_project`).
    CompileProject,
    /// Unions: Create Union… (`create_union`).
    CreateUnion,
    ExpandAll,
    CollapseAll,
}

/// Where a panel kind currently lives inside the dock.
///
/// A kind is expected to occupy at most one of these — see
/// `DockArea::locate`. Detached OS windows are a fourth home the dock
/// cannot see; `Signex::show_panel` checks `ui_state.windows` for those.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelSite {
    /// Docked as a tab: which region, and its index within it.
    Docked(PanelPosition, usize),
    /// Floating over the main window, by index into `DockArea::floating`.
    Floating(usize),
}

/// A panel floating as an overlay window.
#[derive(Debug, Clone, PartialEq)]
pub struct FloatingPanel {
    pub kind: PanelKind,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub dragging: bool,
}

#[derive(Clone, PartialEq)]
pub(super) struct DockRegion {
    pub(super) panels: Vec<PanelKind>,
    pub(super) active: usize,
    pub(super) collapsed: bool,
    /// First visible tab index (for overflow scrolling).
    pub(super) tab_offset: usize,
    /// Extension panel keys the saved layout named that no installed
    /// extension registered: kept, and written back where they stood
    /// (DECISIONS 2026-11-25, #2495).
    pub(super) kept: Vec<super::KeptPanelKey>,
}

/// `Clone` and `PartialEq` serve the workspace snapshot (#3069): a saved
/// arrangement is a settled copy of the dock, compared whole.
#[derive(Clone, PartialEq)]
pub struct DockArea {
    pub(super) left: DockRegion,
    pub(super) right: DockRegion,
    pub(super) bottom: DockRegion,
    pub floating: Vec<FloatingPanel>,
    /// Active tab drag: (region, tab index). Set on mouse-down, cleared on release or undock.
    pub tab_drag: Option<(PanelPosition, usize)>,
    /// Dock tab currently under the pointer, for Altium-style hover
    /// highlight on inactive tabs. `None` when no tab is hovered.
    pub hovered_tab: Option<(PanelPosition, usize)>,
    /// Region a floating panel would dock into if released now; drawn as
    /// the drop preview. `None` when a release would leave it floating.
    pub drop_preview: Option<PanelPosition>,
    /// Open dock tab right-click menu, if any.
    pub tab_menu: Option<DockTabMenu>,
    /// Editor docks still owed to a fresh layout; see
    /// `DockArea::seed_for_editor`. Never set for a saved layout.
    pub(super) editor_seeds: EditorSeeds,
    /// Width the user dragged each side dock to; see `preferred_width`.
    pub(super) preferred_left_width: f32,
    pub(super) preferred_right_width: f32,
    /// Whether the person dragged each side dock this session (#4152), the
    /// default width included; see `DockArea::opening_width`. Never stored:
    /// a dock rebuilt from a layout starts without it.
    pub(super) left_width_dragged: bool,
    pub(super) right_width_dragged: bool,
}

/// Which editor contexts have not yet got their default dock.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct EditorSeeds {
    pub(super) footprint: bool,
    pub(super) symbol: bool,
    pub(super) pcb: bool,
    pub(super) component: bool,
}

/// A document editor whose tab asks for its own default panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorContext {
    Footprint,
    Symbol,
    Pcb,
    Component,
}
