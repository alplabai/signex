//! The Bill of Materials export dialog (mockup row 112): header, toolbar,
//! the data grid (`table`) beside the Properties sidebar (`sidebar`,
//! `rules`), and the footer (`footer`).

use super::*;
use iced::widget::{Column, Space, container, row};
use iced::{Element, Length, Widget};
use signex_i18n::{UserText, ids, t};

#[cfg(test)]
mod column_set_tests;
mod computed;
#[cfg(test)]
mod computed_tests;
mod footer;
#[cfg(test)]
mod names_tests;
mod rules;
mod sidebar;
mod table;
mod template_menu;
mod toolbar;
#[cfg(test)]
mod view_tests;

pub(in crate::app) use table::{default_column_width, line_height, sorted_row_order};

/// Width of the Properties sidebar, as drawn.
const SIDEBAR_W: f32 = 300.0;

impl Signex {
    pub(in crate::app::view) fn view_bom_preview(&self) -> Element<'_, Message> {
        view_bom_preview(self)
    }

    /// The in-window BOM modal: 1000 x 700 where the window allows, capped
    /// to the window otherwise (#1227).
    pub(in crate::app::view) fn bom_modal_size(&self) -> (f32, f32) {
        bom_modal_size(self)
    }

    pub(in crate::app::view) fn view_bom_preview_body(&self) -> Element<'_, Message> {
        view_bom_preview_body(self)
    }

    /// The project file the BOM is built for (the document's own name when
    /// it has no project): the header's subtitle, in the window and in a
    /// borderless window's title bar.
    pub(in crate::app::view) fn bom_subject(&self, source: &std::path::Path) -> Option<String> {
        bom_subject(self, source)
    }

    fn view_bom_preview_body_inner(&self, draggable: bool) -> Element<'_, Message> {
        view_bom_preview_body_inner(self, draggable)
    }
}

fn view_bom_preview(app: &Signex) -> Element<'_, Message> {
    let dialog = app.view_bom_preview_body_inner(true);
    app.wrap_dialog(
        crate::app::state::ModalId::BomPreview,
        dialog,
        app.bom_modal_size(),
    )
}

fn bom_modal_size(app: &Signex) -> (f32, f32) {
    super::widgets::fit_modal_size(app.ui_state.window_size, (1000.0, 700.0))
}

fn view_bom_preview_body(app: &Signex) -> Element<'_, Message> {
    app.view_bom_preview_body_inner(false)
}

fn bom_subject(app: &Signex, source: &std::path::Path) -> Option<String> {
    let project = app.document_state.document_project(source);
    let path = project.map_or(source, |p| p.path.as_path());
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

fn view_bom_preview_body_inner(app: &Signex, draggable: bool) -> Element<'_, Message> {
    let Some(ref preview) = app.document_view.bom_preview else {
        return container(Space::new()).boxed();
    };
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let across = || crate::kit::divider::horizontal::<Message>(tokens);

    // Table, a hairline, then the Properties sidebar.
    let main_row = row![
        container(app.bom_table())
            .width(Length::Fill)
            .height(Length::Fill),
        crate::kit::divider::vertical(tokens),
        container(app.bom_sidebar())
            .width(Length::Fixed(SIDEBAR_W))
            .height(Length::Fill),
    ]
    .height(Length::Fill);

    // In-window: the window-capped card, dragged by its title bar (the
    // kit's rule under it is the one the card drew below its header);
    // detached: the OS window, no title bar.
    let mut spec = app.kit_detachable_spec(
        "bom",
        super::super::super::state::ModalId::BomPreview,
        t!(i18n, ids::DIALOG_TITLE_BOM).into(),
        Message::BomPreview(BomPreviewMsg::Close),
        draggable.then(|| app.bom_modal_size()),
    );
    if draggable && let Some(subject) = app.bom_subject(&preview.source) {
        spec = spec.subtitle(UserText::new(subject).into());
    }
    let spec = spec.footer_element(app.bom_footer());
    let mut body = Column::<Element<'_, Message>>::new().height(Length::Fill);
    if !draggable {
        // The rule the detached window drew under its OS title bar.
        body = body.push(across());
    }
    let body = body
        .push(app.bom_toolbar())
        .push(across())
        .push(main_row.boxed())
        .push(across());
    crate::kit::modal_card(tokens, spec, body.boxed(), None)
}
