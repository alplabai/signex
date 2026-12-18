//! The Variant Manager as a page tab of its project (mockup row 32): one tab
//! per project, `<project> — Variants`, saving into the `.snxprj`. Opening
//! it again focuses it. Its parts are read while it is open.

use iced::widget::container;
use iced::{Element, Length, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::text;

use crate::app::state::ProjectId;
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::styles::TypeScale;

impl Signex {
    /// The project's Variant Manager tab is open (shown or not).
    pub(crate) fn variant_manager_is_open(&self, id: ProjectId) -> bool {
        variant_manager_is_open(self, id)
    }

    /// Focus `id`'s Variant Manager tab, or open it, and read its parts: a
    /// new tab always reads them, a focused one when the last read no
    /// longer holds.
    pub(crate) fn open_variant_manager_tab(&mut self, id: ProjectId) -> iced::Task<Message> {
        open_variant_manager_tab(self, id)
    }

    /// What every Variant Manager view reads from outside its project.
    pub(in crate::app::project_tab) fn variant_manager_sources(&self) -> super::ManagerSources<'_> {
        variant_manager_sources(self)
    }

    /// The Variant Manager tab of `project_id`. A tab whose project is gone
    /// renders a short note instead.
    pub(crate) fn view_variant_manager_tab(&self, project_id: ProjectId) -> Element<'_, Message> {
        view_variant_manager_tab(self, project_id)
    }
}

fn variant_manager_is_open(app: &Signex, id: ProjectId) -> bool {
    app.document_state
        .tabs
        .iter()
        .any(|tab| tab.kind.as_variant_manager() == Some(id))
}

fn open_variant_manager_tab(app: &mut Signex, id: ProjectId) -> iced::Task<Message> {
    let Some(project) = app.document_state.project_by_id(id) else {
        return iced::Task::none();
    };
    let path = project.path.clone();
    let existing = app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.kind.as_variant_manager() == Some(id));
    let idx = match existing {
        Some(idx) => idx,
        None => {
            let kind = TabKind::VariantManager(id);
            // A page tab: "<project> — Variants" (docs/PROJECT_TAB.md,
            // "Page tabs").
            let title = app.page_tab_title(&kind).unwrap_or_default();
            app.document_view.project_tabs.entry(id).or_default();
            app.document_state.tabs.push(TabInfo {
                title,
                path,
                project_id: Some(id),
                kind,
            });
            app.document_state.tabs.len() - 1
        }
    };
    if idx != app.document_state.active_tab || existing.is_none() {
        app.park_active_schematic_session();
        app.document_state.active_tab = idx;
        app.sync_active_tab();
    }
    app.read_variant_parts(id, existing.is_none())
}

fn variant_manager_sources(app: &Signex) -> super::ManagerSources<'_> {
    super::ManagerSources {
        sheet_epoch: app.document_state.sheet_content_epoch,
        library: &app.library,
    }
}

fn view_variant_manager_tab(app: &Signex, project_id: ProjectId) -> Element<'_, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return container(
            text(t!(app.ui_state.i18n, ids::RULES_NO_PROJECT))
                .size(TypeScale::default().title)
                .color(crate::styles::ti(tokens.text_secondary)),
        )
        .center(Length::Fill)
        .style(crate::styles::panel_region(tokens))
        .boxed();
    };
    let tab = app.document_view.project_tabs.get(&project_id);
    let body = super::shell(
        project,
        tab,
        app.variant_manager_sources(),
        app.ui_state.i18n.as_ref(),
        tokens,
    );
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(crate::styles::panel_region(tokens))
        .boxed()
}
