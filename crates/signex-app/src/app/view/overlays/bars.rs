//! Editor-surface overlay builders — the blocking-modal gate, the
//! export/preview/net-colour top-of-stack overlays, the schematic /
//! footprint / symbol active bars. The in-canvas text-edit input lives in
//! `text_edit.rs`, the Placement Paused card in `placement_paused.rs` and
//! the status-bar panel list in `panel_list.rs`.
//!
//! Extracted from the former 1223-line `collect_overlays` god-function
//! in `view/mod.rs` (behaviour-preserving decomposition). Each builder
//! owns one overlay's guard + widget tree; `collect_overlays` is now a
//! thin assembler that calls them in push order. These are methods of
//! the same `Signex` view impl, split across sibling files.

use super::*;

impl Signex {
    /// True when a modal that must own the entire overlay stack is up —
    /// the error notice, the netlist-incomplete prompt, print preview, or
    /// the custom net-colour picker. Mirrors the inline guard that
    /// early-returns from `collect_overlays` before any tool/menu overlay
    /// is pushed.
    ///
    /// Each term is filtered by detachment: a modal detached into its own
    /// OS window no longer covers this window (#547).
    ///
    /// `OpenOverlays::has_blocking_modal`
    /// (`app/bootstrap/subscription/esc_ladder.rs`) is the Esc ladder's copy,
    /// built from a snapshot. The two must agree term for term. History:
    /// docs/DETACHED_MODALS.md, "Blocking-modal predicates".
    pub(crate) fn has_blocking_modal(&self) -> bool {
        has_blocking_modal(self)
    }

    /// Export-error modal — appears when PDF / netlist / BOM export
    /// hits a user-actionable failure (write permission, invalid path,
    /// empty schematic). Dismiss via OK button or clicking outside.
    /// The card goes to the dismiss helper unpositioned, so a press on its
    /// padding keeps it open (#2377).
    pub(in crate::app::view) fn error_notice_overlay(&self) -> Vec<Element<'_, Message>> {
        error_notice_overlay(self)
    }

    /// #431 — netlist-incomplete "Export anyway?" prompt. Same modal idiom as
    /// [`Self::error_notice_overlay`], but the card offers TWO actions —
    /// "Export anyway (incomplete)" and "Cancel". Clicking outside cancels
    /// (writes nothing); a press on the card or its padding does not (#2377).
    pub(in crate::app::view) fn netlist_incomplete_prompt_overlay(
        &self,
    ) -> Vec<Element<'_, Message>> {
        netlist_incomplete_prompt_overlay(self)
    }

    /// Print preview overlay — Altium parity: opens as a separate OS
    /// window (see `handle_print_preview_requested → handle_detach_modal`)
    /// so it can be dragged outside the app's client area. Only fall
    /// back to the in-window overlay if the OS window failed to open.
    pub(in crate::app::view) fn print_preview_overlay(&self) -> Option<Element<'_, Message>> {
        print_preview_overlay(self)
    }

    /// BOM preview overlay — same detach-first pattern as Print Preview.
    pub(in crate::app::view) fn bom_preview_overlay(&self) -> Option<Element<'_, Message>> {
        bom_preview_overlay(self)
    }

    /// Custom net-colour picker. Bespoke modal (not the iced_aw
    /// ColorPicker) because the user needs a quick-pick palette +
    /// precise RGB inputs side-by-side. The card is placed by the dismiss
    /// helper, so a press on its padding keeps it open (#2377).
    pub(in crate::app::view) fn net_color_custom_overlay(&self) -> Vec<Element<'_, Message>> {
        net_color_custom_overlay(self)
    }

    /// The footprint editor `window_id` shows, with its path.
    pub(super) fn footprint_editor_in_window(
        &self,
        window_id: iced::window::Id,
    ) -> Option<(&std::path::Path, &crate::app::FootprintDocument)> {
        footprint_editor_in_window(self, window_id)
    }

    /// The symbol editor `window_id` shows, with its path.
    fn symbol_editor_in_window(
        &self,
        window_id: iced::window::Id,
    ) -> Option<(&std::path::Path, &crate::app::SymbolDocument)> {
        symbol_editor_in_window(self, window_id)
    }

    /// Schematic Active Bar overlay for the schematic `window_id` shows;
    /// its selection set is that window's canvas.
    pub(in crate::app::view) fn schematic_active_bar_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        schematic_active_bar_overlay(self, window_id)
    }

    /// The footprint editor's Active Bar (+ its dropdown overlay), mounted
    /// at the same app-view layer as the schematic's: a `Translate` placed
    /// at the canvas top plus the bar margin, so every editor's bar lands
    /// on the same screen y.
    pub(in crate::app::view) fn footprint_active_bar_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        footprint_active_bar_overlay(self, window_id)
    }

    /// The canvas between the docks of `window_id`, where its Active Bar
    /// fits and centres: the window's own layout when undocked, the focused
    /// pane when the main window is tiled.
    pub(in crate::app) fn active_bar_span(
        &self,
        window_id: iced::window::Id,
    ) -> crate::active_bar::BarSpan {
        active_bar_span(self, window_id)
    }

    /// Window y of the top of the canvas `window_id`'s Active Bar floats
    /// over: under the focused pane's tab strip in a tiled main window, else
    /// under the chrome. The canvas right-click band is measured from the
    /// same edge.
    pub(in crate::app) fn active_bar_canvas_top(&self, window_id: iced::window::Id) -> f32 {
        active_bar_canvas_top(self, window_id)
    }

    /// [`Self::active_bar_span`] of `window` (`None`: the main window).
    pub(in crate::app) fn active_bar_span_in(
        &self,
        window: Option<iced::window::Id>,
    ) -> crate::active_bar::BarSpan {
        active_bar_span_in(self, window)
    }

    /// v0.26 — right-click context menu overlay for the footprint
    /// canvas. Sits above the active-bar dropdown so a long-press menu
    /// is occluded by — never under — its own dismiss layer. Pushes the
    /// dismiss layer then the clamped menu card.
    pub(in crate::app::view) fn footprint_context_menu_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        footprint_context_menu_overlay(self, window_id)
    }

    /// v0.14 — typed-delta "Move Selection By X, Y…" modal for the
    /// footprint editor. A blocking dialog once open; pushes its dismiss
    /// backdrop then the centered card.
    pub(in crate::app::view) fn footprint_move_by_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        footprint_move_by_overlay(self, window_id)
    }

    /// #370 — "Align…" dialog for the footprint editor. Mounted at the
    /// same overlay layer as the Move-By modal (a blocking dialog once
    /// open): a dismiss backdrop that routes to `AlignCancel`, then the
    /// centered card.
    pub(in crate::app::view) fn footprint_align_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        footprint_align_overlay(self, window_id)
    }

    /// v0.13 — symbol library editor active bar (+ its dropdown overlay)
    /// mounted at the SAME app-view layer as the schematic / footprint
    /// bars.
    pub(in crate::app::view) fn symbol_editor_active_bar_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        symbol_editor_active_bar_overlay(self, window_id)
    }

    /// The symbol editor's Move Selection By dialog (#2602), mounted as the
    /// footprint editor's is: a dismiss backdrop that cancels it, then the
    /// centred card.
    pub(in crate::app::view) fn symbol_move_by_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        symbol_move_by_overlay(self, window_id)
    }

    /// Right-click context menu overlay for the symbol canvas. Mirrors
    /// [`Self::footprint_context_menu_overlay`] 1:1 in structure — see
    /// that method for the coordinate / clamping rationale.
    pub(in crate::app::view) fn symbol_context_menu_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        symbol_context_menu_overlay(self, window_id)
    }
}

fn has_blocking_modal(app: &Signex) -> bool {
    (app.document_view.error_notice.is_some()
        && !app.modal_detached(crate::app::state::ModalId::ErrorNotice))
        || (app.document_view.netlist_incomplete_prompt.is_some()
            && !app.modal_detached(crate::app::state::ModalId::NetlistIncompletePrompt))
        || (app.document_view.preview.is_some()
            && !app.modal_detached(crate::app::state::ModalId::PrintPreview))
        || (app.ui_state.net_color_custom.show
            && !app.modal_detached(crate::app::state::ModalId::NetColorCustom))
}

fn error_notice_overlay(app: &Signex) -> Vec<Element<'_, Message>> {
    if app.modal_detached(crate::app::state::ModalId::ErrorNotice) {
        return Vec::new();
    }
    let Some(card) = app.error_notice_card() else {
        return Vec::new();
    };
    Signex::dismiss_and_centre(Message::Overlay(OverlayMsg::DismissErrorNotice), card)
}

fn netlist_incomplete_prompt_overlay(app: &Signex) -> Vec<Element<'_, Message>> {
    if app.modal_detached(crate::app::state::ModalId::NetlistIncompletePrompt) {
        return Vec::new();
    }
    let Some(card) = app.netlist_incomplete_prompt_card() else {
        return Vec::new();
    };
    Signex::dismiss_and_centre(Message::Export(ExportMsg::NetlistCancelIncomplete), card)
}

fn print_preview_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    let preview_detached = app.modal_detached(crate::app::state::ModalId::PrintPreview);
    if app.document_view.preview.is_some() && !preview_detached {
        Some(app.view_print_preview())
    } else {
        None
    }
}

fn bom_preview_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    let bom_detached = app.modal_detached(crate::app::state::ModalId::BomPreview);
    if app.document_view.bom_preview.is_some() && !bom_detached {
        Some(app.view_bom_preview())
    } else {
        None
    }
}

fn net_color_custom_overlay(app: &Signex) -> Vec<Element<'_, Message>> {
    if !app.ui_state.net_color_custom.show
        || app.modal_detached(crate::app::state::ModalId::NetColorCustom)
    {
        return Vec::new();
    }
    Signex::dismiss_and_place(
        Message::NetColor(NetColorMsg::CustomShow(false)),
        app.view_net_color_custom_picker(),
        app.net_color_custom_anchor(),
    )
}

fn footprint_editor_in_window(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<(&std::path::Path, &crate::app::FootprintDocument)> {
    // A board in sketch mode shows its sketch editor (#2234).
    if app.ui_state.main_window_id == Some(window_id)
        && let Some(editor) = app.board_sketch_editor()
    {
        return Some((editor.path.as_path(), editor));
    }
    let docs = &app.document_state;
    let path = docs
        .tab_shown_in_window(window_id, &app.ui_state)?
        .kind
        .as_footprint_editor()?;
    Some((path, docs.footprint_editors.get(path)?))
}

fn symbol_editor_in_window(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<(&std::path::Path, &crate::app::SymbolDocument)> {
    let docs = &app.document_state;
    let path = docs
        .tab_shown_in_window(window_id, &app.ui_state)?
        .kind
        .as_symbol_editor()?;
    Some((path, docs.symbol_editors.get(path)?))
}

fn schematic_active_bar_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<Element<'_, Message>> {
    app.document_state
        .engine_for_window(window_id, &app.ui_state)?;
    let ui = &app.ui_state;
    let document = &app.document_view;
    let interaction = &app.interaction_state;
    let y_offset: f32 = app.active_bar_canvas_top(window_id);
    let bar_has_selection = !interaction.canvas_for_window(window_id).selected.is_empty();
    let bar_has_net_colors = !ui.net_colors.is_empty();
    let bar = crate::active_bar::view_bar(
        interaction.current_tool,
        interaction.corner_rule.mode,
        &interaction.last_tool,
        &document.panel_ctx.tokens,
        app.ui_state.effective_theme_id(),
        bar_has_selection,
        bar_has_net_colors,
        &ui.i18n,
        ui.active_bar_size,
    )
    .map(Message::ActiveBar)
    .boxed();
    // Centred on the canvas between the docks; the dropdown anchor and
    // the canvas right-click hit-test place it through the same span.
    let left = crate::active_bar::bar_left_in(
        interaction.current_tool,
        app.active_bar_span(window_id),
        &ui.active_bar_size.metrics(),
    );
    let top = y_offset + crate::active_bar::bar_top_margin();
    Some(signex_widgets::Translate::new(super::scroll_guard(bar), (left, top)).boxed())
}

fn footprint_active_bar_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    let document = &app.document_view;
    let interaction = &app.interaction_state;
    let Some((_, editor)) = app.footprint_editor_in_window(window_id) else {
        return Vec::new();
    };
    let mut out: Vec<Element<'_, Message>> = Vec::new();
    let y_offset: f32 = app.active_bar_canvas_top(window_id);
    let bar_margin = crate::active_bar::bar_top_margin();
    let theme_id = app.ui_state.effective_theme_id();
    let tokens = &document.panel_ctx.tokens;
    // Task 6 — footprint-native presets (`SelectionFilterKind`),
    // not the schematic `custom_filter_presets`.
    let footprint_presets = &interaction.footprint_filter_presets;
    let bar_items = crate::library::editor::footprint::unified_active_bar::bar_items(
        editor,
        theme_id,
        tokens,
        &app.ui_state.i18n,
    );
    use crate::library::editor::footprint::unified_active_bar as footprint_bar;
    let size = app.ui_state.active_bar_size;
    let metrics = size.metrics();
    let span = app.active_bar_span(window_id);
    let run = footprint_bar::scrolling_slots(editor);
    let left = footprint_bar::bar_left_in(&bar_items, run.clone(), span, &metrics);
    let bar = signex_widgets::active_bar::view_within(
        bar_items,
        run,
        footprint_bar::bar_max_width(span.width, &metrics),
        tokens,
        &metrics,
    )
    .map(Message::Library)
    .boxed();
    // Translated, not padded: padding would limit a bar wider than the
    // canvas and squeeze its last slots to nothing.
    out.push(
        signex_widgets::Translate::new(super::scroll_guard(bar), (left, y_offset + bar_margin))
            .boxed(),
    );
    // Position the dropdown panel directly below the bar's bottom edge.
    let dropdown_top: u16 =
        ((y_offset + bar_margin) as u16).saturating_add(library_dropdown_drop(size));
    if let Some(overlay) = crate::library::editor::footprint::unified_active_bar::dropdown_overlay(
        editor,
        theme_id,
        tokens,
        footprint_presets,
        dropdown_top,
        span,
        &app.ui_state.i18n,
        size,
    ) {
        out.push(super::scroll_guard(overlay.map(Message::Library).boxed()));
    }
    out
}

fn active_bar_span(app: &Signex, window_id: iced::window::Id) -> crate::active_bar::BarSpan {
    let undocked = (app.ui_state.main_window_id != Some(window_id)).then_some(window_id);
    app.active_bar_span_in(undocked)
}

fn active_bar_canvas_top(app: &Signex, window_id: iced::window::Id) -> f32 {
    let undocked = (app.ui_state.main_window_id != Some(window_id)).then_some(window_id);
    app.canvas_bounds_in(undocked).y
}

fn active_bar_span_in(
    app: &Signex,
    window: Option<iced::window::Id>,
) -> crate::active_bar::BarSpan {
    let canvas = app.canvas_bounds_in(window);
    crate::active_bar::BarSpan {
        x: canvas.x,
        width: canvas.width,
        window_width: app.window_size_of(window).0,
    }
}

fn footprint_context_menu_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    let document = &app.document_view;
    let Some((path, editor)) = app.footprint_editor_in_window(window_id) else {
        return Vec::new();
    };
    let tokens = &document.panel_ctx.tokens;
    let Some(menu_state) = editor.gui.state.context_menu.as_ref() else {
        return Vec::new();
    };
    let Some(card) = crate::library::editor::footprint::context_menu::view_context_menu(
        editor,
        tokens,
        path,
        document.pad_clipboard.is_some(),
        &app.ui_state.active_keymap,
        &app.ui_state.i18n,
    ) else {
        return Vec::new();
    };
    // Dismiss layer — left-click anywhere outside closes the menu.
    // Right-press passes through to the canvas (so a right-drag-to-
    // pan gesture starts pan motion + closes the menu via the
    // CursorMoved threshold).
    let close_msg = Message::Library(
        crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
            path: path.to_path_buf(),
            msg: crate::library::messages::PrimitiveEdit::Footprint(
                crate::library::messages::FootprintEditorMsg::CloseContextMenu,
            ),
        },
    );
    let card_msg = card.map(Message::Library).boxed();
    Signex::menu_overlay(close_msg, card_msg, (menu_state.x, menu_state.y))
}

fn footprint_move_by_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    let document = &app.document_view;
    let Some((path, editor)) = app.footprint_editor_in_window(window_id) else {
        return Vec::new();
    };
    let tokens = &document.panel_ctx.tokens;
    let Some(card) = crate::library::editor::footprint::move_by_modal::view_move_by_modal(
        editor,
        tokens,
        &app.ui_state.i18n,
        app.ui_state.text_scale,
    ) else {
        return Vec::new();
    };
    let close_msg = Message::Library(
        crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
            path: path.to_path_buf(),
            msg: crate::library::messages::PrimitiveEdit::Footprint(
                crate::library::messages::FootprintEditorMsg::MoveByCancel,
            ),
        },
    );
    Signex::dismiss_and_centre(close_msg, card.map(Message::Library).boxed())
}

fn footprint_align_overlay(app: &Signex, window_id: iced::window::Id) -> Vec<Element<'_, Message>> {
    let document = &app.document_view;
    let Some((path, editor)) = app.footprint_editor_in_window(window_id) else {
        return Vec::new();
    };
    let tokens = &document.panel_ctx.tokens;
    let Some(card) = crate::library::editor::footprint::align_modal::view_align_modal(
        editor,
        tokens,
        &app.ui_state.i18n,
        app.ui_state.text_scale,
    ) else {
        return Vec::new();
    };
    let close_msg = Message::Library(
        crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
            path: path.to_path_buf(),
            msg: crate::library::messages::PrimitiveEdit::Footprint(
                crate::library::messages::FootprintEditorMsg::AlignCancel,
            ),
        },
    );
    Signex::dismiss_and_centre(close_msg, card.map(Message::Library).boxed())
}

fn symbol_editor_active_bar_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    let document = &app.document_view;
    let Some((_, editor)) = app.symbol_editor_in_window(window_id) else {
        return Vec::new();
    };
    let mut out: Vec<Element<'_, Message>> = Vec::new();
    let y_offset: f32 = app.active_bar_canvas_top(window_id);
    // Below the editor's own toolbar strip so the bar never covers it.
    let bar_margin = crate::active_bar::bar_top_margin()
        + crate::active_bar::symbol_editor_bar_drop(&document.panel_ctx.tokens);
    let theme_id = app.ui_state.effective_theme_id();
    let tokens = &document.panel_ctx.tokens;
    let i18n = &app.ui_state.i18n;
    let size = app.ui_state.active_bar_size;
    let metrics = size.metrics();
    let bar_items = crate::library::editor::symbol::active_bar::bar_items(editor, theme_id, i18n);
    let span = app.active_bar_span(window_id);
    let (_, bar_width) = signex_widgets::active_bar::slot_offsets(&bar_items, &metrics);
    let left = span.bar_left(bar_width);
    let bar = signex_widgets::active_bar::view(bar_items, tokens, &metrics)
        .map(Message::Library)
        .boxed();
    // Translated, not centred in a `Fill` row, so a bar wider than the
    // canvas stays whole (#2854).
    out.push(
        signex_widgets::Translate::new(super::scroll_guard(bar), (left, y_offset + bar_margin))
            .boxed(),
    );
    let dropdown_top: u16 =
        ((y_offset + bar_margin) as u16).saturating_add(library_dropdown_drop(size));
    if let Some(overlay) = crate::library::editor::symbol::active_bar::dropdown_overlay(
        editor,
        theme_id,
        tokens,
        dropdown_top,
        span,
        i18n,
        size,
    ) {
        out.push(super::scroll_guard(overlay.map(Message::Library).boxed()));
    }
    out
}

fn symbol_move_by_overlay(app: &Signex, window_id: iced::window::Id) -> Vec<Element<'_, Message>> {
    let Some((path, editor)) = app.symbol_editor_in_window(window_id) else {
        return Vec::new();
    };
    let Some(card) = crate::library::editor::symbol::move_by_modal::view_move_by_modal(
        editor,
        path,
        &app.document_view.panel_ctx.tokens,
        &app.ui_state.i18n,
        app.ui_state.text_scale,
    ) else {
        return Vec::new();
    };
    let close_msg = Message::Library(
        crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
            path: path.to_path_buf(),
            msg: crate::library::messages::PrimitiveEdit::Symbol(
                crate::library::messages::SymbolEditorMsg::MoveBy(
                    crate::library::editor::move_by::MoveByEvent::Cancelled,
                ),
            ),
        },
    );
    Signex::dismiss_and_centre(close_msg, card.map(Message::Library).boxed())
}

fn symbol_context_menu_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    let document = &app.document_view;
    let Some((path, editor)) = app.symbol_editor_in_window(window_id) else {
        return Vec::new();
    };
    let tokens = &document.panel_ctx.tokens;
    let Some(menu_state) = editor.gui.context_menu.as_ref() else {
        return Vec::new();
    };
    let Some(card) = crate::library::editor::symbol::context_menu::view_context_menu(
        editor,
        tokens,
        path,
        &app.ui_state.active_keymap,
        &app.ui_state.i18n,
    ) else {
        return Vec::new();
    };
    let close_msg = Message::Library(
        crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
            path: path.to_path_buf(),
            msg: crate::library::messages::PrimitiveEdit::Symbol(
                crate::library::messages::SymbolEditorMsg::CloseContextMenu,
            ),
        },
    );
    let card_msg = card.map(Message::Library).boxed();
    // An expanded Place ▸ grows the card in place (accordion, not a
    // flyout); the placement measures the card it really lays out.
    Signex::menu_overlay(close_msg, card_msg, (menu_state.x, menu_state.y))
}

/// Gap between a library editor's Small Active Bar and its open dropdown.
const LIBRARY_DROPDOWN_GAP_PX: f32 = 2.0;

/// How far below a library editor bar's top edge its dropdown opens: the
/// height of the bar drawn at `size`, then the gap, which grows with the bar
/// (38 px for the Small bar).
pub(in crate::app::view) fn library_dropdown_drop(size: crate::active_bar::ActiveBarSize) -> u16 {
    (crate::active_bar::bar_height_for(&size.metrics()) + size.px(LIBRARY_DROPDOWN_GAP_PX)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::{ModalId, PreviewState, WindowKind};

    /// A print preview with no pages — enough to set the state flag the
    /// blocking predicate reads, which is all these tests care about.
    fn blank_preview() -> PreviewState {
        PreviewState {
            source: std::path::PathBuf::new(),
            pages: Vec::new(),
            raster_source: None,
            selected: 0,
            pdf_options: signex_output::PdfOptions::default(),
            page_setup: crate::app::state::PageSetupInputs::from_options(
                &signex_output::PdfOptions::default(),
            ),
            specific_page_input: "1".to_string(),
            range_note: None,
            zoom: 1.0,
            dialog: Default::default(),
            pan: (0.0, 0.0),
            panning: None,
            sheet_files: Vec::new(),
            selected_files: std::collections::HashSet::new(),
            variants: Vec::new(),
            quality: crate::app::state::PdfQuality::Draft72,
            raster_generation: 0,
            listed_from: None,
            source_path: None,
            export_status: None,
            unfinished_notes_said: None,
        }
    }

    /// #547 — the painter kept suppressing the whole overlay stack for a
    /// print preview that had moved into its own OS window, while
    /// `print_preview_overlay` had already stopped painting the in-window
    /// card. The main window then painted NOTHING: `collect_overlays`
    /// early-returns on this predicate, and all five pre-blocking
    /// builders return empty. Ctrl+G, the quit confirm, Preferences and
    /// the library modals all opened their state with nothing on screen.
    #[test]
    fn a_detached_print_preview_stops_blocking_the_main_windows_overlay_stack() {
        let (mut app, _boot) = Signex::new();
        app.document_view.preview = Some(blank_preview());
        assert!(
            app.has_blocking_modal(),
            "an in-window print preview does own the whole stack"
        );

        app.ui_state.windows.insert(
            iced::window::Id::unique(),
            WindowKind::DetachedModal(ModalId::PrintPreview),
        );
        assert!(
            !app.has_blocking_modal(),
            "a preview in its own OS window covers nothing in this one"
        );
    }

    /// The filter is one term, not four. `net_color_custom` is the
    /// bespoke picker, a different overlay from the detachable F5 palette
    /// (`ModalId::NetColorPalette`) — detaching that palette must not
    /// unblock the picker.
    #[test]
    fn detaching_the_net_colour_palette_does_not_unblock_the_custom_picker() {
        let (mut app, _boot) = Signex::new();
        app.ui_state.net_color_custom.show = true;
        app.ui_state.windows.insert(
            iced::window::Id::unique(),
            WindowKind::DetachedModal(ModalId::NetColorPalette),
        );
        assert!(
            app.has_blocking_modal(),
            "the custom picker has no detached form and still owns the stack"
        );
    }

    /// The Esc ladder builds its own copy of this predicate from a
    /// snapshot (`OpenOverlays::has_blocking_modal`,
    /// `app/bootstrap/subscription.rs`). If the two disagree, Esc
    /// resolves against a stack that is not on screen — which is exactly
    /// what #547 was. Pin the agreement on the term that diverged.
    #[test]
    fn the_painter_and_the_esc_ladder_agree_about_a_detached_preview() {
        let (mut app, _boot) = Signex::new();
        // `Signex::new()` opens the first-run tour, which is a rung of its
        // own and would answer the Esc before the question below is even
        // asked.
        app.ui_state.first_run_tour_open = false;
        app.document_view.preview = Some(blank_preview());
        app.ui_state.windows.insert(
            iced::window::Id::unique(),
            WindowKind::DetachedModal(ModalId::PrintPreview),
        );
        // The ladder's answer, reached through its public entry point: a
        // detached preview claims no Esc, so it is not blocking there
        // either.
        assert!(
            app.escape_overlay_message().is_none(),
            "the ladder already treats a detached preview as not blocking"
        );
        assert!(
            !app.has_blocking_modal(),
            "so the painter must too, or Esc and paint disagree"
        );
    }
}
