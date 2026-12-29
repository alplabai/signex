//! Sub-message enums: window / palette / overlay / selection / panel edits.

use super::*;

/// Window lifecycle, docking, and native-chrome message family
/// (ADR-0001 D3). Namespaced under `Message::Window`, routed to
/// `dispatch_window_message`.
#[derive(Debug, Clone)]
pub enum WindowMsg {
    /// Resize event carrying the window id. Forwarded by the
    /// `iced::window::resize_events()` subscription so the dispatcher
    /// can drop non-main-window resizes before they touch
    /// `ui_state.window_size`.
    WindowResizedFor(iced::window::Id, f32, f32),
    /// A window moved. Only marks the window for a settled re-read, see
    /// `handlers::window_geometry_events`.
    WindowMoved(iced::window::Id),
    /// A window has been still long enough: read its geometry.
    WindowGeometrySettled(iced::window::Id),
    /// The settled geometry of a window and the monitors at that time.
    WindowGeometryRead(Box<crate::app::handlers::window_geometry_events::GeometryReadout>),
    /// The background write of the main-window geometry finished: the record
    /// on success, the error text on failure.
    WindowGeometrySaved(Result<crate::app::window_geometry::SavedGeometry, String>),
    /// Fired once `iced::window::open` completes for the initial main
    /// window — lets us stash the id so `view(id)` knows which window is
    /// the primary app shell versus a detached modal / undocked tab.
    MainWindowOpened(iced::window::Id),
    /// OS-reported scale factor of a window. Fired when any window opens
    /// and on every resize of any window (winit emits a resize event when
    /// a window moves across monitors with different scale factors).
    /// Stored per window in `ui_state.window_os_scales` (#1887); the menu
    /// bar's wordmark tier and each canvas's stroke floor read it.
    WindowScaleChanged(iced::window::Id, f32),
    /// Fired when any secondary (non-main) window closes. Cleans up the
    /// corresponding entry in `ui_state.windows` so the app can re-attach
    /// the modal or tab to the main window's overlay stack.
    SecondaryWindowClosed(iced::window::Id),
    /// OS-level close request (native close button, Alt+F4, taskbar
    /// close) for a window. Windows do not auto-close on it, because every
    /// `window::open` sets `exit_on_close_request: false`; the app decides.
    /// The main window goes through the unsaved-changes guard, a detached
    /// modal through its own close path, any other window closes directly.
    WindowCloseRequested(iced::window::Id),
    /// Pop a modal out of the main window into its own OS window. Altium
    /// triggers this when the user drags the modal's title bar past the
    /// main window edge, or clicks the pop-out icon in the title bar.
    DetachModal(crate::app::state::ModalId),
    /// Fired after `window::open` resolves for a detached modal — stores
    /// the new window's id in `ui_state.windows` so `view(id)` can render
    /// it and `SecondaryWindowClosed` can reattach when the user dismisses
    /// the window.
    DetachedModalOpened {
        modal: crate::app::state::ModalId,
        id: iced::window::Id,
    },
    /// Pop a document tab into its own OS window (Altium-style tab
    /// undocking). Fires from the tab bar's ↗ button or when a tab drag
    /// crosses the main window edge.
    UndockTab(usize),
    /// `iced::window::open` resolved for an undocked tab — records the
    /// window id so the tab bar hides the tab while its window lives.
    UndockedTabOpened {
        path: std::path::PathBuf,
        id: iced::window::Id,
    },
    /// Reattach an undocked tab to the main window's tab bar. Closing
    /// the secondary window triggers this implicitly via
    /// `SecondaryWindowClosed`; the in-window "Reattach" button emits it
    /// directly.
    ReattachTab(iced::window::Id),
    /// Convert a floating in-app panel into its own OS window. Fires
    /// when the floating panel's drag crosses the main window edge.
    DetachFloatingPanel(usize),
    /// `iced::window::open` resolved for a detached panel — records its
    /// id + panel kind so `view(id)` can render the panel's content.
    DetachedPanelOpened {
        kind: crate::panels::PanelKind,
        id: iced::window::Id,
    },
    /// User pressed on empty chrome (menu-bar row outside buttons) — start
    /// an OS-level window drag for the main borderless window. The chrome
    /// is the replacement for the OS title bar.
    StartMainWindowDrag,
    /// User pressed one of the 6 px edge strips around the borderless
    /// main window — ask the OS to start a resize drag in that
    /// direction. Replaces the WS_THICKFRAME edges we lose when
    /// decorations are disabled.
    StartMainWindowResize(iced::window::Direction),
    /// The title bar of a borderless dialog window was pressed: the OS
    /// moves that window.
    DialogTitleBarPressed(iced::window::Id),
    /// A resize edge of a borderless dialog window was pressed.
    DialogEdgePressed(iced::window::Id, iced::window::Direction),
    /// The close button in a borderless dialog window's title bar was
    /// clicked; handled as the OS close of that window.
    DialogCloseClicked(iced::window::Id),
    /// Custom min/max/close buttons in the borderless main-window chrome.
    MinimizeMainWindow,
    ToggleMaximizeMainWindow,
    CloseMainWindow,
    /// The locked main window (or an undocked tab) was clicked while a
    /// confirm dialog in its own window is open: raise that dialog.
    LockedWindowClicked,
    /// A window gained keyboard focus.
    WindowFocused(iced::window::Id),
    /// A window lost keyboard focus.
    WindowUnfocused(iced::window::Id),
    /// A model row of the macOS system menu bar was chosen
    /// (`menu_bar::native`); only that bar sends it.
    NativeMenuRowChosen(crate::menu_bar::MenuMessage),
    /// The iced runtime could not build the macOS system menu bar; carries
    /// the reason.
    NativeMenuFailed(String),
    /// The system asked the app to quit (macOS: Command+Q, Dock Quit,
    /// logout). It stays unanswered until the app exits or cancels it.
    QuitRequested,
    /// The Linux startup probe finished: the buttons the desktop lists, or
    /// `None` when it could not be read, or the probe's failure reason.
    ControlsLayoutDetected(Result<Option<crate::chrome::desktop::DesktopButtonLayout>, String>),
    /// A window's fullscreen flag changed (the fork's
    /// `window::Event::ModeChanged`). Only the main window's is kept;
    /// fullscreen hides the macOS traffic-light inset. macOS reports an exit
    /// when its animation ends.
    WindowFullscreenChanged(iced::window::Id, bool),
    /// The monitor size was read after a resize; together with the flag it
    /// tells a real fullscreen window from one still shrinking out of
    /// fullscreen (the event carries no monitor).
    MainWindowMonitorSizeRead(Option<iced::Size>),
    /// iced said what draws the windows, asked once the main window opened (#199).
    GraphicsReported(iced::system::Graphics),
    /// The GPU path's pipelines were built, or the card refused one (#199,
    /// `crate::gpu_check`).
    PipelinesChecked(crate::gpu_check::Verdict),
    /// View ▸ Window ▸ Tile Horizontally / Tile Vertically (#2247, #2249): show the
    /// main window's documents in tile panes and arrange the main window
    /// with the undocked document windows.
    TileRequested(crate::app::TileLayout),
    /// View ▸ Window ▸ Untile (#2249): back to one document in the main window.
    UntileRequested,
    /// A press on an unfocused tile pane, carrying its place among the
    /// panes: it takes the focus and its document becomes the active one
    /// (#2249, #1307).
    TilePanePressed(usize),
    /// The document area's panes (mockup row 207): split, pane strips and
    /// menus, splitters.
    Pane(super::PaneMsg),
    /// Dock back was pressed in the title strip of the detached panel
    /// window: the window closes, which re-docks the panel (mockup row 8).
    DetachedPanelDockBackPressed(iced::window::Id),
    /// The full-window extension surface (#3070): enter and leave.
    FullWindow(crate::app::FullWindowMsg),
    /// The text pointer on Windows (#4194): the start-up setting read and
    /// the cursors made for it.
    TextPointer(crate::chrome::text_pointer::TextPointerMsg),
}

/// Command-palette message family (ADR-0001 D3). Namespaced under
/// `Message::CommandPalette` and routed to
/// `dispatch_command_palette_message`.
#[derive(Debug, Clone)]
pub enum CommandPaletteMsg {
    /// Open the command palette dropdown and focus the chrome-strip
    /// search bar. Bound to Ctrl+Shift+P. Already open: the highlighted
    /// row resets to 0 and the input is refocused with its text selected.
    Open,
    /// [`Self::Open`] from a key or menu in the undocked window: its rows and
    /// the command picked follow that window's sheet (#2037).
    OpenInWindow(iced::window::Id),
    /// Close the dropdown without executing. Bound to Esc and to
    /// click-outside. Leaves the chrome-strip input visible (it's the
    /// always-on placeholder) but unfocused; query is preserved so a
    /// re-open continues where the user left off.
    Close,
    /// Live query update from the chrome-strip text_input. Resets the
    /// selected row to 0 because the result list reorders on every
    /// keystroke.
    QueryChanged(String),
    /// [`Self::QueryChanged`] from the text input of an undocked window's
    /// palette: the query changes, the palette stays that window's (#2067). Ignored unless that window still owns the palette.
    QueryTypedInWindow(iced::window::Id, String),
    /// Move the highlighted row by `delta` (wraps around at both ends).
    /// Wired to ArrowUp / ArrowDown when the palette is open.
    MoveSelection(i32),
    /// Click on a specific row in the dropdown — sets selected_index
    /// and executes in one shot.
    Select(usize),
    /// Execute the currently selected entry. Wired to Enter and to
    /// `text_input::on_submit`.
    ExecuteSelected,
    /// The project search index finished building off-thread. `generation`
    /// is the request it answers; an older one is dropped.
    IndexBuilt {
        generation: u64,
        result: std::sync::Arc<
            Result<std::sync::Arc<crate::app::palette_index::ProjectSearchIndex>, String>,
        >,
    },
    /// The title-bar search field was clicked while the palette is open in
    /// the main window. The palette's backdrop leaves the field undimmed but
    /// takes the click, so the field keeps the focus and the palette stays
    /// open.
    FieldClicked,
}

/// In-canvas text-edit message family (ADR-0001 D3). Namespaced under
/// `Message::TextEdit` and routed to `dispatch_text_edit_message`.
#[derive(Debug, Clone)]
pub enum TextEditMsg {
    /// Live text update from the in-place editor overlay.
    Changed(String),
    /// Commit the in-place edit back to the engine (Enter / blur).
    Submit,
    /// A command (F2, V, U, F) asked to edit a field in place; the target
    /// is the object under the cursor, else the single selection.
    Requested(TextEditTarget),
    /// Tab in the editor on a part's field: keep the text and go on to the
    /// part's next field (mockup row 65).
    NextFieldRequested,
    /// A rich text note, its compiles and its in-place editor (#1114,
    /// mockup row 203).
    RichNote(crate::app::rich_note::RichNoteMsg),
}

/// Which text a field-edit command asks for (#1670).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEditTarget {
    /// A part's value (`edit_value`).
    Value,
    /// A part's designator (`edit_reference_designator`).
    Designator,
    /// A part's footprint (`edit_footprint_field`).
    FootprintField,
    /// Whatever text the object has: a label, a text note, or a part's
    /// designator (`edit_text_in_place`).
    Text,
}

/// Overlay / modal-chrome message family (ADR-0001 D3). Namespaced
/// under `Message::Overlay` and routed to `dispatch_overlay_message`.
#[derive(Debug, Clone)]
pub enum OverlayMsg {
    /// Toggle the "＋ panel" dropdown in the right dock header.
    TogglePanelList,
    /// Open (dock) a panel of the given kind into the dock.
    OpenPanel(crate::panels::PanelKind),
    /// A panel shortcut: open the panel, close it when it is open and in
    /// front, or bring it forward when it is open but hidden.
    PanelToggled(crate::panels::PanelKind),
    /// Hide a panel wherever it is (#4039): closed in the dock, docked or
    /// floating, in front or not; a panel in a window of its own has that
    /// window closed and is not docked again.
    PanelCloseRequested(crate::panels::PanelKind),
    /// Open the Find modal (replace row hidden).
    OpenFind,
    /// Open the Find/Replace modal with the replace row visible.
    OpenReplace,
    /// A search-panel shortcut: close Find when it is open, else open it.
    FindToggled,
    /// Close the Help ▸ Keyboard Shortcuts modal — fired by the close
    /// chrome ✕ and by Esc dismiss handling.
    CloseKeyboardShortcuts,
    /// Close the Help ▸ About Signex dialog — close chrome ✕ and Esc.
    CloseAbout,
    /// About dialog ▸ Copy version info — puts the plain-text version
    /// block on the clipboard.
    CopyAboutInfo,
    /// Open an external page (About dialog's licence link) in the default
    /// browser.
    OpenLink(crate::about::ExternalLink),
    /// The default browser could not be launched for an external link;
    /// carries the reason for the shared error card.
    LinkOpenFailed(signex_i18n::Translatable),
    /// Open the Tools > Passive Network Calculator modal — fired by the
    /// Tools menu entry. Re-invoking while it is already open is a no-op.
    OpenPassiveCalculator,
    /// Close the Tools > Passive Network Calculator modal - fired by
    /// the close chrome X.
    ClosePassiveCalculator,
    /// Dismiss the first-run tour card and persist the flag so it
    /// never reappears. Fired by the card's ✕ button, by Esc, and by
    /// the first canvas interaction after launch.
    DismissFirstRunTour,
    /// Dismiss the shared error card (`DocumentViewState::error_notice`).
    /// Fired by its OK button, its click-outside backdrop, and Esc.
    ///
    /// Lived on `ExportMsg` as `DismissError` until #532. The card was
    /// never export-only — the project-close path raised it too — and a
    /// message named for one caller is how it ended up showing "Export
    /// Failed" over a failed save.
    DismissErrorNotice,
    /// "Overwrite" on a File Changed on Disk card: save over the other
    /// program's change (#1826).
    DiskConflictOverwriteChosen,
    /// "Reload from disk" on the same card: replace the document with the file.
    DiskConflictReloadChosen,
    /// "Save As…" on the same card: write the document to a new file and
    /// leave the changed one as it is (mockup row 11).
    DiskConflictSaveAsChosen,
    /// Save As… on the card of a sheet whose folder is not bound.
    UnboundSaveAsChosen,
    /// "Keep open" on the card of a close holding a refused timing draft
    /// (#3579): those sheets stay open, the other tabs close.
    TimingDraftKeepOpenChosen,
    /// "Discard draft" on that card, or on a quit's: the drafts are dropped
    /// and the close or quit goes on.
    TimingDraftDiscardChosen,
    /// "Copy" on the error card: its heading, sentence and system part go to
    /// the clipboard.
    ErrorNoticeCopyPressed,
    /// User pressed the title bar of a modal at window-space (x, y) —
    /// begin dragging it. The next DragMove events update its offset.
    ModalDragStart {
        modal: crate::app::state::ModalId,
        x: f32,
        y: f32,
    },
    /// Modal drag released (mouse-up). Clears `modal_dragging`.
    ModalDragEnd,
    /// Navigate to a world-space point on the canvas; optionally
    /// replace the current selection with the given item. Used for
    /// click-to-zoom in the Messages panel.
    FocusAt {
        world_x: f64,
        world_y: f64,
        select: Option<signex_types::schematic::SelectedItem>,
    },
    /// Toggle AutoFocus — dim everything not in the current selection.
    ToggleAutoFocus,
    /// The Grid read-out of `window`'s status bar was right-clicked: the
    /// Grid & Snap popover opens there, or closes when it is open there.
    GridSnapPopoverToggled(iced::window::Id),
    /// A press outside the Grid & Snap popover closed it.
    GridSnapPopoverDismissed,
    /// The pointer moved over the popover's drawing or a Pitch row.
    GridSnapPreviewHovered(signex_widgets::property_illustration::IllustrationMsg),
    /// Help cards (#2262). The Keyboard Shortcuts filter text changed.
    ShortcutsFilterChanged(String),
    /// The filter's clear button was pressed.
    ShortcutsFilterCleared,
    /// A scope was picked on the switch, or All from the no-match note.
    ShortcutsScopePicked(crate::keyboard_shortcuts_modal::ShortcutScope),
    /// "Edit in Preferences…" was pressed: the sheet closes and Preferences
    /// opens on its Keyboard Shortcuts page.
    ShortcutsPreferencesPressed,
    /// The first-run card's "change" link was pressed: Preferences opens on
    /// Appearance (the Mouse wheel setting); the card stays open.
    FirstRunTourWheelChangePressed,
}

/// What a finished `Mod` move of a custom shortcut profile hands back.
#[derive(Debug, Clone)]
pub struct KeymapModMigration {
    /// The profile set the move was computed from: if the live set is no
    /// longer this one, something (an Apply) changed it in between.
    pub source: crate::keymap::ShortcutProfileSet,
    pub set: crate::keymap::ShortcutProfileSet,
    /// `Ctrl` chords left alone because their `Mod` twin was already bound.
    pub skipped: Vec<String>,
    /// The copy of the file kept before it was rewritten, when there was one.
    pub backup: Option<String>,
}

/// UI / chrome message family (ADR-0001 D3). Namespaced under
/// `Message::Ui` and routed to `dispatch_ui_message`. Groups theme,
/// unit + grid toggles, the footprint grid picker, layout drag, main-
/// window resize, and the status-bar request enum. Canvas events keep
/// their own top-level `Message::CanvasEvent(…)` variants.
#[derive(Debug, Clone)]
pub enum UiMsg {
    /// Nothing to do. Produced by widgets / tasks that must emit a
    /// `Message` but carry no event.
    Noop,
    /// A background `prefs.json` write finished (#1351). A failed write has
    /// already logged its error; this republishes the Messages panel so the
    /// record shows now rather than at the next unrelated message.
    PrefWriteFinished,
    /// A frame came while a change of the extensions' active context was
    /// owed (#3085): the change is delivered, once for the frame.
    ExtensionContextTicked,
    /// The one-time macOS question about a custom shortcut profile's `Ctrl`
    /// rows was answered (#1645): `true` is "Use ⌘", `false` is "Keep Control".
    KeymapModPromptAnswered { use_command: bool },
    /// The `Mod` move of the active custom profile finished: the profile set
    /// to adopt and the backup it was saved over, or why nothing was written.
    KeymapModMigrationWritten(Result<KeymapModMigration, String>),
    /// A move that was not adopted (shortcuts changed meanwhile) had already
    /// overwritten the file; the live profiles were saved back over it.
    KeymapModStaleResaved(Result<(), String>),
    /// Edit → Undo / Redo clicked in an undocked tab's own menu bar. Runs
    /// the command against that window's document, as its shortcut does
    /// (#1550); every other menu row still arrives as `Message::Menu`.
    MenuInWindow {
        window: iced::window::Id,
        msg: MenuMessage,
    },
    /// Async result of a per-file Git history load issued by the
    /// right-dock History panel. `generation` is the value of
    /// `DocumentViewState.history.generation` when the load was kicked off;
    /// the handler discards stale results whose generation no longer
    /// matches (the user has switched tabs since). `path` is the file
    /// the load targeted, for diagnostic logging only. `window` is the
    /// undocked window whose panel asked (`None`: the main window); the
    /// answer lands in that window's history, or is dropped if it has closed.
    HistoryLoaded {
        window: Option<iced::window::Id>,
        generation: u32,
        path: std::path::PathBuf,
        result: Result<crate::panels::history::HistoryLoad, String>,
    },
    /// A History panel repository job finished. `window` as for
    /// [`UiMsg::HistoryLoaded`]; branch and tag writes report on `None`.
    HistoryRepo {
        window: Option<iced::window::Id>,
        event: crate::panels::history::HistoryRepoEvent,
    },
    /// Switch the active colour theme and persist the preference.
    ThemeChanged(ThemeId),
    /// Switch the UI language at runtime and persist it.
    LanguageChanged(signex_i18n::LanguagePref),
    /// Cycle the display unit (mm / mil / inch).
    UnitCycled,
    /// Toggle grid visibility across every canvas.
    GridToggle,
    /// Clear the active canvas background cache (grid density change).
    GridCycle,
    /// The reverse of [`UiMsg::GridCycle`]: step to the previous grid preset.
    GridCycleBackward,
    /// A fast grid was picked (`fast_grid_1` / `fast_grid_2`): the index
    /// into `UiState::fast_grids_mm`.
    FastGridPicked(usize),
    /// Step to the other fast grid (`cycle_fast_grid`).
    FastGridCycled,
    /// v0.18.10 — open the Altium-style grid picker popup at the
    /// current `last_mouse_pos`. Footprint editor only (today);
    /// other contexts fall through to no-op.
    GridPickerOpen,
    /// v0.18.10 — dismiss the grid picker without picking.
    GridPickerClose,
    /// v0.18.10 — user picked a grid step from the picker. The
    /// payload is the step in mm; the dispatcher writes it to the
    /// active footprint editor's `state.snap_options.grid_step_mm`.
    GridPickerSelect(f64),
    /// The pointer entered the picker's ladder row of this step (mm): the
    /// preview draws it.
    GridPickerStepHovered(f64),
    /// The pointer left the ladder row of this step (mm): the preview
    /// returns to the active step unless another row is hovered.
    GridPickerStepLeft(f64),
    /// Layout drag started on a dock splitter / floating element.
    DragStart(DragTarget),
    /// Layout drag moved to window-space (x, y).
    DragMove(f32, f32),
    /// [`Self::DragMove`] while a pointer drag is live, with the window the
    /// pointer is in: its position is in that window's coordinates (#2037).
    DragMovedIn {
        window: iced::window::Id,
        x: f32,
        y: f32,
    },
    /// Layout drag released in the given window.
    DragEnd(iced::window::Id),
    /// Main-window content resized (width, height) in logical px.
    WindowResized(f32, f32),
    /// Status-bar request (unit / grid / snap toggles, panel list,
    /// properties). Kept as its own sub-enum in `StatusBarRequest`.
    StatusBar(StatusBarRequest),
    /// Toggle electrical-hotspot snapping (the keymap's
    /// `toggle_electrical_grid` command). Namespaced here rather than as
    /// a flat root variant, per ADR-0001 D3.
    ToggleSnapHotspots,
    /// A raw keystroke forwarded from the keyboard subscription for
    /// keymap resolution. Multi-stroke chords are accumulated in
    /// `UiState::keymap_pending_sequence` and resolved here in `update`
    /// (where `&mut self` is available), which keeps the chord buffer
    /// out of a process-global static.
    KeymapStroke {
        /// Which window produced the stroke (#559). Shortcut contexts
        /// resolve against it rather than against the main window's
        /// active tab, and a multi-stroke chord is dropped when the
        /// window changes mid-sequence.
        ///
        /// `None` for a synthesised stroke that names no window, which
        /// resolves as the main window does.
        window: Option<iced::window::Id>,
        stroke: crate::keymap::KeyStroke,
    },
    /// The chord timeout elapsed for a complete shortcut that was waiting
    /// on a longer chord (#1378). `generation` names the wait it belongs to.
    KeymapChordTimedOut { generation: u64 },
    /// A pointer press or a window focus change abandoned a pending chord
    /// (#1378).
    KeymapChordCancelled,
    /// The background scan of installed font families finished (#510). Text
    /// whose document names a family redraws with it, and open documents
    /// are checked for families this machine lacks.
    InstalledFontsScanned,
    /// The background resolution of the canvas's net-class styles finished
    /// (#1042). Applied only if no newer refresh has started since.
    NetClassStylesResolved(
        std::sync::Arc<
            Result<
                crate::app::state::net_class_styles::ResolvedStyles,
                crate::app::state::net_class_styles::ResolveFailed,
            >,
        >,
    ),
    /// Cross-sheet net navigation family (#1270-#1272): partner jumps, sheet
    /// history, net highlight and the hover insight.
    NetNav(super::net_nav::NetNavMsg),
    /// The zoom pill's percentage was clicked: the preset menu opens, or
    /// closes when it is up (Graphite mockup #64).
    ZoomPresetsToggled,
    /// The preset menu was dismissed by Esc or a click outside it.
    ZoomPresetsDismissed,
    /// A zoom level was picked from the preset menu, in percent of the
    /// default scale; the canvas zooms to it about its centre.
    ZoomPresetPicked(u16),
    /// Fit All or Fit Selection was picked from the preset menu: the menu
    /// closes and the command runs as from the menu bar.
    ZoomPresetCommandPicked(crate::keymap::AppCommandId),
    /// Home View was asked for (the Home button by the zoom pill, View ▸
    /// Home View, `home_view`; mockup row 194): the main window's view goes
    /// back to rotation 0°, Flip off, and fits.
    HomeViewRequested,
    /// One of the shell's toasts (#3350): its Undo, or its timeout.
    Toast(crate::app::toast::ToastMsg),
}

/// Move Selection dialog message family (ADR-0001 D3). Namespaced under
/// `Message::MoveSelection` and routed to `dispatch_move_selection_message`.
#[derive(Debug, Clone)]
pub enum MoveSelectionMsg {
    /// Open the Move Selection dialog (Altium numeric ΔX / ΔY move).
    Open,
    /// Close the dialog without applying.
    Close,
    /// ΔX text-field edit.
    DxChanged(String),
    /// ΔY text-field edit.
    DyChanged(String),
    /// Apply the current ΔX / ΔY to every selected item. Closes the
    /// dialog on success.
    Apply,
}

/// BOM-preview modal message family (ADR-0001 D3). Namespaced under
/// `Message::BomPreview` and routed to `dispatch_bom_preview_message`.
#[derive(Debug, Clone)]
pub enum BomPreviewMsg {
    /// User changed BOM grouping (Grouped / Ungrouped / Flat).
    SetGrouping(signex_output::BomGrouping),
    /// User changed BOM output format (CSV / XLSX / HTML).
    SetFormat(signex_output::BomFormat),
    /// User ticked or cleared the one not-fitted option. Sets
    /// `BomOptions.include_dnp` and `include_not_fitted` together
    /// (docs/DECISIONS.md, 2026-11-19).
    NotFittedIncludedToggled(bool),
    /// User typed in the General tab's Boards field (#3463); carries the
    /// text as typed. A whole number of at least 1 sets `BomOptions.boards`
    /// and the project's Build quantity (#3715).
    BoardsChanged(String),
    /// User pressed Enter in the Boards field: what was typed since is one
    /// undo step, and the next typing is another (#3715).
    BoardsSubmitted,
    /// User typed in the toolbar filter. View-only: it hides lines and never
    /// changes what Export writes.
    FilterChanged(String),
    /// User clicked a table line; carries its row index in `table.rows`.
    RowSelected(usize),
    /// User clicked an issue in the Rules tab; carries its index in the
    /// validation report. Selects and reveals the issue's line.
    IssueSelected(usize),
    /// The table body scrolled; carries its horizontal offset so the sticky
    /// header follows it.
    BodyScrolled(f32),
    /// The user scrolled the header strip sideways (shift-wheel or a touchpad
    /// swipe over it); carries its offset so the lines follow (#2615).
    HeaderScrolled(f32),
    /// User toggled a single column on / off in the BOM preview
    /// column picker. The handler flips the column's presence in
    /// `BomOptions.columns`, preserving the existing display order
    /// when re-adding so the user's column ordering survives toggles.
    ToggleColumn(signex_output::BomColumn),
    /// User picked a variant in the BOM preview variant dropdown.
    /// `None` means the "Base" (no-variant) view.
    SetVariant(Option<String>),
    /// User clicked a column header — set or cycle the sort spec.
    /// First click on a column sorts ascending; same column again
    /// flips to descending; a third click clears the sort and goes
    /// back to rollup order.
    SortColumn(usize),
    /// User started dragging a column header. Carries the source
    /// index in `options.columns`.
    ColumnDragStart(usize),
    /// User dropped a dragged column header onto another header.
    /// The source column moves to the destination index, preserving
    /// the user's column order intent.
    ColumnDragDrop(usize),
    /// Cursor entered a column header — used by the in-progress
    /// drag-reorder feedback to highlight the drop target.
    ColumnHoverEnter(usize),
    /// Cursor left a column header. Clears the hover state for that
    /// idx; the next on_enter on a sibling header replaces it.
    ColumnHoverExit(usize),
    /// User pressed a column's right-edge resize handle. Stores
    /// the start x and start width on `BomPreviewState`; subsequent
    /// mouse-move events compute the new width as
    /// `start_width + (current_x - start_x)`.
    ColumnResizeStart(usize),
    /// User released the mouse — clears the in-flight resize state.
    ColumnResizeEnd,
    /// User clicked a Properties-sidebar tab (General / Columns / Rules), or
    /// the toolbar's issue chip, which opens Rules.
    SetSidebarTab(crate::app::state::BomSidebarTab),
    /// User toggled one validation rule in the Rules tab.
    SetRule(signex_output::BomRule, bool),
    /// Computed-column form, row menu and Template menu (#3164).
    ColumnSet(super::BomColumnSetMsg),
    /// User clicked Export in the BOM preview modal — drives the file
    /// dialog with the live options.
    Export,
    /// User dismissed the BOM preview modal.
    Close,
}

/// Print-preview modal message family (ADR-0001 D3). Namespaced under
/// `Message::PrintPreview` and routed to `dispatch_print_preview_message`.
#[derive(Debug, Clone)]
pub enum PrintPreviewMsg {
    /// User triggered print preview via Ctrl+P or menu. Open preview dialog.
    Requested,
    /// A background rasterisation finished: the layout of every page plus
    /// the pixels of the first one(s) shown. `generation` identifies the
    /// request; a result older than the newest request is discarded.
    Rasterized {
        generation: u64,
        outline: std::sync::Arc<Vec<signex_output::PreviewPageInfo>>,
        /// `(position in outline, page)`.
        pages: std::sync::Arc<Vec<(usize, signex_output::PreviewPage)>>,
        /// The placed images' bytes the layout read, for the pages drawn
        /// later; `None` when it read none (#3249).
        images: Option<std::sync::Arc<signex_output::svg::ExportImages>>,
        /// One line per image file the layout could not read, whose picture
        /// the preview leaves out (#3249).
        image_warnings: Vec<String>,
    },
    /// Pages the user navigated to finished rasterising, for the layout of
    /// `generation`. Dropped when a newer request has begun.
    PagesRasterized {
        generation: u64,
        /// `(position in outline, page)`.
        pages: std::sync::Arc<Vec<(usize, signex_output::PreviewPage)>>,
    },
    /// The background rasterisation for `generation` died (the render
    /// panicked). Reported as a failure, not as an empty page range (#1092).
    RasterFailed {
        generation: u64,
        reason: String,
    },
    /// User selected a page in the print preview thumbnail list.
    SelectPage(usize),
    /// User changed preview colour mode.
    SetColourMode(signex_output::ColourMode),
    /// User changed preview page range to all sheets.
    SetPageRangeAll,
    /// User changed preview page range to current sheet.
    SetPageRangeCurrent,
    /// User changed preview page range to one specific page.
    SetPageRangeSpecific,
    /// User edited the specific page input in preview.
    SetSpecificPageInput(String),
    /// User picked a page size (a named size, or `Custom`).
    SetPageSize(signex_output::PageSize),
    /// User picked portrait or landscape.
    SetOrientation(signex_types::schematic::SheetOrientation),
    /// User edited the Custom page width (mm).
    SetCustomWidth(String),
    /// User edited the Custom page height (mm).
    SetCustomHeight(String),
    /// User edited one margin (mm).
    SetMargin(signex_output::MarginEdge, String),
    /// User picked Fit to Page / 1:1 / Percent.
    SetScaleMode(signex_output::PdfScaleMode),
    /// User edited the scale percentage.
    SetScalePercent(String),
    /// User toggled "Include Title Block" in the unified PDF preview modal.
    SetIncludeTitleBlock(bool),
    /// Mouse wheel scrolled over the preview image. Carries the
    /// vertical delta — positive = scroll up = zoom in. Multiplies
    /// `PreviewState.zoom` by `ZOOM_STEP` per notch.
    Zoom(f32),
    /// User clicked the "Export PDF" button in the preview dialog.
    Export,
    /// User closed the print preview dialog (the header X or Cancel).
    Close,
    /// User pressed mouse-down on the preview viewport — kicks off
    /// pan-drag. The handler reads the cursor from
    /// `interaction_state.last_mouse_pos` rather than carrying it on
    /// the message; iced builds messages eagerly at view-render time
    /// so embedded coords would be one frame stale.
    PanStart,
    /// User released the pan drag — clears `panning`.
    PanFinished,
    /// User toggled a sheet in the Sheets section.
    ToggleFile(crate::app::state::PageKey),
    /// Select All in the Sheets section.
    SelectAllFiles,
    /// Deselect all project files (effectively "no override —
    /// fall back to all").
    ClearAllFiles,
    /// Variant picker dropdown — None = Base.
    SetVariant(Option<String>),
    SetUsePhysicalStructure(bool),
    SetPhysicalDesignators(bool),
    SetPhysicalNetLabels(bool),
    SetPhysicalPorts(bool),
    SetPhysicalSheetNumber(bool),
    SetPhysicalDocumentNumber(bool),
    SetIncludeNoErcMarkers(bool),
    SetIncludeNoConnectMarkers(bool),
    SetIncludeParameterSets(bool),
    SetIncludeProbes(bool),
    SetIncludeBlankets(bool),
    SetIncludeCompileMasks(bool),
    SetIncludeDiffPairs(bool),
    SetIncludeNotes(bool),
    SetIncludeCollapsedNotes(bool),
    SetQuality(crate::app::state::PdfQuality),
    SetBookmarkZoom(f32),
    SetGenerateNetsInfo(bool),
    SetBookmarkPins(bool),
    SetBookmarkNetLabels(bool),
    SetBookmarkPorts(bool),
    SetGlobalBookmarks(bool),
    SetPcbColourMode(signex_output::ColourMode),
    /// A settings section header was clicked: fold or unfold it.
    SectionToggled(crate::app::state::PdfSection),
    /// The page toolbar's Fit button was pressed.
    ZoomFitPressed,
    /// A Watermark, PDF Layers or Bookmarks control changed (#1298).
    PdfOption(PdfOptionMsg),
}

impl PrintPreviewMsg {
    /// Whether the Export window's last export outcome stays on screen after
    /// this message. Only viewing, rendering and the Export click itself
    /// keep it; any change to the pages, files or options replaces it by the
    /// page count again.
    pub fn keeps_export_status(&self) -> bool {
        match self {
            Self::Requested
            | Self::Rasterized { .. }
            | Self::PagesRasterized { .. }
            | Self::RasterFailed { .. }
            | Self::SelectPage(..)
            | Self::Zoom(..)
            | Self::Export
            | Self::Close
            | Self::SectionToggled(..)
            | Self::ZoomFitPressed
            | Self::PanStart
            | Self::PanFinished => true,
            Self::SetColourMode(..)
            | Self::SetPageRangeAll
            | Self::SetPageRangeCurrent
            | Self::SetPageRangeSpecific
            | Self::SetSpecificPageInput(..)
            | Self::SetPageSize(..)
            | Self::SetOrientation(..)
            | Self::SetCustomWidth(..)
            | Self::SetCustomHeight(..)
            | Self::SetMargin(..)
            | Self::SetScaleMode(..)
            | Self::SetScalePercent(..)
            | Self::SetIncludeTitleBlock(..)
            | Self::ToggleFile(..)
            | Self::SelectAllFiles
            | Self::ClearAllFiles
            | Self::SetVariant(..)
            | Self::SetUsePhysicalStructure(..)
            | Self::SetPhysicalDesignators(..)
            | Self::SetPhysicalNetLabels(..)
            | Self::SetPhysicalPorts(..)
            | Self::SetPhysicalSheetNumber(..)
            | Self::SetPhysicalDocumentNumber(..)
            | Self::SetIncludeNoErcMarkers(..)
            | Self::SetIncludeNoConnectMarkers(..)
            | Self::SetIncludeParameterSets(..)
            | Self::SetIncludeProbes(..)
            | Self::SetIncludeBlankets(..)
            | Self::SetIncludeCompileMasks(..)
            | Self::SetIncludeDiffPairs(..)
            | Self::SetIncludeNotes(..)
            | Self::SetIncludeCollapsedNotes(..)
            | Self::SetQuality(..)
            | Self::SetBookmarkZoom(..)
            | Self::SetGenerateNetsInfo(..)
            | Self::SetBookmarkPins(..)
            | Self::SetBookmarkNetLabels(..)
            | Self::SetBookmarkPorts(..)
            | Self::SetGlobalBookmarks(..)
            | Self::SetPcbColourMode(..)
            | Self::PdfOption(..) => false,
        }
    }
}

/// Grid Properties dialog message family (ADR-0001 D3). Namespaced
/// under `Message::GridProperties` and routed to
/// `dispatch_grid_properties_message`.
#[derive(Debug, Clone)]
pub enum GridPropertiesMsg {
    /// v0.18.11 — open the Grid Properties modal (Ctrl+G).
    /// Footprint editor only; other contexts no-op.
    Open,
    /// The grid picker's last row: open it for the picker's footprint.
    OpenFromPicker,
    /// v0.18.11 — close the Grid Properties modal (Esc). Discards
    /// in-flight edits; Esc while a preview label is open closes only
    /// that label.
    Close,
    /// Cancel or the header X was pressed: the modal closes, discarding
    /// in-flight edits and any open preview label.
    CancelPressed,
    /// v0.18.11 — Grid Properties modal: text input bound to the
    /// Step field (one value for both axes). Strings are validated on
    /// Apply, not per keystroke, so partial input doesn't fight the user.
    SetStep(String),
    /// v0.18.11 — Grid Properties modal: OK button (and Enter in the Step
    /// field). Validates + writes the active footprint editor's
    /// `snap_options.grid_step_mm` and commits fine/coarse display +
    /// multiplier.
    Apply,
    /// v0.18.19 — Grid Properties modal: Fine grid display style.
    SetFineDisplay(crate::library::editor::footprint::state::GridDisplay),
    /// v0.18.19 — Grid Properties modal: Coarse grid display style.
    SetCoarseDisplay(crate::library::editor::footprint::state::GridDisplay),
    /// v0.18.19 — Grid Properties modal: Multiplier (5x / 10x / 2x / 1x).
    SetMultiplier(u32),
    /// The preview's expand button was pressed: taller, or back.
    PreviewExpandToggled,
    /// A step or coarse label on the preview was pressed, edited, committed
    /// (Enter) or closed (Esc, a press elsewhere).
    PreviewLabelEdited(signex_widgets::dimension_label::DimensionLabelMessage),
}

/// Keyboard-input message family (ADR-0001 D3). Routed to
/// `dispatch_input_message`.
#[derive(Debug, Clone)]
pub enum InputMsg {
    /// Esc-key tool cancel routed through the dispatcher. In a footprint
    /// editor it fires `FootprintToolEscape`; otherwise it falls back to
    /// the schematic `Tool::Select` reset.
    EscapePressed {
        /// Which OS window the key was pressed in (#547).
        ///
        /// `keyboard::listen()` drops this, so every Esc used to look
        /// identical no matter which window produced it, and an Esc
        /// typed into a detached modal's own window reset the MAIN
        /// window's canvas tool. The subscription now goes through
        /// `event::listen_with`, which hands the window id to its filter.
        ///
        /// `None` means the Esc was synthesised rather than typed — the
        /// `cancel_current_tool` command id arriving from the palette or
        /// a keymap binding (`app/command/bridge.rs`). It resolves
        /// exactly as a main-window Esc does.
        window: Option<iced::window::Id>,
    },
    /// A keyboard event no widget wanted, with the window it landed in
    /// (#557 phase 1).
    ///
    /// The keyboard subscription is a pure transport: it filters
    /// `Status::Ignored` keyboard events and forwards them unexamined.
    /// Which app-level consumer owns the event is decided in
    /// `app/dispatch/input.rs` against live state.
    KeyInput {
        window: iced::window::Id,
        event: iced::keyboard::Event,
    },
    /// The Esc press that resumed from the dimension Override box is over:
    /// it was released, or its window lost the keys.
    HeldEscapeEnded,
    /// Footprint editor mode switch (`1` / `2` / `3`). The dispatcher
    /// sets the mode only when the active tab is a footprint editor, so
    /// the keys don't steal text input on other tabs.
    FootprintModeShortcut(crate::library::editor::footprint::state::EditorMode),
    /// The "recompute courtyard outline" command (palette, #1473). Acts on
    /// the active footprint editor tab; a no-op on any other tab.
    FootprintCourtyardOutlineRequested,
    /// Tools ▸ Attach STEP Model… (#3132): the STEP file dialog of the
    /// active footprint editor tab; a no-op on any other tab.
    FootprintStepAttachRequested,
    /// Pad Actions ▸ Renumber Pads… (mockup row 220, `Shift+R`): starts the
    /// Renumber Pads tool of the active footprint editor tab; a no-op on any
    /// other tab.
    FootprintRenumberRequested,
}
