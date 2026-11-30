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
        match msg {
            DockMessage::TitleMenuRequested(kind) => {
                self.close_all_context_menus();
                let (x, y) = self.interaction_state.last_mouse_pos;
                self.document_view.dock.tab_menu = Some(DockTabMenu {
                    kind: *kind,
                    x,
                    y,
                    rows: DockMenuRows::Title,
                });
                Some(Task::none())
            }
            DockMessage::TitleMenuRowPicked(row) => {
                let menu = self.document_view.dock.tab_menu.take();
                let kind = menu
                    .filter(|menu| menu.rows == DockMenuRows::Title)
                    .map(|menu| menu.kind);
                let task = kind.map_or_else(Task::none, |kind| self.run_title_row(kind, *row));
                Some(task)
            }
            _ => None,
        }
    }

    /// Run `row` of the ⋯ menu of `kind`. A command row runs its catalog
    /// command as the palette does, so it is gated and logged the same.
    fn run_title_row(&mut self, kind: PanelKind, row: PanelTitleRow) -> Task<Message> {
        let unions = |msg| Message::Edit(EditMsg::Unions(msg));
        let message = match (kind, row) {
            (_, PanelTitleRow::CompileProject) => return self.run_title_command("compile_project"),
            (_, PanelTitleRow::CreateUnion) => return self.run_title_command("create_union"),
            (PanelKind::CompiledDesign, PanelTitleRow::ExpandAll) => {
                Message::from(CompiledDesignMsg::AllRowsExpanded)
            }
            (PanelKind::CompiledDesign, PanelTitleRow::CollapseAll) => {
                Message::from(CompiledDesignMsg::AllRowsCollapsed)
            }
            (PanelKind::Unions, PanelTitleRow::ExpandAll) => unions(UnionsMsg::AllGroupsExpanded),
            (PanelKind::Unions, PanelTitleRow::CollapseAll) => {
                unions(UnionsMsg::AllGroupsCollapsed)
            }
            // No other panel lists these rows.
            _ => return Task::none(),
        };
        self.update(message)
    }

    fn run_title_command(&mut self, id: &'static str) -> Task<Message> {
        match AppCommandId::new(id) {
            Ok(id) => self.dispatch_command(&id, CommandArgs::default(), None),
            Err(_) => Task::none(),
        }
    }
}
