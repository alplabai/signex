//! A panel's title-bar ⋯ menu (mockup rows 154 and 158): opening it at the
//! cursor and running its rows. The menu shares the dock tab menu's slot,
//! so one click outside or Esc closes either; the rows are
//! `app/view/context_menu/dock_tab.rs`, `title_menu_entries`.

use iced::Task;

use crate::app::command::CommandArgs;
use crate::app::unions::UnionsMsg;
use crate::app::{CompiledDesignMsg, EditMsg, Message, Signex};
use crate::dock::{DockMenuRows, DockMessage, DockTabMenu, PanelTitleRow};
use crate::keymap::AppCommandId;
use crate::panels::PanelKind;

impl Signex {
    /// `Some` when `msg` is the ⋯ menu's: it was opened or a row was run.
    pub(super) fn handle_dock_title_menu_message(
        &mut self,
        msg: &DockMessage,
    ) -> Option<Task<Message>> {
        handle_dock_title_menu_message(self, msg)
    }

    /// Run `row` of the ⋯ menu of `kind`, opened in `window` (`None`: the
    /// main window). A command row runs its catalog command as the palette
    /// does, gated and run in that window; a fold row runs against that
    /// window's panels.
    fn run_title_row(
        &mut self,
        kind: PanelKind,
        row: PanelTitleRow,
        window: Option<iced::window::Id>,
    ) -> Task<Message> {
        run_title_row(self, kind, row, window)
    }

    fn run_title_command(
        &mut self,
        id: &'static str,
        window: Option<iced::window::Id>,
    ) -> Task<Message> {
        run_title_command(self, id, window)
    }
}

fn handle_dock_title_menu_message(app: &mut Signex, msg: &DockMessage) -> Option<Task<Message>> {
    match msg {
        DockMessage::TitleMenuRequested(kind) => {
            app.close_all_context_menus();
            let (x, y) = app.interaction_state.last_mouse_pos;
            app.document_view.dock.tab_menu = Some(DockTabMenu {
                kind: *kind,
                x,
                y,
                rows: DockMenuRows::Title,
                // An undocked window stamps itself once this has run
                // (`handle_dock_message_in_window`).
                window: None,
            });
            Some(Task::none())
        }
        DockMessage::TitleMenuRowPicked(row) => {
            let menu = app.document_view.dock.tab_menu.take();
            let Some(menu) = menu.filter(|menu| menu.rows == DockMenuRows::Title) else {
                return Some(Task::none());
            };
            Some(app.run_title_row(menu.kind, *row, menu.window))
        }
        _ => None,
    }
}

fn run_title_row(
    app: &mut Signex,
    kind: PanelKind,
    row: PanelTitleRow,
    window: Option<iced::window::Id>,
) -> Task<Message> {
    let unions = |msg| Message::Edit(EditMsg::Unions(msg));
    let message = match (kind, row) {
        (_, PanelTitleRow::CompileProject) => {
            return app.run_title_command("compile_project", window);
        }
        (_, PanelTitleRow::CreateUnion) => {
            return app.run_title_command("create_union", window);
        }
        (PanelKind::CompiledDesign, PanelTitleRow::ExpandAll) => {
            Message::from(CompiledDesignMsg::AllRowsExpanded)
        }
        (PanelKind::CompiledDesign, PanelTitleRow::CollapseAll) => {
            Message::from(CompiledDesignMsg::AllRowsCollapsed)
        }
        (PanelKind::Unions, PanelTitleRow::ExpandAll) => unions(UnionsMsg::AllGroupsExpanded),
        (PanelKind::Unions, PanelTitleRow::CollapseAll) => unions(UnionsMsg::AllGroupsCollapsed),
        // No other panel lists these rows.
        _ => return Task::none(),
    };
    match window.filter(|w| app.is_document_window(*w)) {
        Some(window) => app.run_in_window_document(window, |app| app.update(message)),
        None => app.update(message),
    }
}

fn run_title_command(
    app: &mut Signex,
    id: &'static str,
    window: Option<iced::window::Id>,
) -> Task<Message> {
    match AppCommandId::new(id) {
        Ok(id) => app.dispatch_command(&id, CommandArgs::default(), window),
        Err(_) => Task::none(),
    }
}
