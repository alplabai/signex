//! Esc resolution: which OS window the key was typed in, and what Esc
//! means there.
//!
//! Split out of the `Message::EscapePressed` arm in `dispatch/mod.rs`
//! (#554), which had grown into ~110 inline lines that read the MAIN
//! window's state no matter where the key came from.
//!
//! # Windows are not interchangeable
//!
//! [`InputTarget`] is derived from `WindowKind` by an exhaustive match,
//! so a new window kind is a compile error here rather than silently
//! inheriting the main window's Esc — which is how #547 and this issue
//! both happened.
//!
//! The four kinds split by **what they paint**, not by what they are:
//!
//! * an undocked tab renders a full duplicate of the main view, overlay
//!   stack included (`view/mod.rs` maps `UndockedTab { .. } =>
//!   view_main_for(window_id)`, and `view_main_for` pushes
//!   `collect_overlays()` unconditionally), so the Esc ladder is
//!   *correct* there — a modal it dismisses really is on screen in that
//!   window;
//! * a detached modal paints one modal and no stack (#547);
//! * a detached panel and a component-editor window paint neither, so
//!   the ladder must not run for them at all.

use super::input::InputTarget;
use super::*;
use crate::app::state::SheetPlacementPause;

impl Signex {
    /// Resolve one Esc against the window it was typed in.
    pub(crate) fn handle_escape_pressed(
        &mut self,
        window: Option<iced::window::Id>,
    ) -> Task<Message> {
        handle_escape_pressed(self, window)
    }

    /// Esc closes a menu open in a panel the user can see, and nothing behind
    /// it. Below the modal ladder: a dialog paints over the panels.
    fn panel_menu_escape(&self) -> Option<Message> {
        panel_menu_escape(self)
    }

    /// Stop a floating-panel drag in flight, leaving the panel floating.
    /// `true` when there was one.
    fn cancel_floating_drag(&mut self) -> bool {
        cancel_floating_drag(self)
    }

    /// Esc closes the Components panel table's open popover (Columns,
    /// Filter, a header menu, "+ Group") while the panel is shown: in
    /// front in the dock, or the detached window the key was typed in
    /// (#3236). Not from a detached modal or a component editor window, and
    /// not while a dialog in the window's overlay stack would take the Esc.
    fn components_popover_escape(&self, window: Option<iced::window::Id>) -> Option<Message> {
        components_popover_escape(self, window)
    }

    /// Esc closes an open Components panel row menu.
    pub(super) fn components_row_menu_escape(&self) -> Option<Message> {
        components_row_menu_escape(self)
    }

    /// Esc closes an open board layer tab menu (#2379) or layer set menu
    /// (#2394).
    fn layer_tab_menu_escape(&self) -> Option<Message> {
        layer_tab_menu_escape(self)
    }

    /// Esc closes an open Active Bar flyout, schematic or board, and nothing
    /// behind it (#2377): an armed tool stays armed.
    fn active_bar_menu_escape(&self) -> Option<Message> {
        active_bar_menu_escape(self)
    }

    /// Esc closes an open dock tab right-click menu.
    fn dock_tab_menu_escape(&self) -> Option<Message> {
        dock_tab_menu_escape(self)
    }

    /// The close of a dialog, card or menu the primitive editor in front
    /// paints, outside the overlay ladder: the footprint's Import DXF card,
    /// Align… and its other popups (`FootprintEditorState::has_open_popup`),
    /// the same on a board in sketch mode, the symbol's Move Selection By
    /// and right-click menu. `None` while none is open.
    fn editor_popup_escape(&self) -> Option<Message> {
        editor_popup_escape(self)
    }

    /// v0.15 — the main window's post-ladder Esc once no editor popup is
    /// open ([`Self::editor_popup_escape`]): if its active tab is a
    /// primitive editor, leave that editor's tool; otherwise fall back to
    /// the schematic tool reset.
    fn escape_editor_or_tool_reset(&mut self, window: Option<iced::window::Id>) -> Task<Message> {
        escape_editor_or_tool_reset(self, window)
    }

    /// Cancel the placement session and drop back to `Tool::Select`.
    ///
    /// There is exactly ONE placement session app-wide —
    /// `InteractionState::current_tool` and every placement buffer are
    /// single fields, and a tool picked from an undocked window's toolbar
    /// sets those same globals — so this is the same operation whichever
    /// window the Esc came from. Only the *visuals* are per-window, and
    /// `clear_transient_schematic_tool_state` sweeps all of them.
    fn escape_tool_reset(&mut self, window: Option<iced::window::Id>) -> Task<Message> {
        escape_tool_reset(self, window)
    }

    /// Tab pausing the footprint editor at `path`: keep the pad values it
    /// paused with. Tab while paused resumes with the edits, so nothing is kept.
    pub(super) fn note_footprint_pause(&mut self, path: &std::path::Path) {
        note_footprint_pause(self, path)
    }

    /// Esc while placement is paused: go on placing with the values the
    /// pause began with. The panel edits made while paused are dropped, the
    /// tool stays armed (#2529).
    pub(in crate::app) fn resume_placement_without_edits(&mut self) -> Task<Message> {
        resume_placement_without_edits(self)
    }

    /// Put back what the paused form's edits mirrored onto the ghosts and
    /// the part on the cursor: each field edited since `at_pause` is set
    /// again to its value at the pause, through the form's own handler.
    fn undo_pause_mirrors(
        &mut self,
        at_pause: Option<&crate::panels::PrePlacementData>,
    ) -> Task<Message> {
        undo_pause_mirrors(self, at_pause)
    }
}

fn handle_escape_pressed(app: &mut Signex, window: Option<iced::window::Id>) -> Task<Message> {
    // #1378 - Esc abandons a pending chord, a waiting `T A` included.
    app.cancel_pending_chord();
    // Esc ends the dim of a notebook cross-probe and goes on (#3092).
    app.end_notebook_probe_dim();
    if app.close_unit_menu_in(window) {
        return Task::none();
    }
    if app.close_measurement_menu_in(window) {
        return Task::none();
    }
    // These edits live in the main window's panels. Only the main and
    // undocked-tab windows paint them; an Esc typed in a detached modal
    // belongs to that modal (#547) and must keep the typed text.
    let in_workspace = matches!(
        app.input_target(window),
        InputTarget::Main | InputTarget::UndockedTab
    );
    // Under a full-window surface a docked panel's box takes no Esc (#4039).
    use crate::panels::PanelKind;
    // Esc in a drawing's number box puts the old value back (#2768).
    if in_workspace
        && panel_box_takes_escape(app, window, PanelKind::Properties)
        && app.restore_drawing_field()
    {
        return app.finish_update();
    }
    // Esc in an Object List cell puts its text back (#2953).
    if in_workspace
        && panel_box_takes_escape(app, window, PanelKind::ObjectList)
        && app.cancel_object_list_cell_edit()
    {
        return app.finish_update();
    }
    // Esc in an edited To-Do task puts its text back (#3505).
    if panel_box_takes_escape(app, window, PanelKind::Todo) && app.cancel_todo_edit() {
        return app.finish_update();
    }
    // Esc in the status bar's angle field closes it and goes no further
    // (#2316): the board's tool and selection stay.
    if app.close_view_angle_entry_in(window) {
        return Task::none();
    }
    // Esc mid-drag drops the panel where it floats and clears the preview.
    if in_workspace && app.cancel_floating_drag() {
        return Task::none();
    }
    // An open Components panel table popover takes Esc before anything
    // else Esc does in the panel (Caner, delegated 2026-11-27).
    if let Some(dismiss) = app.components_popover_escape(window) {
        return app.update(dismiss);
    }
    // Esc mid-drag of a Components panel row drops nothing.
    if let Some(drag) = app.library.components_panel.drag.take() {
        if drag.armed {
            app.cancel_placement_session();
        }
        return Task::none();
    }
    // Esc mid-drag of a Snippets card drops nothing (#3141).
    if app.cancel_snippet_drag() {
        return Task::none();
    }
    match app.input_target(window) {
        // #547 — an Esc inside a detached modal's own window
        // addresses THAT modal and nothing else. The ladder is not
        // walked: it ranks overlays by where they paint in the main
        // window, and none of that stack covers a separate OS window,
        // so walking it would let a dialog elsewhere outrank the one
        // the user is typing into.
        //
        // `None` means the modal has no Esc at all (the
        // `every_modal_claims_escape` gap — Move Selection, the
        // net-colour palette). Its in-window
        // card ignores Esc too, so swallowing the key keeps the two
        // spellings of one gesture agreeing.
        InputTarget::DetachedModal(modal) => {
            // The per-browser library dialogs answer for the browser that
            // opened the window, not for the first one with a dialog open.
            let bound = window
                .filter(|id| app.ui_state.library_modal_owners.contains_key(id))
                .and_then(|id| app.window_close_message(id, modal));
            match bound.or_else(|| app.detached_modal_escape_message(modal)) {
                Some(msg) => app.update(msg),
                None => Task::none(),
            }
        }

        // #554 — neither of these paints an overlay stack
        // (`view/mod.rs` renders a panel body / an editor surface and
        // nothing else), and neither owns a canvas or a tool. Running
        // the ladder here would dismiss a card the user cannot see
        // from this window, and the tool reset would cancel a
        // placement session in a window they are not typing into.
        //
        // Deliberately NOT "Esc closes the window": closing a
        // detached panel re-docks it
        // (`WindowMsg::SecondaryWindowClosed`), so a reflexive Esc
        // would destroy a layout the user arranged on purpose; and
        // the inline Component Preview tab has no Esc, so giving only
        // the detached form a dismissal is the asymmetry
        // `detached_modal_escape_message` argues against.
        // The one exception: a menu the detached panel's window paints
        // is that window's to close (#3251, #3693).
        // Then the extension panel that is this window's own (#4039).
        InputTarget::DetachedPanel => match app
            .detached_panel_menu_escape(window)
            .or_else(|| app.extension_detached_panel_escape(window))
        {
            Some(dismiss) => app.update(dismiss),
            None => Task::none(),
        },
        InputTarget::ComponentEditor => Task::none(),

        // An undocked tab paints the same overlay stack as the main
        // window, so the ladder is right — but the editor branch
        // behind it is not. `view_center` gates the footprint /
        // symbol / component-editor surfaces on `is_main`, so an
        // undocked window only ever hosts a schematic (or PCB)
        // canvas; consulting the MAIN window's active tab from here
        // could only ever fire `FootprintToolEscape` at an editor
        // living in another window.
        InputTarget::UndockedTab => {
            // First the layout row menu this window paints (#3705).
            if let Some(dismiss) = app
                .layout_row_menu_escape_in(window)
                .or_else(|| app.dock_tab_menu_escape())
                .or_else(|| app.components_row_menu_escape())
                .or_else(|| app.layer_tab_menu_escape())
                .or_else(|| app.active_bar_menu_escape())
            {
                return app.update(dismiss);
            }
            // An undocked footprint's Import DXF card is this window's to
            // close, whatever the main window shows (mockup row 219). It
            // goes before the overlay ladder, which reads the main
            // window's overlays (a board sketch's own card among them).
            if let Some(footprint) = window.and_then(|id| app.footprint_dxf_in_window(id)) {
                let target = crate::app::state::DxfSketchTarget::Footprint(footprint);
                return app.update(crate::app::handlers::pcb_dxf_sketch::dialog_cancelled(
                    target,
                ));
            }
            if let Some(overlay_msg) = app.undocked_tab_escape_overlay_message(window) {
                return app.update(overlay_msg);
            }
            // A board window clears its own selection, drag and Move,
            // never the board the main window shows (#2240).
            if let Some(id) =
                window.filter(|id| app.interaction_state.pcb_canvases.contains_key(id))
            {
                let cleared = app.run_in_window(id, false, |app| {
                    app.clear_pcb_selection();
                    Task::none()
                });
                if app.is_pause_of_another(window) {
                    return cleared;
                }
                let reset = app.reset_tool_of_window(window, select_tool);
                return Task::batch([cleared, reset]);
            }
            app.escape_tool_reset(window)
        }

        InputTarget::Main => {
            // An open dock-tab menu takes the Esc before anything else.
            if let Some(dismiss) = app.dock_tab_menu_escape() {
                return app.update(dismiss);
            }
            if let Some(dismiss) = app
                .components_row_menu_escape()
                .or_else(|| app.layer_tab_menu_escape())
                .or_else(|| app.active_bar_menu_escape())
                .or_else(|| app.board_3d_popover_escape())
                .or_else(|| app.layout_row_menu_escape())
            {
                return app.update(dismiss);
            }
            if app.interaction_state.start_row_menu.is_some() && app.start_screen_shown() {
                return app.update(crate::start_screen::message(
                    crate::start_screen::StartScreenMsg::RowMenuDismissed,
                ));
            }
            // The modal Esc ladder resolves FIRST, and here rather
            // than in the keyboard subscription (#535). Two things
            // follow from resolving it against live state:
            //
            // - a rung can carry owned data, which is what finally
            //   gives the per-browser delete-confirm modal a rung at
            //   all (its Cancel is addressed to one library path);
            // - there is no one-update staleness. The subscription
            //   snapshot was rebuilt only after `update` returned, so
            //   an Esc arriving in the same frame as a click-Close was
            //   resolved against the pre-click world.
            //
            // A behaviour change falls out of the second point, and it
            // is deliberate: when a click closes the LAST open modal
            // and an Esc is queued behind it, that Esc now falls
            // through to the tool reset below instead of being
            // swallowed as a Cancel for an already-closed modal. No
            // modal is open at that point, so the reset is what the
            // user is looking at.
            if let Some(overlay_msg) = app.escape_overlay_message() {
                return app.update(overlay_msg);
            }
            // A full-window extension surface hides the panels and the
            // documents, so Esc leaves it before reaching them (#3070),
            // unless the surface takes the Esc itself (#4039).
            if app.ui_state.full_window.is_some() {
                let leave = crate::extension::points::FullWindowSurfaceKind::leave_message;
                let answer = app.full_window_escape().unwrap_or_else(leave);
                return app.update(answer);
            }
            // The host's panel menus, then the editor's own dialog, card
            // or menu, before any extension panel is asked.
            if let Some(dismiss) = app
                .panel_menu_escape()
                .or_else(|| app.editor_popup_escape())
            {
                return app.update(dismiss);
            }
            // A shown extension panel's own menu closes before the tool
            // reset (#4039).
            if let Some(answer) = app.extension_panel_escape() {
                return app.update(answer);
            }
            app.escape_editor_or_tool_reset(window)
        }
    }
}

/// Whether an edit box in the `kind` panel may take an Esc typed in
/// `window`: not while a full-window surface covers the main window and the
/// panel is docked under it (#4039). Entering the surface settled the box,
/// so the first Esc leaves the surface instead of dropping hidden typing.
fn panel_box_takes_escape(
    app: &Signex,
    window: Option<iced::window::Id>,
    kind: crate::panels::PanelKind,
) -> bool {
    app.full_window_surface().is_none()
        || app.input_target(window) != InputTarget::Main
        || app.is_panel_on_screen(kind)
}

fn panel_menu_escape(app: &Signex) -> Option<Message> {
    use crate::panels::history::{HistoryCommitMsg, HistoryPanelMsg, HistorySwitcherMsg};
    use crate::panels::{LayersPanelMsg, PanelKind, PanelMsg};
    let docs = &app.document_view;
    let history = docs
        .dock
        .is_frontmost(PanelKind::History)
        .then_some(&docs.history.ui)
        .and_then(|ui| {
            if ui.switcher_open {
                Some(HistoryPanelMsg::Switcher(HistorySwitcherMsg::Dismissed))
            } else if ui.more_open {
                Some(HistoryPanelMsg::Commit(HistoryCommitMsg::MoreToggled))
            } else {
                None
            }
        })
        .map(PanelMsg::History);
    let layers = (docs.panel_ctx.pcb_layers_ui.more_menu_open
        && app.has_active_pcb()
        && docs.dock.is_frontmost(PanelKind::Layers))
    .then_some(PanelMsg::LayersPanel(LayersPanelMsg::MoreMenuDismissed));
    history
        .or(layers)
        .map(|msg| Message::Dock(crate::dock::DockMessage::Panel(msg)))
        .or_else(|| app.naming_menu_escape())
        .or_else(|| app.part_menu_escape())
        .or_else(|| app.timing_template_escape())
        .or_else(|| app.page_template_escape())
}

fn cancel_floating_drag(app: &mut Signex) -> bool {
    let dock = &mut app.document_view.dock;
    let dragging = dock.floating.iter().any(|fp| fp.dragging);
    for fp in &mut dock.floating {
        fp.dragging = false;
    }
    let had_preview = dock.drop_preview.take().is_some();
    dragging || had_preview
}

fn components_popover_escape(app: &Signex, window: Option<iced::window::Id>) -> Option<Message> {
    use crate::app::state::WindowKind;
    use crate::panels::PanelKind;
    app.library.components_panel.table.popover.as_ref()?;
    match app.input_target(window) {
        InputTarget::DetachedModal(_) | InputTarget::ComponentEditor => return None,
        InputTarget::DetachedPanel => {
            let kind = window.and_then(|id| app.ui_state.windows.get(&id));
            if !matches!(kind, Some(WindowKind::DetachedPanel(PanelKind::Components))) {
                return None;
            }
        }
        InputTarget::Main | InputTarget::UndockedTab => {
            if app.escape_overlay_message().is_some()
                || !app.document_view.dock.is_frontmost(PanelKind::Components)
            {
                return None;
            }
        }
    }
    // A bound's prefix menu closes before the popover holding it.
    use crate::library::messages::{ComponentsTableMsg, RangeFilterMsg};
    let table = &app.library.components_panel.table;
    let dismiss = if table
        .filters()
        .is_some_and(|f| f.range.has_open_prefix_menu())
    {
        ComponentsTableMsg::RangeFilter(RangeFilterMsg::PrefixMenuDismissed)
    } else {
        ComponentsTableMsg::PopoverDismissed
    };
    Some(Message::Library(
        crate::library::LibraryMessage::ComponentsTable(dismiss),
    ))
}

fn components_row_menu_escape(app: &Signex) -> Option<Message> {
    app.library
        .components_panel
        .row_menu
        .is_some()
        .then_some(Message::Library(
            crate::library::LibraryMessage::ComponentsPanelRowMenuDismissed,
        ))
}

fn layer_tab_menu_escape(app: &Signex) -> Option<Message> {
    let interaction = &app.interaction_state;
    if interaction.pcb_layer_set_menu.is_some() {
        return Some(Message::Pcb(PcbMsg::LayerSetMenu(
            crate::app::LayerSetMenuMsg::Dismissed,
        )));
    }
    interaction
        .pcb_layer_tab_menu
        .is_some()
        .then_some(Message::Pcb(PcbMsg::LayerTabMenu(
            LayerTabMenuMsg::Dismissed,
        )))
}

fn active_bar_menu_escape(app: &Signex) -> Option<Message> {
    let interaction = &app.interaction_state;
    if interaction.active_bar_menu.is_some() {
        return Some(Message::ActiveBar(
            crate::active_bar::ActiveBarMsg::CloseMenus,
        ));
    }
    interaction
        .pcb_bar_menu
        .is_some()
        .then_some(Message::Pcb(PcbMsg::Bar(
            crate::app::PcbBarMsg::MenuDismissed,
        )))
}

fn dock_tab_menu_escape(app: &Signex) -> Option<Message> {
    app.document_view
        .dock
        .tab_menu
        .is_some()
        .then_some(Message::Dock(crate::dock::DockMessage::TabMenuDismissed))
}

fn escape_editor_or_tool_reset(
    app: &mut Signex,
    window: Option<iced::window::Id>,
) -> Task<Message> {
    // A board in sketch mode: cancel the sketch tool, then leave (#2234).
    if let Some(msg) = app.board_sketch_escape() {
        return app.update(msg);
    }
    let footprint_path = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .and_then(|t| t.kind.as_footprint_editor())
        .cloned();
    if let Some(path) = footprint_path {
        // Relies on `editor_popup_escape` running first: it closed Align…
        // and the right-click menu, so the old `context_menu.is_none()`
        // guard is gone. A paused placement goes back to placing (#2529);
        // any other footprint Esc goes to `ToolEscape`.
        let editor = app.document_state.footprint_editors.get(&path);
        if editor.is_some_and(|ed| ed.gui.state.placement_paused) {
            return app.resume_placement_without_edits();
        }
        return app.update(footprint_event(
            path,
            crate::library::messages::FootprintEditorMsg::ToolEscape,
        ));
    }

    let symbol_path = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .and_then(|t| t.kind.as_symbol_editor())
        .cloned();
    if let Some(path) = symbol_path {
        // Symbol editor tab: its dialog and right-click menu closed first
        // (`editor_popup_escape`); Esc leaves the active placement tool (an
        // in-flight gesture was already cancelled by the canvas, which only
        // claims the key while one exists).
        let Some(editor) = app.document_state.symbol_editors.get(&path) else {
            return Task::none();
        };
        if editor.gui.tool == crate::library::editor::symbol::canvas::SymbolTool::Select {
            return Task::none();
        }
        let select = crate::library::messages::SymbolEditorMsg::SetTool(
            crate::library::messages::SymbolToolMsg::Select,
        );
        return app.update(symbol_event(path, select));
    }

    app.escape_tool_reset(window)
}

fn footprint_event(
    path: std::path::PathBuf,
    msg: crate::library::messages::FootprintEditorMsg,
) -> Message {
    Message::Library(
        crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
            path,
            msg: crate::library::messages::PrimitiveEdit::Footprint(msg),
        },
    )
}

fn symbol_event(
    path: std::path::PathBuf,
    msg: crate::library::messages::SymbolEditorMsg,
) -> Message {
    Message::Library(
        crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
            path,
            msg: crate::library::messages::PrimitiveEdit::Symbol(msg),
        },
    )
}

/// The editor popups `escape_editor_or_tool_reset` closed first, in its
/// order. A board in sketch mode answers before any editor tab, as there.
fn editor_popup_escape(app: &Signex) -> Option<Message> {
    use crate::library::messages::{FootprintEditorMsg, SymbolEditorMsg};
    if app.board_sketch_in_view().is_some() {
        return app.board_sketch_popup_escape();
    }
    // A footprint's Import DXF card answers Esc first (mockup row 219).
    if let Some(footprint) = app.footprint_dxf_in_view() {
        let target = crate::app::state::DxfSketchTarget::Footprint(footprint);
        return Some(crate::app::handlers::pcb_dxf_sketch::dialog_cancelled(
            target,
        ));
    }
    let tab = app.document_state.tabs.get(app.document_state.active_tab)?;
    if let Some(path) = tab.kind.as_footprint_editor() {
        // #370 — the "Align…" dialog closes and the selection stays; the
        // editor's other popups close through `ToolEscape`, which closes
        // them before it touches the tool (the Active Bar dropdown also
        // leaves the tool in the same press, as before). A paused placement with no
        // right-click menu resumes in the tool step, as it always did.
        let state = &app.document_state.footprint_editors.get(path)?.gui.state;
        let paused = state.placement_paused && state.context_menu.is_none();
        let msg = if state.align_modal.is_some() {
            FootprintEditorMsg::AlignCancel
        } else if !paused && state.has_open_popup() {
            FootprintEditorMsg::ToolEscape
        } else {
            return None;
        };
        return Some(footprint_event(path.clone(), msg));
    }
    let path = tab.kind.as_symbol_editor()?;
    let gui = &app.document_state.symbol_editors.get(path)?.gui;
    // The Move Selection By dialog closes first (#2602).
    let msg = if gui.move_by.is_some() {
        SymbolEditorMsg::MoveBy(crate::library::editor::move_by::MoveByEvent::Cancelled)
    } else if gui.context_menu.is_some() {
        SymbolEditorMsg::CloseContextMenu
    } else {
        return None;
    };
    Some(symbol_event(path.clone(), msg))
}

fn escape_tool_reset(app: &mut Signex, window: Option<iced::window::Id>) -> Task<Message> {
    // A paused sheet tool, whatever the tool, answers only its own
    // window's Esc, which resumes it there (#2842).
    if let Some(answered) = app.escape_sheet_pause(window) {
        return answered;
    }
    // The first Esc of a paused board tool resumes it; the next one
    // leaves the tool (#2529).
    if app.interaction_state.active_canvas().placement_paused {
        return app.resume_placement_without_edits();
    }
    // A shown keepout pick is dropped alone, before the tool reset (#4142).
    if app.escape_keepout_pick() {
        return Task::none();
    }
    if app.has_active_pcb() {
        app.clear_pcb_selection();
    }
    app.reset_tool_of_window(window, select_tool)
}

fn select_tool(app: &mut Signex) -> Task<Message> {
    app.update(Message::Tool(crate::app::ToolMessage::SelectTool(
        crate::app::Tool::Select,
    )))
}

fn note_footprint_pause(app: &mut Signex, path: &std::path::Path) {
    let Some(editor) = app.document_state.footprint_editors.get(path) else {
        return;
    };
    app.interaction_state.placement_pause =
        (!editor.gui.state.placement_paused).then(|| SheetPlacementPause::Footprint {
            path: path.to_path_buf(),
            pad_defaults: Box::new(editor.gui.state.next_pad_defaults.clone()),
        });
}

fn resume_placement_without_edits(app: &mut Signex) -> Task<Message> {
    let undone = match app.interaction_state.placement_pause.take() {
        Some(SheetPlacementPause::Sheet {
            before,
            at_pause,
            reference_override,
            ..
        }) => {
            let undone = app.undo_pause_mirrors(at_pause.as_deref());
            if let Some(session) = app.interaction_state.placement.as_mut() {
                session.reference_override = reference_override;
            }
            app.refresh_placement_reference();
            app.document_view.panel_ctx.pre_placement = before.map(|form| *form);
            app.restore_dimension_tool_pause();
            undone
        }
        Some(SheetPlacementPause::Footprint { path, pad_defaults }) => {
            if let Some(editor) = app.document_state.footprint_editors.get_mut(&path) {
                editor.gui.state.next_pad_defaults = *pad_defaults;
            }
            Task::none()
        }
        None => Task::none(),
    };
    let resumed = app.update(Message::Tool(crate::app::ToolMessage::ResumePlacement));
    Task::batch([undone, resumed])
}

fn undo_pause_mirrors(
    app: &mut Signex,
    at_pause: Option<&crate::panels::PrePlacementData>,
) -> Task<Message> {
    use crate::panels::PanelMsg;
    let (Some(base), Some(now)) = (at_pause, &app.document_view.panel_ctx.pre_placement) else {
        return Task::none();
    };
    let mut edits = Vec::new();
    if now.label_text != base.label_text {
        edits.push(PanelMsg::SetPrePlacementText(base.label_text.clone()));
    }
    if now.rotation != base.rotation {
        edits.push(PanelMsg::SetPrePlacementRotation(base.rotation));
    }
    if now.font_size_pt != base.font_size_pt {
        edits.push(PanelMsg::SetPrePlacementFontSize(base.font_size_pt));
    }
    // The justification grid's pick moves the ghost's anchor back too.
    if now.justify_h != base.justify_h || now.justify_v != base.justify_v {
        edits.push(PanelMsg::PrePlacementPosition(
            crate::panels::PrePlacementPositionMsg::AnchorPicked(base.justify_h, base.justify_v),
        ));
    }
    let tasks: Vec<Task<Message>> = edits
        .into_iter()
        .map(|edit| app.update(Message::Dock(crate::dock::DockMessage::Panel(edit))))
        .collect();
    Task::batch(tasks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Tool;
    use crate::app::state::{ModalId, WindowKind};

    /// A freshly built app with nothing claiming Esc.
    ///
    /// `Signex::new()` opens the first-run tour, which is a legitimate
    /// rung and would answer every Esc these tests send. Closing it is
    /// the whole fixture; the assertion keeps that honest if another
    /// overlay ever starts life open.
    fn quiet_app() -> Signex {
        let (mut app, _boot) = Signex::new();
        app.ui_state.first_run_tour_open = false;
        assert!(
            app.escape_overlay_message().is_none(),
            "fixture is not quiet — something else opens on construction and \
             would claim these Escs"
        );
        app
    }

    /// Give `kind` its own OS window and hand back that window's id.
    fn open_window(app: &mut Signex, kind: WindowKind) -> iced::window::Id {
        let id = iced::window::Id::unique();
        app.ui_state.windows.insert(id, kind);
        id
    }

    fn detach(app: &mut Signex, modal: ModalId) -> iced::window::Id {
        open_window(app, WindowKind::DetachedModal(modal))
    }

    /// The History panel in front, with the tool armed that a fall-through
    /// Esc would reset.
    fn history_in_front() -> Signex {
        use crate::panels::PanelKind;
        let mut app = quiet_app();
        app.document_view.dock.show_panel(PanelKind::History);
        app.interaction_state.current_tool = Tool::Wire;
        app
    }

    /// Esc closes the Components table's popover first: the row menu that
    /// is also open and the armed tool stay; the next Esc reaches them.
    #[test]
    fn esc_closes_the_components_popover_before_anything_else() {
        let mut app = quiet_app();
        app.document_view
            .dock
            .show_panel(crate::panels::PanelKind::Components);
        app.interaction_state.current_tool = Tool::Wire;
        app.library.components_panel.table.popover =
            Some(crate::panels::components_panel::table::TablePopover::Filter);
        app.library.components_panel.row_menu = Some(crate::library::state::ComponentsRowMenu {
            key: crate::library::state::ComponentsPanelRowKey {
                library_path: "lib.snxlib".into(),
                table: "t".into(),
                row_id: signex_library::RowId(uuid::Uuid::from_u128(1)),
            },
            x: 0.0,
            y: 0.0,
            window: None,
        });
        let _ = app.handle_escape_pressed(None);
        assert_eq!(app.library.components_panel.table.popover, None);
        assert!(app.library.components_panel.row_menu.is_some());
        assert_eq!(app.interaction_state.current_tool, Tool::Wire);
        let _ = app.handle_escape_pressed(None);
        assert!(app.library.components_panel.row_menu.is_none());
    }

    /// #3236: a popover left open in a Components panel behind another tab
    /// is not on screen; Esc goes on to the tool and the popover stays.
    #[test]
    fn esc_leaves_the_popover_of_a_hidden_components_panel_alone() {
        use crate::panels::PanelKind;
        let mut app = quiet_app();
        app.document_view.dock.show_panel(PanelKind::Components);
        app.interaction_state.current_tool = Tool::Wire;
        app.library.components_panel.table.popover =
            Some(crate::panels::components_panel::table::TablePopover::Columns);
        let _ = app.document_view.dock.close_panel(PanelKind::Components);
        assert!(!app.document_view.dock.is_frontmost(PanelKind::Components));
        let _ = app.handle_escape_pressed(None);
        assert!(app.library.components_panel.table.popover.is_some());
        assert_eq!(app.interaction_state.current_tool, Tool::Select);

        // In its own detached window the panel is shown, and Esc there
        // closes the popover.
        let id = open_window(&mut app, WindowKind::DetachedPanel(PanelKind::Components));
        let _ = app.handle_escape_pressed(Some(id));
        assert_eq!(app.library.components_panel.table.popover, None);
    }

    /// An Esc typed into a detached modal's window is that modal's, even
    /// with a table popover open.
    #[test]
    fn esc_in_a_detached_modal_leaves_the_components_popover_open() {
        let mut app = quiet_app();
        app.library.components_panel.table.popover =
            Some(crate::panels::components_panel::table::TablePopover::Columns);
        let id = detach(&mut app, ModalId::NewProject);
        let _ = app.handle_escape_pressed(Some(id));
        assert!(app.library.components_panel.table.popover.is_some());
    }

    #[test]
    fn esc_closes_the_history_switcher_and_leaves_the_tool() {
        let mut app = history_in_front();
        app.document_view.history.ui.switcher_open = true;
        let _ = app.handle_escape_pressed(None);
        assert!(!app.document_view.history.ui.switcher_open);
        assert_eq!(app.interaction_state.current_tool, Tool::Wire);
    }

    #[test]
    fn esc_closes_the_history_more_row_and_leaves_the_tool() {
        let mut app = history_in_front();
        app.document_view.history.ui.more_open = true;
        let _ = app.handle_escape_pressed(None);
        assert!(!app.document_view.history.ui.more_open);
        assert_eq!(app.interaction_state.current_tool, Tool::Wire);
    }

    /// A menu left open in a panel behind another tab is not on screen, so
    /// it does not take the key.
    #[test]
    fn esc_ignores_a_menu_in_a_panel_behind_another_tab() {
        use crate::panels::PanelKind;
        let mut app = history_in_front();
        app.document_view.history.ui.switcher_open = true;
        let _ = app.document_view.dock.close_panel(PanelKind::History);
        let _ = app.handle_escape_pressed(None);
        assert!(app.document_view.history.ui.switcher_open);
        assert_eq!(app.interaction_state.current_tool, Tool::Select);
    }

    // ── #547: a detached modal's own window ─────────────────────────
    //
    // `keyboard::listen()` dropped the window id, so an Esc typed into a
    // detached modal's own OS window was indistinguishable from one typed
    // into the main window. The ladder skips a detached modal's rung on
    // purpose (its in-window card is not painted), so nothing claimed the
    // key and it fell through to the main window's tool reset — a canvas
    // in a window the user was not even looking at.

    #[test]
    fn esc_in_a_detached_modal_window_addresses_that_modal_and_not_the_canvas() {
        let mut app = quiet_app();
        app.ui_state.preferences_open = true;
        let prefs_window = detach(&mut app, ModalId::Preferences);
        app.interaction_state.current_tool = Tool::Wire;

        // The bug, stated as the contrast: resolved as a main-window Esc
        // this state claims nothing, which is what used to reach the tool
        // reset.
        assert!(
            app.escape_overlay_message().is_none(),
            "a detached Preferences must stay unclaimed by a MAIN-window Esc — \
             its in-window card is not painted"
        );

        let _task = app.update(Message::Input(InputMsg::EscapePressed {
            window: Some(prefs_window),
        }));

        assert!(
            !app.ui_state.preferences_open,
            "Esc inside the detached Preferences window must close Preferences"
        );
        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Wire,
            "Esc in another window must not touch the main window's canvas tool"
        );
        assert!(
            !app.ui_state.windows.contains_key(&prefs_window),
            "closing the modal must take its OS window with it"
        );
    }

    /// Esc in a detached modal closes the modal; the main window's dock
    /// drag preview is none of its business.
    #[test]
    fn esc_in_a_detached_modal_leaves_the_main_windows_drag_alone() {
        let mut app = quiet_app();
        app.ui_state.preferences_open = true;
        let prefs_window = detach(&mut app, ModalId::Preferences);
        app.document_view.dock.drop_preview = Some(crate::dock::PanelPosition::Left);

        let _task = app.update(Message::Input(InputMsg::EscapePressed {
            window: Some(prefs_window),
        }));

        assert!(!app.ui_state.preferences_open, "the modal must close");
        assert!(
            app.document_view.dock.drop_preview.is_some(),
            "a detached modal's Esc must not cancel a main-window drag"
        );
    }

    #[test]
    fn esc_in_the_main_window_still_leaves_a_detached_modal_alone() {
        let mut app = quiet_app();
        app.ui_state.preferences_open = true;
        let _prefs_window = detach(&mut app, ModalId::Preferences);
        app.interaction_state.current_tool = Tool::Wire;

        // `main_window_id` is never inserted into `ui_state.windows`, so
        // the main window is exactly the "not in the map" case.
        let main = app.ui_state.main_window_id;
        let _task = app.update(Message::Input(InputMsg::EscapePressed { window: main }));

        assert!(
            app.ui_state.preferences_open,
            "an Esc in the main window must not dismiss a dialog living in \
             another window the user can still see"
        );
        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Select,
            "with nothing painted to claim it, a main-window Esc still resets \
             the tool"
        );
    }

    #[test]
    fn a_synthesised_esc_resolves_as_a_main_window_one() {
        // `cancel_current_tool` from the palette or a keymap binding names
        // no window (`app/command/bridge.rs`). It must not be mistaken for
        // a detached-window Esc and swallowed.
        let mut app = quiet_app();
        app.interaction_state.current_tool = Tool::Wire;

        let _task = app.update(Message::Input(InputMsg::EscapePressed { window: None }));

        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Select,
            "a windowless Esc must still reach the tool reset"
        );
    }

    #[test]
    fn a_detached_modal_with_no_rung_still_swallows_its_own_esc() {
        // Move Selection is one of the modals with no `OverlayId` and no
        // `OpenOverlays` field — Esc over its in-window card does nothing.
        // Its detached window must match that, NOT fall through to the main
        // window's tool reset.
        let mut app = quiet_app();
        app.ui_state.move_selection.open = true;
        let window = detach(&mut app, ModalId::MoveSelection);
        app.interaction_state.current_tool = Tool::Wire;

        let _task = app.update(Message::Input(InputMsg::EscapePressed {
            window: Some(window),
        }));

        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Wire,
            "an Esc with nothing to claim it in ITS OWN window is swallowed, \
             not redirected at the main window's canvas"
        );
    }

    // ── #1783: the parameter manager's Esc ──────────────────────────

    #[test]
    fn esc_in_the_parameter_manager_closes_it() {
        let mut app = quiet_app();
        app.ui_state.parameter_manager_open = true;
        let window = detach(&mut app, ModalId::ParameterManager);
        app.interaction_state.current_tool = Tool::Wire;

        let _task = app.update(Message::Input(InputMsg::EscapePressed {
            window: Some(window),
        }));

        assert!(
            !app.ui_state.parameter_manager_open,
            "Esc must close the Parameter Manager"
        );
        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Wire,
            "and the keypress stays in its own window, off the canvas tool"
        );
    }

    // ── #554: the other three window kinds ──────────────────────────

    #[test]
    fn escape_source_classifies_every_window_kind() {
        let mut app = quiet_app();

        assert_eq!(
            app.input_target(None),
            InputTarget::Main,
            "a synthesised Esc names no window and resolves as the main one"
        );
        assert_eq!(
            app.input_target(app.ui_state.main_window_id),
            InputTarget::Main,
            "the main window is deliberately absent from `ui_state.windows`"
        );
        assert_eq!(
            app.input_target(Some(iced::window::Id::unique())),
            InputTarget::Main,
            "a window already dropped from the map (close frame) falls back \
             to the main answer, as it did before #547"
        );

        let modal = detach(&mut app, ModalId::ErcDialog);
        let tab = open_window(
            &mut app,
            WindowKind::UndockedTab {
                path: std::path::PathBuf::from("/tmp/sheet.snxsch"),
                title: "sheet".to_string(),
            },
        );
        let panel = open_window(
            &mut app,
            WindowKind::DetachedPanel(crate::panels::PanelKind::Projects),
        );
        let editor = open_window(
            &mut app,
            WindowKind::ComponentEditor {
                library_path: std::path::PathBuf::from("/tmp/parts.snxlib"),
                table: "Resistors".to_string(),
                row_id: signex_library::RowId::new(),
            },
        );

        assert_eq!(
            app.input_target(Some(modal)),
            InputTarget::DetachedModal(ModalId::ErcDialog)
        );
        assert_eq!(app.input_target(Some(tab)), InputTarget::UndockedTab);
        assert_eq!(app.input_target(Some(panel)), InputTarget::DetachedPanel);
        assert_eq!(app.input_target(Some(editor)), InputTarget::ComponentEditor);
    }

    #[test]
    fn esc_in_an_undocked_tab_window_still_runs_the_ladder() {
        // An undocked tab renders `view_main_for`, which pushes
        // `collect_overlays()` unconditionally — the modal really is on
        // screen in that window, so the ladder claiming Esc there is
        // correct and must not be "fixed".
        let mut app = quiet_app();
        app.ui_state.keyboard_shortcuts_open = true;
        app.interaction_state.current_tool = Tool::Wire;
        let tab = open_window(
            &mut app,
            WindowKind::UndockedTab {
                path: std::path::PathBuf::from("/tmp/sheet.snxsch"),
                title: "sheet".to_string(),
            },
        );

        let _task = app.update(Message::Input(InputMsg::EscapePressed {
            window: Some(tab),
        }));

        assert!(
            !app.ui_state.keyboard_shortcuts_open,
            "the modal is painted in this window, so its Esc must close it"
        );
        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Wire,
            "the ladder claimed the key, so the tool reset must not also run"
        );
    }

    #[test]
    fn an_undocked_tabs_esc_never_reaches_the_main_windows_footprint_editor() {
        // The headline #554 bug. The post-ladder branch read the MAIN
        // window's active tab, so with a footprint editor open there and
        // the user wiring in an undocked schematic window, Esc fired
        // `FootprintEditorMsg::ToolEscape` at an editor in another
        // window. `view_center` gates the footprint surface on `is_main`,
        // so an undocked window can never be showing that editor.
        let mut app = quiet_app();
        let footprint = std::path::PathBuf::from("/tmp/part.snxfpt");
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "part".to_string(),
            path: footprint.clone(),
            project_id: None,
            kind: crate::app::TabKind::FootprintEditor(footprint),
        });
        app.document_state.active_tab = 0;
        app.interaction_state.current_tool = Tool::Wire;

        // Baseline: a MAIN-window Esc takes the footprint branch, so the
        // schematic tool reset deliberately does NOT run.
        let _task = app.update(Message::Input(InputMsg::EscapePressed {
            window: app.ui_state.main_window_id,
        }));
        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Wire,
            "the main window's Esc belongs to its footprint editor"
        );

        // Same state, Esc typed in an undocked schematic window. That
        // editor is in another window, so the branch must be skipped and
        // the schematic reset must run instead.
        let tab = open_window(
            &mut app,
            WindowKind::UndockedTab {
                path: std::path::PathBuf::from("/tmp/sheet.snxsch"),
                title: "sheet".to_string(),
            },
        );
        let _task = app.update(Message::Input(InputMsg::EscapePressed {
            window: Some(tab),
        }));
        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Select,
            "an undocked window's Esc must not be answered by an editor \
             living in the main window"
        );
    }

    #[test]
    fn esc_in_an_undocked_tab_window_falls_through_to_the_tool_reset() {
        let mut app = quiet_app();
        app.interaction_state.current_tool = Tool::Wire;
        let tab = open_window(
            &mut app,
            WindowKind::UndockedTab {
                path: std::path::PathBuf::from("/tmp/sheet.snxsch"),
                title: "sheet".to_string(),
            },
        );

        let _task = app.update(Message::Input(InputMsg::EscapePressed {
            window: Some(tab),
        }));

        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Select,
            "there is one placement session app-wide, so cancelling it from \
             the undocked window is the same operation"
        );
    }

    #[test]
    fn esc_in_a_detached_panel_window_changes_nothing() {
        // No canvas, no tool, no overlay stack — running the ladder here
        // would dismiss a card that does not render in this window, and
        // the tool reset would cancel a session in another one.
        let mut app = quiet_app();
        app.ui_state.keyboard_shortcuts_open = true;
        app.interaction_state.current_tool = Tool::Wire;
        let panel = open_window(
            &mut app,
            WindowKind::DetachedPanel(crate::panels::PanelKind::Projects),
        );

        let _task = app.update(Message::Input(InputMsg::EscapePressed {
            window: Some(panel),
        }));

        assert!(
            app.ui_state.keyboard_shortcuts_open,
            "a modal invisible from this window must survive its Esc"
        );
        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Wire,
            "a panel window has no tool of its own to reset"
        );
        assert!(
            app.ui_state.windows.contains_key(&panel),
            "Esc must not close the window — that would re-dock the panel"
        );
    }

    #[test]
    fn esc_in_a_component_editor_window_changes_nothing() {
        let mut app = quiet_app();
        app.ui_state.keyboard_shortcuts_open = true;
        app.interaction_state.current_tool = Tool::Wire;
        let editor = open_window(
            &mut app,
            WindowKind::ComponentEditor {
                library_path: std::path::PathBuf::from("/tmp/parts.snxlib"),
                table: "Resistors".to_string(),
                row_id: signex_library::RowId::new(),
            },
        );

        let _task = app.update(Message::Input(InputMsg::EscapePressed {
            window: Some(editor),
        }));

        assert!(
            app.ui_state.keyboard_shortcuts_open,
            "a modal invisible from this window must survive its Esc"
        );
        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Wire,
            "the inline Component Preview tab has no Esc either"
        );
        assert!(
            app.ui_state.windows.contains_key(&editor),
            "Esc must not close the editor window"
        );
    }

    #[test]
    fn cancelling_a_placement_session_clears_the_ghost_in_every_window() {
        // The preview paint gate is two per-`CanvasSlot` fields
        // (`drawing_mode` + a non-empty `wire_preview`), and the cancel
        // used to reach only the main slot — so the undocked window kept
        // painting a frozen ghost wire after the session was cancelled.
        let mut app = quiet_app();
        let tab_window = iced::window::Id::unique();

        let point = signex_types::schematic::Point { x: 1.0, y: 2.0 };
        app.interaction_state.wire_drawing = true;
        app.interaction_state.canvas.drawing_mode = true;
        app.interaction_state.canvas.wire_preview = vec![point];

        let mut per_window = crate::canvas::CanvasSlot::new();
        per_window.drawing_mode = true;
        per_window.wire_preview = vec![point];
        app.interaction_state
            .canvases
            .insert(tab_window, per_window);

        // Esc typed in the MAIN window, with the wire being drawn in the
        // undocked one. Per-window Esc routing alone would not fix this.
        let _task = app.update(Message::Input(InputMsg::EscapePressed {
            window: app.ui_state.main_window_id,
        }));

        let undocked = &app.interaction_state.canvases[&tab_window];
        assert!(
            !undocked.drawing_mode && undocked.wire_preview.is_empty(),
            "the undocked window kept a ghost of a cancelled wire"
        );
        assert!(
            !app.interaction_state.canvas.drawing_mode
                && app.interaction_state.canvas.wire_preview.is_empty(),
            "the main canvas must still be cleared too"
        );
        assert!(
            !app.interaction_state.wire_drawing,
            "the app-wide session flag must be cleared once"
        );
    }

    // ── #170: Esc in the symbol editor ──────────────────────────────

    fn app_with_symbol_editor(
        tool: crate::library::editor::symbol::canvas::SymbolTool,
    ) -> (Signex, std::path::PathBuf) {
        let mut app = quiet_app();
        let path = std::path::PathBuf::from("/tmp/part.snxsym");
        let mut editor = crate::app::SymbolDocument::new(
            path.clone(),
            signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("T")),
        );
        editor.gui.tool = tool;
        app.document_state
            .symbol_editors
            .insert(path.clone(), editor);
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "part".to_string(),
            path: path.clone(),
            project_id: None,
            kind: crate::app::TabKind::SymbolEditor(path.clone()),
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        (app, path)
    }

    #[test]
    fn esc_closes_the_symbol_context_menu_before_leaving_the_tool() {
        use crate::library::editor::symbol::canvas::SymbolTool;
        use crate::library::editor::symbol::state::{SymbolContextMenuState, SymbolContextTarget};
        let (mut app, path) = app_with_symbol_editor(SymbolTool::AddPin);
        app.document_state
            .symbol_editors
            .get_mut(&path)
            .unwrap()
            .gui
            .context_menu = Some(SymbolContextMenuState {
            x: 1.0,
            y: 2.0,
            target: SymbolContextTarget::Empty,
            open_submenu: None,
        });

        let _task = app.update(Message::Input(InputMsg::EscapePressed { window: None }));
        let editor = &app.document_state.symbol_editors[&path];
        assert!(editor.gui.context_menu.is_none(), "the menu must close");
        assert_eq!(editor.gui.tool, SymbolTool::AddPin, "the tool is untouched");

        let _task = app.update(Message::Input(InputMsg::EscapePressed { window: None }));
        assert_eq!(
            app.document_state.symbol_editors[&path].gui.tool,
            SymbolTool::Select,
            "the next Esc leaves the tool"
        );
    }

    #[test]
    fn esc_with_a_modal_open_leaves_the_symbol_tool_alone() {
        use crate::library::editor::symbol::canvas::SymbolTool;
        let (mut app, path) = app_with_symbol_editor(SymbolTool::AddPin);
        app.ui_state.keyboard_shortcuts_open = true;

        let _task = app.update(Message::Input(InputMsg::EscapePressed { window: None }));

        assert!(!app.ui_state.keyboard_shortcuts_open);
        assert_eq!(
            app.document_state.symbol_editors[&path].gui.tool,
            SymbolTool::AddPin,
            "the modal rung claims the key; the editor behind it must not change"
        );
    }

    // ── #2529: Esc while placement is paused ────────────────────────

    fn esc(app: &mut Signex) {
        let _task = app.update(Message::Input(InputMsg::EscapePressed { window: None }));
    }

    fn panel(app: &mut Signex, msg: crate::panels::PanelMsg) {
        let _task = app.update(Message::Dock(crate::dock::DockMessage::Panel(msg)));
    }

    fn tool(app: &mut Signex, msg: crate::app::ToolMessage) {
        let _task = app.update(Message::Tool(msg));
    }

    fn wire_width(app: &Signex) -> Option<signex_types::schematic::WireWidthPreset> {
        app.document_view
            .panel_ctx
            .pre_placement
            .as_ref()
            .map(|pp| pp.wire_width)
    }

    #[test]
    fn esc_while_paused_resumes_placing_without_the_panel_edits() {
        use crate::app::ToolMessage;
        use crate::panels::PanelMsg;
        use signex_types::schematic::WireWidthPreset;
        let mut app = quiet_app();
        app.interaction_state.current_tool = Tool::Wire;
        // A first pause applied with Resume: its value is the one to keep.
        tool(&mut app, ToolMessage::PrePlacementTab);
        panel(
            &mut app,
            PanelMsg::SetPrePlacementWireWidth(WireWidthPreset::Large),
        );
        tool(&mut app, ToolMessage::ResumePlacement);
        assert_eq!(wire_width(&app), Some(WireWidthPreset::Large));

        // A second pause, edited and left with Esc.
        tool(&mut app, ToolMessage::PrePlacementTab);
        assert!(app.interaction_state.active_canvas().placement_paused);
        panel(
            &mut app,
            PanelMsg::SetPrePlacementWireWidth(WireWidthPreset::Medium),
        );
        esc(&mut app);

        assert!(
            !app.interaction_state.active_canvas().placement_paused,
            "the first Esc ends the pause"
        );
        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Wire,
            "and keeps the tool"
        );
        assert_eq!(
            wire_width(&app),
            Some(WireWidthPreset::Large),
            "the edit made while paused is dropped"
        );
        assert!(app.interaction_state.placement_pause.is_none());

        esc(&mut app);
        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Select,
            "the second Esc leaves the tool"
        );
    }

    #[test]
    fn esc_after_a_first_pause_puts_back_no_form_at_all() {
        use crate::app::ToolMessage;
        use crate::panels::PanelMsg;
        let mut app = quiet_app();
        app.interaction_state.current_tool = Tool::Wire;
        tool(&mut app, ToolMessage::PrePlacementTab);
        panel(
            &mut app,
            PanelMsg::SetPrePlacementWireColor(Some(signex_types::theme::Color::new(
                255, 0, 0, 255,
            ))),
        );
        esc(&mut app);
        assert!(
            app.document_view.panel_ctx.pre_placement.is_none(),
            "no form before the Tab, so none after the Esc: the tool defaults place"
        );
        assert_eq!(app.interaction_state.current_tool, Tool::Wire);
    }

    #[test]
    fn resume_keeps_the_panel_edits() {
        use crate::app::ToolMessage;
        use crate::panels::PanelMsg;
        use signex_types::schematic::WireWidthPreset;
        let mut app = quiet_app();
        app.interaction_state.current_tool = Tool::Wire;
        tool(&mut app, ToolMessage::PrePlacementTab);
        panel(
            &mut app,
            PanelMsg::SetPrePlacementWireWidth(WireWidthPreset::Large),
        );
        tool(&mut app, ToolMessage::ResumePlacement);
        assert_eq!(wire_width(&app), Some(WireWidthPreset::Large));
        assert!(app.interaction_state.placement_pause.is_none());
    }

    /// The form's OK ends the pause with the edits, like Resume: nothing is
    /// left for a later Esc to put back.
    #[test]
    fn ok_on_the_form_ends_the_pause_record() {
        use crate::app::ToolMessage;
        use crate::panels::PanelMsg;
        use signex_types::schematic::WireWidthPreset;
        let mut app = quiet_app();
        app.interaction_state.current_tool = Tool::Wire;
        tool(&mut app, ToolMessage::PrePlacementTab);
        panel(
            &mut app,
            PanelMsg::SetPrePlacementWireWidth(WireWidthPreset::Large),
        );
        panel(&mut app, PanelMsg::ConfirmPrePlacement);
        assert!(!app.interaction_state.active_canvas().placement_paused);
        assert!(app.interaction_state.placement_pause.is_none());
        assert_eq!(wire_width(&app), Some(WireWidthPreset::Large));
    }

    /// Clearing the tool state while paused ends the pause record too.
    #[test]
    fn a_tool_clear_ends_the_pause_record() {
        use crate::app::ToolMessage;
        let mut app = quiet_app();
        app.interaction_state.current_tool = Tool::Wire;
        tool(&mut app, ToolMessage::PrePlacementTab);
        assert!(app.interaction_state.placement_pause.is_some());
        app.clear_transient_schematic_tool_state();
        assert!(!app.interaction_state.active_canvas().placement_paused);
        assert!(app.interaction_state.placement_pause.is_none());
    }

    fn app_with_footprint_editor() -> (Signex, std::path::PathBuf) {
        let mut app = quiet_app();
        let path = std::path::PathBuf::from("/tmp/part.snxfpt");
        let file =
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("fp"));
        let mut editor = crate::app::FootprintDocument::new(path.clone(), file);
        editor.gui.state.pads_tool = crate::library::editor::footprint::PadsTool::PlacePad;
        app.document_state
            .footprint_editors
            .insert(path.clone(), editor);
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "part".to_string(),
            path: path.clone(),
            project_id: None,
            kind: crate::app::TabKind::FootprintEditor(path.clone()),
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        (app, path)
    }

    #[test]
    fn esc_in_a_paused_footprint_editor_resumes_with_the_pad_values_it_paused_with() {
        use crate::library::editor::footprint::PadsTool;
        let (mut app, path) = app_with_footprint_editor();
        let size_before = app.document_state.footprint_editors[&path]
            .gui
            .state
            .next_pad_defaults
            .size_x_mm;
        tool(&mut app, crate::app::ToolMessage::PrePlacementTab);
        assert!(
            app.document_state.footprint_editors[&path]
                .gui
                .state
                .placement_paused
        );
        // An edit in the pad form while paused.
        app.document_state
            .footprint_editors
            .get_mut(&path)
            .unwrap()
            .gui
            .state
            .next_pad_defaults
            .size_x_mm = size_before + 1.0;

        esc(&mut app);
        let editor = &app.document_state.footprint_editors[&path];
        assert!(
            !editor.gui.state.placement_paused,
            "the first Esc ends the pause"
        );
        assert_eq!(
            editor.gui.state.pads_tool,
            PadsTool::PlacePad,
            "and keeps the tool"
        );
        assert_eq!(
            editor.gui.state.next_pad_defaults.size_x_mm, size_before,
            "the edit made while paused is dropped"
        );

        esc(&mut app);
        assert_eq!(
            app.document_state.footprint_editors[&path]
                .gui
                .state
                .pads_tool,
            PadsTool::Select,
            "the second Esc leaves the tool"
        );
    }
}
