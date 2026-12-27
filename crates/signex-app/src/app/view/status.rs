//! The status bar of one window, fed from the surface that window shows,
//! and the Grid & Snap popover its Grid read-out opens.

use iced::{Element, Length, Padding};

use super::*;
use crate::status_bar::{GridPopoverEvent, GridSnapSettings, LayerReadout, SurfaceReadout};

impl Signex {
    /// The status bar for `window_id`. A symbol tab shows its own grid, unit,
    /// tool and segment and no schematic selection; its Grid and unit buttons
    /// drive the symbol's library.
    pub(in crate::app) fn view_status_bar(
        &self,
        window_id: iced::window::Id,
    ) -> Element<'_, Message> {
        view_status_bar(self, window_id)
    }

    /// Image files `window`'s sheet's project names and cannot show; none
    /// off a sheet.
    fn status_missing_assets(&self, window: iced::window::Id) -> usize {
        status_missing_assets(self, window)
    }

    /// The left edge of the Variant card over `window`'s bar: above the
    /// Variant segment (#3374), measured from the values `view_status_bar`
    /// draws the bar from. `None` when the bar shows no Variant segment.
    pub(in crate::app::view) fn variant_popover_left(
        &self,
        window: iced::window::Id,
    ) -> Option<f32> {
        variant_popover_left(self, window)
    }

    /// The pin a click picked on the part that is `window`'s whole selection
    /// (#2998, mockup row 50): the pin the canvas highlights, by the same rule.
    fn status_focused_pin(&self, window: iced::window::Id) -> Option<String> {
        status_focused_pin(self, window)
    }

    /// Whether `window` shows no document: the Start screen (mockup row 1) or
    /// the project hint (mockup row 2), with no tab and no canvas content.
    fn status_shows_no_document(&self, window: iced::window::Id) -> bool {
        status_shows_no_document(self, window)
    }

    /// The layer pill of `window`: the active layer's caption and name, and
    /// the colour that window's board view draws the layer in.
    fn status_layer(&self, window: iced::window::Id) -> Option<LayerReadout> {
        status_layer(self, window)
    }

    /// The schematic tab `window` shows, if it shows one: only a sheet's
    /// Grid read-out opens the Grid & Snap popover (the board's grids are
    /// the Grid Manager's).
    pub(in crate::app) fn status_sheet_tab(
        &self,
        window: iced::window::Id,
    ) -> Option<&crate::app::TabInfo> {
        status_sheet_tab(self, window)
    }

    /// Whether the Grid & Snap popover paints: it is open and its window
    /// shows a sheet. The Esc ladder reads this, not the bare `Option`.
    pub(crate) fn grid_snap_popover_shown(&self) -> bool {
        grid_snap_popover_shown(self)
    }

    /// The Grid & Snap popover of `window_id`'s status bar, above its Grid
    /// read-out. It shows the Document Options grid settings and sends the
    /// messages those rows send. Pushes the dismiss layer then the card.
    pub(in crate::app::view) fn grid_snap_popover_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        grid_snap_popover_overlay(self, window_id)
    }
}

fn view_status_bar(app: &Signex, window_id: iced::window::Id) -> Element<'_, Message> {
    let document = &app.document_state;
    let document_view = &app.document_view;
    let board_import_name = document.altium_import_running.as_ref().map(|run| {
        run.input
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_else(|| run.input.display().to_string())
    });
    let (cursor_x, cursor_y) = app.status_cursor(window_id);
    let grid = app.status_grid(window_id);
    let symbol = app.status_symbol_path(window_id);
    // A parameter text counts with its part (#4070).
    let canvas = app.interaction_state.canvas_for_window(window_id);
    let by_part: Vec<signex_types::schematic::SelectedItem> = match canvas.active_snapshot() {
        Some(sheet) if symbol.is_none() => sheet.texts_with_their_parts(&canvas.selected),
        _ => Vec::new(),
    };
    let selected: &[signex_types::schematic::SelectedItem] = if symbol.is_some() {
        &[]
    } else if canvas.active_snapshot().is_some() {
        &by_part
    } else {
        &canvas.selected
    };
    let activity = app.status_activity(window_id);
    let focused_pin = if symbol.is_some() {
        None
    } else {
        app.status_focused_pin(window_id)
    };
    let bar = crate::status_bar::view(
        cursor_x,
        cursor_y,
        grid.visible,
        app.ui_state.snap_enabled,
        app.status_zoom(window_id),
        grid.unit,
        app.status_tool(window_id),
        grid.size_mm,
        selected,
        &document_view.panel_ctx.tokens,
        document.version_queue.files_committing(|_| true),
        board_import_name.as_deref(),
        app.ui_state
            .board_output
            .step_export
            .as_ref()
            .map(|run| run.percent),
        activity.as_ref(),
        SurfaceReadout {
            active_layer: app.status_layer(window_id),
            view_angle: app.status_view_angle(window_id),
            opens_grid_popover: app.status_sheet_tab(window_id).is_some(),
            opens_grid_picker: app.status_shows_footprint(window_id),
            board: app.status_board(window_id),
            no_document: app.status_shows_no_document(window_id),
            library: app.library_status(window_id),
            missing_libraries: app.skipped_missing_libraries().len(),
            missing_assets: app.status_missing_assets(window_id),
            focused_pin,
            variant: app.status_variant(window_id),
            notebook: app.status_notebook(window_id),
            extension: app.status_extension(window_id),
        },
        &app.ui_state.i18n,
    );
    bar.map(move |req| Signex::status_bar_message(window_id, symbol.as_deref(), req))
        .boxed()
}

fn status_missing_assets(app: &Signex, window: iced::window::Id) -> usize {
    if app.status_sheet_tab(window).is_some() {
        app.missing_asset_count()
    } else {
        0
    }
}

fn variant_popover_left(app: &Signex, window: iced::window::Id) -> Option<f32> {
    let variant = app.status_variant(window)?;
    let on_symbol = app.status_symbol_path(window).is_some();
    let selected: &[signex_types::schematic::SelectedItem] = if on_symbol {
        &[]
    } else {
        &app.interaction_state.canvas_for_window(window).selected
    };
    let focused_pin = if on_symbol {
        None
    } else {
        app.status_focused_pin(window)
    };
    let board = app.status_board(window);
    let view_angle = app.status_view_angle(window);
    let (window_width, _) = app.ui_state.size_of_window(window);
    let bar = crate::status_bar::VariantAnchorBar {
        variant: &variant,
        board: board.as_ref(),
        selected,
        focused_pin: focused_pin.as_deref(),
        view_angle: view_angle.as_ref(),
        missing_libraries: app.skipped_missing_libraries().len(),
        missing_assets: app.status_missing_assets(window),
        zoom: app.status_zoom(window),
        window_width,
    };
    Some(crate::status_bar::variant_popover_left(
        &bar,
        &app.ui_state.i18n,
    ))
}

fn status_focused_pin(app: &Signex, window: iced::window::Id) -> Option<String> {
    let canvas = app.interaction_state.canvas_for_window(window);
    let (symbol, pin) = canvas.focused_pin.as_ref()?;
    crate::canvas::pin_focus::is_sole_selected_symbol(&canvas.selected, *symbol)
        .then(|| pin.clone())
}

fn status_shows_no_document(app: &Signex, window: iced::window::Id) -> bool {
    let document = &app.document_state;
    document
        .tab_shown_in_window(window, &app.ui_state)
        .is_none()
        && app.pcb_for_window(window).is_none()
        && app
            .interaction_state
            .canvas_for_window(window)
            .active_snapshot()
            .is_none()
}

fn status_layer(app: &Signex, window: iced::window::Id) -> Option<LayerReadout> {
    let (caption, name) = app.status_active_layer(window)?;
    let view = app.pcb_layer_view_of_window(Some(window));
    let layer = view.shown_active()?;
    Some(LayerReadout {
        caption,
        name,
        colour: crate::pcb_canvas::layer_style::painted_layer_colour(view.paint(), layer),
        opens_list: !app.shows_pcb_layer_strip(),
    })
}

fn status_sheet_tab(app: &Signex, window: iced::window::Id) -> Option<&crate::app::TabInfo> {
    app.document_state
        .tab_shown_in_window(window, &app.ui_state)
        .filter(|tab| matches!(tab.kind, crate::app::TabKind::Schematic))
}

fn grid_snap_popover_shown(app: &Signex) -> bool {
    app.ui_state
        .grid_snap_popover
        .as_deref()
        .is_some_and(|popover| app.status_sheet_tab(popover.window).is_some())
}

fn grid_snap_popover_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    let ui = &app.ui_state;
    let Some(popover) = ui.grid_snap_popover.as_deref() else {
        return Vec::new();
    };
    if popover.window != window_id {
        return Vec::new();
    }
    let Some(tab) = app.status_sheet_tab(window_id) else {
        return Vec::new();
    };
    let settings = GridSnapSettings {
        grid_visible: ui.grid_visible,
        visible_grid_mm: ui.visible_grid_mm,
        snap_enabled: ui.snap_enabled,
        snap_grid_mm: ui.grid_size_mm,
        snap_hotspots: ui.snap_hotspots,
        unit: ui.unit,
    };
    let file_name = tab
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let hotspot_key = ui
        .active_keymap
        .shortcut_label_for_id(crate::status_bar::HOTSPOTS_COMMAND);
    let tokens = &app.document_view.panel_ctx.tokens;
    let ctx = &app.document_view.panel_ctx;
    let drafts = crate::status_bar::GridDrafts {
        visible: ctx.visible_grid_draft.as_deref(),
        snap: ctx.snap_grid_draft.as_deref(),
    };
    let card = crate::status_bar::grid_popover_view(
        &settings,
        drafts,
        &popover.hover,
        file_name,
        hotspot_key,
        tokens,
        &ui.i18n,
    )
    .map(grid_popover_message);
    // The card claims the pointer over itself, so a press on its padding
    // does not reach the click-outside layer.
    let card = iced::widget::mouse_area(card).interaction(iced::mouse::Interaction::Idle);
    let status_h = crate::status_bar::status_bar_height(tokens);
    let anchored = iced::widget::container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: 0.0,
            bottom: status_h + crate::status_bar::POPUP_GAP,
            left: crate::status_bar::grid_readout_x(),
        })
        .align_x(iced::alignment::Horizontal::Left)
        .align_y(iced::alignment::Vertical::Bottom)
        .boxed();
    Signex::dismiss_over(
        Message::Overlay(OverlayMsg::GridSnapPopoverDismissed),
        anchored,
    )
}

/// The app message of a popover event: a setting goes the way the
/// Document Options row sends it, a hover to the popover's link state.
fn grid_popover_message(event: GridPopoverEvent) -> Message {
    match event {
        GridPopoverEvent::SettingChanged(msg) => {
            Message::Dock(crate::dock::DockMessage::Panel(msg))
        }
        GridPopoverEvent::PreviewHovered(msg) => {
            Message::Overlay(OverlayMsg::GridSnapPreviewHovered(msg))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::StatusBarRequest;
    use crate::panels::PanelMsg;
    use signex_widgets::property_illustration::{FieldId, IllustrationMsg};

    fn app_with_window() -> (Signex, iced::window::Id) {
        let (mut app, _boot) = Signex::new();
        let window = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(window);
        (app, window)
    }

    fn right_click(window: iced::window::Id) -> Message {
        Signex::status_bar_message(window, None, StatusBarRequest::GridReadoutRightClicked)
    }

    /// Mockup row 1: the Start screen has no document, so its bar carries no
    /// grid, snap, tool or zoom read-out.
    #[test]
    fn the_start_screen_bar_shows_no_document_read_outs() {
        let (app, window) = app_with_window();
        let shown = crate::layout_probe::lay_out_texts(
            app.view_status_bar(window),
            iced::Size::new(1200.0, 40.0),
        );
        assert!(shown.iter().any(|t| t.text.contains("Panels")));
        for gone in ["Grid", "Snap", "Select", "%"] {
            assert!(!shown.iter().any(|t| t.text.contains(gone)), "{gone}");
        }
    }

    /// Mockup row 2: a project with no document in view drops the grid, snap,
    /// tool and zoom; opening a tab brings them back.
    #[test]
    fn the_project_hint_bar_shows_no_document_state() {
        let (mut app, window) = app_with_window();
        assert!(
            app.status_shows_no_document(window),
            "mockup row 1: the Start screen has no document"
        );
        app.document_state.active_project = Some(app.document_state.mint_project_id());
        assert!(app.status_shows_no_document(window));
        let shown = crate::layout_probe::lay_out_texts(
            app.view_status_bar(window),
            iced::Size::new(1200.0, 40.0),
        );
        assert!(shown.iter().any(|t| t.text.contains("Panels")));
        for gone in ["Grid", "Snap", "%"] {
            assert!(!shown.iter().any(|t| t.text.contains(gone)), "{gone}");
        }
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "a.snxsch".into(),
            path: "a.snxsch".into(),
            project_id: None,
            kind: crate::app::TabKind::Schematic,
        });
        app.document_state.active_tab = 0;
        assert!(!app.status_shows_no_document(window));
    }

    /// Mockup row 63: on a footprint tab the status bar reads the step the
    /// grid picker marks as active.
    #[test]
    fn a_footprint_tab_reads_the_step_its_picker_marks() {
        let (mut app, window) = app_with_window();
        let path = open_footprint_tab(&mut app);
        let editor = app
            .document_state
            .footprint_editors
            .get_mut(&path)
            .expect("the footprint is open");
        editor.gui.state.snap_options.grid_step_mm = 0.5;
        assert_ne!(app.ui_state.grid_size_mm, 0.5);
        assert_eq!(app.status_grid(window).size_mm, 0.5);
    }

    /// An empty footprint `f.snxfpt` open in the active tab.
    fn open_footprint_tab(app: &mut Signex) -> std::path::PathBuf {
        let path = std::path::PathBuf::from("f.snxfpt");
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "f".into(),
            path: path.clone(),
            project_id: None,
            kind: crate::app::TabKind::FootprintEditor(path.clone()),
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        let file =
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("f"));
        let editor = crate::app::FootprintDocument::new(path.clone(), file);
        app.document_state
            .footprint_editors
            .insert(path.clone(), editor);
        path
    }

    /// Where `window`'s bar draws the Grid read-out's text.
    fn grid_text_x(app: &Signex, window: iced::window::Id) -> f32 {
        crate::layout_probe::lay_out_texts(
            app.view_status_bar(window),
            iced::Size::new(1200.0, 40.0),
        )
        .into_iter()
        .find(|t| t.text.contains("Grid"))
        .expect("the Grid read-out is drawn")
        .bounds
        .x
    }

    /// Mockup row 63: on a footprint tab the Grid read-out starts with the
    /// grid glyph, so its text sits a glyph further right than on a sheet;
    /// its caret opens the step list on that footprint.
    #[test]
    fn a_footprint_grid_read_out_has_a_glyph_and_its_caret_opens_the_steps() {
        let (mut app, window) = app_with_window();
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "a.snxsch".into(),
            path: "a.snxsch".into(),
            project_id: None,
            kind: crate::app::TabKind::Schematic,
        });
        app.document_state.active_tab = 0;
        let sheet_x = grid_text_x(&app, window);
        let path = open_footprint_tab(&mut app);
        assert!(app.status_shows_footprint(window));
        let glyph = crate::styles::TypeScale::DEFAULT.body;
        let footprint_x = grid_text_x(&app, window);
        assert!(
            footprint_x >= sheet_x + glyph,
            "no grid glyph: sheet {sheet_x}, footprint {footprint_x}"
        );
        assert!(app.interaction_state.grid_picker.is_none());
        let caret = StatusBarRequest::GridCaretClicked { window: None };
        let _ = app.update(Signex::status_bar_message(window, None, caret));
        assert_eq!(
            app.interaction_state
                .grid_picker
                .as_ref()
                .map(|p| p.target.clone()),
            Some(path)
        );
    }

    /// Mockup row 63: the step list the caret opens is drawn above the
    /// status bar, its left edge at the Grid read-out; the key's list still
    /// opens at the pointer.
    #[test]
    fn the_carets_step_list_is_drawn_above_the_bar() {
        let (mut app, window) = app_with_window();
        let size = iced::Size::new(1400.0, 1400.0);
        app.ui_state.window_size = (size.width, size.height);
        open_footprint_tab(&mut app);
        let tokens = &app.document_view.panel_ctx.tokens;
        let bar_h = crate::status_bar::status_bar_height(tokens);
        let card_bottom = size.height - bar_h - crate::status_bar::POPUP_GAP;
        // The click lands on the caret, inside the bar.
        let readout_x = crate::status_bar::grid_readout_x();
        app.interaction_state.last_mouse_pos = (readout_x + bar_h, size.height - bar_h / 2.0);
        let caret = StatusBarRequest::GridCaretClicked { window: None };
        let _ = app.update(Signex::status_bar_message(window, None, caret));
        let mut overlay = app.grid_picker_overlay(window);
        assert_eq!(overlay.len(), 2, "backdrop and menu");
        let texts = crate::layout_probe::lay_out_texts(overlay.remove(1), size);
        assert!(!texts.is_empty(), "the step list is drawn");
        let bottom = texts
            .iter()
            .map(|t| t.bounds.y + t.bounds.height)
            .fold(f32::MIN, f32::max);
        let left = texts.iter().map(|t| t.bounds.x).fold(f32::MAX, f32::min);
        assert!(
            bottom <= card_bottom,
            "rows reach {bottom}, card ends at {card_bottom}"
        );
        assert!(left >= readout_x, "left {left}");
        let picker = app.interaction_state.grid_picker.as_ref().expect("open");
        assert!(picker.opens_upward);
        assert_eq!(picker.y, card_bottom);
        // The drawn overlay borrows the app; release it before the next update.
        drop(overlay);

        let _ = app.update(Message::Ui(UiMsg::GridPickerClose));
        app.interaction_state.last_mouse_pos = (300.0, 200.0);
        let _ = app.update(Message::Ui(UiMsg::GridPickerOpen));
        let picker = app.interaction_state.grid_picker.as_ref().expect("open");
        assert!(!picker.opens_upward, "the key's list opens at the pointer");
        assert_eq!((picker.x, picker.y), (300.0, 200.0));
    }

    /// A right-click on the Grid read-out opens the popover over the window
    /// that asked and closes the panel list; a second one closes it.
    #[test]
    fn a_right_click_on_the_grid_read_out_toggles_the_popover() {
        let (mut app, window) = app_with_window();
        app.ui_state.panel_list_open = true;
        let _ = app.update(right_click(window));
        assert_eq!(
            app.ui_state.grid_snap_popover.as_deref().map(|p| p.window),
            Some(window)
        );
        assert!(
            !app.ui_state.panel_list_open,
            "one status-bar popover at a time"
        );
        let _ = app.update(right_click(window));
        assert!(app.ui_state.grid_snap_popover.is_none());
    }

    /// Opening the panel list closes the popover; so does a press outside it.
    #[test]
    fn the_panel_list_and_a_press_outside_close_the_popover() {
        let (mut app, window) = app_with_window();
        let _ = app.update(right_click(window));
        let _ = app.update(Message::Overlay(OverlayMsg::TogglePanelList));
        assert!(app.ui_state.grid_snap_popover.is_none());
        assert!(app.ui_state.panel_list_open);
        let _ = app.update(Message::Overlay(OverlayMsg::TogglePanelList));
        let _ = app.update(right_click(window));
        let _ = app.update(Message::Overlay(OverlayMsg::GridSnapPopoverDismissed));
        assert!(app.ui_state.grid_snap_popover.is_none());
    }

    /// The popover's switches and Pitch picks change the settings the
    /// Document Options ▸ General rows show, through the same messages.
    #[test]
    fn the_popover_changes_the_document_options_settings() {
        let (mut app, _window) = app_with_window();
        let message = grid_popover_message(GridPopoverEvent::SettingChanged(PanelMsg::ToggleGrid));
        assert!(matches!(
            message,
            Message::Dock(crate::dock::DockMessage::Panel(PanelMsg::ToggleGrid))
        ));
        let visible = app.ui_state.grid_visible;
        let _ = app.update(message);
        assert_eq!(app.ui_state.grid_visible, !visible);

        let hotspots = app.ui_state.snap_hotspots;
        let _ = app.update(grid_popover_message(GridPopoverEvent::SettingChanged(
            PanelMsg::ToggleSnapHotspots,
        )));
        assert_eq!(app.ui_state.snap_hotspots, !hotspots);
        assert_eq!(app.document_view.panel_ctx.snap_hotspots, !hotspots);

        let _ = app.update(grid_popover_message(GridPopoverEvent::SettingChanged(
            PanelMsg::SetVisibleGridSize(5.08),
        )));
        assert!((app.ui_state.visible_grid_mm - 5.08).abs() < f32::EPSILON);
        assert!((app.document_view.panel_ctx.visible_grid_mm - 5.08).abs() < f32::EPSILON);
    }

    /// A pitch typed in the popover waits in the panel context (the Document
    /// Options row's draft); Enter applies it through the grid-size message,
    /// and text the snap limits refuse stays, marked, with the pitch kept.
    #[test]
    fn a_typed_pitch_applies_on_enter_through_the_grid_size_path() {
        use crate::panels::{DocGridField, DocGridMsg};
        let (mut app, _window) = app_with_window();
        app.ui_state.unit = signex_types::coord::Unit::Mm;
        let doc_grid =
            |msg| grid_popover_message(GridPopoverEvent::SettingChanged(PanelMsg::DocGrid(msg)));
        let _ = app.update(doc_grid(DocGridMsg::DraftChanged(
            DocGridField::Snap,
            "abc".into(),
        )));
        let before = app.ui_state.grid_size_mm;
        let _ = app.update(doc_grid(DocGridMsg::DraftSubmitted(DocGridField::Snap)));
        assert_eq!(
            app.ui_state.grid_size_mm, before,
            "a refused pitch changes nothing"
        );
        assert_eq!(
            app.document_view.panel_ctx.snap_grid_draft.as_deref(),
            Some("abc")
        );

        let _ = app.update(doc_grid(DocGridMsg::DraftChanged(
            DocGridField::Snap,
            "0.5".into(),
        )));
        let _ = app.update(doc_grid(DocGridMsg::DraftSubmitted(DocGridField::Snap)));
        assert!((app.ui_state.grid_size_mm - 0.5).abs() < 1e-6);
        assert!((app.document_view.panel_ctx.grid_size_mm - 0.5).abs() < 1e-6);
        assert!(app.document_view.panel_ctx.snap_grid_draft.is_none());
    }

    /// A hover on a Pitch row lights its callout through the popover state.
    #[test]
    fn a_pitch_row_hover_reaches_the_popover() {
        let (mut app, window) = app_with_window();
        let _ = app.update(right_click(window));
        let field = FieldId::new("grid-snap.visible-pitch");
        let _ = app.update(grid_popover_message(GridPopoverEvent::PreviewHovered(
            IllustrationMsg::FieldHovered(field.clone()),
        )));
        let popover = app.ui_state.grid_snap_popover.as_deref().expect("open");
        assert!(popover.hover.is_field_highlighted(&field));
    }

    /// The popover paints only over the window that opened it, and only
    /// while that window shows a sheet (a board's grids are not in it).
    #[test]
    fn the_popover_paints_only_over_its_own_sheet_window() {
        let (mut app, window) = app_with_window();
        let _ = app.update(right_click(window));
        assert!(
            app.grid_snap_popover_overlay(iced::window::Id::unique())
                .is_empty()
        );
        if app.status_sheet_tab(window).is_none() {
            assert!(app.grid_snap_popover_overlay(window).is_empty());
        } else {
            assert!(!app.grid_snap_popover_overlay(window).is_empty());
        }
    }

    fn next_document_tab(app: &mut Signex) {
        let command = crate::keymap::AppCommandId::new("next_document_tab").expect("id");
        let message = crate::app::command::bridge::core_to_message(
            &command,
            &crate::app::command::CommandArgs::none(),
        )
        .expect("the command resolves");
        let _ = app.update(message);
    }

    /// Ctrl+Tab from the sheet to a board closes the popover: the next Esc
    /// resets the board's tool instead of closing a popover that no longer
    /// paints, and going back to the sheet does not bring it back.
    #[test]
    fn switching_to_a_board_closes_the_popover_and_esc_resets_the_tool() {
        let (mut app, window) = app_with_window();
        // The first-run tour opens on a fresh app and would take the Esc.
        app.ui_state.first_run_tour_open = false;
        for (name, kind) in [
            ("a.snxsch", crate::app::TabKind::Schematic),
            ("b.snxpcb", crate::app::TabKind::Pcb),
        ] {
            app.document_state
                .tabs
                .push(crate::test_adapter::boardless_tab(name, name, kind));
        }
        app.document_state.active_tab = 0;
        let _ = app.update(right_click(window));
        assert!(app.grid_snap_popover_shown(), "open over the sheet");
        assert!(
            app.escape_overlay_message().is_some(),
            "Esc closes it first"
        );

        next_document_tab(&mut app);
        assert_eq!(app.document_state.active_tab, 1);
        assert!(app.ui_state.grid_snap_popover.is_none());
        app.interaction_state.current_tool = crate::app::Tool::Wire;
        let _ = app.update(Message::Input(crate::app::InputMsg::EscapePressed {
            window: Some(window),
        }));
        assert_eq!(app.interaction_state.current_tool, crate::app::Tool::Select);

        next_document_tab(&mut app);
        assert_eq!(app.document_state.active_tab, 0);
        assert!(app.ui_state.grid_snap_popover.is_none(), "it stays closed");
    }

    /// Closing the undocked sheet window the popover was opened in closes
    /// the popover with it: nothing is left to take a later Esc.
    #[test]
    fn closing_the_popovers_window_closes_the_popover() {
        let (mut app, _main) = app_with_window();
        let path = std::path::PathBuf::from("a.snxsch");
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "a.snxsch".into(),
            path: path.clone(),
            project_id: None,
            kind: crate::app::TabKind::Schematic,
        });
        let window = iced::window::Id::unique();
        app.ui_state.windows.insert(
            window,
            crate::app::state::WindowKind::UndockedTab {
                path,
                title: String::new(),
            },
        );
        let _ = app.update(right_click(window));
        assert!(
            app.grid_snap_popover_shown(),
            "open over the undocked sheet"
        );

        let _ = app.update(Message::Window(
            crate::app::WindowMsg::SecondaryWindowClosed(window),
        ));
        assert!(app.ui_state.grid_snap_popover.is_none());
    }

    /// A popover whose window no longer shows a sheet claims no Esc, however
    /// it got there.
    #[test]
    fn a_popover_that_does_not_paint_claims_no_escape() {
        let (mut app, window) = app_with_window();
        // The first-run tour opens on a fresh app and would take the Esc.
        app.ui_state.first_run_tour_open = false;
        let _ = app.update(right_click(window));
        assert!(app.ui_state.grid_snap_popover.is_some());
        assert!(!app.grid_snap_popover_shown(), "no sheet in the window");
        assert!(app.escape_overlay_message().is_none());
    }
}
