//! Panels and commands of an undocked document window act on the sheet that
//! window shows (#1966).
//!
//! It builds on the #1910 mechanism: a window's messages are wrapped
//! (`DockMessage::ScopedToWindow`, like `ActiveBarMsg::ScopedToWindow`) and run
//! through `run_in_window_document`, which swaps the window's canvas, sheet and
//! panel context in for the duration of the handler.

use iced::Task;

use crate::app::state::{DocumentSwitch, WindowKind, may_switch_document};
use crate::app::{Message, Signex};

/// Whether a dock message runs in the document of the undocked window it
/// came from. Every panel message does unless [`PanelMsg::runs_in_window`]
/// names it app-wide; the dock's own layout never does. No wildcard: a new
/// variant must be classified to compile.
///
/// [`PanelMsg::runs_in_window`]: crate::panels::PanelMsg::runs_in_window
fn dock_message_runs_in_window(message: &crate::dock::DockMessage) -> bool {
    use crate::dock::DockMessage as D;
    use crate::library::LibraryMessage;
    match message {
        D::Panel(panel) => panel.runs_in_window(),
        D::Library(library) => matches!(
            library,
            LibraryMessage::ComponentsPanelRowPressed(_)
                | LibraryMessage::ComponentsPanelRowRightClicked(_)
                | LibraryMessage::ComponentsPanelRowMenuPicked(_)
        ),
        // A dock menu opened in a window belongs to it: only it paints the
        // menu, at its own pointer.
        D::TabContextMenuRequested(..) | D::TitleMenuRequested(..) => true,
        D::SelectTab(..)
        | D::ToggleCollapse(..)
        | D::ClosePanel(..)
        | D::UndockPanel(..)
        | D::TabDragStart(..)
        | D::TabClick(..)
        | D::TabHoverEnter(..)
        | D::TabHoverExit(..)
        | D::MoveFloating(..)
        | D::StartDragFloating(..)
        | D::FloatingDragEnd(..)
        | D::DockFloating(..)
        | D::DockFloatingTo(..)
        | D::TabMenuDismissed
        | D::TabMenuActionPicked(..)
        | D::TitleMenuRowPicked(..)
        // An extension's own message: it acts on no sheet.
        | D::Extension(..)
        | D::ScopedToWindow(..) => false,
        // The pointer over an extension panel's body: no sheet either.
        D::ExtensionPanelPointerEntered(..) | D::ExtensionPanelPointerLeft(..) => false,
    }
}

/// Whether the message a command resolved to edits the sheet an undocked
/// window shows. An explicit allow-list of variants (never a whole enum):
/// sheet edits, selection, tools, in-place text edits, Active Bar actions,
/// the view zoom and opening Find or Find Similar (the dialog then works on
/// that window's sheet).
fn command_edits_shown_sheet(message: &Message) -> bool {
    use crate::active_bar::ActiveBarMsg;
    use crate::app::selection_request::SelectionRequest as Sel;
    use crate::app::{EditMsg, InputMsg, OverlayMsg, TextEditMsg, ToolMessage};
    use crate::library::{LibraryMessage, PlacedPartMsg};
    use crate::menu_bar::MenuMessage;
    match message {
        Message::Edit(edit) => matches!(
            edit,
            EditMsg::DeleteSelected
                | EditMsg::RotateSelectedClockwise
                | EditMsg::RotateSelectedCounterclockwise
                | EditMsg::MirrorSelectedX
                | EditMsg::MirrorSelectedY
                | EditMsg::ActiveBarTurn(_)
                | EditMsg::FlipSelection
                | EditMsg::Copy
                | EditMsg::Cut
                | EditMsg::Paste
                | EditMsg::SmartPaste
                | EditMsg::Duplicate
                | EditMsg::RepeatLastItem
                | EditMsg::RubberStampCopy
                | EditMsg::PasteArrayRequested
                | EditMsg::ArrangeDrawings(_)
                | EditMsg::Extras(
                    crate::app::PlacementExtrasMsg::AutoplaceFieldsRequested
                        | crate::app::PlacementExtrasMsg::CopyAttributesRequested { .. }
                )
                | EditMsg::SheetSwap(_)
        ),
        Message::Selection(selection) => matches!(
            selection,
            Sel::SelectAll
                | Sel::ClearAll
                | Sel::StoreSlot { .. }
                | Sel::RecallSlot { .. }
                | Sel::SelectConnected { .. }
                | Sel::ConnectionItemAtCursorRequested
                | Sel::CycleMode
                | Sel::LassoCommit
                | Sel::FindSimilar(crate::find_similar::FindSimilarMsg::OpenRequested { .. })
        ),
        Message::Tool(tool) => matches!(
            tool,
            ToolMessage::SelectTool(_)
                | ToolMessage::PrePlacementTab
                | ToolMessage::ResumePlacement
                | ToolMessage::CycleDrawMode
                | ToolMessage::CornerFlipRequested
                | ToolMessage::DragWiringCycleRequested
                | ToolMessage::CancelDrawing
                | ToolMessage::RemoveLastVertex
                | ToolMessage::LastSegmentUndoRequested
        ),
        Message::ActiveBar(ActiveBarMsg::Action(_)) => true,
        // Placed-part actions act on the selected part of the shown sheet.
        Message::Library(LibraryMessage::PlacedPart(PlacedPartMsg::ActionRequested(_))) => true,
        // AutoFocus dims by the shown sheet's selection; Esc resets the tool;
        // Find opens bound to the window, so it searches the shown sheet.
        Message::Overlay(
            OverlayMsg::ToggleAutoFocus
            | OverlayMsg::OpenFind
            | OverlayMsg::OpenReplace
            | OverlayMsg::FindToggled,
        ) => true,
        Message::Input(InputMsg::EscapePressed { .. }) => true,
        Message::TextEdit(TextEditMsg::Requested(_)) => true,
        Message::Menu(menu) => matches!(menu, MenuMessage::ZoomIn | MenuMessage::ZoomOut),
        _ => false,
    }
}

/// Whether a command's message acts on the sheet or board an undocked
/// window shows, so it runs in the window's swap: it edits that sheet, reads
/// it, or edits that board. A canvas menu row picked in the window resolves
/// to one of these (#2267), as do the window's keys and menu bar. Everything
/// else (sheet stepping, project opens, net jumps, Find next / previous,
/// Annotate, ERC, sheet export, app-wide toggles, and any message added
/// later) runs on the main window, where it cannot load one sheet into
/// another's canvas.
fn command_runs_in_shown_document(message: &Message) -> bool {
    command_edits_shown_sheet(message)
        || command_reads_shown_sheet(message)
        || command_edits_shown_board(message)
        || command_steps_shown_grid(message)
        || command_outputs_shown_board(message)
}

/// The grid-step commands: on a board they edit that board's own grid. The
/// picker and Grid Properties bind to the footprint the window shows.
fn command_steps_shown_grid(message: &Message) -> bool {
    use crate::app::{GridPropertiesMsg, UiMsg};
    matches!(
        message,
        Message::Ui(
            UiMsg::GridCycle
                | UiMsg::GridCycleBackward
                | UiMsg::FastGridPicked(_)
                | UiMsg::FastGridCycled
                | UiMsg::GridPickerOpen
        ) | Message::GridProperties(GridPropertiesMsg::Open)
    )
}

/// The board outputs that start from the board in view: each dialog or
/// file request then carries that board's path.
fn command_outputs_shown_board(message: &Message) -> bool {
    use crate::app::{BoardOutputMsg as Output, PcbMsg};
    matches!(
        message,
        Message::Pcb(PcbMsg::Output(
            Output::ReportRequested(_)
                | Output::CsvExportRequested
                | Output::KindCsvExportRequested(_)
                | Output::PrintRequested
                | Output::AssemblyPrintRequested(_)
                | Output::SvgExportRequested
                | Output::StepExportRequested
        ))
    )
}

/// Commands that start from what the shown sheet holds: its net at the menu
/// point or the selection, the selection's cross probe, the selected sheet
/// symbol's child sheet and its entry sync, the sheet a new sheet symbol
/// lands on, the sheet's project for Number Sheets, and the selected part's
/// fit in the active variant (#3137; on the board a window shows, the parts
/// of its selected footprints, #3371).
fn command_reads_shown_sheet(message: &Message) -> bool {
    use crate::app::{
        ContextAction, ContextMenuMsg, CrossProbeMsg, EditMsg, NetNavMsg, ProjectMsg,
        SheetNumberingMsg, SheetSyncMsg, UiMsg,
    };
    match message {
        Message::Ui(UiMsg::NetNav(nav)) => matches!(
            nav,
            NetNavMsg::NetHighlightAtRequested { .. } | NetNavMsg::NetHighlightRequested
        ),
        Message::CrossProbe(CrossProbeMsg::ProbeRequested) => true,
        Message::ContextMenu(ContextMenuMsg::Action(action)) => matches!(
            action,
            ContextAction::OpenChildSheet
                | ContextAction::CreateChildSheet
                | ContextAction::SyncSheetPins
                | ContextAction::SelectedPartFit { .. }
                | ContextAction::ToggleSelectedPartsFit
        ),
        Message::Project(ProjectMsg::SheetNumbering(SheetNumberingMsg::Requested)) => true,
        Message::Edit(EditMsg::SheetSync(
            SheetSyncMsg::Requested | SheetSyncMsg::CreateSymbolRequested,
        )) => true,
        _ => false,
    }
}

/// The board menu's edits and net rows, on the board the window shows:
/// every Tools row, Repour and Tune included (#2629).
fn command_edits_shown_board(message: &Message) -> bool {
    use crate::app::{
        BoardNetMsg, BoardSketchMsg, BoardToolsMsg, FootprintSwapMsg, PartSwapMsg, PcbMsg,
        ReuseBlockMsg, TuneMsg,
    };
    let Message::Pcb(pcb) = message else {
        return false;
    };
    match pcb {
        PcbMsg::Tools(tool) => matches!(
            tool,
            BoardToolsMsg::StitchRequested
                | BoardToolsMsg::TeardropsAddRequested
                | BoardToolsMsg::TeardropsRemoveRequested
                | BoardToolsMsg::GlossRequested
                | BoardToolsMsg::BoardShapeRequested
                | BoardToolsMsg::KeepoutRequested
                | BoardToolsMsg::ArrangeRequested
                | BoardToolsMsg::PadShapesRemoveRequested
                | BoardToolsMsg::PadShapesRestoreRequested
        ),
        PcbMsg::Net(net) => matches!(
            net,
            BoardNetMsg::SelectRequested(_) | BoardNetMsg::HighlightRequested(_)
        ),
        PcbMsg::Tune(tune) => matches!(
            tune,
            TuneMsg::NetLengthRequested | TuneMsg::DiffPairRequested
        ),
        PcbMsg::PlaceToolPicked(_)
        | PcbMsg::LockRequested { .. }
        | PcbMsg::UnfillRequested
        | PcbMsg::RepourRequested { .. }
        | PcbMsg::FootprintSwap(FootprintSwapMsg::Requested)
        | PcbMsg::PartSwap(PartSwapMsg::Requested(_))
        | PcbMsg::ReuseBlock(ReuseBlockMsg::SaveRequested)
        | PcbMsg::Sketch(BoardSketchMsg::ModeToggled) => true,
        _ => false,
    }
}

/// Tag a pick from the Components row menu of the undocked `window` so it
/// acts on that window's sheet; anything else passes through.
pub(in crate::app) fn scope_row_menu_message(
    window: iced::window::Id,
    message: Message,
) -> Message {
    use crate::library::LibraryMessage;
    match message {
        Message::Library(inner @ LibraryMessage::ComponentsPanelRowMenuPicked(_)) => {
            Message::Dock(crate::dock::DockMessage::ScopedToWindow(
                window,
                Box::new(crate::dock::DockMessage::Library(inner)),
            ))
        }
        other => other,
    }
}

impl Signex {
    /// The one guard for everything that changes which sheet is shown (a tab
    /// switch, a sheet open, a document read). Inside an undocked window's
    /// swap the window's canvas is in the main slot, so a switch would load
    /// another sheet into it while the window keeps its own path. Such a call
    /// is refused with a Messages line; a descent through a sheet symbol is
    /// queued to the main window instead (`ProjectMsg::DescendRequested`).
    pub(crate) fn sheet_switch_refused_in_window(&self, switch: DocumentSwitch) -> bool {
        sheet_switch_refused_in_window(self, switch)
    }

    /// Whether `window` is an undocked tab window with a canvas of its own,
    /// so an action from it can run against the document it shows.
    pub(crate) fn is_document_window(&self, window: iced::window::Id) -> bool {
        is_document_window(self, window)
    }

    /// `message` as the dock of `window` sends it: wrapped when it runs in
    /// the document that undocked window shows, unchanged otherwise (and for
    /// the main window).
    pub fn scope_dock_message(&self, window: iced::window::Id, message: Message) -> Message {
        scope_dock_message(self, window, message)
    }

    /// Run a dock message against the sheet `window` shows. A window that has
    /// closed since the click drops the action rather than let it fall
    /// through to the main window. A detached panel window runs it against
    /// the document its panel follows (#3693).
    pub(crate) fn handle_dock_message_in_window(
        &mut self,
        window: iced::window::Id,
        message: crate::dock::DockMessage,
    ) -> Task<Message> {
        handle_dock_message_in_window(self, window, message)
    }

    /// Run the message a command resolved to against the sheet `window`
    /// shows when it edits that sheet; anything else runs on the main window.
    pub(crate) fn run_command_in_window(
        &mut self,
        window: iced::window::Id,
        message: Message,
    ) -> Task<Message> {
        run_command_in_window(self, window, message)
    }
}

fn sheet_switch_refused_in_window(app: &Signex, switch: DocumentSwitch) -> bool {
    let in_undocked_window = app.interaction_state.acting_window.is_some();
    let Err(why) = may_switch_document(switch, in_undocked_window) else {
        return false;
    };
    crate::diagnostics::log_warning(why.to_string());
    true
}

fn is_document_window(app: &Signex, window: iced::window::Id) -> bool {
    app.ui_state.main_window_id != Some(window)
        && matches!(
            app.ui_state.windows.get(&window),
            Some(WindowKind::UndockedTab { .. })
        )
        && app.interaction_state.canvases.contains_key(&window)
}

fn scope_dock_message(app: &Signex, window: iced::window::Id, message: Message) -> Message {
    match message {
        Message::Dock(dock)
            if app.is_document_window(window) && dock_message_runs_in_window(&dock) =>
        {
            Message::Dock(crate::dock::DockMessage::ScopedToWindow(
                window,
                Box::new(dock),
            ))
        }
        other => other,
    }
}

fn handle_dock_message_in_window(
    app: &mut Signex,
    window: iced::window::Id,
    message: crate::dock::DockMessage,
) -> Task<Message> {
    if let Some(WindowKind::DetachedPanel(kind)) = app.ui_state.windows.get(&window) {
        let kind = *kind;
        return app.handle_dock_message_in_detached_panel(window, kind, message);
    }
    if !app.is_document_window(window) {
        crate::diagnostics::log_warning(
            "A panel action for a window that has closed was dropped; repeat it in the window that shows the sheet.",
        );
        return Task::none();
    }
    use crate::dock::DockMessage;
    use crate::library::LibraryMessage;
    let presses_row = matches!(
        message,
        DockMessage::Library(LibraryMessage::ComponentsPanelRowPressed(_))
    );
    let opens_row_menu = matches!(
        message,
        DockMessage::Library(LibraryMessage::ComponentsPanelRowRightClicked(_))
    );
    let opens_dock_menu = matches!(
        message,
        DockMessage::TabContextMenuRequested(..) | DockMessage::TitleMenuRequested(_)
    );
    // Opening the window's ⋯ menu closes every other menu, the main
    // window's part menu too: during the swap that one is out of reach.
    if let DockMessage::Panel(crate::panels::PanelMsg::Part(
        crate::panels::PartPanelMsg::MenuToggled(part),
    )) = &message
        && app.panel_ctx_for(window).part_panel.menu_for != Some(*part)
    {
        app.close_all_context_menus();
    }
    let task = app.run_in_window_document(window, |app| app.handle_dock_message(message));
    // The row's drag and menu are owned by the window they started in
    // (#1910's `overlay_owner`), recorded only once the action ran.
    let owner = app.overlay_owner(window);
    if presses_row && let Some(drag) = app.library.components_panel.drag.as_mut() {
        drag.window = owner;
    }
    if opens_row_menu && let Some(menu) = app.library.components_panel.row_menu.as_mut() {
        menu.window = owner;
    }
    if opens_dock_menu && let Some(menu) = app.document_view.dock.tab_menu.as_mut() {
        menu.window = owner;
    }
    task
}

fn run_command_in_window(
    app: &mut Signex,
    window: iced::window::Id,
    message: Message,
) -> Task<Message> {
    // The palette is opened for this window: its rows and the command
    // picked follow the window's sheet (#2037).
    if matches!(
        message,
        Message::CommandPalette(crate::app::CommandPaletteMsg::Open)
    ) {
        return app.dispatch_update(Message::CommandPalette(
            crate::app::CommandPaletteMsg::OpenInWindow(window),
        ));
    }
    if matches!(
        message,
        Message::FindReplaceMsg(
            crate::find_replace::FindReplaceMsg::NextRequested
                | crate::find_replace::FindReplaceMsg::PreviousRequested
        )
    ) {
        return app.step_find_in_window(window, message);
    }
    if !command_runs_in_shown_document(&message) {
        return app.dispatch_update(message);
    }
    app.run_in_window_document(window, |app| app.dispatch_update(message))
}

#[cfg(test)]
#[path = "window_action_tests/mod.rs"]
mod tests;
