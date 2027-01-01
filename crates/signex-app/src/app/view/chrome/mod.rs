//! Window chrome and layout scaffolding — the borderless main-window
//! chrome strip, the Preferences body, the detached-modal frame, and the
//! dock-panel / resize-handle helpers.
//!
//! Extracted verbatim from `view/mod.rs` (ADR-0001, issue #164) as pure
//! code motion — no behaviour change. These are methods of the same
//! `Signex` view impl, split across sibling files.

use super::*;

/// Default type / spacing scales; equal to the old literals at the default size.
const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

mod buttons;
#[cfg(test)]
mod edition_tests;
mod graphite;
#[cfg(test)]
mod hardware_acceleration_tests;
mod item_faces;
#[cfg(test)]
mod item_frame_tests;
#[cfg(test)]
mod item_menu_label_tests;
#[cfg(test)]
mod item_min_text_tests;
#[cfg(test)]
mod item_on_tests;
#[cfg(test)]
mod item_popover_tests;
#[cfg(test)]
mod item_press_only_tests;
mod item_ring;
#[cfg(test)]
mod item_round_tests;
#[cfg(test)]
mod item_side_open_tests;
mod item_sizes;
#[cfg(test)]
mod item_sizes_tests;
#[cfg(test)]
mod item_state_tests;
#[cfg(test)]
mod item_tooltip_tests;
mod items;
#[cfg(test)]
mod items_tests;
#[cfg(test)]
mod keymap_page_tests;
#[cfg(test)]
mod keymap_reload_banner_tests;
#[cfg(test)]
mod launch_font_tests;
#[cfg(test)]
mod preferences_graphite_tests;
#[cfg(test)]
mod preferences_text_tests;
#[cfg(test)]
mod search_collapse_tests;
mod search_field;
#[cfg(test)]
mod search_field_look_tests;
#[cfg(test)]
mod search_frame_tests;
#[cfg(test)]
mod title_bar_order_tests;
mod unsaved_pill;

pub(in crate::app::view) use graphite::SearchSlot;

impl Signex {
    /// Custom chrome for the borderless main window. Replaces the OS
    /// title bar with a strip (`MENU_BAR_HEIGHT`; Graphite themes use
    /// `view_graphite_window_chrome`):
    ///
    /// `[leading controls] [wordmark + menus] [drag] [drag] [trailing controls]`
    ///
    /// With the macOS system menu bar installed `menu_row` is `None` and the
    /// wordmark + menus section is absent.
    ///
    /// Which buttons sit where depends on the platform and the Window
    /// controls preference (`Signex::window_controls_layout`). The search
    /// bar is stacked on top of it, centred on the window
    /// (see `chrome_search_slot`).
    ///
    /// The drag zones are the only mouse-area clickable regions — menu
    /// buttons, search, and window controls keep their own click
    /// handlers. Double-click on a drag zone toggles maximize.
    pub(super) fn view_main_window_chrome<'a>(
        &'a self,
        menu_row: Option<Element<'a, Message>>,
        tokens: &signex_types::theme::ThemeTokens,
    ) -> Element<'a, Message> {
        view_main_window_chrome(self, menu_row, tokens)
    }

    /// Where the search sits (the field at `x`, `w` wide, or the search
    /// button) for the current window width and control layout; the palette
    /// card centres under the same slot.
    pub(in crate::app::view) fn chrome_search_slot(&self) -> SearchSlot {
        chrome_search_slot(self)
    }

    /// The unsaved pill's size this frame, `None` while nothing is unsaved.
    fn unsaved_pill_size(&self) -> Option<unsaved_pill::PillSize> {
        unsaved_pill_size(self)
    }

    /// The search slot with `pill` in the right cluster. The unsaved pill
    /// (mockup row 4) widens that cluster: the field stays window-centred
    /// and only clamps to clear it.
    fn search_slot_beside(&self, pill: Option<unsaved_pill::PillSize>) -> SearchSlot {
        search_slot_beside(self, pill)
    }

    /// The extension items' widths with `pill` in the right cluster: with
    /// their text while the search field keeps at least 330 px (#4039), or
    /// while the text fits beside the search button (#4153).
    fn title_bar_item_sizes(&self, pill: Option<unsaved_pill::PillSize>) -> item_sizes::ItemSizes {
        title_bar_item_sizes(self, pill)
    }

    /// The UI font the chrome's labels are drawn in, for measuring them.
    fn chrome_ui_font(&self) -> iced::Font {
        chrome_ui_font(self)
    }

    fn view_preferences_body(&self) -> Element<'_, Message> {
        view_preferences_body(self)
    }

    /// What the Preferences dialog renders from, for both the detached
    /// window and the in-window fallback.
    pub(in crate::app::view) fn preferences_view_inputs(
        &self,
    ) -> crate::preferences::PrefsView<'_> {
        preferences_view_inputs(self)
    }

    pub(in crate::app::view) fn view_detached_modal(
        &self,
        window: iced::window::Id,
        modal: super::state::ModalId,
    ) -> Element<'_, Message> {
        view_detached_modal(self, window, modal)
    }

    /// Full-window-sized Stack overlay that anchors 6 px resize hit
    /// zones at the borderless main window's edges and corners. Clicks
    /// on the edges call `iced::window::drag_resize` via
    /// `StartMainWindowResize`; anywhere in the middle is an empty
    /// `Space` so events fall through to the content layer below.
    ///
    /// Used as a stack layer over `main` rather than as a structural
    /// wrapper, so the content keeps its natural y-origin and overlay
    /// coordinates (Active Bar, text edit, net-colour picker) stay
    /// correct without a +EDGE correction everywhere.
    pub(super) fn resize_edges_overlay<'a>() -> Element<'a, Message> {
        resize_edges_overlay()
    }

    /// [`Self::resize_edges_overlay`] sending `on_edge(direction)`, for a
    /// borderless window other than the main one.
    pub(in crate::app::view) fn resize_edges_overlay_with<'a>(
        on_edge: impl Fn(iced::window::Direction) -> Message + Copy + 'a,
    ) -> Element<'a, Message> {
        resize_edges_overlay_with(on_edge)
    }

    pub(super) fn view_dock_panel(
        &self,
        window_id: iced::window::Id,
        pos: PanelPosition,
        has_panels: bool,
        collapsed: bool,
        size: f32,
    ) -> Element<'_, Message> {
        view_dock_panel(self, window_id, pos, has_panels, collapsed, size)
    }

    pub(super) fn view_dock_panel_h(
        &self,
        window_id: iced::window::Id,
        pos: PanelPosition,
        has_panels: bool,
        collapsed: bool,
        size: f32,
    ) -> Element<'_, Message> {
        view_dock_panel_h(self, window_id, pos, has_panels, collapsed, size)
    }

    pub(super) fn view_resize_handle(
        &self,
        target: DragTarget,
        visible: bool,
        horizontal: bool,
    ) -> Element<'_, Message> {
        view_resize_handle(self, target, visible, horizontal)
    }
}

fn view_main_window_chrome<'a>(
    app: &'a Signex,
    menu_row: Option<Element<'a, Message>>,
    tokens: &signex_types::theme::ThemeTokens,
) -> Element<'a, Message> {
    app.view_graphite_window_chrome(menu_row, tokens)
}

fn chrome_search_slot(app: &Signex) -> SearchSlot {
    app.search_slot_beside(app.unsaved_pill_size())
}

fn unsaved_pill_size(app: &Signex) -> Option<unsaved_pill::PillSize> {
    unsaved_pill::PillSize::of(
        &app.ui_state.i18n,
        app.unsaved_file_count(),
        app.chrome_ui_font(),
    )
}

/// What the search shares the strip with, the extension items aside:
/// `(leading_w, trailing_w, menu_w)`, the trailing width being the window
/// controls and `pill`. With items on the bar the menu row is its measured
/// width (#4039); without, the estimate public Signex has always laid out by.
fn chrome_room(
    app: &Signex,
    pill: Option<unsaved_pill::PillSize>,
    with_items: bool,
) -> (f32, f32, f32) {
    let fullscreen = app.ui_state.main_window_is_fullscreen();
    let (leading_w, controls_w) =
        buttons::extents_for(&app.window_controls_layout(), fullscreen, true);
    let menu_w = if app.native_menu.hides_in_window_menu() {
        0.0
    } else if with_items {
        app.ui_state.menu_row_width()
    } else {
        // The edition label beside the mark widens the row (#4039).
        crate::menu_bar::approx_menu_bar_width_with_edition(
            &app.ui_state.i18n,
            app.ui_state.branding.edition(),
        )
    };
    let trailing_w = controls_w + unsaved_pill::PillSize::room(pill);
    (leading_w, trailing_w, menu_w)
}

/// The visible items as the width budget sees them. A hidden item takes no
/// width (#4039).
fn title_bar_item_measures(app: &Signex) -> Vec<item_sizes::ItemMeasure> {
    let font = app.chrome_ui_font();
    let cx = app.title_bar_view_context();
    app.extensions
        .visible_title_bar_items()
        .into_iter()
        .map(|item| item_sizes::ItemMeasure::of(item, cx, font))
        .collect()
}

/// The items' sizes and where the search goes beside them, with `pill`.
fn title_bar_layout(
    app: &Signex,
    pill: Option<unsaved_pill::PillSize>,
) -> (item_sizes::ItemSizes, SearchSlot) {
    let measures = title_bar_item_measures(app);
    let (leading_w, trailing_w, menu_w) = chrome_room(app, pill, !measures.is_empty());
    let window_w = app.ui_state.window_size.0;
    // Extension items sit between the toggle and the controls (#3072):
    // the search clears them as it clears the controls. Its minimum is
    // measured on each layout: the field's whole placeholder and key cap at
    // the live text scale (#4153), as is the button it collapses to.
    let field_min_w = app.search_field_min_w();
    let button = search_field::SearchButton::at(app.ui_state.text_scale);
    item_sizes::ItemSizes::lay_out(
        &measures,
        window_w,
        leading_w,
        trailing_w,
        menu_w,
        field_min_w,
        button,
    )
}

fn title_bar_item_sizes(
    app: &Signex,
    pill: Option<unsaved_pill::PillSize>,
) -> item_sizes::ItemSizes {
    title_bar_layout(app, pill).0
}

fn search_slot_beside(app: &Signex, pill: Option<unsaved_pill::PillSize>) -> SearchSlot {
    title_bar_layout(app, pill).1
}

/// The font the title bar draws and measures its items in: the one the app
/// launched with, not the saved preference, since a changed UI font applies
/// after a restart (`signex_widgets::ui_font`).
fn chrome_ui_font(_app: &Signex) -> iced::Font {
    signex_widgets::ui_font::regular()
}

fn view_preferences_body(app: &Signex) -> Element<'_, Message> {
    let dialog: Element<'_, Message> = crate::preferences::view_body(app.preferences_view_inputs())
        .map(|m| Message::Preferences(PreferencesMsg::Inner(m)))
        .boxed();

    dialog
}

fn preferences_view_inputs(app: &Signex) -> crate::preferences::PrefsView<'_> {
    let ui = &app.ui_state;
    crate::preferences::PrefsView {
        nav: ui.preferences_nav,
        draft_theme: ui.preferences_draft_theme,
        saved_theme: ui.theme_id,
        draft_font: &ui.preferences_draft_font,
        draft_grid_style: ui.preferences_draft_grid_style,
        draft_pcb_gpu_render: ui.preferences_draft_pcb_gpu_render,
        schematic_gpu: &ui.schematic_gpu,
        draft_antialiasing: ui.preferences_draft_antialiasing,
        draft_annotate_undo: ui.preferences_draft_annotate_undo,
        draft_move_keeps_wires: ui.preferences_draft_move_keeps_wires,
        draft_net_hover_enabled: ui.preferences_draft_net_hover_enabled,
        draft_edge_pan: ui.preferences_draft_edge_pan,
        draft_symbol_body_fill: ui.preferences_draft_symbol_body_fill,
        draft_pcb_defaults: &ui.preferences_pcb_defaults,
        draft_pcb_dim_others_percent: ui.preferences_draft_pcb_dim_others_percent,
        draft_pcb_ratsnest_tenth_px: ui.preferences_draft_pcb_ratsnest_tenth_px,
        body_fill_palette_open: ui.preferences_body_fill_palette_open,
        body_fill_picker_open: ui.preferences_body_fill_picker_open,
        draft_cross_out_not_fitted: ui.preferences_draft_cross_out_not_fitted,
        draft_trackpad_pan: ui.preferences_draft_trackpad_pan,
        draft_wheel_mode: ui.preferences_draft_wheel_mode,
        draft_layer_switcher: ui.preferences_draft_layer_switcher,
        draft_selected_segment: ui.preferences_draft_selected_segment,
        draft_active_bar_size: ui.preferences_draft_active_bar_size,
        draft_remember_window_geometry: ui.preferences_draft_remember_window_geometry,
        draft_drag_direction_select: ui.preferences_draft_drag_direction_select,
        draft_increment_step: ui.preferences_draft_increment_step,
        draft_paste_designators: ui.preferences_draft_paste_designators,
        draft_window_controls_placement: ui.preferences_draft_window_controls_placement,
        window_controls_restart_note: app.window_controls_needs_restart(),
        draft_autosave_enabled: ui.preferences_draft_autosave_enabled,
        draft_check_cores: ui.preferences_pages.check_cores.draft,
        draft_agent_connections_enabled: ui.preferences_draft_agent_connections_enabled,
        agent_mode: ui.preferences_pages.agent_mode.as_ref(),
        agent_peers: &app.agent.permission.peers,
        i18n: &ui.i18n,
        draft_language: &ui.preferences_pages.draft_language,
        // The preview is built when the dialog opens; until then the
        // live catalog stands in.
        language_preview: ui
            .preferences_pages
            .language_preview
            .as_deref()
            .unwrap_or(ui.i18n.as_ref()),
        system_language_name: &ui.preferences_pages.system_language_name,
        dirty_pages: &ui.preferences_pages.dirty_pages,
        pages_view: &ui.preferences_pages.pages_view,
        keymap_view: &ui.preferences_pages.keymap_view,
        keymap_reload: &ui.preferences_pages.keymap_reload,
        keymap_not_saved: ui.preferences_pages.keymap_not_saved.as_ref(),
        classes_view: &ui.preferences_pages.classes_view,
        draft_symbol_grid_size_mm: ui.preferences_draft_symbol_grid_size_mm,
        draft_fast_grids: &ui.preferences_draft_fast_grids,
        fast_grid_status: &ui.preferences_fast_grid_status,
        draft_symbol_grid_style: ui.preferences_draft_symbol_grid_style,
        draft_symbol_pin_selection: ui.preferences_draft_symbol_pin_selection,
        draft_zoom_step_percent: ui.preferences_draft_zoom_step_percent,
        draft_ui_scale_percent: ui.preferences_draft_ui_scale_percent,
        draft_text_size_px: ui.preferences_draft_text_size_px,
        text_scale: ui.text_scale,
        dirty: ui.preferences_dirty,
        profiles: &ui.profile_manager,
        profiles_saving: !app.document_state.profile_writes_idle(),
        profiles_missing: app.document_state.missing_profile_changes(),
        keymap_saving: ui.preferences_keymap_writing.is_some(),
        machine_rules_issue: app.machine_rules_issue(),
        default_profile: app.default_rule_profile(),
        live_erc: ui.live_erc.enabled,
        distributor_settings: &app.library.settings,
        notebook_cells: &ui.notebook_tabs.cells,
        panel_tokens: &app.document_view.panel_ctx.tokens,
        draft_component_classes: &ui.preferences_draft_component_classes,
        keymap_editor: &ui.preferences_keymap_editor,
        keymap_status: &ui.preferences_keymap_status,
        keymap_load_error: ui.keymap_load_error.as_deref(),
        keymap_backup: ui.keymap_backup.as_deref(),
        prefs_load_error: ui.prefs_load_error.as_deref(),
        prefs_status: &ui.preferences_prefs_status,
        keymap_search: &ui.preferences_keymap_search,
        nav_search: &ui.preferences_nav_search,
        keymap_recorder: ui.preferences_keymap_recorder.as_ref(),
        extensions: &app.extensions,
        extension_commands: &ui.extension_commands,
        installed: app.commands.catalog(),
    }
}

fn view_detached_modal(
    app: &Signex,
    window: iced::window::Id,
    modal: super::state::ModalId,
) -> Element<'_, Message> {
    use super::state::ModalId;
    match modal {
        ModalId::AnnotateDialog => app.view_annotate_dialog_body(),
        ModalId::ErcDialog => app.view_erc_dialog_body(),
        ModalId::AnnotateResetConfirm => app.view_annotate_reset_confirm_body(),
        ModalId::ReprefixConfirm => app.view_reprefix_confirm_body(),
        ModalId::MoveSelection => app.view_move_selection_body(),
        ModalId::NetColorPalette => app.view_net_color_palette_body(),
        ModalId::ParameterManager => app.view_parameter_manager_body(),
        ModalId::ParameterImport => app.view_parameter_import_body(),
        ModalId::PinImport => app.view_pin_import_body(),
        ModalId::PrintPreview => app.view_print_preview_body(),
        ModalId::BomPreview => app.view_bom_preview_body(),
        ModalId::Preferences => app.view_preferences_body(),
        ModalId::FindReplace => crate::find_replace::window_view(
            &app.ui_state.find_replace,
            &app.document_view.panel_ctx.tokens,
            &app.ui_state.i18n,
        )
        .map(Message::FindReplaceMsg)
        .boxed(),
        ModalId::RenameDialog => app.view_rename_dialog_body(),
        ModalId::RemoveDialog => app.view_remove_dialog_body(),
        ModalId::EnableVersionControl => app.view_enable_version_control_dialog_body(),
        ModalId::GridProperties => app.view_grid_properties_dialog_body(),
        ModalId::SelectionFilterCustom => app.view_selection_filter_custom_body(),
        ModalId::NewProject => app.view_new_project_window(),
        ModalId::About => {
            crate::about_modal::window_view(&app.ui_state.i18n, &app.document_view.panel_ctx.tokens)
        }
        ModalId::KeyboardShortcuts => app.view_keyboard_shortcuts_window(),
        ModalId::PassiveCalculator => crate::passive_calculator_modal::window_view(
            &app.ui_state.i18n,
            &app.document_view.panel_ctx.tokens,
            &app.ui_state.passive_calculator,
        ),
        ModalId::CreateChildSheet => app.view_create_child_sheet_body(),
        ModalId::LibraryPicker
        | ModalId::LibraryEditRow
        | ModalId::LibraryPrimitivePicker
        | ModalId::LibraryDocumentOptions
        | ModalId::LibraryCreateOptions
        | ModalId::LibraryStockCopy
        | ModalId::LibraryUpdates
        | ModalId::LibraryImport
        | ModalId::LibraryCloseConfirm
        | ModalId::LibraryDeleteConfirm
        | ModalId::LibraryRecovery
        | ModalId::NetColorCustom => {
            // The card centred in its own window: no scrim, and for the
            // per-browser dialogs the browser that opened this window.
            let owner = app.ui_state.library_modal_owners.get(&window);
            match app.library_dialog_card(modal, owner.map(std::path::PathBuf::as_path)) {
                Some(card) => iced::widget::container(card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(crate::styles::modal_card(
                        &app.document_view.panel_ctx.tokens,
                    ))
                    .boxed(),
                None => iced::widget::Space::new().boxed(),
            }
        }
        ModalId::ErrorNotice => app.view_error_notice(),
        ModalId::NetlistIncompletePrompt => app.view_netlist_incomplete_prompt(),
        ModalId::AutosaveRecovery => match app.document_state.autosave.current_offer() {
            Some(offer) => app.view_autosave_recovery_window(offer),
            None => iced::widget::Space::new().boxed(),
        },
        ModalId::ProjectCloseConfirm => app.view_project_close_confirm_body(),
        ModalId::AppQuitConfirm => app.view_app_quit_confirm_body(),
        ModalId::FirstRunTour => {
            let ui = &app.ui_state;
            let facts =
                crate::first_run_tour::TourFacts::read(ui.wheel_mode, &ui.active_keymap, &ui.i18n);
            crate::first_run_tour::window_view(
                &ui.i18n,
                &app.document_view.panel_ctx.tokens,
                &facts,
            )
        }
    }
}

fn resize_edges_overlay<'a>() -> Element<'a, Message> {
    Signex::resize_edges_overlay_with(|d| Message::Window(WindowMsg::StartMainWindowResize(d)))
}

fn resize_edges_overlay_with<'a>(
    on_edge: impl Fn(iced::window::Direction) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    use iced::mouse::Interaction;
    use iced::widget::{Space, column, mouse_area, row};
    use iced::window::Direction;

    const EDGE: f32 = 6.0;

    let straight =
        |(direction, cursor): (Direction, Interaction), horizontal: bool| -> Element<'a, Message> {
            let (w, h) = if horizontal {
                (Length::Fill, Length::Fixed(EDGE))
            } else {
                (Length::Fixed(EDGE), Length::Fill)
            };
            mouse_area(Space::new().width(w).height(h))
                .on_press(on_edge(direction))
                .interaction(cursor)
                .boxed()
        };

    let corner = |(direction, cursor): (Direction, Interaction)| -> Element<'a, Message> {
        mouse_area(
            Space::new()
                .width(Length::Fixed(EDGE))
                .height(Length::Fixed(EDGE)),
        )
        .on_press(on_edge(direction))
        .interaction(cursor)
        .boxed()
    };

    let [top, bottom, left, right, nw, ne, sw, se] = edge_table();
    let top = straight(top, true);
    let bottom = straight(bottom, true);
    let left = straight(left, false);
    let right = straight(right, false);
    let nw = corner(nw);
    let ne = corner(ne);
    let sw = corner(sw);
    let se = corner(se);

    // Middle row: left/right edges frame a Fill/Fill empty Space so
    // the whole overlay is window-sized and the centre passes
    // clicks through.
    let middle = row![
        left,
        Space::new().width(Length::Fill).height(Length::Fill),
        right
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    column![
        row![nw, top, ne]
            .width(Length::Fill)
            .height(Length::Fixed(EDGE)),
        middle,
        row![sw, bottom, se]
            .width(Length::Fill)
            .height(Length::Fixed(EDGE)),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

fn view_dock_panel(
    app: &Signex,
    window_id: iced::window::Id,
    pos: PanelPosition,
    has_panels: bool,
    collapsed: bool,
    size: f32,
) -> Element<'_, Message> {
    // A region drawn with no panels (the bare Start screen) lays out
    // nothing: a zero-width container does not clip its content.
    if !has_panels {
        return iced::widget::Space::new()
            .width(0.0)
            .height(Length::Fill)
            .boxed();
    }
    let panel = app
        .document_view
        .dock
        .view_region(
            pos,
            app.panel_ctx_for(window_id),
            &app.library,
            &app.extensions,
            app.sheet_grid(),
        )
        .map(move |msg| app.scope_dock_message(window_id, Message::Dock(msg)));
    let width = if collapsed { 28.0 } else { size };
    container(panel)
        .width(width)
        .height(Length::Fill)
        .style(crate::styles::panel_region(
            &app.document_view.panel_ctx.tokens,
        ))
        .boxed()
}

fn view_dock_panel_h(
    app: &Signex,
    window_id: iced::window::Id,
    pos: PanelPosition,
    has_panels: bool,
    collapsed: bool,
    size: f32,
) -> Element<'_, Message> {
    if !has_panels {
        return iced::widget::Space::new()
            .width(Length::Fill)
            .height(0.0)
            .boxed();
    }
    let panel = app
        .document_view
        .dock
        .view_region(
            pos,
            app.panel_ctx_for(window_id),
            &app.library,
            &app.extensions,
            app.sheet_grid(),
        )
        .map(move |msg| app.scope_dock_message(window_id, Message::Dock(msg)));
    let height = if collapsed { 28.0 } else { size };
    container(panel)
        .width(Length::Fill)
        .height(height)
        .style(crate::styles::panel_region(
            &app.document_view.panel_ctx.tokens,
        ))
        .boxed()
}

fn view_resize_handle(
    app: &Signex,
    target: DragTarget,
    visible: bool,
    horizontal: bool,
) -> Element<'_, Message> {
    let size = if visible { 5 } else { 0 };
    let handle_container = if horizontal {
        container(iced::widget::Space::new())
            .width(size)
            .height(Length::Fill)
            .style(crate::styles::resize_handle_edge(
                &app.document_view.panel_ctx.tokens,
                true,
            ))
    } else {
        container(iced::widget::Space::new())
            .width(Length::Fill)
            .height(size)
            .style(crate::styles::resize_handle_edge(
                &app.document_view.panel_ctx.tokens,
                false,
            ))
    };
    let interaction = if horizontal {
        iced::mouse::Interaction::ResizingHorizontally
    } else {
        iced::mouse::Interaction::ResizingVertically
    };
    iced::widget::mouse_area(handle_container)
        .interaction(interaction)
        .on_press(Message::Ui(UiMsg::DragStart(target)))
        .boxed()
}

/// The eight resize hit zones in overlay order (N, S, W, E, NW, NE, SW,
/// SE), each paired with its cursor from `Direction::interaction`.
fn edge_table() -> [(iced::window::Direction, iced::mouse::Interaction); 8] {
    use iced::window::Direction::{
        East, North, NorthEast, NorthWest, South, SouthEast, SouthWest, West,
    };
    [
        North, South, West, East, NorthWest, NorthEast, SouthWest, SouthEast,
    ]
    .map(|d| (d, d.interaction()))
}

#[cfg(test)]
mod edge_table_tests {
    use super::edge_table;
    use iced::mouse::Interaction as I;
    use iced::window::Direction as D;

    #[test]
    fn resize_edge_cursors_match_the_direction_mapping() {
        let t = edge_table();
        let expect = [
            (D::North, I::ResizingVertically),
            (D::South, I::ResizingVertically),
            (D::West, I::ResizingHorizontally),
            (D::East, I::ResizingHorizontally),
            (D::NorthWest, I::ResizingDiagonallyDown),
            (D::NorthEast, I::ResizingDiagonallyUp),
            (D::SouthWest, I::ResizingDiagonallyUp),
            (D::SouthEast, I::ResizingDiagonallyDown),
        ];
        assert_eq!(t, expect);
        for (d, i) in t {
            assert_eq!(I::from(d), i);
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::layout_probe::{LaidOutText, find, lay_out_texts, natural};

    const RESET: &str = "Start a fresh preferences file";

    /// #623: the #602 banner's one action, laid out in the detached
    /// Preferences window at its opening size (900 × 620). Before #604 the
    /// text column measured against the whole width first and left the
    /// button a ~37 px sliver, its label wrapped onto five lines; every
    /// gate passed, because nothing laid the tree out.
    #[test]
    fn the_preferences_file_reset_button_shows_its_label_on_one_line() {
        let (mut app, _task) = Signex::new();
        app.ui_state.prefs_load_error = Some("could not be read as JSON".into());

        let texts = lay_out_texts(app.view_preferences_body(), iced::Size::new(900.0, 620.0));

        let label = find(&texts, RESET).bounds;
        // The banner's actions are small buttons at the caption size (the
        // Preferences mock's `btn sm`).
        let one_line = natural::<()>(
            signex_widgets::text(signex_widgets::raw(RESET))
                .size(TS.caption)
                .boxed(),
            RESET,
        );
        assert!(
            label.height <= one_line.height + 0.5,
            "the button label wraps: {label:?}, one line is {one_line:?}"
        );
        assert!(
            label.width + 0.5 >= one_line.width,
            "the button is narrower than its label: {label:?}, natural {one_line:?}"
        );
    }

    /// #3040, mockup row 143: the broken-file banner keeps the path alone on
    /// its own line, the loader's reason as plain text under it, and nothing
    /// runs past the banner at the dialog's opening size.
    #[test]
    fn the_broken_file_banner_keeps_the_path_on_its_own_line() {
        const ERROR: &str = "is not valid JSON: EOF while parsing a value at line 1 column 11";
        let window = iced::Size::new(900.0, 620.0);
        let (mut app, _task) = Signex::new();
        app.ui_state.prefs_load_error = Some(ERROR.into());
        let path = crate::fonts::prefs_file_path().display().to_string();
        let reason = format!("The file {ERROR}.");

        let texts: Vec<LaidOutText> = lay_out_texts(app.view_preferences_body(), window)
            .into_iter()
            .map(|t| LaidOutText {
                text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
                bounds: t.bounds,
            })
            .collect();

        let at_path = find(&texts, &path).bounds;
        let at_reason = find(&texts, &reason).bounds;
        assert!(
            at_reason.y >= at_path.y + at_path.height - 0.5,
            "{texts:#?}"
        );
        for shown in [at_path, at_reason] {
            assert!(shown.x + shown.width <= window.width + 0.5, "{shown:?}");
        }
        assert!(
            !texts
                .iter()
                .any(|t| t.text.contains(&path) && t.text.contains("JSON")),
            "the path and the reason share a line: {texts:#?}"
        );
    }

    fn preferences_texts(app: &Signex) -> Vec<String> {
        lay_out_texts(app.view_preferences_body(), iced::Size::new(900.0, 620.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect()
    }

    /// #2627: every page with a draft draws Restore defaults in its footer
    /// except Keyboard; Keyboard, Rule Profiles and Distributor APIs draw
    /// none. The footer's other buttons are Cancel, Apply and OK, with Close
    /// in place of Cancel on Rule Profiles (mockup row 148).
    #[test]
    fn restore_defaults_is_drawn_on_every_draft_page_but_keyboard() {
        use crate::preferences::PrefNav;
        let (mut app, _task) = Signex::new();
        for nav in PrefNav::ALL.iter().copied() {
            app.ui_state.preferences_nav = nav;

            let texts = preferences_texts(&app);

            let dismiss = if nav == PrefNav::RuleProfiles {
                "Close"
            } else {
                "Cancel"
            };
            for button in [dismiss, "Apply", "OK"] {
                assert!(
                    texts.iter().any(|t| t == button),
                    "{nav:?}: no {button} in the footer"
                );
            }
            let offered = !matches!(
                nav,
                PrefNav::Keyboard | PrefNav::RuleProfiles | PrefNav::LibraryDistributors
            );
            if offered {
                assert!(
                    texts.iter().any(|t| t == "Restore defaults"),
                    "{nav:?}: no Restore defaults in the footer"
                );
            } else {
                assert!(
                    !texts
                        .iter()
                        .any(|t| t.to_lowercase().contains("restore default")),
                    "{nav:?} draws Restore defaults"
                );
            }
        }
    }

    /// Mockup row 148: Rule Profiles edits are already saved, so its footer
    /// offers no Cancel.
    #[test]
    fn the_rule_profiles_footer_offers_close_and_no_cancel() {
        let (mut app, _task) = Signex::new();
        app.ui_state.preferences_nav = crate::preferences::PrefNav::RuleProfiles;

        let texts = preferences_texts(&app);

        assert!(texts.iter().any(|t| t == "Close"), "{texts:?}");
        assert!(!texts.iter().any(|t| t == "Cancel"), "{texts:?}");
    }

    /// Mockup row 147: Autosave recovery copies and Allow agent connections
    /// are drawn on System › General, and no longer on Editing.
    #[test]
    fn autosave_and_agent_connections_are_on_general_not_editing() {
        use crate::preferences::PrefNav;
        let rows = ["Autosave recovery copies", "Allow agent connections"];
        let (mut app, _task) = Signex::new();

        app.ui_state.preferences_nav = PrefNav::General;
        let general = preferences_texts(&app);
        app.ui_state.preferences_nav = PrefNav::Editing;
        let editing = preferences_texts(&app);

        for row in rows {
            assert!(general.iter().any(|t| t == row), "General has no {row}");
            assert!(!editing.iter().any(|t| t == row), "Editing still has {row}");
        }
    }

    /// Mockup row 147: Show net info on hover shows the one-sentence summary
    /// with More…, and the whole help only once More… is pressed.
    #[test]
    fn the_net_hover_help_draws_its_summary_with_more() {
        use signex_i18n::ids;
        let en = signex_i18n::I18n::en_us();
        let summary = en.message_plain(ids::PREFERENCES_NET_HOVER_HELP_SUMMARY, &[]);
        let whole = en.message_plain(ids::PREFERENCES_NET_HOVER_HELP, &[]);
        let (mut app, _task) = Signex::new();
        app.ui_state.preferences_nav = crate::preferences::PrefNav::Editing;

        let texts = preferences_texts(&app);

        let help = texts.iter().find(|t| t.starts_with(&summary));
        assert_eq!(help.map(|t| t.ends_with("More…")), Some(true), "{texts:#?}");
        assert!(!texts.iter().any(|t| t.contains(&whole)), "{texts:#?}");
    }

    /// Mockup row 143: nav search finds a page by its listed setting
    /// labels, so each page draws every label listed for it.
    #[test]
    fn every_listed_setting_label_is_drawn_on_its_page() {
        use crate::preferences::{PrefNav, setting_labels};
        let (mut app, _task) = Signex::new();
        // The fill colour row is drawn only while the body fill is on.
        app.ui_state.preferences_draft_symbol_body_fill.enabled = true;
        let en = signex_i18n::I18n::en_us();
        for &nav in PrefNav::ALL {
            app.ui_state.preferences_nav = nav;
            let texts = preferences_texts(&app);
            for &id in setting_labels(nav) {
                let label = signex_i18n::t!(en, id).into_string();
                assert!(texts.contains(&label), "{nav:?} does not draw {label}");
            }
        }
    }

    fn main_window_app() -> (Signex, iced::window::Id) {
        let window = iced::window::Id::unique();
        let (mut app, _task) = Signex::new();
        app.ui_state.main_window_id = Some(window);
        app.ui_state.first_run_tour_open = false;
        (app, window)
    }

    fn main_window_texts(app: &Signex, window: iced::window::Id) -> Vec<LaidOutText> {
        lay_out_texts(app.view(window), iced::Size::new(1400.0, 900.0))
    }

    /// Without a working system menu bar (any other OS, or a failed install
    /// on macOS) the strip carries the in-window row.
    #[test]
    fn the_in_window_menu_row_shows_when_the_system_menu_bar_is_not_in_use() {
        let (mut app, window) = main_window_app();
        app.native_menu.fall_back("test");
        let texts = main_window_texts(&app, window);
        for root in crate::menu_bar::model::ROOT_TITLES {
            assert!(texts.iter().any(|t| t.text == root), "no {root} root");
        }
    }

    /// On macOS the row is left out from the first frame, before the first
    /// install, so it does not flash.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_menu_row_is_absent_on_macos_from_the_first_frame() {
        let (app, window) = main_window_app();
        let texts = main_window_texts(&app, window);
        for root in crate::menu_bar::model::ROOT_TITLES {
            assert!(!texts.iter().any(|t| t.text == root), "{root} still drawn");
        }
    }
}
