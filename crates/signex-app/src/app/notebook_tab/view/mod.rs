//! The notebook tab's view (mockup row 195): the document-tab shell with
//! the toolbar and the status footer around the side panel (Outline, Pages,
//! References), the code editor and the preview, as Source, Split or
//! Preview shows them, and the margin lane beside the preview (mockup rows
//! 196 and 199); the empty state while the project has no notebook. On a
//! narrow tab the editor and the page keep their minimum widths and the
//! lane, then the side panel, fold (`notebook_tab::panes`). Pure: reads the
//! notebook document and the tab state and emits messages. Every text is a
//! catalog message or the person's own.

mod editor;
mod empty;
mod find;
mod fold;
mod footer;
mod lane;
mod origin;
mod picker;
pub(super) mod place;
mod preview;
mod references;
mod side;
pub(super) mod timing;
mod toolbar;

pub(super) use editor::line_offset;
#[cfg(test)]
pub(super) use editor::{Mark, marks};
use place::{CardPlace, LANE_EMS, SIDE_EMS};

use iced::widget::{Row, Space, Stack, column, container, row, stack};
use iced::{Element, Length, Size, Widget as _};
use signex_i18n::{I18n, Localized, MessageId, UserText, ids, t};
use signex_notebook::{DesignIndex, NotebookDocument, ReferenceReport};
use signex_types::theme::ThemeTokens;
use signex_widgets::doc_tab_shell::{DocTabShell, DocTabShellStyle};
use signex_widgets::text;

use super::panes::{PaneWidths, folded};
use super::{Load, NotebookTab};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::styles::{Spacing, TypeScale, ti};

pub(super) const TS: TypeScale = TypeScale::DEFAULT;
pub(super) const SP: Spacing = Spacing::DEFAULT;

/// The narrowest the editor and the page get before a pane folds (Q25).
const EDITOR_MIN_EMS: f32 = 26.0;
const PAGE_MIN_EMS: f32 = 26.0;

/// The pane widths the fold reads, in pixels.
pub(super) const PANE_WIDTHS: PaneWidths = PaneWidths {
    side: TS.body * SIDE_EMS,
    lane: TS.body * LANE_EMS,
    editor_min: TS.body * EDITOR_MIN_EMS,
    page_min: TS.body * PAGE_MIN_EMS,
};

/// What every part of the view reads.
#[derive(Clone, Copy)]
pub(super) struct Look<'a> {
    pub id: ProjectId,
    pub tokens: &'a ThemeTokens,
    pub i18n: &'a I18n,
    /// The notebook document the tab shows.
    pub doc: &'a NotebookDocument,
    /// The notebook file's references resolved against the design, once
    /// the project's notebook read has landed (mockup row 196).
    pub references: Option<&'a ReferenceReport>,
    /// The design they were resolved against, for the References panel's
    /// values, pin names and pin counts.
    pub design: Option<&'a DesignIndex>,
    /// The Python runtime and the cells' preferences (#2977).
    pub cells: &'a crate::app::notebook_cells::CellsShared,
}

impl Look<'_> {
    pub(super) fn t(&self, id: MessageId) -> Localized {
        t!(self.i18n, id)
    }
}

/// The person's own text, owned.
pub(super) fn user(text_: impl Into<String>) -> UserText {
    UserText::new(text_.into())
}

impl Signex {
    /// The notebook tab of project `id`.
    pub(crate) fn view_notebook_tab(&self, id: ProjectId) -> Element<'_, Message> {
        view_notebook_tab(self, id)
    }
}

fn view_notebook_tab(app: &Signex, id: ProjectId) -> Element<'_, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let Some((doc, tab)) = app.notebook_parts(id) else {
        return notice(tokens, t!(app.ui_state.i18n, ids::NOTEBOOK_TAB_READING));
    };
    let look = Look {
        id,
        tokens,
        i18n: &app.ui_state.i18n,
        doc,
        references: app.notebook_references_report(id),
        design: app.notebook_references_design(id),
        cells: &app.ui_state.notebook_tabs.cells,
    };
    let with_lane = doc.load == Load::Open && tab.view.shows_preview();
    tab_view(look, tab, with_lane)
}

/// The whole tab; with `with_lane`, the margin lane beside the preview
/// when it has something to show.
pub(super) fn tab_view<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    with_lane: bool,
) -> Element<'a, Message> {
    let body = match &look.doc.load {
        Load::Reading => notice(look.tokens, look.t(ids::NOTEBOOK_TAB_READING)),
        Load::Failed(why) => notice(
            look.tokens,
            t!(look.i18n, ids::NOTEBOOK_TAB_READ_FAILED, "why" => why.as_str()),
        ),
        Load::Missing => empty::view(look, tab).map(Message::from).boxed(),
        Load::Open => with_cells_banner(
            look,
            tab,
            iced::widget::responsive(move |size: Size| open_body(look, tab, with_lane, size))
                .boxed(),
        ),
    };
    DocTabShell::new(body, DocTabShellStyle::from_tokens(look.tokens, TS.body))
        .toolbar(toolbar::view(look, tab))
        .footer(footer::view(look, tab))
        .view()
}

/// The Python cells' banner (#2977, mockup row 200: the question before a
/// run, or Python not installed) over `body` when there is one.
fn with_cells_banner<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    let has_cells = tab
        .compile
        .last
        .as_ref()
        .is_some_and(|last| last.cells.summary.cells > 0);
    match crate::app::notebook_cells::views::banner(
        look.i18n,
        look.tokens,
        look.id,
        &tab.cells,
        look.cells,
        has_cells,
    ) {
        Some(banner) => iced::widget::column![banner, body]
            .spacing(SP.xs)
            .height(Length::Fill)
            .boxed(),
        None => body,
    }
}

/// Side panel, editor, preview and margin lane in a body `size`, folded as
/// the width needs; the size also places the reference card level with
/// its reference, or over the page when the lane would leave the page too
/// narrow, clear of the page's equations.
fn open_body<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    with_lane: bool,
    size: Size,
) -> Element<'a, Message> {
    let width = size.width;
    let card_at = place::card_place(tab, width);
    let lane = if with_lane {
        lane::view(look, tab, card_at)
    } else {
        None
    };
    let folds = folded(width, tab.view, lane.is_some(), PANE_WIDTHS);
    // A folded lane is drawn by the preview, over the page under its
    // header (#3388).
    let (beside, over) = match lane {
        Some(_) if folds.lane => (None, Some(preview::FoldedLane { card_at })),
        lane => (lane, None),
    };
    let preview_width = place::preview_width(tab, width, beside.is_some());
    let mut middle: Row<Element<'a, Message>> = Row::new().height(Length::Fill);
    if tab.view.shows_source() {
        middle = middle.push(
            container(editor::view(look, tab).map(Message::from))
                .width(Length::FillPortion(1))
                .height(Length::Fill)
                .clip(true)
                .boxed(),
        );
    }
    if tab.view.shows_preview() {
        let preview = preview::view(look, tab, over);
        let preview = match (card_at, lane::card_with_close(look, tab)) {
            (CardPlace::OverPage, Some(card)) => stack![
                preview,
                over_page(card, place::over_page_spot(tab, preview_width, size.height))
            ]
            .boxed(),
            _ => preview,
        };
        let page: Element<'a, Message> = container(preview)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .boxed();
        middle = middle.push(
            container(page)
                .width(Length::FillPortion(1))
                .height(Length::Fill)
                .boxed(),
        );
    }
    if let Some(lane) = beside {
        middle = middle.push(
            container(lane)
                .width(Length::Fixed(PANE_WIDTHS.lane))
                .height(Length::Fill)
                .boxed(),
        );
    }
    let panes = with_side(look, tab, folds.side, middle);
    // After a badge click, the banner over the panes (mockup row 197).
    origin::with_banner(look, tab, panes)
}

/// The side panel beside `middle`, or, `folded`, its strip, with the panel
/// opened from the strip over the editor.
fn with_side<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    folded: bool,
    middle: Row<Element<'a, Message>>,
) -> Element<'a, Message> {
    let side = |look: Look<'a>| {
        container(side::view(look, tab).map(Message::from))
            .width(Length::Fixed(PANE_WIDTHS.side))
            .height(Length::Fill)
    };
    let mut panes: Row<Element<'a, Message>> = Row::new().height(Length::Fill);
    if !folded {
        return panes.push(side(look).boxed()).push(middle.boxed()).boxed();
    }
    panes = panes.push(side::strip(look, tab).map(Message::from).boxed());
    if !tab.panes.side_open {
        return panes.push(middle.boxed()).boxed();
    }
    // The folded side panel, opened from its strip, over the editor.
    let open = side(look).style(crate::styles::card(look.tokens));
    let over_editor = Stack::new()
        .push(middle.boxed())
        .push(open.boxed())
        .width(Length::Fill)
        .height(Length::Fill);
    panes.push(over_editor.boxed()).boxed()
}

/// The reference card over the page at `at` in the preview pane, at most
/// the lane's width (question 16, #3218).
fn over_page<'a>(card: Element<'a, Message>, at: place::OverPage) -> Element<'a, Message> {
    let card = container(card).width(Length::Fill.max(TS.body * LANE_EMS));
    column![
        Space::new().height(Length::Fixed(at.top)).boxed(),
        row![Space::new().width(Length::Fixed(at.left)), card]
            .padding(iced::Padding::ZERO.right(SP.m))
            .boxed(),
    ]
    .width(Length::Fill)
    .boxed()
}

/// A line of text in the middle of the body.
fn notice<'a, M: 'a>(tokens: &ThemeTokens, line: Localized) -> Element<'a, M> {
    let ink = ti(tokens.text_secondary);
    container(text(line).size(TS.body).color(ink))
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .boxed()
}
