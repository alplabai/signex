//! The status bar's cursor X/Y and zoom readouts: each window asks the
//! canvas it is showing, never a stored copy that another canvas wrote
//! (#1789). The board counters' readout lives in `board_status` (#2460).

use std::path::{Path, PathBuf};

use signex_types::coord::Unit;

use super::super::super::*;
use crate::library::state::LibraryDisplaySettings;

mod board_status;

/// The grid and unit a window's status bar shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StatusGrid {
    pub visible: bool,
    pub size_mm: f32,
    pub unit: Unit,
    /// On a board: the grid in effect is one of its extra grids.
    pub extra: bool,
}

/// The surface a window's canvas area is showing.
enum Surface<'a> {
    SymbolEditor(&'a SymbolDocument),
    FootprintEditor(&'a FootprintDocument),
    /// A Component Preview, Library Browser or Project tab: it has no camera
    /// of its own, so it has no zoom or cursor to report (#1818).
    NoCamera,
    /// A full-window surface covers the window (#4109): the zoom and cursor
    /// are the ones it says of its own view, else the no-camera values.
    Extension(Option<crate::extension::StatusReadout>),
    Pcb,
    Schematic,
}

/// What the zoom readout shows over a surface without a camera.
const NO_CAMERA_ZOOM_PERCENT: f64 = 100.0;

impl Signex {
    /// What `window_id` shows, by the tab it shows: the main window's active
    /// tab, or an undocked window's own tab. A schematic or PCB tab, or a
    /// window with no tab, reads its own schematic or PCB canvas.
    fn status_surface(&self, window_id: iced::window::Id) -> Surface<'_> {
        status_surface(self, window_id)
    }

    /// The symbol editor `window_id` is showing, if it shows one.
    pub(crate) fn status_symbol_editor(
        &self,
        window_id: iced::window::Id,
    ) -> Option<&SymbolDocument> {
        status_symbol_editor(self, window_id)
    }

    /// The footprint editor `window_id` is showing, if it shows one.
    pub(crate) fn status_footprint_editor(
        &self,
        window_id: iced::window::Id,
    ) -> Option<&FootprintDocument> {
        status_footprint_editor(self, window_id)
    }

    /// Whether the footprint tab in `window_id` draws its own layer strip:
    /// where the Layers panel cannot reach it, in an undocked window (the
    /// panel follows the main window's tab) or a layout without the panel.
    pub(crate) fn shows_footprint_layer_strip(&self, window_id: iced::window::Id) -> bool {
        shows_footprint_layer_strip(self, window_id)
    }

    /// The file of the symbol tab `window_id` is showing: its status bar's
    /// Grid and unit buttons drive that symbol's library.
    pub fn status_symbol_path(&self, window_id: iced::window::Id) -> Option<PathBuf> {
        status_symbol_path(self, window_id)
    }

    /// Whether `window_id` shows a footprint tab: its Grid read-out opens
    /// the grid step list (mockup row 63).
    pub(crate) fn status_shows_footprint(&self, window_id: iced::window::Id) -> bool {
        status_shows_footprint(self, window_id)
    }

    /// Where the step list opened from the Grid caret of `window`'s bar
    /// goes (the main window's when `None`): its left edge at the Grid
    /// read-out, its bottom just above the status bar (mockup row 63).
    pub(crate) fn grid_caret_anchor(&self, window: Option<iced::window::Id>) -> (f32, f32) {
        grid_caret_anchor(self, window)
    }

    /// The Document Options of the library holding the symbol at `path`;
    /// a lone file, outside any open library, gets the defaults.
    pub(crate) fn symbol_display(&self, path: &Path) -> LibraryDisplaySettings {
        symbol_display(self, path)
    }

    /// The grid and unit the status bar of `window_id` shows: a symbol
    /// tab's library settings, a footprint tab's step (the one its grid
    /// picker marks, mockup row 63), the grid in effect on a board, or the
    /// app-wide ones.
    pub fn status_grid(&self, window_id: iced::window::Id) -> StatusGrid {
        status_grid(self, window_id)
    }

    /// The grid was shown or hidden: every footprint canvas, the board
    /// sketch's included, repaints its cached backdrop so it agrees with
    /// the Grid read-out (#2801). Clearing a canvas cache writes no
    /// document, so the editors are only read.
    pub(crate) fn repaint_footprint_backdrops(&self) {
        repaint_footprint_backdrops(self)
    }

    /// The tool the status bar of `window_id` names.
    pub fn status_tool(&self, window_id: iced::window::Id) -> String {
        status_tool(self, window_id)
    }

    /// What a full-window surface covering `window_id` puts on its status
    /// bar, written out (#4109); `None` while no surface covers it.
    pub(crate) fn status_extension(
        &self,
        window_id: iced::window::Id,
    ) -> Option<crate::status_bar::ExtensionReadout> {
        status_extension(self, window_id)
    }

    /// The zoom, in percent, of the canvas `window_id` is showing.
    pub(crate) fn status_zoom(&self, window_id: iced::window::Id) -> f64 {
        status_zoom(self, window_id)
    }

    /// The cursor's position in mm over the canvas `window_id` is showing.
    /// On a schematic sheet Y is shown from the sheet's page origin (#2034);
    /// on a board, from the board origin with Y up (#2384).
    /// A library editor that has not seen the cursor reads the origin, as the
    /// app does before the first hover.
    pub(crate) fn status_cursor(&self, window_id: iced::window::Id) -> (f64, f64) {
        status_cursor(self, window_id)
    }
}

/// What the full-window surface on screen says of its own view, if one
/// covers `window_id` (the main window): `Some(None)` is a surface that says
/// nothing; `None` is no surface.
fn surface_status_readout(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<Option<crate::extension::StatusReadout>> {
    if app.ui_state.main_window_id != Some(window_id) {
        return None;
    }
    let kind = app.full_window_surface()?;
    let ctx = &app.document_view.panel_ctx;
    let now = app.extensions.agent_connections();
    let cx = crate::extension::ViewContext::new(&ctx.tokens, &ctx.i18n, now)
        .with_documents(crate::extension::DocumentReader::of(app))
        .with_text_scale(ctx.text_scale);
    Some(app.extensions.status_readout_full_window(kind, cx))
}

fn status_surface(app: &Signex, window_id: iced::window::Id) -> Surface<'_> {
    if let Some(readout) = surface_status_readout(app, window_id) {
        return Surface::Extension(readout);
    }
    let docs = &app.document_state;
    if let Some(tab) = docs.tab_shown_in_window(window_id, &app.ui_state) {
        if tab.kind.as_component_editor().is_some()
            || tab.kind.as_library_browser().is_some()
            || tab.kind.is_project_page()
            || tab.kind.is_gerber_viewer()
            || tab.kind.is_output_job()
            || tab.kind.is_block_diagram()
        {
            return Surface::NoCamera;
        }
        if let Some(editor) = tab
            .kind
            .as_symbol_editor()
            .and_then(|path| docs.symbol_editors.get(path))
        {
            return Surface::SymbolEditor(editor);
        }
        if let Some(editor) = tab
            .kind
            .as_footprint_editor()
            .and_then(|path| docs.footprint_editors.get(path))
        {
            return Surface::FootprintEditor(editor);
        }
    }
    if app.pcb_for_window(window_id).is_some() {
        Surface::Pcb
    } else {
        Surface::Schematic
    }
}

fn status_extension(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<crate::status_bar::ExtensionReadout> {
    let Surface::Extension(readout) = app.status_surface(window_id) else {
        return None;
    };
    let readout = readout.unwrap_or_default();
    let i18n = &app.ui_state.i18n;
    Some(crate::status_bar::ExtensionReadout {
        left: readout.left.as_ref().map(|text| text.render(i18n)),
        right: readout.right.as_ref().map(|text| text.render(i18n)),
        has_cursor: readout.cursor_mm.is_some(),
        has_zoom: readout.zoom_percent.is_some(),
    })
}

fn status_symbol_editor(app: &Signex, window_id: iced::window::Id) -> Option<&SymbolDocument> {
    match app.status_surface(window_id) {
        Surface::SymbolEditor(editor) => Some(editor),
        _ => None,
    }
}

fn status_footprint_editor(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<&FootprintDocument> {
    match app.status_surface(window_id) {
        Surface::FootprintEditor(editor) => Some(editor),
        _ => None,
    }
}

fn shows_footprint_layer_strip(app: &Signex, window_id: iced::window::Id) -> bool {
    app.ui_state.main_window_id != Some(window_id)
        || app
            .document_view
            .dock
            .locate(crate::panels::PanelKind::Layers)
            .is_none()
}

fn status_symbol_path(app: &Signex, window_id: iced::window::Id) -> Option<PathBuf> {
    app.status_symbol_editor(window_id)
        .map(|editor| editor.path.clone())
}

fn status_shows_footprint(app: &Signex, window_id: iced::window::Id) -> bool {
    matches!(app.status_surface(window_id), Surface::FootprintEditor(_))
}

fn grid_caret_anchor(app: &Signex, window: Option<iced::window::Id>) -> (f32, f32) {
    let ui = &app.ui_state;
    let (_, height) = window.map_or(ui.window_size, |window| ui.size_of_window(window));
    let status_h = crate::status_bar::status_bar_height(&app.document_view.panel_ctx.tokens);
    (
        crate::status_bar::grid_readout_x(),
        height - status_h - crate::status_bar::POPUP_GAP,
    )
}

fn symbol_display(app: &Signex, path: &Path) -> LibraryDisplaySettings {
    app.library
        .containing_library_with(path, app.identity_fold_for(path))
        .map(|lib| lib.display)
        .unwrap_or_default()
}

fn status_grid(app: &Signex, window_id: iced::window::Id) -> StatusGrid {
    let ui = &app.ui_state;
    match app.status_surface(window_id) {
        Surface::SymbolEditor(editor) => {
            let display = app.symbol_display(&editor.path);
            return StatusGrid {
                visible: display.grid_visible,
                size_mm: display.grid_size_mm,
                unit: display.unit,
                extra: false,
            };
        }
        Surface::FootprintEditor(editor) => {
            return StatusGrid {
                visible: ui.grid_visible,
                size_mm: editor.gui.state.snap_options.grid_step_mm as f32,
                unit: ui.unit,
                extra: false,
            };
        }
        Surface::NoCamera | Surface::Extension(_) | Surface::Pcb | Surface::Schematic => {}
    }
    let owner = (ui.main_window_id != Some(window_id)).then_some(window_id);
    let (size_mm, extra) =
        app.status_board_target(window_id)
            .map_or((ui.grid_size_mm, false), |(path, board)| {
                let what = app.pcb_grid_use(&path, owner);
                let extra = board.options.grids.iter().any(|g| g.applies_to(what));
                let step = signex_engine::pcb::placement::grid_for(board, what).step_mm;
                (step as f32, extra)
            });
    StatusGrid {
        visible: ui.grid_visible,
        size_mm,
        unit: ui.unit,
        extra,
    }
}

fn repaint_footprint_backdrops(app: &Signex) {
    for editor in app.document_state.footprint_editors.values() {
        editor.gui.canvas_cache.clear();
    }
    if let Some(session) = app.interaction_state.board_sketch.as_ref() {
        session.editor.gui.canvas_cache.clear();
    }
}

fn status_tool(app: &Signex, window_id: iced::window::Id) -> String {
    match app.status_surface(window_id) {
        Surface::SymbolEditor(editor) => editor.gui.tool.label().to_string(),
        _ => app.interaction_state.current_tool.to_string(),
    }
}

fn status_zoom(app: &Signex, window_id: iced::window::Id) -> f64 {
    match app.status_surface(window_id) {
        Surface::SymbolEditor(editor) => editor.gui.camera.zoom_percent(),
        Surface::FootprintEditor(editor) => editor.gui.state.zoom_percent(),
        Surface::NoCamera => NO_CAMERA_ZOOM_PERCENT,
        Surface::Extension(readout) => readout
            .and_then(|readout| readout.zoom_percent)
            .unwrap_or(NO_CAMERA_ZOOM_PERCENT),
        Surface::Pcb => app
            .interaction_state
            .pcb_canvas_for_window(window_id)
            .zoom_percent(),
        Surface::Schematic => app
            .interaction_state
            .canvas_for_window(window_id)
            .zoom_percent(),
    }
}

fn status_cursor(app: &Signex, window_id: iced::window::Id) -> (f64, f64) {
    let (x, y) = (app.ui_state.cursor_x, app.ui_state.cursor_y);
    match app.status_surface(window_id) {
        Surface::SymbolEditor(editor) => editor.gui.cursor_mm.unwrap_or_default(),
        Surface::FootprintEditor(editor) => editor.gui.state.cursor_mm.unwrap_or_default(),
        Surface::NoCamera => (0.0, 0.0),
        Surface::Extension(readout) => readout
            .and_then(|readout| readout.cursor_mm)
            .unwrap_or((0.0, 0.0)),
        // On a board, from its origin with Y up (#2384).
        Surface::Pcb => app.pcb_for_window(window_id).map_or((x, y), |board| {
            // The sketch canvas keeps its own cursor (main window only).
            let (x, y) = app
                .board_sketch_in_view()
                .filter(|_| app.ui_state.main_window_id == Some(window_id))
                .and_then(|session| session.editor.gui.state.cursor_mm)
                .unwrap_or((x, y));
            let shown = board
                .options
                .origin
                .to_user(signex_types::pcb::Point::new(x, y));
            (shown.x, shown.y)
        }),
        Surface::Schematic => {
            let sheet = app
                .interaction_state
                .canvas_for_window(window_id)
                .active_snapshot();
            (x, sheet.map_or(y, |sheet| sheet.page_y(y)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::TabKind;
    use std::path::PathBuf;

    const SCHEMATIC_ZOOM: f64 = 100.0;

    /// A main window whose only tab is the standalone editor `kind`
    /// builds; the schematic canvas camera sits at its default zoom and the
    /// schematic cursor at (7, 8).
    fn app_showing(kind: fn(PathBuf) -> TabKind) -> (Signex, iced::window::Id, PathBuf) {
        let (mut app, _task) = Signex::new();
        let window = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(window);
        app.ui_state.cursor_x = 7.0;
        app.ui_state.cursor_y = 8.0;
        let path = PathBuf::from("readout.snxlib-file");
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "e".into(),
            path: path.clone(),
            project_id: None,
            kind: kind(path.clone()),
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        (app, window, path)
    }

    #[test]
    fn a_symbol_editor_tab_reads_the_editors_zoom_and_cursor() {
        let (mut app, window, path) = app_showing(TabKind::SymbolEditor);
        let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("s"));
        let mut editor = SymbolDocument::new(path.clone(), file);
        editor.gui.camera.scale *= 2.5;
        editor.gui.cursor_mm = Some((1.5, -2.5));
        app.document_state.symbol_editors.insert(path, editor);

        assert_eq!(app.status_zoom(window), SCHEMATIC_ZOOM * 2.5);
        assert_eq!(app.status_cursor(window), (1.5, -2.5));
    }

    #[test]
    fn a_footprint_editor_tab_reads_the_editors_zoom_and_cursor() {
        let (mut app, window, path) = app_showing(TabKind::FootprintEditor);
        let file =
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("f"));
        let mut editor = FootprintDocument::new(path.clone(), file);
        editor.gui.state.view_px_per_mm *= 3.0;
        editor.gui.state.cursor_mm = Some((4.0, 5.0));
        app.document_state.footprint_editors.insert(path, editor);

        assert_eq!(app.status_zoom(window), SCHEMATIC_ZOOM * 3.0);
        assert_eq!(app.status_cursor(window), (4.0, 5.0));
    }

    #[test]
    fn a_footprint_canvas_cursor_event_carries_its_zoom_to_the_readout() {
        let (mut app, window, path) = app_showing(TabKind::FootprintEditor);
        let file =
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("f"));
        app.document_state
            .footprint_editors
            .insert(path.clone(), FootprintDocument::new(path.clone(), file));
        let _ = app.update(Message::Library(
            crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
                path,
                msg: crate::library::messages::PrimitiveEdit::Footprint(
                    crate::library::messages::FootprintEditorMsg::CursorAt {
                        x_mm: 0.0,
                        y_mm: 0.0,
                        px_per_mm: 60.0,
                        offset_px: [0.0, 0.0],
                    },
                ),
            },
        ));

        assert_eq!(app.status_zoom(window), 200.0);
    }

    /// A main window showing a Component Preview tab while the schematic
    /// camera sits zoomed and the schematic cursor at (7, 8).
    fn app_showing_a_component_preview() -> (Signex, iced::window::Id) {
        let (mut app, window, _path) = app_showing(|_| TabKind::Schematic);
        app.interaction_state.canvas.set_viewport(viewport());
        assert!(app.interaction_state.canvas.zoom_about_centre(true, 1.5));
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "R1".into(),
            path: PathBuf::from("parts.snxlib/Resistors.tsv#1"),
            project_id: None,
            kind: TabKind::ComponentEditor(crate::app::ComponentEditorTab {
                library_path: PathBuf::from("parts.snxlib"),
                table: "Resistors".to_string(),
                row_id: signex_library::RowId::new(),
            }),
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        (app, window)
    }

    /// #1808: a Component Preview has no camera, so the readout must not
    /// show the schematic's zoom or cursor behind it.
    #[test]
    fn a_component_preview_tab_does_not_read_the_schematic_camera() {
        let (app, window) = app_showing_a_component_preview();
        assert_ne!(app.interaction_state.canvas.zoom_percent(), 100.0);
        assert_eq!(app.status_zoom(window), 100.0);
        assert_eq!(app.status_cursor(window), (0.0, 0.0));
    }

    #[test]
    fn a_window_without_an_editor_keeps_reading_the_schematic() {
        let (app, window, _path) = app_showing(|_| TabKind::Schematic);
        assert_eq!(app.status_zoom(window), SCHEMATIC_ZOOM);
        assert_eq!(app.status_cursor(window), (7.0, 8.0));
    }

    /// #2034: the status bar reads Y from the sheet's page origin; Lower
    /// Left (the default) counts up from the bottom edge of the paper.
    #[test]
    fn the_schematic_cursor_reads_y_from_the_page_origin() {
        use signex_types::schematic::{PageOrigin, SchematicSheet, SheetPageSettings};
        let (mut app, window, _path) = app_showing(|_| TabKind::Schematic);
        for (origin, y) in [
            (PageOrigin::LowerLeft, 210.0 - 8.0),
            (PageOrigin::UpperLeft, 8.0),
        ] {
            let sheet = SchematicSheet {
                paper_size: "A4".into(),
                page: SheetPageSettings {
                    origin,
                    ..Default::default()
                },
                ..Default::default()
            };
            app.interaction_state.canvas.set_render_cache(Some(
                crate::schematic_runtime::SchematicRenderCache::from_sheet(&sheet),
            ));
            assert_eq!(app.status_cursor(window), (7.0, y), "{origin:?}");
        }
    }

    fn viewport() -> iced::Rectangle {
        iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 600.0))
    }

    /// #1771 — a zoom change with no cursor event in between (a fit on the
    /// first frame) shows in the readout.
    #[test]
    fn the_readout_follows_the_camera_without_any_cursor_event() {
        let (app, window, _path) = app_showing(|_| TabKind::Schematic);
        let before = app.status_zoom(window);
        app.interaction_state.canvas.set_viewport(viewport());

        assert!(app.interaction_state.canvas.zoom_about_centre(true, 1.5));

        let after = app.status_zoom(window);
        assert!(after > before + 1.0, "{before} -> {after}");
    }

    /// #1771 — an undocked schematic window's readout follows its own
    /// camera, not the main window's, and each window keeps its own PCB
    /// camera to read.
    #[test]
    fn an_undocked_window_reads_its_own_camera() {
        let (mut app, main, _path) = app_showing(|_| TabKind::Schematic);
        let sch_window = iced::window::Id::unique();
        let pcb_window = iced::window::Id::unique();
        let sch = crate::canvas::CanvasSlot::new();
        sch.set_viewport(viewport());
        sch.zoom_about_centre(true, 1.5);
        let pcb = crate::pcb_canvas::PcbCanvas::new();
        pcb.set_viewport(viewport());
        pcb.zoom_about_centre(false, 1.5);
        app.interaction_state.canvases.insert(sch_window, sch);
        app.interaction_state.pcb_canvases.insert(pcb_window, pcb);

        let main_zoom = app.status_zoom(main);
        let own_sch = app.status_zoom(sch_window);
        let interaction = &app.interaction_state;
        let main_pcb = interaction.pcb_canvas_for_window(main).zoom_percent();
        let own_pcb = interaction.pcb_canvas_for_window(pcb_window).zoom_percent();

        assert_eq!(main_zoom, SCHEMATIC_ZOOM);
        assert!(own_sch > main_zoom + 1.0, "{own_sch} vs {main_zoom}");
        assert!(own_pcb < main_pcb - 1.0, "{own_pcb} vs {main_pcb}");
    }
}
