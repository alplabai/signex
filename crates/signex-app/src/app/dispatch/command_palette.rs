//! Command palette dispatch — open/close, query updates, execute.

use iced::Task;
use iced::widget::operation;

use super::super::*;
use crate::app::command_palette::{
    COMMAND_PALETTE_INPUT_ID, COMMAND_PALETTE_WINDOW_INPUT_ID, CommandAction, CommandEntry,
    MAX_RESULTS, build_catalog, catalog_stamp, group_for_display, rank_results_in,
};
use crate::app::handlers::canvas::{AfterOpen, SheetOpen};
use crate::app::sheet_in_view::engine_in_view;

impl Signex {
    pub(super) fn dispatch_command_palette_message(
        &mut self,
        message: CommandPaletteMsg,
    ) -> Task<Message> {
        dispatch_command_palette_message(self, message)
    }

    fn change_palette_query(&mut self, query: String) -> Task<Message> {
        change_palette_query(self, query)
    }

    fn open_command_palette(&mut self) -> Task<Message> {
        open_command_palette(self)
    }

    /// Rebuild the catalog and rank it against the live query, keeping the
    /// top [`MAX_RESULTS`] for the dropdown to render.
    pub(in crate::app) fn refresh_command_palette_results(&mut self) {
        refresh_command_palette_results(self)
    }

    /// Re-rank the open palette when the symbols or files behind its rows
    /// changed since the list was built, so Enter never runs a row the user
    /// is not looking at.
    pub(in crate::app) fn refresh_command_palette_if_stale(&mut self) {
        refresh_command_palette_if_stale(self)
    }

    fn move_command_palette_selection(&mut self, delta: i32) {
        move_command_palette_selection(self, delta)
    }

    fn execute_command_palette_selected(&mut self) -> Task<Message> {
        execute_command_palette_selected(self)
    }

    /// Open `path` at `placement` and focus the item a search row names. A
    /// row can outlive what it pointed at (a sheet closed, renamed or
    /// deleted, a symbol removed): the file is looked up by path, so a stale
    /// row never opens a different file, and a missing item opens the sheet
    /// and says so. Nothing in any document is changed.
    ///
    /// A sheet nobody holds is read on a worker; the item is selected when it
    /// arrives.
    fn reveal_in_project(
        &mut self,
        path: std::path::PathBuf,
        placement: Option<signex_types::schematic::InstancePath>,
        select: Option<signex_types::schematic::SelectedItem>,
    ) -> Task<Message> {
        reveal_in_project(self, path, placement, select)
    }

    /// Select `item` where it is now on the sheet at `path`, which is showing
    /// (not where it was when the index was built).
    pub(crate) fn reveal_item_on_active_sheet(
        &mut self,
        path: &std::path::Path,
        select: Option<signex_types::schematic::SelectedItem>,
    ) -> Task<Message> {
        reveal_item_on_active_sheet(self, path, select)
    }

    /// Resolve a placed symbol's world position from the active
    /// engine and dispatch a `FocusAt` to centre + select it. No-op
    /// when nothing matches (e.g. the symbol was deleted between
    /// catalog build and Enter press).
    fn focus_symbol_by_reference(
        &mut self,
        reference: &str,
        window: Option<iced::window::Id>,
    ) -> Task<Message> {
        focus_symbol_by_reference(self, reference, window)
    }

    /// The sheet a palette opened in `window` reads symbols from.
    fn palette_sheet_path(&self, window: Option<iced::window::Id>) -> Option<std::path::PathBuf> {
        palette_sheet_path(self, window)
    }

    /// The panel context whose placed symbols the palette lists: the window's
    /// it was opened in, else the main window's.
    pub(crate) fn palette_panel_ctx(&self) -> &crate::panels::PanelContext {
        palette_panel_ctx(self)
    }
}

fn dispatch_command_palette_message(app: &mut Signex, message: CommandPaletteMsg) -> Task<Message> {
    match message {
        CommandPaletteMsg::Open => {
            app.ui_state.command_palette.window = None;
            app.open_command_palette()
        }
        CommandPaletteMsg::OpenInWindow(window) => {
            app.ui_state.command_palette.window = app.overlay_owner(window);
            app.open_command_palette()
        }
        CommandPaletteMsg::Close => {
            app.ui_state.command_palette.open = false;
            Task::none()
        }
        CommandPaletteMsg::QueryChanged(q) => {
            // First keystroke promotes a passive (placeholder)
            // chrome bar into a live palette. The bar is the main
            // window's, so the typed query is the main window's.
            app.ui_state.command_palette.window = None;
            app.change_palette_query(q)
        }
        CommandPaletteMsg::QueryTypedInWindow(window, q) => {
            // A late keystroke for a palette that closed or moved to
            // another window is stale.
            if !app.ui_state.command_palette.open
                || app.ui_state.command_palette.window != Some(window)
            {
                return Task::none();
            }
            app.change_palette_query(q)
        }
        CommandPaletteMsg::IndexBuilt { generation, result } => {
            app.apply_palette_index(generation, &result);
            Task::none()
        }
        CommandPaletteMsg::MoveSelection(delta) => {
            app.move_command_palette_selection(delta);
            Task::none()
        }
        CommandPaletteMsg::Select(idx) => {
            app.ui_state.command_palette.selected_index = idx;
            app.execute_command_palette_selected()
        }
        CommandPaletteMsg::ExecuteSelected => app.execute_command_palette_selected(),
        CommandPaletteMsg::FieldClicked => {
            if !app.ui_state.command_palette.open || app.ui_state.command_palette.window.is_some() {
                return Task::none();
            }
            operation::focus(COMMAND_PALETTE_INPUT_ID.clone())
        }
    }
}

fn change_palette_query(app: &mut Signex, query: String) -> Task<Message> {
    app.ui_state.command_palette.query = query;
    app.ui_state.command_palette.selected_index = 0;
    app.ui_state.command_palette.open = true;
    app.refresh_command_palette_results();
    app.start_palette_index()
}

fn open_command_palette(app: &mut Signex) -> Task<Message> {
    app.ui_state.command_palette.open = true;
    app.ui_state.command_palette.selected_index = 0;
    app.refresh_command_palette_results();
    let input = if app.ui_state.command_palette.window.is_some() {
        COMMAND_PALETTE_WINDOW_INPUT_ID.clone()
    } else {
        COMMAND_PALETTE_INPUT_ID.clone()
    };
    // Focus + select-all so a fresh `Ctrl+Shift+P` can be typed
    // over without the user clearing the previous query manually.
    Task::batch([
        operation::focus(input.clone()),
        operation::text_input::select_all(input),
        // The project-wide rows come from an index built off-thread.
        app.start_palette_index(),
    ])
}

fn refresh_command_palette_results(app: &mut Signex) {
    let catalog = build_catalog(app);
    let ranked = rank_results_in(
        &app.ui_state.i18n,
        &catalog,
        &app.ui_state.command_palette.query,
    );
    let stamp = catalog_stamp(app);
    let palette = &mut app.ui_state.command_palette;
    let typed = !palette.query.trim().is_empty();
    palette.catalog_stamp = stamp;
    palette.total_matches = ranked.len();
    let mut shown: Vec<(CommandEntry, i32)> = ranked
        .iter()
        .take(MAX_RESULTS)
        .map(|&(catalog_idx, score)| (catalog[catalog_idx].clone(), score))
        .collect();
    group_for_display(&mut shown, typed);
    palette.results = shown.into_iter().map(|(entry, _)| entry).collect();
}

fn refresh_command_palette_if_stale(app: &mut Signex) {
    if !app.ui_state.command_palette.open
        || app.ui_state.command_palette.catalog_stamp == catalog_stamp(app)
    {
        return;
    }
    app.refresh_command_palette_results();
    let palette = &mut app.ui_state.command_palette;
    palette.selected_index = palette
        .selected_index
        .min(palette.results.len().saturating_sub(1));
}

fn move_command_palette_selection(app: &mut Signex, delta: i32) {
    let total = app.ui_state.command_palette.total_matches.min(MAX_RESULTS);
    if total == 0 {
        app.ui_state.command_palette.selected_index = 0;
        return;
    }
    let cur = app.ui_state.command_palette.selected_index as i32;
    // Wrap so ArrowDown past the bottom lands on the first row,
    // matching VS Code's palette.
    let next = (cur + delta).rem_euclid(total as i32);
    app.ui_state.command_palette.selected_index = next as usize;
}

fn execute_command_palette_selected(app: &mut Signex) -> Task<Message> {
    // The row the user sees and selected: the cached results, not a
    // re-rank, which can order differently once the catalog has moved.
    let Some(action) = app
        .ui_state
        .command_palette
        .results
        .get(app.ui_state.command_palette.selected_index)
        .map(|entry| entry.action.clone())
    else {
        // Empty result list — close the palette quietly.
        app.ui_state.command_palette.open = false;
        return Task::none();
    };

    // Close palette before dispatching so re-entrant updates
    // (e.g. a menu that itself opens a modal) don't fight an
    // open dropdown.
    let window = app.ui_state.command_palette.window;
    app.ui_state.command_palette.open = false;
    app.ui_state.command_palette.query.clear();
    app.ui_state.command_palette.selected_index = 0;

    match action {
        // Through the same bridge the keyboard uses. The palette
        // carries an id and never learns which `Message` it becomes
        // — Command ≠ Message (#278). An id that stopped resolving
        // between `build_catalog` and here is a no-op rather than a
        // panic; `core_to_message` logs which one and why.
        CommandAction::Command(command) => {
            app.dispatch_command(&command, crate::app::command::CommandArgs::none(), window)
        }
        CommandAction::Panel(panel) => Task::done(Message::Overlay(OverlayMsg::OpenPanel(panel))),
        CommandAction::OpenFile(path) => Task::done(Message::File(FileMsg::Opened(Some(path)))),
        CommandAction::FocusSymbol { reference } => {
            app.focus_symbol_by_reference(&reference, window)
        }
        CommandAction::Reveal {
            path,
            placement,
            select,
        } => app.reveal_in_project(path, placement, select),
        CommandAction::OpenRule {
            project,
            domain,
            rule,
        } => app.open_palette_rule(project, domain, rule),
    }
}

fn reveal_in_project(
    app: &mut Signex,
    path: std::path::PathBuf,
    placement: Option<signex_types::schematic::InstancePath>,
    select: Option<signex_types::schematic::SelectedItem>,
) -> Task<Message> {
    app.open_sheet(
        path,
        SheetOpen::at(placement).then(AfterOpen::Reveal { item: select }),
    )
}

fn reveal_item_on_active_sheet(
    app: &mut Signex,
    path: &std::path::Path,
    select: Option<signex_types::schematic::SelectedItem>,
) -> Task<Message> {
    let Some(item) = select else {
        return Task::none();
    };
    // Any kind with a point (a Messages row's Show names labels and
    // wires too, mockup row 86); a symbol's point is its position.
    let position = engine_in_view(app).and_then(|engine| engine.document().item_anchor(&item));
    let Some(position) = position else {
        crate::diagnostics::log_info(format!(
            "Search: that item is no longer on {}.",
            path.display()
        ));
        return Task::none();
    };
    app.handle_focus_at(position.x, position.y, Some(item))
}

fn focus_symbol_by_reference(
    app: &mut Signex,
    reference: &str,
    window: Option<iced::window::Id>,
) -> Task<Message> {
    // A palette opened in an undocked window offers that window's
    // symbols: they are found and focused on its sheet.
    let Some(active_path) = app.palette_sheet_path(window) else {
        return Task::none();
    };
    let Some(engine) = app.document_state.engines.get(&active_path) else {
        return Task::none();
    };
    let Some(symbol) = engine
        .document()
        .symbols
        .iter()
        .find(|s| s.reference == reference)
    else {
        return Task::none();
    };
    let (x, y) = (symbol.position.x, symbol.position.y);
    let item = signex_types::schematic::SelectedItem {
        uuid: symbol.uuid,
        kind: signex_types::schematic::SelectedKind::Symbol,
    };
    match window.filter(|w| app.is_document_window(*w)) {
        Some(window) => {
            app.run_in_window_document(window, |app| app.handle_focus_at(x, y, Some(item)))
        }
        None => Task::done(Message::Overlay(OverlayMsg::FocusAt {
            world_x: x,
            world_y: y,
            select: Some(item),
        })),
    }
}

fn palette_sheet_path(
    app: &Signex,
    window: Option<iced::window::Id>,
) -> Option<std::path::PathBuf> {
    match window.and_then(|w| app.ui_state.windows.get(&w)) {
        Some(crate::app::state::WindowKind::UndockedTab { path, .. }) => Some(path.clone()),
        _ => app.sheet_in_view().map(std::path::Path::to_path_buf),
    }
}

fn palette_panel_ctx(app: &Signex) -> &crate::panels::PanelContext {
    match app.ui_state.command_palette.window {
        Some(window) => app.panel_ctx_for(window),
        None => &app.document_view.panel_ctx,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::handlers::menu::export::tests::app_workspace;

    #[test]
    fn the_query_ranks_into_the_cache_the_view_reads() {
        let dir = std::env::temp_dir().join(format!("signex-palette-{}", uuid::Uuid::now_v7()));
        let mut app = app_workspace(&dir.to_string_lossy(), &["a_root.snxsch"]);

        let _ =
            app.dispatch_command_palette_message(CommandPaletteMsg::QueryChanged(String::new()));
        let everything = app.ui_state.command_palette.total_matches;
        assert!(everything > 0);
        assert_eq!(
            app.ui_state.command_palette.results.len(),
            everything.min(MAX_RESULTS)
        );

        let _ = app.dispatch_command_palette_message(CommandPaletteMsg::QueryChanged(
            "zzzzqqqqxxxx".to_string(),
        ));
        assert_eq!(app.ui_state.command_palette.total_matches, 0);
        assert!(app.ui_state.command_palette.results.is_empty());
    }

    /// The messages `task` hands back to `update`, in order.
    fn output_messages(task: Task<Message>) -> Vec<Message> {
        use futures::StreamExt as _;
        let Some(mut stream) = iced_runtime::task::into_stream(task) else {
            return Vec::new();
        };
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let mut out = Vec::new();
        runtime.block_on(async {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(message) = action {
                    out.push(message);
                }
            }
        });
        out
    }

    fn symbol_row(reference: &str) -> (String, String, String, String) {
        (
            reference.into(),
            String::new(),
            String::new(),
            String::new(),
        )
    }

    #[test]
    fn enter_runs_the_row_the_user_selected_not_a_fresh_ranking() {
        let (mut app, _task) = Signex::new();
        // A cached row the live catalog does not contain: a re-rank against
        // the query would find nothing and drop the action.
        let palette = &mut app.ui_state.command_palette;
        palette.open = true;
        palette.query = "qzxjk-no-live-match".into();
        palette.results = vec![crate::app::command_palette::CommandEntry {
            source: crate::app::command_palette::CommandSource::Command,
            label: "Open Panel: ERC".into(),
            value: String::new(),
            detail: String::new(),
            action: CommandAction::Panel(crate::panels::PanelKind::Erc),
        }];
        palette.selected_index = 0;

        let task = app.execute_command_palette_selected();

        // Exactly one message comes out, and it is the cached row's action.
        let messages = output_messages(task);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Overlay(OverlayMsg::OpenPanel(
                    crate::panels::PanelKind::Erc
                ))]
            ),
            "the cached row's action must run, got {messages:?}"
        );
        assert!(!app.ui_state.command_palette.open);
    }

    #[test]
    fn an_open_palette_follows_the_symbols_behind_its_rows() {
        let (mut app, _task) = Signex::new();
        app.document_view.panel_ctx.placed_symbols = vec![symbol_row("QZX1")];
        let _focus = app.open_command_palette();
        app.ui_state.command_palette.query = "QZX".into();
        app.refresh_command_palette_results();
        assert_eq!(app.ui_state.command_palette.total_matches, 1);

        // A symbol is placed while the palette is open.
        app.document_view.panel_ctx.placed_symbols = vec![symbol_row("QZX1"), symbol_row("QZX2")];
        app.refresh_command_palette_if_stale();

        assert_eq!(app.ui_state.command_palette.total_matches, 2);
    }

    /// #2057 - the rows are worded in the message language, so a language
    /// switch while the palette is open rebuilds them.
    #[test]
    fn an_open_palette_follows_a_language_switch() {
        use crate::app::{Message, UiMsg};
        use signex_i18n::LanguagePref;
        let switch = |app: &mut Signex, tag: &str| {
            let pref = LanguagePref::Locale(tag.to_owned());
            let _ = app.update(Message::Ui(UiMsg::LanguageChanged(pref)));
        };
        let (mut app, _task) = Signex::new();
        switch(&mut app, "en-US");
        let _focus = app.open_command_palette();
        app.ui_state.command_palette.query = "Open Panel".into();
        app.refresh_command_palette_results();
        let before = app.ui_state.command_palette.results[0].label.clone();

        switch(&mut app, "en-XA");

        // Under the pseudolocale the English query no longer matches: the stale
        // English row must be gone, not kept.
        let rows = &app.ui_state.command_palette.results;
        assert!(rows.iter().all(|row| row.label != before), "{rows:?}");
    }

    /// Mockup row 9: the title-bar field is the query input, so a click on it
    /// while the palette is open keeps the palette and the query.
    #[test]
    fn a_click_on_the_title_bar_field_keeps_the_open_palette() {
        let (mut app, _task) = Signex::new();
        let _focus = app.open_command_palette();
        app.ui_state.command_palette.query = "wire".into();
        let _focus = app.dispatch_command_palette_message(CommandPaletteMsg::FieldClicked);
        assert!(app.ui_state.command_palette.open);
        assert_eq!(app.ui_state.command_palette.query, "wire");
    }

    /// #1351 - a palette row goes through the same funnel as a keystroke,
    /// so a command with nothing to act on is dropped, not run.
    #[test]
    fn a_palette_command_obeys_the_enablement_gate() {
        use crate::app::command_palette::{CommandEntry, CommandSource};
        let (mut app, _task) = Signex::new();
        assert!(app.document_state.active_engine().is_none());
        let before = app.interaction_state.current_tool;
        let palette = &mut app.ui_state.command_palette;
        palette.open = true;
        palette.results = vec![CommandEntry {
            source: CommandSource::Command,
            label: "Place Wire".into(),
            value: String::new(),
            detail: String::new(),
            action: CommandAction::Command(crate::keymap::AppCommandId::new("place_wire").unwrap()),
        }];
        palette.selected_index = 0;

        let _ = app.execute_command_palette_selected();

        assert_eq!(app.interaction_state.current_tool, before);
        assert!(!app.ui_state.command_palette.open);
    }
}
