//! The page's references from the keyboard (#3212, mockup row 196): with
//! the page holding the keyboard, Tab moves to the next reference in
//! reading order and Shift+Tab to the one before, on to the next page at
//! the end of one; the reference shows its card as on hover and is drawn
//! with a focus ring. Enter cross-probes it, the context-menu key opens
//! its menu. The order is `CompiledNotebook::references_in_order`.

use iced::Task;
use signex_notebook::{CardAction, step_reference};

use super::NotebookTab;
use crate::app::notebook_references::NotebookReferenceMsg;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    /// Tab (`forward`) or Shift+Tab on the page: the next or the previous
    /// reference takes the focus, its page shows and its card opens.
    pub(super) fn notebook_reference_focus_stepped(
        &mut self,
        id: ProjectId,
        forward: bool,
    ) -> Task<Message> {
        notebook_reference_focus_stepped(self, id, forward)
    }

    /// Enter on the focused reference: the click's cross-probe.
    pub(super) fn notebook_focused_reference_activated(&mut self, id: ProjectId) -> Task<Message> {
        notebook_focused_reference_activated(self, id)
    }

    /// The context-menu key on the focused reference: its menu opens, as
    /// on a right-click.
    pub(super) fn notebook_focused_reference_menu_opened(&mut self, id: ProjectId) {
        notebook_focused_reference_menu_opened(self, id)
    }
}

fn notebook_reference_focus_stepped(
    app: &mut Signex,
    id: ProjectId,
    forward: bool,
) -> Task<Message> {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    let Some(order) = tab
        .compile
        .last_good
        .as_ref()
        .and_then(|good| good.notebook.as_ref())
        .map(|notebook| notebook.references_in_order())
    else {
        return Task::none();
    };
    let at = step_reference(&order, tab.preview.focus.as_ref(), tab.page, forward);
    let Some(found) = at.and_then(|at| order.get(at)).cloned() else {
        return Task::none();
    };
    tab.preview.menu = None;
    tab.preview.focus = Some(found.clone());
    let page = found.rect.page;
    let turn = page != tab.page;
    if turn {
        tab.preview.held = true;
    }
    app.show_page_reference(id, &found);
    if turn {
        app.draw_notebook_page(id, page)
    } else {
        Task::none()
    }
}

fn notebook_focused_reference_activated(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(found) = app
        .ui_state
        .notebook_tabs
        .get(&id)
        .and_then(|tab| tab.preview.focus.clone())
    else {
        return Task::none();
    };
    app.handle_notebook_reference_message(NotebookReferenceMsg::CardActionPicked {
        reference: found.reference,
        action: CardAction::CrossProbe,
    })
}

fn notebook_focused_reference_menu_opened(app: &mut Signex, id: ProjectId) {
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) {
        tab.preview.menu = tab.preview.focus.clone();
    }
}

impl NotebookTab {
    /// The editor took the keyboard back: the page lets go of it and of
    /// its focused reference.
    pub(super) fn release_page_keys(&mut self) {
        self.preview.has_keys = false;
        self.preview.focus = None;
    }
}
