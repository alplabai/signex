//! The Design Checklist as a page tab of its project (mockup row 206): one
//! tab per project, `<project> — Design Checklist`, saving into the
//! `.snxprj`. Opening it again focuses it. Like the Project tab, it is not
//! undocked. Opened from Project ▸ Design Checklist and from the project's
//! row in the Projects panel; opening it reads the user's saved templates
//! and asks who the user is (for Mine and the history), both off the UI
//! thread.

use iced::widget::{container, responsive};
use iced::{Element, Length, Task, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::text;

use super::link_card::picker_open;
use super::view::Seen;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex, TabInfo, TabKind};

impl Signex {
    /// Project ▸ Design Checklist: `project`'s tab, else the active
    /// document's project's, focused or opened. With no project open there
    /// is no tab to open.
    pub(crate) fn open_design_checklist(&mut self, project: Option<ProjectId>) -> Task<Message> {
        open_design_checklist(self, project)
    }

    /// The Projects panel's project row ▸ Design Checklist: the tab of the
    /// project at tree index `project_idx`.
    pub(crate) fn open_design_checklist_at(&mut self, project_idx: usize) -> Task<Message> {
        open_design_checklist_at(self, project_idx)
    }

    /// Focus `id`'s Design Checklist tab, or open it; the saved templates
    /// are read again and the user's identity asked once.
    pub(crate) fn open_design_checklist_tab(&mut self, id: ProjectId) -> Task<Message> {
        open_design_checklist_tab(self, id)
    }

    /// The Design Checklist tab of `project_id`, laid out for the width it
    /// gets: the table's columns fit it (#3939).
    pub(crate) fn view_design_checklist_tab(&self, project_id: ProjectId) -> Element<'_, Message> {
        view_design_checklist_tab(self, project_id)
    }

    /// The tab of `project_id` for a body `width` wide. A tab whose project
    /// is gone renders a short note instead.
    fn design_checklist_tab_at(&self, project_id: ProjectId, width: f32) -> Element<'_, Message> {
        design_checklist_tab_at(self, project_id, width)
    }
}

fn open_design_checklist(app: &mut Signex, project: Option<ProjectId>) -> Task<Message> {
    match app.rules_project_for(project) {
        Some(id) => app.open_design_checklist_tab(id),
        None => {
            crate::diagnostics::log_warning(
                "Design Checklist: no project is open; nothing was opened",
            );
            Task::none()
        }
    }
}

fn open_design_checklist_at(app: &mut Signex, project_idx: usize) -> Task<Message> {
    match app.document_state.projects.get(project_idx).map(|p| p.id) {
        Some(id) => app.open_design_checklist_tab(id),
        None => {
            crate::diagnostics::log_warning(format!(
                "Design Checklist: no project at tree index {project_idx}"
            ));
            Task::none()
        }
    }
}

fn open_design_checklist_tab(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(project) = app.document_state.project_by_id(id) else {
        return Task::none();
    };
    let path = project.path.clone();
    let existing = app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.kind.as_design_checklist() == Some(id));
    let idx = match existing {
        Some(idx) => idx,
        None => {
            let kind = TabKind::DesignChecklist(id);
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
    Task::batch([app.ask_user_identity(), app.read_checklist_templates(id)])
}

fn view_design_checklist_tab(app: &Signex, project_id: ProjectId) -> Element<'_, Message> {
    responsive(move |size| app.design_checklist_tab_at(project_id, size.width)).boxed()
}

fn design_checklist_tab_at(
    app: &Signex,
    project_id: ProjectId,
    width: f32,
) -> Element<'_, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return container(
            text(t!(app.ui_state.i18n, ids::RULES_NO_PROJECT))
                .size(app.ui_state.text_scale.type_scale.title)
                .color(crate::styles::ti(tokens.text_secondary)),
        )
        .center(Length::Fill)
        .style(crate::styles::panel_region(tokens))
        .boxed();
    };
    let state = app.checklist_tab_ref(project_id);
    let me = app.checklist_user();
    // The picker's rows read the open documents: only while it is open.
    let choices = if picker_open(state) {
        app.document_state.checklist_link_choices(project_id)
    } else {
        Vec::new()
    };
    let seen = Seen {
        runs: &app.document_state.checklist_runs,
        me: &me,
        choices: &choices,
        i18n: app.ui_state.i18n.as_ref(),
        tokens,
        width,
    };
    let body = super::view::view(project, state, &seen);
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(crate::styles::panel_region(tokens))
        .boxed()
}
