//! The design report tab's view (mockup row 201): Regenerate and Save on
//! the toolbar, the "Generated … Unsaved: Save writes …" banner, the close
//! prompt while it is up, the generated sections and their sources beside
//! the page, and the status footer. Pure: reads the tab and emits messages.

use iced::widget::{Column, Row, column, container, image, row, scrollable};
use iced::{Alignment, ContentFit, Element, Length, Widget as _};
use signex_i18n::{I18n, Localized, MessageId, UserText, ids, t};
use signex_notebook::generate::generated_path;
use signex_types::theme::ThemeTokens;
use signex_widgets::doc_tab_shell::{DocTabShell, DocTabShellStyle, Footer, Toolbar};
use signex_widgets::{button, text};

use super::{CloseAnswer, ReportTab, ReportTabMsg};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::kit::pane_scroll::pane_scroll_embedded;
use crate::panels::graphite::hint_tooltip;
use crate::styles::{Radii, Spacing, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// The side panel's width, in body-text ems, as the notebook tab's.
const SIDE_EMS: f32 = 16.0;
/// Save's shortcut as the keymap spells it.
const SAVE_SHORTCUT: &str = "Mod+S";

/// What every part of the view reads.
#[derive(Clone, Copy)]
struct Look<'a> {
    id: ProjectId,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
    /// The report is held, not yet written.
    unsaved: bool,
}

impl Look<'_> {
    fn t(&self, id: MessageId) -> Localized {
        t!(self.i18n, id)
    }
}

impl Signex {
    /// The project whose design report tab the main window shows.
    pub(crate) fn design_report_tab_in_window(&self, is_main: bool) -> Option<ProjectId> {
        if !is_main {
            return None;
        }
        let docs = &self.document_state;
        docs.tabs
            .get(docs.active_tab)
            .and_then(|tab| tab.kind.as_design_report())
    }

    /// The design report tab of project `id`.
    pub(crate) fn view_design_report_tab(&self, id: ProjectId) -> Element<'_, Message> {
        let look = Look {
            id,
            tokens: &self.document_view.panel_ctx.tokens,
            i18n: &self.ui_state.i18n,
            unsaved: self.report_is_unsaved(id),
        };
        let Some(tab) = self.ui_state.notebook_generate.reports.get(&id) else {
            return notice(look, look.t(ids::NOTEBOOK_REPORT_DRAWING));
        };
        let body = body(look, tab).map(Message::from).boxed();
        DocTabShell::new(body, DocTabShellStyle::from_tokens(look.tokens, TS.body))
            .toolbar(toolbar(look, tab))
            .footer(footer(look, tab))
            .view()
    }
}

fn toolbar<'a>(look: Look<'a>, tab: &'a ReportTab) -> Toolbar<'a, Message> {
    let id = look.id;
    let (label, press) = if tab.regenerating {
        (ids::NOTEBOOK_REPORT_REGENERATING, None)
    } else {
        (
            ids::NOTEBOOK_REPORT_REGENERATE,
            Some(ReportTabMsg::RegeneratePressed { project_id: id }),
        )
    };
    let regenerate = hint_tooltip(
        button(text(look.t(label)).size(TS.dense))
            .padding([SP.xs, SP.s])
            .style(crate::styles::ghost_button(look.tokens))
            .on_press_maybe(press.map(Message::from))
            .boxed(),
        look.t(ids::NOTEBOOK_REPORT_REGENERATE_TIP),
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    );
    let save = button(text(look.t(ids::NOTEBOOK_TAB_SAVE)).size(TS.dense))
        .padding([SP.xs, SP.m])
        .style(crate::styles::primary_button(look.tokens))
        .on_press_maybe(
            look.unsaved
                .then(|| Message::from(ReportTabMsg::SavePressed { project_id: id })),
        );
    let save = hint_tooltip(
        save.boxed(),
        t!(
            look.i18n,
            ids::NOTEBOOK_REPORT_SAVE_TIP,
            "path" => generated_path(),
            "key" => crate::keymap::shown_in(SAVE_SHORTCUT, look.i18n)
        ),
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    );
    // Export PDF… (Caner 2026-12-17): the compiled report's pages; it
    // waits for a compile.
    let export = button(text(look.t(ids::NOTEBOOK_TAB_EXPORT_PDF)).size(TS.dense))
        .padding([SP.xs, SP.m])
        .style(crate::styles::ghost_button(look.tokens))
        .on_press_maybe(
            tab.compiled
                .is_some()
                .then(|| Message::from(ReportTabMsg::ExportPdfPressed { project_id: id })),
        );
    let export = hint_tooltip(
        export.boxed(),
        look.t(ids::NOTEBOOK_REPORT_EXPORT_PDF_TIP),
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    );
    Toolbar::new()
        .push(regenerate)
        .push_end(export)
        .push_end(save)
}

fn footer<'a>(look: Look<'a>, tab: &ReportTab) -> Footer<'a> {
    let saved = if look.unsaved {
        look.t(ids::NOTEBOOK_REPORT_UNSAVED)
    } else {
        look.t(ids::NOTEBOOK_REPORT_SAVED)
    };
    Footer::new(t!(
        look.i18n,
        ids::NOTEBOOK_REPORT_STATUS,
        "time" => tab.generated_at.as_str(),
        "pages" => tab.page_count(),
        "saved" => saved.into_string()
    ))
}

fn body<'a>(look: Look<'a>, tab: &'a ReportTab) -> Element<'a, ReportTabMsg> {
    let mut lines: Column<Element<'a, ReportTabMsg>> = column![banner(look, tab)].spacing(SP.xs);
    if tab.close_asked {
        lines = lines.push(close_prompt(look));
    }
    if let Some(why) = &tab.problem {
        let line = if tab.compiled.is_none() && !tab.drawing {
            t!(look.i18n, ids::NOTEBOOK_REPORT_NOT_COMPILED, "why" => why.as_str())
        } else {
            t!(look.i18n, ids::NOTEBOOK_REPORT_REGENERATE_FAILED, "why" => why.as_str())
        };
        lines = lines.push(
            text(line)
                .size(TS.caption)
                .color(ti(look.tokens.error))
                .boxed(),
        );
    }
    let side = container(side(look, tab))
        .width(Length::Fixed(TS.body * SIDE_EMS))
        .height(Length::Fill)
        .boxed();
    let panes = row![side, preview(look, tab)].height(Length::Fill);
    lines.push(panes.boxed()).height(Length::Fill).boxed()
}

/// "Generated 14:20 from buck-3v3.snxprj rev B, variant Base. Unsaved: …"
fn banner<'a>(look: Look<'a>, tab: &ReportTab) -> Element<'a, ReportTabMsg> {
    let summary = &tab.report.summary;
    let project = match &summary.revision {
        Some(revision) => t!(
            look.i18n,
            ids::NOTEBOOK_REPORT_PROJECT_REVISION,
            "project" => summary.project.as_str(),
            "revision" => revision.as_str()
        )
        .into_string(),
        None => summary.project.clone(),
    };
    let id = if look.unsaved {
        ids::NOTEBOOK_REPORT_BANNER_UNSAVED
    } else {
        ids::NOTEBOOK_REPORT_BANNER_SAVED
    };
    let line = t!(
        look.i18n,
        id,
        "time" => tab.generated_at.as_str(),
        "project" => project,
        "variant" => summary.variant.as_str(),
        "path" => generated_path()
    );
    bar(look, text(line).size(TS.caption).boxed())
}

/// "The design report is not saved. …" with Save, Discard and Cancel.
fn close_prompt<'a>(look: Look<'a>) -> Element<'a, ReportTabMsg> {
    let id = look.id;
    let line = t!(look.i18n, ids::NOTEBOOK_REPORT_CLOSE_ASK, "path" => generated_path());
    let answer = |label: MessageId, answer: CloseAnswer| {
        button(text(look.t(label)).size(TS.dense))
            .padding([SP.xs, SP.s])
            .style(crate::styles::ghost_button(look.tokens))
            .on_press(ReportTabMsg::CloseAnswered {
                project_id: id,
                answer,
            })
            .boxed()
    };
    let content: Row<Element<'a, ReportTabMsg>> = row![
        text(line).size(TS.caption).boxed(),
        answer(ids::NOTEBOOK_REPORT_CLOSE_SAVE, CloseAnswer::Save),
        answer(ids::NOTEBOOK_REPORT_CLOSE_DISCARD, CloseAnswer::Discard),
        answer(ids::NOTEBOOK_REPORT_CLOSE_CANCEL, CloseAnswer::Cancel),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    bar(look, content.boxed())
}

/// A line across the tab in the info pill's colours.
fn bar<'a>(look: Look<'a>, content: Element<'a, ReportTabMsg>) -> Element<'a, ReportTabMsg> {
    let (fill, ink) = crate::styles::pill_colors(look.tokens, crate::styles::PillTone::Info);
    container(content)
        .padding([SP.xs, SP.m])
        .width(Length::Fill)
        .style(crate::kit::tab_faces::tinted_radius(
            fill,
            ink,
            Radii::GRAPHITE.control,
        ))
        .boxed()
}

/// The generated sections, each pressable to its page, then the sources.
fn side<'a>(look: Look<'a>, tab: &'a ReportTab) -> Element<'a, ReportTabMsg> {
    let id = look.id;
    let quiet = ti(look.tokens.text_secondary);
    let ink = ti(look.tokens.text);
    let heading = |id: MessageId| text(look.t(id)).size(TS.caption).color(quiet).boxed();
    let mut list: Column<Element<'a, ReportTabMsg>> =
        column![heading(ids::NOTEBOOK_REPORT_SECTIONS)].spacing(SP.xs);
    for section in tab.outline.sections.iter().filter(|s| s.depth <= 1) {
        let page = tab.outline_pages.page(&section.at);
        let mut face: Row<Element<'a, ReportTabMsg>> = row![
            text(UserText::new(section.number.clone()))
                .size(TS.dense)
                .boxed(),
            text(UserText::new(section.title.clone()))
                .size(TS.dense)
                .width(Length::Fill)
                .boxed(),
        ]
        .spacing(SP.s);
        if let Some(page) = page {
            face = face.push(
                text(UserText::new(page.to_string()))
                    .size(TS.dense)
                    .color(quiet)
                    .boxed(),
            );
        }
        let press = page.map(|page| ReportTabMsg::PagePicked {
            project_id: id,
            page: page.saturating_sub(1),
        });
        list = list.push(
            button(face)
                .padding([SP.xs, SP.s])
                .width(Length::Fill)
                .style(crate::styles::ghost_button(look.tokens))
                .on_press_maybe(press)
                .boxed(),
        );
    }
    list = list.push(heading(ids::NOTEBOOK_REPORT_SOURCES));
    for source in &tab.report.summary.sources {
        let line = t!(
            look.i18n,
            ids::NOTEBOOK_REPORT_SOURCE,
            "section" => source.section,
            "from" => source.from.as_str()
        );
        list = list.push(text(line).size(TS.dense).color(ink).boxed());
    }
    // In its own gutter: the page column stays clear of the scrollbar.
    pane_scroll_embedded(look.tokens, list.padding(SP.s).boxed()).boxed()
}

/// The page step over the page, or what is being drawn.
fn preview<'a>(look: Look<'a>, tab: &'a ReportTab) -> Element<'a, ReportTabMsg> {
    let Some(shown) = &tab.shown else {
        if tab.drawing {
            return notice(look, look.t(ids::NOTEBOOK_REPORT_DRAWING));
        }
        return Column::<Element<'a, ReportTabMsg>>::new()
            .width(Length::Fill)
            .boxed();
    };
    let id = look.id;
    let count = tab.page_count();
    let page = shown.page;
    let step = |label: MessageId, to: Option<usize>| {
        button(text(look.t(label)).size(TS.dense))
            .padding([SP.xs, SP.s])
            .style(crate::styles::ghost_button(look.tokens))
            .on_press_maybe(to.map(|page| ReportTabMsg::PagePicked {
                project_id: id,
                page,
            }))
            .boxed()
    };
    let previous = page.checked_sub(1);
    let next = (page + 1 < count).then_some(page + 1);
    let steps = row![
        step(ids::NOTEBOOK_REPORT_PAGE_PREVIOUS, previous),
        text(t!(look.i18n, ids::NOTEBOOK_REPORT_PAGE, "page" => page + 1, "count" => count))
            .size(TS.dense)
            .color(ti(look.tokens.text))
            .boxed(),
        step(ids::NOTEBOOK_REPORT_PAGE_NEXT, next),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    let picture = image(shown.handle.clone())
        .content_fit(ContentFit::Contain)
        .width(Length::Fill);
    column![
        container(steps).center_x(Length::Fill),
        scrollable(container(picture).padding(SP.s))
            .style(crate::styles::scrollbar_style(look.tokens))
            .height(Length::Fill),
    ]
    .spacing(SP.xs)
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

/// A line of text in the middle of the body.
fn notice<'a, M: 'a>(look: Look<'_>, line: Localized) -> Element<'a, M> {
    let ink = ti(look.tokens.text_secondary);
    container(text(line).size(TS.body).color(ink))
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .boxed()
}
