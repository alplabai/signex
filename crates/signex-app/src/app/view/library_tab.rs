//! The library tabs' surfaces (Component Preview, symbol and footprint
//! editors, Library Browser) for one tab, so the main window's active tab,
//! an undocked window and an unfocused tile pane (#2249) draw them alike.

use iced::widget::{column, container, stack};
use iced::{Element, Length, Widget as _};

use crate::app::{Message, Signex, TabInfo};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

impl Signex {
    /// The surface of `tab` in `window_id` when it is a library tab, `None`
    /// for any other kind. A Component Preview draws here in the main window
    /// only (`in_main`); its own window draws it through
    /// `WindowKind::ComponentEditor`.
    pub(in crate::app::view) fn view_library_tab<'a>(
        &'a self,
        tab: &'a TabInfo,
        window_id: iced::window::Id,
        in_main: bool,
    ) -> Option<Element<'a, Message>> {
        view_library_tab(self, tab, window_id, in_main)
    }
}

fn view_library_tab<'a>(
    app: &'a Signex,
    tab: &'a TabInfo,
    window_id: iced::window::Id,
    in_main: bool,
) -> Option<Element<'a, Message>> {
    let tokens = &app.document_view.panel_ctx.tokens;
    if in_main && let Some(editor_id) = tab.kind.as_component_editor() {
        let address = crate::library::state::EditorAddress::new(
            editor_id.library_path.clone(),
            editor_id.table.clone(),
            editor_id.row_id,
        );
        return Some(if let Some(editor) = app.row_editor(&address) {
            crate::library::editor::view(
                editor,
                &app.library,
                tokens,
                &app.document_view.panel_ctx.canvas_colors,
                app.sheet_grid(),
                app.ui_state.device_px_per_logical_px(window_id),
                address,
                &app.ui_state.i18n,
            )
            .map(Message::Library)
            .boxed()
        } else {
            container(
                column![
                    // raw: a fallback of the component editor, which
                    // moves with the editors (#2060).
                    signex_widgets::text(signex_widgets::raw(
                        "Component Editor — state not yet loaded"
                    ))
                    .size(TS.title)
                    .color(crate::styles::ti(tokens.text_secondary)),
                ]
                .spacing(SP.s)
                .align_x(iced::Alignment::Center),
            )
            .center(Length::Fill)
            .style(crate::styles::panel_region(tokens))
            .boxed()
        });
    }
    // Standalone primitive editor and Library Browser tabs (#1818).
    // Lookup is path-keyed via `DocumentState.symbol_editors` /
    // `footprint_editors` and `LibraryState.library_browsers`.
    if let Some(path) = tab.kind.as_symbol_editor()
        && let Some(editor) = app.document_state.symbol_editors.get(path)
    {
        // Every editor opened from one library shares its grid, unit and
        // background, as the status bar does.
        let display = app.symbol_display(path);
        // Only the active tab of the main window edge-pans (#2872).
        let active = app
            .document_state
            .tabs
            .get(app.document_state.active_tab)
            .is_some_and(|shown| shown.path == tab.path);
        let edge_pan = (in_main && active).then_some(&app.interaction_state.symbol_edge_pan);
        return Some(
            crate::library::editor::standalone::view_symbol(
                editor,
                &app.document_view.panel_ctx,
                display,
                path,
                app.ui_state.device_px_per_logical_px(window_id),
                edge_pan,
                &app.ui_state.image_cache,
            )
            .map(Message::Library)
            .boxed(),
        );
    }
    if let Some(path) = tab.kind.as_footprint_editor()
        && let Some(editor) = app.document_state.footprint_editors.get(path)
    {
        let surface = crate::library::editor::standalone::view_footprint(
            editor,
            tokens,
            app.ui_state.active_bar_size,
            &app.ui_state.i18n,
            app.shows_footprint_layer_strip(window_id),
            &app.document_view.panel_ctx.ui_font_name,
            app.library.mirror_cards.get(path),
            app.ui_state.grid_visible,
        )
        .map(Message::Library)
        .boxed();
        // Over everything: the sketch waits for Import or Cancel of its
        // Import DXF card (mockup row 219, #2818).
        let Some(dialog) = app.interaction_state.footprint_dxf_dialogs.get(path) else {
            return Some(surface);
        };
        // Its buttons name this footprint, so they act on it in an
        // undocked window too, whatever the main window shows.
        let target = crate::app::state::DxfSketchTarget::Footprint(path.clone());
        let card = super::board_sketch_dxf::overlay(&target, dialog, tokens, &app.ui_state.i18n);
        return Some(stack![surface, card].boxed());
    }
    let path = tab.kind.as_library_browser()?;
    Some(match app.library.library_browsers.get(path) {
        Some(browser) => {
            let look = crate::library::browser::PreviewLook {
                canvas_colors: app.document_view.panel_ctx.canvas_colors,
                grid: app.sheet_grid(),
                device_px_per_logical_px: app.ui_state.device_px_per_logical_px(window_id),
            };
            let (library, i18n) = (&app.library, &app.ui_state.i18n);
            // As the tab narrows the preview, then the sidebar, give way
            // (#2701); under the smallest supported width the tab scrolls
            // sideways inside its frame (mockup row 118).
            crate::library::editor::kit::sideways_frame(
                crate::library::browser::MIN_BROWSER_W,
                tokens,
                move |width| {
                    crate::library::browser::view_at(
                        width, path, library, browser, tokens, i18n, look,
                    )
                },
            )
            .map(Message::Library)
            .boxed()
        }
        // The browser-state map out of step with the tabs: keep the tab
        // renderable rather than crashing.
        None => container(
            // raw: a fallback of the Library Browser, which moves
            // with the library views (#2060).
            signex_widgets::text(signex_widgets::raw(
                "Library Browser — state not yet loaded",
            ))
            .size(TS.title)
            .color(crate::styles::ti(tokens.text_secondary)),
        )
        .center(Length::Fill)
        .style(crate::styles::panel_region(tokens))
        .boxed(),
    })
}
