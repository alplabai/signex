//! Floating overlay builders — the hover cards (`symbol_hover`,
//! `net_hover`), the chrome-strip command-palette dropdown, and the shared
//! click-outside-to-dismiss layer.
//!
//! Extracted verbatim from `view/mod.rs` (ADR-0001, issue #164) as pure
//! code motion — no behaviour change. These are methods of the same
//! `Signex` view impl, split across sibling files. The overlay-assembly
//! entry point `collect_overlays` stays in `view/mod.rs` alongside the
//! other composition-core methods.

use super::canvas_region;
use super::*;

/// Default type / spacing scales; equal to the old literals at the default size.
const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

mod agent_approval;
mod bar_overflow;
mod bars;
#[cfg(test)]
mod dismiss_tests;
mod dock_zones;
#[cfg(test)]
mod filter_menu_tests;
mod font_hover;
mod installed_font_picker;
mod modals;
mod net_hover;
mod notebook_origin;
mod orientation;
// The legend keeps clear of the zoom pill and Home (#4191).
pub(super) use orientation::cluster_rects as zoom_cluster_rects;
// And of the board's orientation tile (#4350).
#[cfg(test)]
pub(crate) use orientation::tile_glyph_insets;
pub(super) use orientation::tile_size_of as orientation_tile_size;
pub(crate) use orientation::{footprint_axis_tile, footprint_axis_tile_width};
mod palette;
#[cfg(test)]
mod palette_scrim_tests;
mod pane_drop;
mod panel_list;
mod placement_paused;
pub(super) mod read_only_badge;
mod reuse_block;
#[cfg(test)]
mod save_failed_file_tests;
#[cfg(test)]
mod save_project_as_offer_tests;
mod symbol_hover;
mod text_edit;
// #3522 W6: the probe line of a hovered timing lane.
mod timing_probe;
mod toasts;
mod variant_part_edit;
#[cfg(test)]
mod window_gate_tests;
mod zoom_pill;
#[cfg(test)]
pub(super) use zoom_pill::pill_origin as zoom_pill_origin;
#[cfg(test)]
mod modal_fill_tests;
#[cfg(test)]
mod zoom_pill_bounds_tests;
#[cfg(test)]
mod zoom_pill_window_tests;
mod zoom_presets;

impl Signex {
    /// The canvas rectangle in window coordinates, from the live dock sizes.
    pub(in crate::app) fn canvas_bounds(&self) -> iced::Rectangle {
        canvas_bounds(self)
    }

    /// [`Self::canvas_bounds`] in the undocked window `window`, laid out at
    /// that window's own size (`None`: the main window). In a tiled main
    /// window it is the focused pane (#2249).
    pub(in crate::app) fn canvas_bounds_in(
        &self,
        window: Option<iced::window::Id>,
    ) -> iced::Rectangle {
        canvas_bounds_in(self, window)
    }

    /// [`Self::canvas_bounds_in`] for `window` laid out at `size`. A layer
    /// that learns its own size at layout passes it here, so it follows the
    /// drawn window even when `window_size` has not heard of a resize (#2911).
    pub(in crate::app) fn canvas_bounds_sized(
        &self,
        window: Option<iced::window::Id>,
        size: (f32, f32),
    ) -> iced::Rectangle {
        canvas_bounds_sized(self, window, size)
    }

    /// The region between the docks, chrome and status bar where the
    /// documents show, in `window` (`None`: the main window).
    pub(in crate::app) fn document_area_in(
        &self,
        window: Option<iced::window::Id>,
    ) -> iced::Rectangle {
        document_area_in(self, window)
    }

    /// The size the model holds for `window` (`None`: the main window).
    fn window_size_of(&self, window: Option<iced::window::Id>) -> (f32, f32) {
        window_size_of(self, window)
    }

    /// [`Self::document_area_in`] in a window of `size`.
    fn document_area_sized(&self, size: (f32, f32)) -> iced::Rectangle {
        document_area_sized(self, size)
    }

    /// Where a hover card may go in `window_id`: the canvas in the main
    /// window, the whole window elsewhere.
    pub(super) fn card_bounds(&self, window_id: iced::window::Id) -> iced::Rectangle {
        card_bounds(self, window_id)
    }

    pub(super) fn dismiss_layer(on_press: Message) -> Element<'static, Message> {
        dismiss_layer(on_press)
    }

    /// [`Self::dismiss_layer`] painted in `scrim`.
    pub(super) fn dismiss_layer_tinted(
        on_press: Message,
        scrim: iced::Color,
    ) -> Element<'static, Message> {
        dismiss_layer_tinted(on_press, scrim)
    }

    /// The click-outside layer of an Active Bar flyout, on either bar. Unlike
    /// [`Self::dismiss_layer`] it takes a right press too and sends
    /// `on_right_press`, which also holds that press's release off the
    /// canvas, so an armed tool stays armed.
    pub(super) fn flyout_dismiss_layer(
        on_dismiss: Message,
        on_right_press: Message,
        scrim: iced::Color,
    ) -> Element<'static, Message> {
        flyout_dismiss_layer(on_dismiss, on_right_press, scrim)
    }

    /// Active-bar dropdown menu (Place / Align / filter presets etc.).
    /// Absolute-positioned with `Translate` so the column can auto-size
    /// to its widest label. Pushes the dismiss layer then the dropdown.
    pub(in crate::app) fn active_bar_menu_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        active_bar_menu_overlay(self, window_id)
    }

    /// Canvas right-click context menu (+ its Place/Align submenu): the
    /// card opens at the click and the open submenu's flyout sits beside it,
    /// level with its launcher row; both are kept inside the window. Pushes
    /// dismiss, then the placed menu.
    pub(in crate::app) fn context_menu_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        context_menu_overlay(self, window_id)
    }

    /// Document-tab right-click menu. Rendered before the project-tree
    /// menu since the two are mutually exclusive. Pushes dismiss then the
    /// placed menu.
    pub(super) fn tab_context_menu_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        tab_context_menu_overlay(self, window_id)
    }

    /// Dock panel tab right-click menu or title-bar ⋯ menu: dismiss layer,
    /// then the placed menu, in the window that opened it only.
    fn dock_tab_context_menu_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        dock_tab_context_menu_overlay(self, window_id)
    }

    /// Projects-panel tree right-click menu (+ its Add New to Project,
    /// Planned or library Add New flyout). Pushes dismiss, then the placed
    /// menu and its flyout.
    pub(super) fn project_tree_context_menu_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        project_tree_context_menu_overlay(self, window_id)
    }

    /// v0.18.10 — Altium-style grid picker popup. Floats at the cursor
    /// when `G` is pressed in a footprint editor, above the status bar when
    /// opened from its Grid caret. Pushes dismiss then the placed menu,
    /// only in the window it opened in.
    pub(super) fn grid_picker_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        grid_picker_overlay(self, window_id)
    }

    /// Floating panels — one `Translate`-positioned widget per floating
    /// panel. No clamp: a panel may be dragged anywhere, even past the
    /// window edge (the OS clips).
    pub(super) fn floating_panels_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        floating_panels_overlay(self, window_id)
    }
}

fn canvas_bounds(app: &Signex) -> iced::Rectangle {
    app.canvas_bounds_in(None)
}

fn canvas_bounds_in(app: &Signex, window: Option<iced::window::Id>) -> iced::Rectangle {
    app.canvas_bounds_sized(window, app.window_size_of(window))
}

fn canvas_bounds_sized(
    app: &Signex,
    window: Option<iced::window::Id>,
    size: (f32, f32),
) -> iced::Rectangle {
    let area = app.document_area_sized(size);
    match (window, app.tiled_pane_view()) {
        // Mockup row 207: the focused pane under its own tab strip, at
        // the size a splitter drag left it.
        (None, Some(panes)) => {
            let cells = app.pane_cells(&panes, (area.width, area.height));
            cells
                .get(panes.focused)
                .map_or(area, |tile| canvas_region::pane_canvas(area, tile))
        }
        _ => area,
    }
}

fn document_area_in(app: &Signex, window: Option<iced::window::Id>) -> iced::Rectangle {
    app.document_area_sized(app.window_size_of(window))
}

fn window_size_of(app: &Signex, window: Option<iced::window::Id>) -> (f32, f32) {
    let ui = &app.ui_state;
    window.map_or(ui.window_size, |w| ui.size_of_window(w))
}

fn document_area_sized(app: &Signex, size: (f32, f32)) -> iced::Rectangle {
    use crate::dock::PanelPosition::{Bottom, Left, Right};
    let dock = &app.document_view.dock;
    let extent = |pos, size| canvas_region::DockExtent {
        present: dock.has_panels(pos),
        collapsed: dock.is_collapsed(pos),
        size,
    };
    let ui = &app.ui_state;
    canvas_region::canvas_bounds(
        size,
        extent(Left, ui.left_width),
        extent(Right, ui.right_width),
        extent(Bottom, ui.bottom_height),
        &app.document_view.panel_ctx.tokens,
    )
}

fn card_bounds(app: &Signex, window_id: iced::window::Id) -> iced::Rectangle {
    canvas_region::card_bounds(
        app.ui_state.main_window_id == Some(window_id),
        app.canvas_bounds(),
        app.ui_state.window_size,
    )
}

fn dismiss_layer(on_press: Message) -> Element<'static, Message> {
    Signex::dismiss_layer_tinted(
        on_press,
        crate::styles::tokens::scrim(crate::styles::tokens::BACKDROP_ALPHA),
    )
}

fn dismiss_layer_tinted(on_press: Message, scrim: iced::Color) -> Element<'static, Message> {
    // Opaque semi-transparent backdrop that blocks interaction with
    // underlying content. Left-click anywhere on it triggers the
    // dismiss message.
    //
    // Right-click menus use `MenuBackdrop` instead (#2349).
    //
    // We intentionally do *not* wire `on_right_press` — iced's
    // `mouse_area` would `capture_event()` the right-press and
    // prevent the underlying canvas from starting a pan. Instead
    // the canvas itself owns the right-press (its pan gesture) and
    // closes the context menu once the pan actually starts moving
    // (see `canvas/mod.rs`'s `CursorMoved` handler, which fires
    // `ContextMenuMsg::Close` the moment `pan_moved` flips on).
    //
    // The wheel is a separate matter, handled one level up:
    // `collect_overlays` wraps every overlay whose id
    // `overlay_id::swallows_scroll` marks, so scroll cannot reach the
    // canvas through an overlay regardless of whether that overlay
    // built a dismiss layer at all (#562).
    iced::widget::mouse_area(
        container(iced::widget::Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(crate::kit::surface::fill(Some(scrim))),
    )
    .on_press(on_press)
    .boxed()
}

fn flyout_dismiss_layer(
    on_dismiss: Message,
    on_right_press: Message,
    scrim: iced::Color,
) -> Element<'static, Message> {
    iced::widget::mouse_area(Signex::dismiss_layer_tinted(on_dismiss, scrim))
        .on_right_press(on_right_press)
        .boxed()
}

fn active_bar_menu_overlay(app: &Signex, window_id: iced::window::Id) -> Vec<Element<'_, Message>> {
    let ui = &app.ui_state;
    let document = &app.document_view;
    let interaction = &app.interaction_state;
    let Some(ab_menu) = interaction.active_bar_menu else {
        return Vec::new();
    };
    // Only the window the dropdown was opened in paints it (#1910).
    if !app.overlay_belongs_to(interaction.active_bar_menu_window, window_id) {
        return Vec::new();
    }
    let has_selection = !interaction.canvas_for_window(window_id).selected.is_empty();
    let has_net_colors = !ui.net_colors.is_empty();
    let filter = crate::active_bar::SchematicFilterState {
        filters: &interaction.selection_filters,
        presets: &interaction.custom_filter_presets,
        editing: app.edited_custom_filter(),
    };
    let dropdown = if let crate::active_bar::ActiveBarMenu::More(kept) = ab_menu {
        let Some(card) = bar_overflow::schematic_overflow_card(app, window_id, kept) else {
            return Vec::new();
        };
        card
    } else {
        crate::active_bar::view_dropdown(
            &app.ui_state.i18n,
            ab_menu,
            &document.panel_ctx.tokens,
            &filter,
            app.ui_state.effective_theme_id(),
            has_selection,
            has_net_colors,
            &|id| app.keymap_shortcut_label(id),
            ui.active_bar_size,
        )
        .map(Message::ActiveBar)
        .boxed()
    };
    let metrics = ui.active_bar_size.metrics();
    // Bar bottom: the canvas top (under a tiled pane's strip) + top
    // margin + bar height, plus a small gap so the dropdown touches.
    let ab_y: f32 = app.active_bar_canvas_top(window_id)
        + crate::active_bar::bar_top_margin()
        + crate::active_bar::bar_height_for(&metrics)
        + ui.active_bar_size
            .px(crate::active_bar::BAR_DROPDOWN_GAP_PX);
    // Under the trigger of the bar as drawn, fitted to the canvas and
    // centred on it; a hidden tool's dropdown under the more button.
    let span = app.active_bar_span(window_id);
    let adjusted_x =
        crate::active_bar::trigger_x_in(ab_menu, interaction.current_tool, span, &metrics);
    Signex::flyout_and_place(
        Message::ActiveBar(crate::active_bar::ActiveBarMsg::CloseMenus),
        Message::ActiveBar(crate::active_bar::ActiveBarMsg::FlyoutRightPressed),
        Message::ActiveBar(crate::active_bar::ActiveBarMsg::RightPressTaken),
        dropdown,
        (adjusted_x, ab_y),
    )
}

fn context_menu_overlay(app: &Signex, window_id: iced::window::Id) -> Vec<Element<'_, Message>> {
    let interaction = &app.interaction_state;
    let Some(ctx_menu) = interaction.context_menu.as_ref() else {
        return Vec::new();
    };
    // Only the window the menu was opened in paints it (#1910).
    if !app.overlay_belongs_to(ctx_menu.window, window_id) {
        return Vec::new();
    }
    let card = app.view_context_menu(window_id);
    let mut menu = super::context_menu::AnchoredMenu::new(card.element, (ctx_menu.x, ctx_menu.y));
    if let (Some(kind), Some(offset)) = (interaction.context_submenu, card.flyout_offset) {
        // A board's menu opens the board's flyouts (#2405).
        let submenu = if app.pcb_targets(Some(window_id)).shown {
            app.view_board_context_submenu(kind, window_id)
        } else {
            app.view_context_submenu(kind, window_id)
        };
        menu = menu.flyout(Signex::submenu_panel(submenu), offset);
    }
    Signex::anchored_layers(Message::ContextMenu(ContextMenuMsg::Close), menu)
}

fn tab_context_menu_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    let interaction = &app.interaction_state;
    let Some(tab_ctx) = interaction.tab_context_menu.as_ref() else {
        // The tab strip's "+N" menu shares this slot; the menus are
        // exclusive (`close_all_context_menus`).
        let overflow = app.tab_overflow_menu_overlay(window_id);
        if !overflow.is_empty() {
            return overflow;
        }
        return app.dock_tab_context_menu_overlay(window_id);
    };
    // Only the main window's tab strip opens this menu, so only the main
    // window paints it (#2037).
    if !app.overlay_belongs_to(None, window_id) {
        return Vec::new();
    }
    Signex::menu_overlay(
        Message::ContextMenu(ContextMenuMsg::CloseTab),
        app.view_tab_context_menu(tab_ctx),
        (tab_ctx.x, tab_ctx.y),
    )
}

fn dock_tab_context_menu_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    let Some(menu_ctx) = app.document_view.dock.tab_menu else {
        return Vec::new();
    };
    if !app.overlay_belongs_to(menu_ctx.window, window_id) {
        return Vec::new();
    }
    Signex::menu_overlay(
        Message::Dock(crate::dock::DockMessage::TabMenuDismissed),
        app.view_dock_tab_context_menu(),
        (menu_ctx.x, menu_ctx.y),
    )
}

fn project_tree_context_menu_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    let interaction = &app.interaction_state;
    let Some(tree_ctx) = interaction.project_tree_context_menu.as_ref() else {
        return Vec::new();
    };
    // Only the window whose Projects panel opened the menu paints it.
    if !app.overlay_belongs_to(tree_ctx.window, window_id) {
        return Vec::new();
    }
    if tree_ctx.add_new_only {
        return Signex::menu_overlay(
            Message::ContextMenu(ContextMenuMsg::CloseProjectTree),
            app.view_context_submenu(ContextSubmenu::AddNewToProject, window_id),
            (tree_ctx.x, tree_ctx.y),
        );
    }
    let card = app.view_project_tree_context_menu(tree_ctx);
    let mut menu = super::context_menu::AnchoredMenu::new(card.element, (tree_ctx.x, tree_ctx.y));
    // Only the tree's own flyouts open from this menu; the offset is
    // there only while one of its launchers is open.
    if let (
        Some(
            kind @ (ContextSubmenu::AddNewToProject
            | ContextSubmenu::ProjectPlanned
            | ContextSubmenu::AddNewToLibrary),
        ),
        Some(offset),
    ) = (interaction.context_submenu, card.flyout_offset)
    {
        let submenu = app.view_context_submenu(kind, window_id);
        menu = menu.flyout(Signex::submenu_panel(submenu), offset);
    }
    Signex::anchored_layers(Message::ContextMenu(ContextMenuMsg::CloseProjectTree), menu)
}

fn grid_picker_overlay(app: &Signex, window_id: iced::window::Id) -> Vec<Element<'_, Message>> {
    let Some(picker) = app.interaction_state.grid_picker.as_ref() else {
        return Vec::new();
    };
    if picker.owner != app.overlay_owner(window_id) {
        return Vec::new();
    }
    let close = Message::Ui(UiMsg::GridPickerClose);
    let menu = app.view_grid_picker_menu();
    if picker.opens_upward {
        let menu = super::context_menu::AnchoredMenu::above(menu, (picker.x, picker.y));
        return Signex::anchored_layers(close, menu);
    }
    Signex::menu_overlay(close, menu, (picker.x, picker.y))
}

fn floating_panels_overlay(app: &Signex, window_id: iced::window::Id) -> Vec<Element<'_, Message>> {
    let document = &app.document_view;
    let mut out: Vec<Element<'_, Message>> = Vec::new();
    for i in 0..document.dock.floating.len() {
        if let Some(panel_widget) = document.dock.view_floating_panel(
            i,
            app.panel_ctx_for(window_id),
            &app.library,
            &app.extensions,
            app.sheet_grid(),
        ) {
            let fp = &document.dock.floating[i];
            out.push(
                signex_widgets::Translate::new(
                    scroll_guard(
                        panel_widget
                            .map(move |msg| app.scope_dock_message(window_id, Message::Dock(msg)))
                            .boxed(),
                    ),
                    (fp.x, fp.y),
                )
                .boxed(),
            );
        }
    }
    out
}

/// `element` with the mouse wheel stopped at its own bounds, so it cannot
/// reach the canvas underneath (#562). Wrap the painted card, not a
/// window-sized positioner (`Translate`, a `Fill` column): `mouse_area`
/// captures wherever its bounds are, so a positioner would take the wheel
/// over the whole canvas.
pub(super) fn scroll_guard<'a>(element: Element<'a, Message>) -> Element<'a, Message> {
    // `Idle` makes the surface count as a hit for the `Stack`, which hands
    // the layers below a levitating cursor: no hover reaches the canvas.
    iced::widget::mouse_area(element)
        .on_scroll(|_| Message::noop())
        .interaction(iced::mouse::Interaction::Idle)
        .boxed()
}
