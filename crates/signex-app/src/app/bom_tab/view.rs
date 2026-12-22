//! The BOM Studio tab's view (mockup row 113): the shared document-tab shell
//! with the top bar's first row as its toolbar, then the second row, the
//! table and its details column as the body, and the status line and the
//! price sources as the footer. Pure: it reads the tab's state and the theme
//! and draws them; every press is a [`TabEvent`].

mod columns;
mod compare;
mod details;
mod empty;
mod matrix;
mod pane;
mod pick_rule;
mod table;
pub(super) mod text;
mod toolbar;

use iced::widget::button::{Status, Style};
use iced::widget::{Column, Row, container, mouse_area};
use iced::{Alignment, Element, Length, Size, Widget as _};
use signex_i18n::{I18n, Localized, MessageId, UserText, ids, t};
use signex_output::bom::studio::StudioColumn;
use signex_types::theme::ThemeTokens;
use signex_widgets::doc_tab_shell::{DocTabShell, DocTabShellStyle, Footer};
use signex_widgets::{Label, button, text as label_text};

use super::msg::{BomStudioMsg, TabEvent};
use super::state::BomStudioTab;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::kit::button as kit_button;
use crate::styles::{Spacing, TypeScale};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// Width of the details column.
pub(super) const DETAILS_WIDTH: f32 = 320.0;

/// What every part of the tab reads while it draws.
#[derive(Clone, Copy)]
pub(super) struct Studio<'a> {
    pub project_id: ProjectId,
    pub tab: &'a BomStudioTab,
    pub tokens: &'a ThemeTokens,
    /// The live text size (#4084).
    pub scale: crate::styles::TextScale,
    pub i18n: &'a I18n,
    /// The project's variants besides Base.
    pub variants: &'a [String],
    /// The project's approved lists, by line key.
    pub alternates: &'a [signex_types::project::BomLineAlternates],
}

impl<'a> Studio<'a> {
    /// `event` of this tab as the message that carries it.
    pub fn send(&self, event: TabEvent) -> Message {
        Message::from(BomStudioMsg::Tab {
            project_id: self.project_id,
            event,
        })
    }

    pub fn words(&self, id: MessageId) -> Localized {
        t!(self.i18n, id)
    }

    /// An overage `field` holding `typed`: while the text has a comma, a
    /// hover tip says why it is refused (#2182), as the Gerber tolerance's.
    pub fn overage_tip(&self, typed: &str, field: Element<'a, Message>) -> Element<'a, Message> {
        if !signex_types::measure::is_comma_decimal(typed) {
            return field;
        }
        crate::kit::tooltip::tooltip(
            field,
            self.words(ids::COMMAND_OPERAND_NUMBER_COMMA_DECIMAL),
            self.tokens,
            iced::widget::tooltip::Position::Bottom,
        )
    }

    /// The name a column carries in the table and the chooser: the catalog's
    /// words, or a supplier's own name.
    pub fn column_name(&self, column: &StudioColumn) -> Label<'a> {
        match (text::column_label(column), column) {
            (Some(id), _) => self.words(id).into(),
            (None, StudioColumn::PerSupplier(name)) => UserText::new(name.clone()).into(),
            (None, _) => UserText::new(String::new()).into(),
        }
    }

    /// The currency the lines are priced in.
    pub fn currency(&self) -> Option<&'a str> {
        self.tab.model().and_then(|m| m.currency.as_deref())
    }

    /// A text button at the regular size in `face`; inert without
    /// `on_press`.
    pub fn button(
        &self,
        label: Label<'a>,
        face: impl Fn(&iced::Theme, Status) -> Style + 'static,
        on_press: Option<Message>,
    ) -> Element<'a, Message> {
        let size = kit_button::size(false);
        button(kit_button::centred(label_text(label).size(TS.body)))
            .height(size.height)
            .padding(size.padding)
            .style(face)
            .on_press_maybe(on_press)
            .boxed()
    }
}

impl Signex {
    /// The BOM Studio tab of `project_id`. Pure: reads the tab's state and
    /// the theme. A project that is gone reads as "No project open".
    pub(crate) fn view_bom_studio_tab(&self, project_id: ProjectId) -> Element<'_, Message> {
        view_bom_studio_tab(self, project_id)
    }
}

fn view_bom_studio_tab(app: &Signex, project_id: ProjectId) -> Element<'_, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let style = DocTabShellStyle::from_tokens(tokens, TS.body);
    let project = app.document_state.project_by_id(project_id);
    let tab = app.document_view.bom_studio_tabs.get(&project_id);
    // A tab opened from a `.snxbom` has no project behind it.
    let is_snapshot = tab.is_some_and(|tab| tab.snapshot.is_some());
    let (Some(tab), true) = (tab, project.is_some() || is_snapshot) else {
        let nothing = Footer::new(t!(i18n, ids::BOM_STUDIO_FOOTER_NOTHING));
        return DocTabShell::new(empty::no_project(tokens, i18n), style)
            .footer(nothing)
            .view();
    };
    let studio = Studio {
        project_id,
        tab,
        tokens,
        scale: app.ui_state.text_scale,
        i18n,
        variants: project
            .map(|project| project.data.variant_definitions.as_slice())
            .unwrap_or_default(),
        // A snapshot tab has no project, so no approved lists.
        alternates: project
            .map(|project| project.data.bom_alternates.as_slice())
            .unwrap_or_default(),
    };
    let body = Column::<Element<'_, Message>>::new()
        .width(Length::Fill)
        .height(Length::Fill)
        .push(toolbar::filter_row(&studio))
        .push(super::edit::selection_bar(&studio))
        .push(content(&studio));
    // The row menu opens at the pointer, in window points.
    let area = app.document_area_in(None);
    let body = super::edit::layers(&studio, (area.x, area.y), body.boxed());
    DocTabShell::new(body, style)
        .toolbar(toolbar::top_row(&studio))
        .footer(footer(&studio))
        .view()
}

/// The table and the details column over the Sourcing pane, or why there is
/// no table.
fn content<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    if s.tab.model().is_none() {
        return empty::without_model(s);
    }
    let s = *s;
    iced::widget::responsive(move |size| split(&s, size)).boxed()
}

/// The table above, the divider, the pane below. The divider drags: the
/// pointer's place in the body, `size` tall, is the pane's share.
fn split<'a>(s: &Studio<'a>, size: Size) -> Element<'a, Message> {
    let view = &s.tab.sourcing;
    let (top, below) = if view.collapsed {
        (Length::Fill, Length::Shrink)
    } else {
        (
            Length::FillPortion(1000 - view.permille),
            Length::FillPortion(view.permille),
        )
    };
    let id = s.project_id;
    let body = Column::<Element<'a, Message>>::new()
        .width(Length::Fill)
        .height(Length::Fill)
        .push(container(upper(s)).width(Length::Fill).height(top).boxed())
        .push(divider(s))
        .push(
            container(pane::view(s))
                .width(Length::Fill)
                .height(below)
                .boxed(),
        );
    let body = mouse_area(body);
    if !view.divider_held {
        return body.boxed();
    }
    let height = size.height.max(1.0);
    body.on_move(move |at| {
        pick_rule::sourcing(
            id,
            super::sourcing::SourcingEvent::DividerMoved(at.y / height),
        )
    })
    .on_release(pick_rule::sourcing(
        id,
        super::sourcing::SourcingEvent::DividerReleased,
    ))
    .boxed()
}

/// The handle between the table and the pane: a hairline to drag, which a
/// double-click collapses or opens.
fn divider<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let id = s.project_id;
    mouse_area(
        container(crate::kit::divider::horizontal(s.tokens))
            .width(Length::Fill)
            .padding(crate::kit::inset::vertical(SP.xs)),
    )
    .on_press(pick_rule::sourcing(
        id,
        super::sourcing::SourcingEvent::DividerPressed,
    ))
    .on_double_click(pick_rule::sourcing(
        id,
        super::sourcing::SourcingEvent::PaneToggled,
    ))
    .interaction(iced::mouse::Interaction::ResizingVertically)
    .boxed()
}

/// The table, and beside it the details column; Compare suppliers folds the
/// details away to leave the room to the suppliers.
fn upper<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let row = Row::<Element<'a, Message>>::new()
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::Start)
        .push(table::view(s));
    if s.tab.sourcing.is_compare() {
        return row.boxed();
    }
    row.push(crate::kit::divider::vertical(s.tokens))
        .push(
            container(details::view(s))
                .width(Length::Fixed(DETAILS_WIDTH))
                .height(Length::Fill)
                .padding(SP.m)
                .boxed(),
        )
        .boxed()
}

/// The status line and the price sources.
fn footer<'a>(s: &Studio<'a>) -> Footer<'a> {
    let Some(model) = s.tab.model() else {
        return Footer::new(s.words(ids::BOM_STUDIO_FOOTER_NOTHING));
    };
    let sort = &s.tab.query.sort;
    let arrow = if sort.descending {
        ids::BOM_STUDIO_SORT_DESCENDING
    } else {
        ids::BOM_STUDIO_SORT_ASCENDING
    };
    let column = s.column_name(&sort.column).as_str().to_owned();
    let filter = s
        .words(text::filter_label(s.tab.query.filter))
        .into_string();
    let group = s.words(ids::BOM_STUDIO_GROUP_VALUE_FOOTPRINT).into_string();
    let status = t!(
        s.i18n,
        ids::BOM_STUDIO_STATUS_LINE,
        "shown" => s.tab.visible_lines().len(),
        "total" => model.lines.len(),
        "filter" => filter,
        "group" => group,
        "column" => column,
        "arrow" => s.words(arrow).into_string()
    );
    let sources = match s.tab.built.as_ref().map(|built| &built.cache) {
        Some(cache) if !cache.distributors.is_empty() => {
            let when = cache
                .newest
                .map(|at| text::stamps(&at.with_timezone(&chrono::Local)).1)
                .unwrap_or_default();
            t!(
                s.i18n,
                ids::BOM_STUDIO_FOOTER_PRICES,
                "distributors" => cache.distributors.join(", "),
                "when" => when
            )
        }
        _ => s.words(ids::BOM_STUDIO_FOOTER_NO_PRICES),
    };
    Footer::new(status).note(sources)
}
