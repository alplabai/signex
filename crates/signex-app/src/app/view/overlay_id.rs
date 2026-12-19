//! Overlay identity and paint order (#535).
//!
//! One ordered list, [`PAINT_ORDER`], that both consumers derive from:
//!
//! * the painter — `collect_overlays` walks it FORWARD, so later entries
//!   stack on top of earlier ones;
//! * the Esc ladder — `OpenOverlays::escape_message`
//!   (`app/bootstrap/subscription.rs`) walks it BACKWARD and takes the
//!   first open overlay, i.e. the topmost painted one.
//!
//! Before this module the two orders were maintained by hand in two
//! places, in opposite directions, with a doc comment asking the next
//! author to keep them in sync. Every ordering bug found across #514's
//! review rounds was that rule violated in one spot. Now there is one
//! list and no rule to remember: moving a variant here moves the paint
//! slot and the Esc rung together, because they are the same fact read
//! from opposite ends.
//!
//! # Openness is not visibility
//!
//! A blocking modal suppresses everything painted after it, and the
//! suppressed overlays' state stays set — Alt+F4 sets `app_quit_confirm`
//! with no modal check anywhere on that path, and keymap strokes are not
//! modal-gated either. So an overlay can be *open* and not *painted*.
//! [`visible`] is the one predicate that resolves that difference, and
//! both sides go through it; neither may walk [`PAINT_ORDER`] directly.

use super::*;

/// Every floating overlay the main window can paint — one variant per
/// builder in this module's siblings (`bars.rs`, `modals.rs`,
/// `overlays/mod.rs`) and in `view/mod.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum OverlayId {
    // Pre-blocking block — painted before the blocking-modal cutoff, so
    // these are the only overlays that survive it. See `visible`.
    //
    // `ErrorNotice` is the app's one generic error card: an export
    // failure, a save that blocked a project close, a primitive that
    // would not open. It carried the hardcoded heading "Export Failed"
    // until #532, which is why a failed project close used to announce
    // itself as an export problem.
    ErrorNotice,
    NetlistIncompletePrompt,
    PrintPreview,
    BomPreview,
    NetColorCustom,

    /// The Length Matching tab's Delete group confirm (mockup row 107). The
    /// tab paints it inside its own page, so it has no builder here; it is
    /// listed for its Esc rung, under every floating overlay.
    LengthGroupDeleteConfirm,

    // Editor-surface chrome.
    PlacementPaused,
    /// The agent approval line above the status bar (#2274): not a modal,
    /// painted last so an open dialog (Preferences, say) does not hide it
    /// while the request waits. Only a blocking card does.
    AgentApproval,
    SchematicActiveBar,
    /// The Graphite zoom pill over the schematic canvas.
    CanvasZoomPill,
    /// The orientation tile and the Home button by the zoom pill, and the
    /// board's zoom pill (mockup row 194).
    CanvasOrientation,
    FootprintActiveBar,
    FootprintMoveBy,
    FootprintAlign,
    SymbolEditorActiveBar,
    /// The board editor's Active Bar and its open dropdown (#2854).
    PcbActiveBar,
    /// The symbol editor's Move Selection By dialog (#2602).
    SymbolMoveBy,
    TextEdit,

    // The Active Bar dropdown, dock drag zones, floating panels.
    ActiveBarMenu,
    DockDragZone,
    ComponentsRowDragLabel,
    FloatingPanels,
    /// The dock drop target's name, above the dragged panel (mockup row 8).
    DockDropTargetLabel,
    /// The shell's toasts at the foot of the canvas (#3350): above the
    /// panels, under the menus and dialogs.
    ShellToasts,

    // Right-click menus and pickers: above the floating panels, so a menu
    // opened from one is not drawn under it (#2376).
    FootprintContextMenu,
    SymbolContextMenu,
    ContextMenu,
    TabContextMenu,
    ProjectTreeContextMenu,
    ComponentsRowContextMenu,
    /// The placed part's ⋯ menu in Properties (#3063).
    PartMenu,
    /// Right-click menu of a Start screen project row (#2305).
    StartRowContextMenu,
    /// The right-click menu of a Modules, Net Classes or ERC panel row (#3666).
    LayoutRowMenu,
    ///Right-click menu of a board layer tab (#2379).
    LayerTabContextMenu,
    GridPicker,
    PanelList,
    /// The zoom pill's preset menu (Graphite mockup #64).
    ZoomPresets,
    /// The status bar's Grid & Snap popover (mockup row 6).
    GridSnapPopover,
    /// The popover a board counter of the status bar opened (#2460).
    BoardStatusPopover,
    /// The status bar Variant segment's list (#3152, mockup row 59 a).
    VariantPopover,
    /// The popover of an extension's title bar item (#3072).
    TitleBarPopover,
    /// The ⋯ menu of a document pane (mockup row 207), main window only.
    PaneMenu,

    // Dialogs.
    Preferences,
    FindReplace,
    FindSimilar,
    PasteArray,
    /// Place ▸ Graphic…'s Place Image dialog (mockup row 204).
    PlaceImage,
    /// The Create Union popover (mockup row 158).
    UnionPopover,
    /// Edit ▸ Paste Special (mockup row 155).
    SmartPaste,
    /// In variant ▸ Alternate… / Edit value for this variant… (mockup rows
    /// 208, 209): the picker, or the popover at the part.
    VariantPartEdit,
    /// The Font list's Add installed font... picker (#3401 Q13).
    InstalledFontPicker,
    /// The Active Bar's Reuse Block picker (#3512, mockup row 229).
    ReuseBlockPicker,
    KeyboardShortcuts,
    About,
    PassiveCalculator,
    FirstRunTour,
    AutosaveRecovery,
    RenameDialog,
    RemoveDialog,
    ProjectCloseConfirm,
    CreateChildSheetConfirm,
    AppQuitConfirm,
    EnableVersionControl,
    GridProperties,
    SelectionFilterCustom,
    /// File > New Project (#2232): the setup dialog.
    NewProject,
    /// File ▸ Save Project As… (#2908).
    SaveProjectAs,
    /// Tools ▸ Assign Footprints (#2248).
    AssignFootprints,
    /// Tools ▸ Annotation ▸ Number Schematic Sheets (#2247).
    SheetNumbering,
    /// Design ▸ Synchronize Sheet Entries and Ports (#1276).
    SheetSync,
    /// Place ▸ Device Sheet Symbol's picker (#3511).
    DeviceSheetPicker,
    /// Tools ▸ Re-Annotate Board (#1312).
    BoardReannotate,
    /// Tools ▸ Remove Unused Pad Shapes and Restore Pad Shapes (#3499).
    BoardPadShapes,
    /// Design ▸ Rooms ▸ Create Rooms from Sheets (#2457).
    CreateRooms,
    /// File ▸ Fabrication Outputs (#2388).
    FabOutputs,
    /// Design ▸ Differential Pair Classes… (#1282).
    DiffPairClasses,
    /// Generate design notebook (#2945, mockup row 201).
    NotebookGenerate,
    /// Board Reports and Board Print / PDF (#2404, #2402).
    BoardOutput,
    /// Export Design Notebook PDF (mockup row 202).
    NotebookPdf,
    /// Tools ▸ Annotation ▸ Back Annotate Schematics (#1312).
    BackAnnotate,
    /// Project ▸ Compare Board with Schematic… (#2462).
    CompareBoard,
    /// Its confirmation listing the board deletions, above it.
    CompareBoardConfirm,
    AnnotateDialog,
    AnnotateResetConfirm,
    ReprefixConfirm,
    ErcDialog,
    /// Update PCB from schematic (#1312).
    UpdatePcb,
    /// New PCB / New Schematic setup (#2232).
    DocumentSetup,
    /// View ▸ Window ▸ Layouts ▸ Manage Layouts (mockup row 166).
    ManageLayouts,
    /// View ▸ Window ▸ Layouts ▸ Save Layout (mockup row 166).
    SaveLayout,

    // Library modals.
    LibraryPicker,
    EditRowModal,
    DeleteConfirm,
    PrimitivePicker,
    DocumentOptions,
    CreateOptions,
    StockCopy,
    CloseLibraryConfirm,
    LibraryRecovery,
    /// The SCH Library panel's Delete of a symbol still in use (mockup row 137).
    SymbolDeleteConfirm,
    /// "Allow agent connections?", which an extension asks for (#4039).
    AgentConnectionsAsk,

    // Painted last, above everything else.
    CommandPalette,
    HoverTooltip,
    LibraryUpdates,
    LibraryImport,
}

/// How many leading [`PAINT_ORDER`] entries paint BEFORE the
/// blocking-modal cutoff.
///
/// The visible set is always a prefix of [`PAINT_ORDER`] — the cutoff is
/// a single early return in `collect_overlays`, not a scattered set of
/// skips — which is why [`visible`] can hand back a borrowed slice
/// instead of building a list per frame.
const PRE_BLOCKING: usize = 5;

/// Paint order, bottom-most first. Later entries stack on top.
///
/// This array IS the ordering contract. Reordering it is a deliberate
/// behaviour change to both the paint stack and the Esc precedence, and
/// `paint_order_is_exhaustive_and_unique` keeps it honest about covering
/// every [`OverlayId`] exactly once.
pub(crate) const PAINT_ORDER: [OverlayId; 105] = [
    OverlayId::ErrorNotice,
    OverlayId::NetlistIncompletePrompt,
    OverlayId::PrintPreview,
    OverlayId::BomPreview,
    OverlayId::NetColorCustom,
    // In the tab's page, so under every floating overlay.
    OverlayId::LengthGroupDeleteConfirm,
    OverlayId::PlacementPaused,
    OverlayId::SchematicActiveBar,
    OverlayId::CanvasZoomPill,
    OverlayId::CanvasOrientation,
    OverlayId::FootprintActiveBar,
    OverlayId::FootprintMoveBy,
    OverlayId::FootprintAlign,
    OverlayId::SymbolEditorActiveBar,
    OverlayId::PcbActiveBar,
    OverlayId::SymbolMoveBy,
    OverlayId::TextEdit,
    OverlayId::ActiveBarMenu,
    OverlayId::DockDragZone,
    OverlayId::ComponentsRowDragLabel,
    OverlayId::FloatingPanels,
    OverlayId::DockDropTargetLabel,
    OverlayId::ShellToasts,
    // Every right-click menu and picker paints above the floating panels, so
    // one opened from a floating panel is on top and takes the clicks (#2376).
    OverlayId::FootprintContextMenu,
    OverlayId::SymbolContextMenu,
    OverlayId::ContextMenu,
    OverlayId::TabContextMenu,
    OverlayId::ProjectTreeContextMenu,
    OverlayId::ComponentsRowContextMenu,
    OverlayId::PartMenu,
    OverlayId::StartRowContextMenu,
    OverlayId::LayoutRowMenu,
    OverlayId::LayerTabContextMenu,
    OverlayId::GridPicker,
    OverlayId::PanelList,
    OverlayId::ZoomPresets,
    OverlayId::GridSnapPopover,
    OverlayId::BoardStatusPopover,
    OverlayId::VariantPopover,
    OverlayId::TitleBarPopover,
    OverlayId::PaneMenu,
    OverlayId::Preferences,
    OverlayId::FindReplace,
    OverlayId::FindSimilar,
    OverlayId::PasteArray,
    OverlayId::PlaceImage,
    OverlayId::UnionPopover,
    OverlayId::SmartPaste,
    OverlayId::VariantPartEdit,
    OverlayId::InstalledFontPicker,
    OverlayId::ReuseBlockPicker,
    OverlayId::KeyboardShortcuts,
    OverlayId::About,
    OverlayId::PassiveCalculator,
    OverlayId::FirstRunTour,
    OverlayId::AutosaveRecovery,
    OverlayId::RenameDialog,
    OverlayId::RemoveDialog,
    // Below the close and quit confirms: they must outrank it for Esc and the lock.
    OverlayId::NewProject,
    OverlayId::SaveProjectAs,
    OverlayId::ProjectCloseConfirm,
    OverlayId::CreateChildSheetConfirm,
    OverlayId::AppQuitConfirm,
    OverlayId::EnableVersionControl,
    OverlayId::GridProperties,
    OverlayId::SelectionFilterCustom,
    OverlayId::AssignFootprints,
    OverlayId::SheetNumbering,
    OverlayId::SheetSync,
    OverlayId::DeviceSheetPicker,
    OverlayId::BoardReannotate,
    OverlayId::BoardPadShapes,
    OverlayId::CreateRooms,
    OverlayId::FabOutputs,
    OverlayId::DiffPairClasses,
    OverlayId::NotebookGenerate,
    OverlayId::BoardOutput,
    OverlayId::NotebookPdf,
    OverlayId::BackAnnotate,
    OverlayId::CompareBoard,
    // Above its dialog: Esc closes the confirmation first.
    OverlayId::CompareBoardConfirm,
    OverlayId::AnnotateDialog,
    OverlayId::AnnotateResetConfirm,
    OverlayId::ReprefixConfirm,
    OverlayId::ErcDialog,
    OverlayId::UpdatePcb,
    // Above Update PCB: its Create PCB opens this dialog on top.
    OverlayId::DocumentSetup,
    OverlayId::ManageLayouts,
    OverlayId::SaveLayout,
    OverlayId::LibraryPicker,
    OverlayId::EditRowModal,
    OverlayId::DeleteConfirm,
    OverlayId::PrimitivePicker,
    OverlayId::DocumentOptions,
    OverlayId::CreateOptions,
    OverlayId::StockCopy,
    OverlayId::CloseLibraryConfirm,
    OverlayId::LibraryRecovery,
    OverlayId::SymbolDeleteConfirm,
    // Above every dialog: the person must see what an extension asks.
    OverlayId::AgentConnectionsAsk,
    OverlayId::CommandPalette,
    OverlayId::HoverTooltip,
    OverlayId::LibraryUpdates,
    OverlayId::LibraryImport,
    // Above every dialog: a request waits on it, so a dialog must not hide it.
    OverlayId::AgentApproval,
];

/// Whether this overlay must stop a mouse wheel from reaching the canvas
/// underneath it (#562).
///
/// The bug: scrolling past the end of a modal's content kept going and
/// panned/zoomed the schematic behind it. Two facts compose into that —
/// `scrollable` stops capturing once it hits its limit (ordinary scroll
/// chaining), and nothing below it captured either. `Stack::update`
/// walks its layers top-down and returns on `shell.is_event_captured()`
/// (`iced_widget-0.14.2/src/stack.rs`), so a layer that captures does
/// shield what is under it — there simply was not one.
///
/// Wiring `on_scroll` on the two backdrops (`wrap_modal`,
/// `dismiss_layer`) was necessary but not sufficient: most overlays build
/// neither. Preferences, for one, renders its body directly. So the
/// guard is applied in `collect_overlays` instead, where every overlay
/// passes through exactly once no matter how its builder is written, except
/// the ids that guard their own hit areas (see the arm below).
///
/// Exhaustive on purpose: a new overlay has to say whether the wheel
/// stops at it.
pub(crate) fn swallows_scroll(id: OverlayId) -> bool {
    match id {
        // The hover tooltip follows the cursor and paints nothing the
        // user aims at. Capturing there would kill wheel-zoom over the
        // canvas whenever a tooltip happened to be showing.
        OverlayId::HoverTooltip
        | OverlayId::ComponentsRowDragLabel
        | OverlayId::DockDropTargetLabel => false,
        // Its layer is window-sized (the pill is placed by `Translate`), so a
        // guard around the layer would swallow every wheel in the window:
        // no panel would scroll. The pill guards its own bounds instead.
        OverlayId::CanvasZoomPill | OverlayId::CanvasOrientation => false,
        // No layer here: the tab paints it in its page.
        OverlayId::LengthGroupDeleteConfirm => false,

        // Their layers are window-sized positioners (a `Fill` column, the zoom
        // pill's `Translate`): a guard there took the wheel over the whole
        // canvas, and with the cursor everything else in the window (#3951).
        // The builders guard the bar, pill, card, panel and dropdown themselves
        // (`overlays::scroll_guard`).
        OverlayId::PlacementPaused
        | OverlayId::AgentApproval
        | OverlayId::ShellToasts
        | OverlayId::FirstRunTour
        | OverlayId::FloatingPanels
        | OverlayId::SchematicActiveBar
        | OverlayId::FootprintActiveBar
        | OverlayId::SymbolEditorActiveBar
        | OverlayId::PcbActiveBar => false,

        // Everything else paints a surface over the canvas. Scrolling on
        // it — or past the end of its own scrollable — must not reach
        // through.
        OverlayId::ErrorNotice
        | OverlayId::NetlistIncompletePrompt
        | OverlayId::PrintPreview
        | OverlayId::BomPreview
        | OverlayId::NetColorCustom
        | OverlayId::FootprintContextMenu
        | OverlayId::FootprintMoveBy
        | OverlayId::FootprintAlign
        | OverlayId::SymbolMoveBy
        | OverlayId::SymbolContextMenu
        | OverlayId::TextEdit
        | OverlayId::ActiveBarMenu
        | OverlayId::ContextMenu
        | OverlayId::TabContextMenu
        | OverlayId::ProjectTreeContextMenu
        | OverlayId::ComponentsRowContextMenu
        | OverlayId::PartMenu
        | OverlayId::StartRowContextMenu
        | OverlayId::LayoutRowMenu
        | OverlayId::LayerTabContextMenu
        | OverlayId::GridPicker
        | OverlayId::PanelList
        | OverlayId::ZoomPresets
        | OverlayId::GridSnapPopover
        | OverlayId::BoardStatusPopover
        | OverlayId::VariantPopover
        | OverlayId::TitleBarPopover
        | OverlayId::PaneMenu
        | OverlayId::DockDragZone
        | OverlayId::Preferences
        | OverlayId::FindReplace
        | OverlayId::FindSimilar
        | OverlayId::PasteArray
        | OverlayId::PlaceImage
        | OverlayId::UnionPopover
        | OverlayId::SmartPaste
        | OverlayId::VariantPartEdit
        | OverlayId::InstalledFontPicker
        | OverlayId::ReuseBlockPicker
        | OverlayId::KeyboardShortcuts
        | OverlayId::About
        | OverlayId::PassiveCalculator
        | OverlayId::AutosaveRecovery
        | OverlayId::RenameDialog
        | OverlayId::RemoveDialog
        | OverlayId::ProjectCloseConfirm
        | OverlayId::CreateChildSheetConfirm
        | OverlayId::AppQuitConfirm
        | OverlayId::EnableVersionControl
        | OverlayId::GridProperties
        | OverlayId::SelectionFilterCustom
        | OverlayId::NewProject
        | OverlayId::SaveProjectAs
        | OverlayId::AssignFootprints
        | OverlayId::SheetNumbering
        | OverlayId::SheetSync
        | OverlayId::DeviceSheetPicker
        | OverlayId::BoardReannotate
        | OverlayId::BoardPadShapes
        | OverlayId::CreateRooms
        | OverlayId::FabOutputs
        | OverlayId::DiffPairClasses
        | OverlayId::NotebookGenerate
        | OverlayId::BoardOutput
        | OverlayId::NotebookPdf
        | OverlayId::BackAnnotate
        | OverlayId::CompareBoard
        | OverlayId::CompareBoardConfirm
        | OverlayId::AnnotateDialog
        | OverlayId::AnnotateResetConfirm
        | OverlayId::ReprefixConfirm
        | OverlayId::ErcDialog
        | OverlayId::UpdatePcb
        | OverlayId::DocumentSetup
        | OverlayId::ManageLayouts
        | OverlayId::SaveLayout
        | OverlayId::LibraryPicker
        | OverlayId::EditRowModal
        | OverlayId::DeleteConfirm
        | OverlayId::PrimitivePicker
        | OverlayId::DocumentOptions
        | OverlayId::CreateOptions
        | OverlayId::StockCopy
        | OverlayId::CloseLibraryConfirm
        | OverlayId::LibraryRecovery
        | OverlayId::SymbolDeleteConfirm
        | OverlayId::AgentConnectionsAsk
        | OverlayId::CommandPalette
        | OverlayId::LibraryUpdates
        | OverlayId::LibraryImport => true,
    }
}

/// Whether this overlay's layers are a right-click menu over its
/// `MenuBackdrop` (`Signex::anchored_layers`), which stops the wheel itself.
/// `collect_overlays` must not wrap them in `scroll_guard`: the guard claims
/// the pointer over the whole window-sized layer, which levitated the cursor
/// off the backdrop, so a click outside the menu never closed it (#2349).
pub(crate) fn has_menu_backdrop(id: OverlayId) -> bool {
    matches!(
        id,
        OverlayId::FootprintContextMenu
            | OverlayId::SymbolContextMenu
            | OverlayId::ContextMenu
            | OverlayId::TabContextMenu
            | OverlayId::ProjectTreeContextMenu
            | OverlayId::ComponentsRowContextMenu
            | OverlayId::PartMenu
            | OverlayId::StartRowContextMenu
            | OverlayId::LayoutRowMenu
            | OverlayId::LayerTabContextMenu
            | OverlayId::GridPicker
            | OverlayId::UnionPopover
            // The Reuse Block picker is laid like the union popover.
            | OverlayId::ReuseBlockPicker
            | OverlayId::ZoomPresets
            // The Edit value popover is laid like a menu; the picker's
            // click-outside layer stops the wheel itself.
            | OverlayId::VariantPartEdit
    )
}

/// Whether this overlay, once painted, takes the cursor off the canvas, so
/// the hover card must not show. Surfaces only: not the text editor or the dock
/// drop preview, nor what guards only its own card or bar (the paused-placement
/// banner, the first-start card, floating panels).
pub(crate) fn covers_canvas_hover(id: OverlayId) -> bool {
    swallows_scroll(id) && !matches!(id, OverlayId::TextEdit | OverlayId::DockDragZone)
}

/// Tag the Active Bar and context-menu messages of overlay `layers` painted
/// in the undocked window `owner`, so `update` runs them against the sheet
/// that window shows (#1910). `None` (the main window) leaves them as is.
fn scoped_to_window<'a>(
    layers: impl IntoIterator<Item = Element<'a, Message>>,
    owner: Option<iced::window::Id>,
) -> Vec<Element<'a, Message>> {
    layers
        .into_iter()
        .map(|layer| match owner {
            None => layer,
            Some(window) => layer
                .map(move |message| scope_overlay_message(window, message))
                .boxed(),
        })
        .collect()
}

/// Tag an Active Bar or context-menu `message` with the undocked `window`
/// that sent it; anything else passes through (#1910).
pub(crate) fn scope_overlay_message(window: iced::window::Id, message: Message) -> Message {
    match message {
        Message::ActiveBar(inner) => Message::ActiveBar(
            crate::active_bar::ActiveBarMsg::ScopedToWindow(window, Box::new(inner)),
        ),
        Message::ContextMenu(inner) => {
            Message::ContextMenu(ContextMenuMsg::ScopedToWindow(window, Box::new(inner)))
        }
        other => other,
    }
}

/// Remap what an undocked window's canvas emits: canvas events carry the
/// window, a right-click opens the menu for that window's sheet, and an
/// Active Bar button pressed on the canvas (right-press, #1509) acts there
/// (#1910).
pub(crate) fn scope_canvas_message(window_id: iced::window::Id, message: Message) -> Message {
    match message {
        Message::CanvasEvent(event) => Message::CanvasEventInWindow { window_id, event },
        show @ Message::ContextMenu(ContextMenuMsg::Show(..)) => {
            scope_overlay_message(window_id, show)
        }
        bar @ Message::ActiveBar(_) => scope_overlay_message(window_id, bar),
        other => other,
    }
}

/// Remap what an undocked window's PCB canvas emits: canvas events and the
/// board's selection and drag messages carry the window, and a right-click
/// opens the menu for that window's board (#2240).
pub(crate) fn scope_pcb_canvas_message(window_id: iced::window::Id, message: Message) -> Message {
    match message {
        Message::PcbCanvas(msg) => Message::Pcb(crate::app::PcbMsg::CanvasInWindow {
            window: window_id,
            msg,
        }),
        other => scope_canvas_message(window_id, other),
    }
}

/// The overlays that can reach the screen right now. A blocking modal owns
/// the stack, so only the pre-blocking ids paint. The painter and the Esc
/// ladder pass their own `has_blocking_modal` and must agree term for term;
/// see docs/DETACHED_MODALS.md, "Blocking-modal predicates" (#547).
pub(crate) fn visible(has_blocking_modal: bool) -> &'static [OverlayId] {
    if has_blocking_modal {
        &PAINT_ORDER[..PRE_BLOCKING]
    } else {
        &PAINT_ORDER
    }
}

impl Signex {
    /// Append `id`'s layers to the stack under construction.
    ///
    /// Each builder keeps its own open/closed guard and returns nothing
    /// when it has nothing to paint; several push two layers (a
    /// click-outside dismiss backdrop, then the card). Both shapes
    /// `extend` the same way, so the arms stay one line each and the
    /// exhaustive match is what guarantees no overlay is silently
    /// dropped from the stack.
    pub(in crate::app::view) fn extend_overlay<'a>(
        &'a self,
        layers: &mut Vec<Element<'a, Message>>,
        id: OverlayId,
        window_id: iced::window::Id,
    ) {
        extend_overlay(self, layers, id, window_id)
    }

    /// The open board status popover over a clear click-outside layer:
    /// mockup row 164 draws no scrim behind it.
    fn board_status_popover_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        board_status_popover_overlay(self, window_id)
    }
}

impl OverlayId {
    /// An overlay that belongs to an editor canvas: its bars, pills, menus
    /// and in-place editors. A full-window surface hides the canvas, so
    /// these are not built over it (#4039).
    pub(crate) const fn is_canvas_overlay(self) -> bool {
        matches!(
            self,
            Self::SchematicActiveBar
                | Self::CanvasZoomPill
                | Self::CanvasOrientation
                | Self::FootprintActiveBar
                | Self::FootprintContextMenu
                | Self::FootprintMoveBy
                | Self::FootprintAlign
                | Self::SymbolEditorActiveBar
                | Self::PcbActiveBar
                | Self::SymbolMoveBy
                | Self::SymbolContextMenu
                | Self::TextEdit
                | Self::PlacementPaused
                | Self::ActiveBarMenu
                | Self::GridPicker
                | Self::ZoomPresets
        )
    }
}

impl Signex {
    /// Whether a full-window surface stands in place of the documents of
    /// `window_id`: the main window while a surface is entered.
    pub(crate) fn surface_covers_canvas(&self, window_id: iced::window::Id) -> bool {
        surface_covers_canvas(self, window_id)
    }

    /// How many layers overlay `id` adds to `window_id` now.
    #[cfg(test)]
    pub(crate) fn overlay_layer_count(&self, id: OverlayId, window_id: iced::window::Id) -> usize {
        let mut layers = Vec::new();
        extend_overlay(self, &mut layers, id, window_id);
        layers.len()
    }
}

fn surface_covers_canvas(app: &Signex, window_id: iced::window::Id) -> bool {
    app.ui_state.main_window_id == Some(window_id) && app.full_window_surface().is_some()
}

fn extend_overlay<'a>(
    app: &'a Signex,
    layers: &mut Vec<Element<'a, Message>>,
    id: OverlayId,
    window_id: iced::window::Id,
) {
    // A canvas overlay over a full-window surface would paint and take
    // presses over a canvas that is not shown. Nothing is changed, so the
    // overlay comes back as it was when the surface is left.
    if id.is_canvas_overlay() && app.surface_covers_canvas(window_id) {
        return;
    }
    match id {
        OverlayId::ErrorNotice => layers.extend(app.error_notice_overlay()),
        OverlayId::NetlistIncompletePrompt => {
            layers.extend(app.netlist_incomplete_prompt_overlay())
        }
        OverlayId::PrintPreview => layers.extend(app.print_preview_overlay()),
        OverlayId::BomPreview => layers.extend(app.bom_preview_overlay()),
        OverlayId::NetColorCustom => layers.extend(app.net_color_custom_overlay()),
        // Painted by the Length Matching tab in its page.
        OverlayId::LengthGroupDeleteConfirm => {}
        OverlayId::PlacementPaused => layers.extend(app.placement_paused_overlay(window_id)),
        // Every window paints it (#3320).
        OverlayId::AgentApproval => layers.extend(app.agent_approval_overlay()),
        OverlayId::SchematicActiveBar => layers.extend(scoped_to_window(
            app.schematic_active_bar_overlay(window_id),
            app.overlay_owner(window_id),
        )),
        OverlayId::CanvasZoomPill => layers.extend(scoped_to_window(
            app.canvas_zoom_pill_overlay(window_id),
            app.overlay_owner(window_id),
        )),
        OverlayId::CanvasOrientation => layers.extend(app.canvas_orientation_overlay(window_id)),
        OverlayId::FootprintActiveBar => layers.extend(app.footprint_active_bar_overlay(window_id)),
        OverlayId::FootprintContextMenu => {
            layers.extend(app.footprint_context_menu_overlay(window_id))
        }
        OverlayId::FootprintMoveBy => layers.extend(app.footprint_move_by_overlay(window_id)),
        OverlayId::FootprintAlign => layers.extend(app.footprint_align_overlay(window_id)),
        OverlayId::SymbolEditorActiveBar => {
            layers.extend(app.symbol_editor_active_bar_overlay(window_id))
        }
        OverlayId::PcbActiveBar => layers.extend(app.pcb_active_bar_overlay(window_id)),
        OverlayId::SymbolMoveBy => layers.extend(app.symbol_move_by_overlay(window_id)),
        OverlayId::SymbolContextMenu => layers.extend(app.symbol_context_menu_overlay(window_id)),
        OverlayId::TextEdit => {
            layers.extend(app.text_edit_overlay(window_id));
            // The rich note editor is the in-place editor of a rich note.
            layers.extend(app.rich_note_editor_overlay(window_id));
        }
        OverlayId::ActiveBarMenu => layers.extend(scoped_to_window(
            app.active_bar_menu_overlay(window_id),
            app.overlay_owner(window_id),
        )),
        OverlayId::ContextMenu => layers.extend(scoped_to_window(
            app.context_menu_overlay(window_id),
            app.overlay_owner(window_id),
        )),
        OverlayId::TabContextMenu => layers.extend(app.tab_context_menu_overlay(window_id)),
        OverlayId::ProjectTreeContextMenu => layers.extend(scoped_to_window(
            app.project_tree_context_menu_overlay(window_id),
            app.overlay_document(app.overlay_owner(window_id)),
        )),
        OverlayId::ComponentsRowContextMenu => {
            layers.extend(app.components_row_context_menu_overlay(window_id))
        }
        OverlayId::PartMenu => layers.extend(app.part_menu_overlay(window_id)),
        OverlayId::StartRowContextMenu => {
            layers.extend(app.start_row_context_menu_overlay(window_id))
        }
        OverlayId::LayoutRowMenu => layers.extend(scoped_to_window(
            app.layout_row_menu_overlay(window_id),
            app.overlay_document(app.overlay_owner(window_id)),
        )),
        OverlayId::LayerTabContextMenu => layers.extend(app.layer_tab_menu_overlay(window_id)),
        OverlayId::GridPicker => layers.extend(app.grid_picker_overlay(window_id)),
        OverlayId::PanelList => layers.extend(app.panel_list_overlay()),
        OverlayId::ZoomPresets => layers.extend(app.zoom_presets_overlay(window_id)),
        OverlayId::GridSnapPopover => layers.extend(app.grid_snap_popover_overlay(window_id)),
        OverlayId::BoardStatusPopover => layers.extend(app.board_status_popover_overlay(window_id)),
        OverlayId::VariantPopover => layers.extend(app.variant_popover_overlay(window_id)),
        OverlayId::TitleBarPopover => layers.extend(app.title_bar_popover_overlay(window_id)),
        OverlayId::PaneMenu => {
            if app.ui_state.main_window_id == Some(window_id) {
                layers.extend(app.pane_menu_overlay());
            }
        }
        OverlayId::DockDragZone => layers.extend(app.dock_drag_zone_overlay()),
        OverlayId::ComponentsRowDragLabel => {
            layers.extend(app.components_row_drag_label_overlay(window_id))
        }
        OverlayId::FloatingPanels => layers.extend(app.floating_panels_overlay(window_id)),
        OverlayId::DockDropTargetLabel => layers.extend(app.dock_drop_target_label_overlay()),
        OverlayId::ShellToasts => layers.extend(app.shell_toasts_overlay(window_id)),
        OverlayId::Preferences => layers.extend(app.preferences_overlay()),
        OverlayId::FindReplace => layers.extend(app.find_replace_overlay(window_id)),
        OverlayId::FindSimilar => layers.extend(app.find_similar_overlay()),
        OverlayId::PasteArray => layers.extend(app.paste_array_overlay()),
        OverlayId::PlaceImage => layers.extend(app.place_image_overlay()),
        OverlayId::UnionPopover => layers.extend(app.union_popover_overlay()),
        OverlayId::SmartPaste => layers.extend(app.smart_paste_overlay()),
        OverlayId::VariantPartEdit => layers.extend(app.variant_part_edit_overlay(window_id)),
        OverlayId::InstalledFontPicker => {
            layers.extend(app.installed_font_picker_overlay(window_id))
        }
        OverlayId::ReuseBlockPicker => layers.extend(app.reuse_block_overlay(window_id)),
        OverlayId::KeyboardShortcuts => layers.extend(app.keyboard_shortcuts_overlay()),
        OverlayId::About => layers.extend(app.about_overlay()),
        OverlayId::PassiveCalculator => layers.extend(app.passive_calculator_overlay()),
        OverlayId::FirstRunTour => layers.extend(app.first_run_tour_overlay()),
        OverlayId::AutosaveRecovery => layers.extend(app.autosave_recovery_overlay()),
        OverlayId::RenameDialog => layers.extend(app.rename_dialog_overlay()),
        OverlayId::RemoveDialog => layers.extend(app.remove_dialog_overlay()),
        OverlayId::ProjectCloseConfirm => layers.extend(app.project_close_confirm_overlay()),
        OverlayId::CreateChildSheetConfirm => {
            layers.extend(app.create_child_sheet_confirm_overlay())
        }
        OverlayId::AppQuitConfirm => layers.extend(app.app_quit_confirm_overlay()),
        OverlayId::EnableVersionControl => layers.extend(app.enable_version_control_overlay()),
        OverlayId::GridProperties => layers.extend(app.grid_properties_overlay()),
        OverlayId::SelectionFilterCustom => layers.extend(app.selection_filter_custom_overlay()),
        OverlayId::NewProject => layers.extend(app.new_project_overlay()),
        OverlayId::SaveProjectAs => layers.extend(app.save_project_as_overlay()),
        OverlayId::AssignFootprints => layers.extend(app.assign_footprints_overlay()),
        OverlayId::SheetNumbering => layers.extend(app.sheet_numbering_overlay()),
        OverlayId::SheetSync => layers.extend(app.sheet_sync_overlay()),
        OverlayId::DeviceSheetPicker => layers.extend(app.device_sheet_overlay()),
        OverlayId::BoardReannotate => layers.extend(app.board_reannotate_overlay()),
        OverlayId::BoardPadShapes => layers.extend(app.board_pad_shapes_overlay()),
        OverlayId::CreateRooms => layers.extend(app.create_rooms_overlay()),
        OverlayId::FabOutputs => layers.extend(app.fab_outputs_overlay()),
        OverlayId::DiffPairClasses => layers.extend(app.diff_pair_classes_overlay()),
        OverlayId::NotebookGenerate => layers.extend(app.notebook_generate_overlay()),
        OverlayId::BoardOutput => layers.extend(app.board_output_overlay()),
        OverlayId::NotebookPdf => layers.extend(app.notebook_pdf_overlay()),
        OverlayId::BackAnnotate => layers.extend(app.back_annotate_overlay()),
        OverlayId::CompareBoard => layers.extend(app.compare_board_overlay()),
        OverlayId::CompareBoardConfirm => {
            layers.extend(app.compare_board_confirm_overlay());
        }
        OverlayId::AnnotateDialog => layers.extend(app.annotate_dialog_overlay()),
        OverlayId::AnnotateResetConfirm => layers.extend(app.annotate_reset_confirm_overlay()),
        OverlayId::ReprefixConfirm => layers.extend(app.reprefix_confirm_overlay()),
        OverlayId::ErcDialog => layers.extend(app.erc_dialog_overlay()),
        OverlayId::UpdatePcb => layers.extend(app.update_pcb_overlay()),
        OverlayId::DocumentSetup => layers.extend(app.document_setup_overlay()),
        OverlayId::ManageLayouts => layers.extend(app.manage_layouts_overlay()),
        OverlayId::SaveLayout => layers.extend(app.save_layout_overlay()),
        OverlayId::LibraryPicker => layers.extend(app.library_picker_overlay()),
        OverlayId::EditRowModal => layers.extend(app.edit_row_modal_overlay()),
        OverlayId::DeleteConfirm => layers.extend(app.delete_confirm_overlay()),
        OverlayId::PrimitivePicker => layers.extend(app.primitive_picker_overlay()),
        OverlayId::DocumentOptions => layers.extend(app.document_options_overlay()),
        OverlayId::CreateOptions => layers.extend(app.create_options_overlay()),
        OverlayId::StockCopy => layers.extend(app.stock_copy_overlay()),
        OverlayId::CloseLibraryConfirm => layers.extend(app.close_library_confirm_overlay()),
        OverlayId::LibraryRecovery => layers.extend(app.library_recovery_overlay()),
        OverlayId::SymbolDeleteConfirm => layers.extend(app.symbol_delete_confirm_overlay()),
        OverlayId::AgentConnectionsAsk => layers.extend(app.agent_connections_ask_overlay()),
        OverlayId::CommandPalette => layers.extend(app.command_palette_overlay(window_id)),
        OverlayId::HoverTooltip => layers.extend(app.view_hover_tooltip(window_id)),
        OverlayId::LibraryUpdates => layers.extend(app.library_updates_overlay()),
        OverlayId::LibraryImport => layers.extend(app.library_import_overlay()),
    }
}

fn board_status_popover_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<Element<'_, Message>> {
    let card = app.board_popover_card(window_id)?;
    let dismissed = Message::Ui(UiMsg::StatusBar(StatusBarRequest::BoardPopover(
        crate::status_bar::BoardPopoverEvent::Dismissed,
    )));
    let outside = Signex::dismiss_layer_tinted(dismissed, iced::Color::TRANSPARENT);
    Some(
        iced::widget::Stack::new()
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .push(outside)
            .push(card)
            .boxed(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn paint_order_is_exhaustive_and_unique() {
        // `PAINT_ORDER`'s declared length pins the count; a new variant
        // that never reaches the array is a compile error there, and a
        // variant listed twice (which would paint twice and give Esc two
        // rungs) is caught here.
        let unique: HashSet<OverlayId> = PAINT_ORDER.iter().copied().collect();
        assert_eq!(
            unique.len(),
            PAINT_ORDER.len(),
            "PAINT_ORDER lists an overlay more than once"
        );
    }

    /// The Grid & Snap popover (mockup row 6) paints above the floating
    /// panels and the dock drop zones, and below every dialog.
    #[test]
    fn the_grid_snap_popover_paints_above_the_floating_panels() {
        let slot = |id| PAINT_ORDER.iter().position(|o| *o == id).expect("listed");
        let popover = slot(OverlayId::GridSnapPopover);
        for under in [OverlayId::FloatingPanels, OverlayId::DockDragZone] {
            assert!(slot(under) < popover, "{under:?} paints over the popover");
        }
        assert!(popover < slot(OverlayId::Preferences));
    }

    #[test]
    fn a_blocking_modal_cuts_the_stack_down_to_the_pre_blocking_prefix() {
        assert_eq!(visible(true), &PAINT_ORDER[..PRE_BLOCKING]);
        assert_eq!(visible(false), &PAINT_ORDER[..]);
    }

    #[test]
    fn the_pre_blocking_prefix_is_exactly_the_five_that_share_the_early_slot() {
        // The four `has_blocking_modal` members plus `BomPreview`, which
        // paints in the same early block without being one of them —
        // "five, not four", the oddity the old hand-written Esc guard
        // spelled out in prose.
        assert_eq!(
            visible(true),
            [
                OverlayId::ErrorNotice,
                OverlayId::NetlistIncompletePrompt,
                OverlayId::PrintPreview,
                OverlayId::BomPreview,
                OverlayId::NetColorCustom,
            ]
        );
    }

    fn paint_slot(id: OverlayId) -> usize {
        PAINT_ORDER
            .iter()
            .position(|o| *o == id)
            .unwrap_or_else(|| panic!("{id:?} is not in PAINT_ORDER"))
    }

    /// #2376: every right-click menu and picker paints above the floating
    /// panels, so one opened from a floating panel is not drawn under it;
    /// the Esc ladder, walking the same list backwards, closes it first.
    #[test]
    fn every_menu_paints_above_the_floating_panels() {
        let floating = paint_slot(OverlayId::FloatingPanels);
        let menus = [
            OverlayId::FootprintContextMenu,
            OverlayId::SymbolContextMenu,
            OverlayId::ContextMenu,
            OverlayId::TabContextMenu,
            OverlayId::ProjectTreeContextMenu,
            OverlayId::ComponentsRowContextMenu,
            OverlayId::PartMenu,
            OverlayId::StartRowContextMenu,
            OverlayId::LayerTabContextMenu,
            OverlayId::GridPicker,
            OverlayId::PanelList,
            OverlayId::ZoomPresets,
            OverlayId::GridSnapPopover,
            OverlayId::BoardStatusPopover,
            OverlayId::VariantPopover,
            OverlayId::TitleBarPopover,
        ];
        for id in menus {
            assert!(
                paint_slot(id) > floating,
                "{id:?} paints under the floating panels"
            );
        }
        for id in PAINT_ORDER
            .iter()
            .copied()
            .filter(|id| has_menu_backdrop(*id))
        {
            assert!(
                paint_slot(id) > floating,
                "{id:?} paints under the floating panels"
            );
        }
    }

    /// Mockup row 164: a board status popover paints no scrim, so the window
    /// behind it keeps its colours, and a press outside it still closes it.
    #[test]
    fn a_board_status_popover_leaves_the_window_undimmed() {
        use crate::layout_probe::{draw_pixels, messages_on_click_at};
        const WINDOW: iced::Size = iced::Size::new(1400.0, 900.0);

        let (mut app, _boot) = Signex::new();
        app.ui_state.first_run_tour_open = false;
        let main = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(main);
        app.ui_state.window_size = (WINDOW.width, WINDOW.height);
        let _ = app.update(Message::File(crate::app::FileMsg::PcbOpenFinished {
            disk: None,
            path: std::path::PathBuf::from("/w/popover.snxpcb"),
            title: "popover".to_string(),
            result: Ok(Box::new(
                crate::app::handlers::document_files::save_async_tests::empty_board(),
            )),
        }));
        app.sync_pcb_canvas_from_visible_board();
        let request = StatusBarRequest::BoardCounterClicked {
            window: None,
            counter: crate::status_bar::BoardCounter::Grid,
        };
        let _ = app.update(Signex::status_bar_message(main, None, request));
        let layers = || {
            let mut layers = Vec::new();
            app.extend_overlay(&mut layers, OverlayId::BoardStatusPopover, main);
            assert!(!layers.is_empty(), "the Grid popover is open");
            let white = iced::widget::container(iced::widget::Space::new())
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
                .style(|_: &iced::Theme| iced::widget::container::Style {
                    background: Some(iced::Background::Color(iced::Color::WHITE)),
                    ..iced::widget::container::Style::default()
                });
            layers
                .into_iter()
                .fold(
                    iced::widget::Stack::new()
                        .width(iced::Length::Fill)
                        .height(iced::Length::Fill)
                        .push(white.boxed()),
                    |stack, layer| stack.push(layer),
                )
                .boxed()
        };
        // The top-left corner: far from the card, which sits above the bar.
        let corner = iced::Point::new(4.0, 4.0);
        let pixels = draw_pixels(layers(), WINDOW);
        let at = (corner.y as usize * WINDOW.width as usize + corner.x as usize) * 4;
        assert_eq!(pixels[at..at + 3], [255, 255, 255], "the window is dimmed");
        let messages = messages_on_click_at(layers(), WINDOW, None, corner);
        assert!(
            messages.iter().any(|m| matches!(
                m,
                Message::Ui(UiMsg::StatusBar(StatusBarRequest::BoardPopover(
                    crate::status_bar::BoardPopoverEvent::Dismissed
                )))
            )),
            "a press outside sent {messages:?}"
        );
    }

    /// #2376, through the whole main-window view: a right-click menu open over
    /// a floating panel is the topmost layer there, so its row takes the click.
    #[test]
    fn a_menu_over_a_floating_panel_takes_the_click() {
        use crate::layout_probe::{lay_out_texts, messages_on_click_at};
        const WINDOW: iced::Size = iced::Size::new(1400.0, 900.0);

        let (mut app, main) = crate::canvas::overlay_camera_tests::graphite_app_showing(|_| {});
        app.ui_state.window_size = (WINDOW.width, WINDOW.height);
        let panel = crate::dock::FloatingPanel {
            kind: crate::panels::PanelKind::Properties,
            x: 500.0,
            y: 200.0,
            width: 320.0,
            height: 420.0,
            dragging: false,
        };
        let panel_rect = iced::Rectangle::new(
            iced::Point::new(panel.x, panel.y),
            iced::Size::new(panel.width, panel.height),
        );
        app.document_view.dock.floating.push(panel);
        app.interaction_state.last_mouse_pos = (panel_rect.x + 40.0, panel_rect.y + 60.0);
        let _ = app.update(Message::ContextMenu(ContextMenuMsg::ShowProjectTree(None)));
        assert!(app.interaction_state.project_tree_context_menu.is_some());

        let row = signex_i18n::t!(
            app.ui_state.i18n,
            signex_i18n::ids::DIALOG_NEW_PROJECT_ENTRY_ROW
        )
        .into_string();
        let texts = lay_out_texts(app.view(main), WINDOW);
        let at = texts
            .iter()
            .find(|t| t.text == row && panel_rect.contains(t.bounds.center()))
            .unwrap_or_else(|| panic!("no menu row over the floating panel: {texts:#?}"))
            .bounds
            .center();
        let messages = messages_on_click_at(app.view(main), WINDOW, None, at);
        assert!(
            messages
                .iter()
                .any(|m| matches!(m, Message::Menu(crate::menu_bar::MenuMessage::NewProject))),
            "the click did not reach the menu row: {messages:?}"
        );
    }
}
