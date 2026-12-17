//! The side panel (mockup row 195): Outline (numbered sections, figures and
//! tables, annotation blocks, attachments), Pages (a thumbnail per page of
//! the last good compile) or References (each part, pin and net the
//! notebook names). A
//! row of the notebook file moves the cursor to it, and shows the page it
//! prints on; a page shows it in the preview. Also the strip the panel
//! folds to on a narrow tab.

use iced::widget::{Column, column, container, image, row, scrollable};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{Localized, MessageId, ids, t};
use signex_notebook::attachment::ATTACHMENTS_DIR;
use signex_notebook::{
    AttachmentEntry, FigureKind, NOTEBOOK_DIR, Reference, ReferenceReport, SourceAt,
};
use signex_widgets::{button, rich_text, segmented, span, text};

use super::editor::mono;
use super::{Look, SP, TS, user};
use crate::app::notebook_tab::open::MAIN_FILE;
use crate::app::notebook_tab::{NotebookMsg, NotebookTab, SidePanel};
use crate::kit::tab_faces::rule_above;
use crate::panels::graphite::hint_tooltip;
use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, ti};

/// A thumbnail's width, in body-text ems.
const THUMB_EMS: f32 = 7.0;

pub(super) fn view<'a>(look: Look<'a>, tab: &'a NotebookTab) -> Element<'a, NotebookMsg> {
    let id = look.id;
    let cells: Vec<(SidePanel, signex_widgets::Label<'a>)> = SidePanel::ALL
        .into_iter()
        .map(|panel| (panel, look.t(panel_label(panel)).into()))
        .collect();
    let switch = segmented(
        cells,
        tab.panel,
        resolve(look.tokens).segmented(TS.dense),
        move |panel| NotebookMsg::PanelPicked {
            project_id: id,
            panel,
        },
    );
    let list = match tab.panel {
        SidePanel::Outline => outline(look, tab),
        SidePanel::Pages => pages(look, tab),
        SidePanel::References => references(look, tab),
    };
    let panel = column![
        switch,
        // In its own gutter: the Outline's page column stays clear of the
        // scrollbar (#3388).
        scrollable(list)
            .direction(iced::widget::scrollable::Direction::Vertical(
                crate::styles::thin_scrollbar().spacing(SP.xs),
            ))
            .style(crate::styles::scrollbar_style(look.tokens))
            .height(Length::Fill)
            .boxed(),
    ]
    .spacing(SP.s)
    .padding(SP.s)
    .height(Length::Fill);
    let has_attachments = tab
        .text
        .as_ref()
        .is_some_and(|typed| !typed.outline.attachments.is_empty());
    if tab.panel == SidePanel::Outline && has_attachments {
        // Outside the padding, so its rule spans the whole panel.
        column![panel, attachments_foot(look)]
            .height(Length::Fill)
            .boxed()
    } else {
        panel.boxed()
    }
}

/// The Outline's foot under the attachments, "Files in
/// notebook/attachments/" with the folder in mono, on a rule across the
/// panel (mockup row 199, `nbk-sfoot`). Plain text: the mockup draws no
/// action on it.
fn attachments_foot<'a>(look: Look<'a>) -> Element<'a, NotebookMsg> {
    let folder = format!("{NOTEBOOK_DIR}/{ATTACHMENTS_DIR}/");
    let words = t!(
        look.i18n,
        ids::NOTEBOOK_TAB_OUTLINE_ATTACHMENTS_FOLDER,
        "folder" => folder.as_str()
    );
    let r = resolve(look.tokens);
    let spans = match words.split_around(&folder) {
        Some((head, path, tail)) => vec![
            span::<()>(head).color(r.ink4),
            span::<()>(path).font(mono()).color(r.ink4),
            span::<()>(tail).color(r.ink4),
        ],
        // A translation that leaves the folder out shows as plain words.
        None => vec![span::<()>(words).color(r.ink4)],
    };
    let line = rich_text::<(), NotebookMsg, iced::Theme>(spans).size(TS.caption);
    // The mockup's 7 px by 12 px, on the spacing scale.
    container(line)
        .padding([SP.m, SP.l])
        .width(Length::Fill)
        .style(rule_above(None, HAIRLINE, r.line_soft))
        .boxed()
}

pub(super) fn panel_label(panel: SidePanel) -> MessageId {
    match panel {
        SidePanel::Outline => ids::NOTEBOOK_TAB_OUTLINE,
        SidePanel::Pages => ids::NOTEBOOK_TAB_PAGES,
        SidePanel::References => ids::NOTEBOOK_TAB_REFERENCES,
    }
}

fn outline<'a>(look: Look<'a>, tab: &'a NotebookTab) -> Element<'a, NotebookMsg> {
    let Some(typed) = &tab.text else {
        return Column::<Element<'a, NotebookMsg>>::new().boxed();
    };
    let outline = &typed.outline;
    if outline.is_empty() {
        return quiet(look, ids::NOTEBOOK_TAB_OUTLINE_EMPTY);
    }
    let mut list: Column<Element<'a, NotebookMsg>> = column![].spacing(SP.xs);
    if !outline.sections.is_empty() {
        list = list.push(group(look, ids::NOTEBOOK_TAB_OUTLINE_SECTIONS));
        for section in &outline.sections {
            let indent = SP.m * f32::from(section.depth.saturating_sub(1));
            let face = row![
                text(user(section.number.clone()))
                    .size(TS.dense)
                    .font(mono())
                    .color(resolve(look.tokens).ink3)
                    .boxed(),
                text(user(section.title.clone())).size(TS.dense).boxed(),
            ]
            .spacing(SP.s)
            .padding(iced::Padding::ZERO.left(indent));
            list = list.push(at_row(look, tab, face.boxed(), &section.at));
        }
    }
    if !outline.figures.is_empty() {
        list = list.push(group(look, ids::NOTEBOOK_TAB_OUTLINE_FIGURES));
        for figure in &outline.figures {
            let kind = match figure.kind {
                // #3522: a timing block prints as a numbered figure.
                FigureKind::Figure | FigureKind::Timing => "figure",
                FigureKind::Table => "table",
            };
            let label = t!(
                look.i18n,
                ids::NOTEBOOK_TAB_FIGURE_ROW,
                "kind" => kind,
                "number" => figure.number,
                "caption" => figure.caption.as_str()
            );
            let face = text(label).size(TS.dense).boxed();
            list = list.push(at_row(look, tab, face, &figure.at));
        }
    }
    if !outline.blocks.is_empty() {
        list = list.push(group(look, ids::NOTEBOOK_TAB_OUTLINE_BLOCKS));
        for block in &outline.blocks {
            let id = block
                .id
                .as_ref()
                .map_or_else(|| block.kind.to_string(), ToString::to_string);
            let face = row![
                text(user(id))
                    .size(TS.dense)
                    .font(mono())
                    .color(resolve(look.tokens).accent_text)
                    .boxed(),
                text(user(block.title.clone())).size(TS.dense).boxed(),
            ]
            .spacing(SP.s);
            list = list.push(at_row(look, tab, face.boxed(), &block.at));
        }
    }
    if !outline.attachments.is_empty() {
        list = list.push(attachments(look, tab, &outline.attachments));
    }
    list.boxed()
}

/// "Attachments · 2", then each `#attachment` figure by its number and
/// caption (its file when it has none) with its page (mockup row 199).
fn attachments<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    attachments: &'a [AttachmentEntry],
) -> Element<'a, NotebookMsg> {
    let heading = t!(
        look.i18n,
        ids::NOTEBOOK_TAB_OUTLINE_ATTACHMENTS,
        "count" => attachments.len()
    );
    let mut list: Column<Element<'a, NotebookMsg>> =
        column![group_line(look, heading)].spacing(SP.xs);
    for attachment in attachments {
        let caption = if attachment.caption.is_empty() {
            attachment.file.as_str()
        } else {
            attachment.caption.as_str()
        };
        let label = t!(
            look.i18n,
            ids::NOTEBOOK_TAB_FIGURE_ROW,
            "kind" => "figure",
            "number" => attachment.number,
            "caption" => caption
        );
        let face = text(label).size(TS.dense).boxed();
        list = list.push(at_row(look, tab, face, &attachment.at));
    }
    list.boxed()
}

/// An outline row: pressable when it sits in the notebook file, with the
/// page it prints on at its right (Q33), greyed while the newest compile
/// failed.
fn at_row<'a>(
    look: Look<'a>,
    tab: &NotebookTab,
    face: Element<'a, NotebookMsg>,
    at: &SourceAt,
) -> Element<'a, NotebookMsg> {
    let press = (at.file == MAIN_FILE).then_some(NotebookMsg::LinePicked {
        project_id: look.id,
        line: at.line,
    });
    let r = resolve(look.tokens);
    let mut face = row![container(face).width(Length::Fill).boxed()]
        .spacing(SP.s)
        .align_y(Alignment::Center);
    if let Some(page) = tab.outline_pages.page(at) {
        let ink = if tab.compile.failed() { r.ink4 } else { r.ink3 };
        face = face.push(
            text(t!(look.i18n, ids::NOTEBOOK_TAB_OUTLINE_PAGE, "page" => page))
                .size(TS.caption)
                .font(mono())
                .color(ink)
                .boxed(),
        );
    }
    button(face)
        .padding(crate::kit::inset::horizontal(SP.xs))
        .width(Length::Fill)
        .style(crate::styles::ghost_button(look.tokens))
        .on_press_maybe(press)
        .boxed()
}

fn pages<'a>(look: Look<'a>, tab: &'a NotebookTab) -> Element<'a, NotebookMsg> {
    if tab.compile.thumbnails.is_empty() {
        return quiet(look, ids::NOTEBOOK_TAB_PAGES_EMPTY);
    }
    let accent = ti(look.tokens.accent);
    let mut list: Column<Element<'a, NotebookMsg>> =
        column![].spacing(SP.s).align_x(Alignment::Center);
    for (index, thumb) in tab.compile.thumbnails.iter().enumerate() {
        let number = t!(look.i18n, ids::NOTEBOOK_TAB_PAGE_ROW, "number" => index + 1);
        let ink = if index == tab.page {
            accent
        } else {
            ti(look.tokens.text_secondary)
        };
        let face = column![
            image(thumb.clone())
                .width(Length::Fixed(TS.body * THUMB_EMS))
                .boxed(),
            text(number).size(TS.caption).color(ink).boxed(),
        ]
        .spacing(SP.xs)
        .align_x(Alignment::Center);
        list = list.push(
            button(face)
                .padding(SP.xs)
                .style(crate::styles::ghost_button(look.tokens))
                .on_press(NotebookMsg::PagePicked {
                    project_id: look.id,
                    page: index,
                })
                .boxed(),
        );
    }
    list.boxed()
}

/// Each reference the notebook file makes. Once the project's notebook
/// read has resolved them against the design (mockup row 196): the summary
/// line, then the groups Stale, Parts, Pins and Nets (`references.rs`); a
/// row shows its card in the margin lane.
fn references<'a>(look: Look<'a>, tab: &'a NotebookTab) -> Element<'a, NotebookMsg> {
    if let Some(report) = look.references {
        return resolved_references(look, report);
    }
    let Some(outcome) = &tab.compile.last else {
        return quiet(look, ids::NOTEBOOK_TAB_REFERENCES_EMPTY);
    };
    if outcome.status.references.is_empty() {
        return quiet(look, ids::NOTEBOOK_TAB_REFERENCES_EMPTY);
    }
    let mut list: Column<Element<'a, NotebookMsg>> = column![].spacing(SP.xs);
    for reference in &outcome.status.references {
        list = list.push(
            row![
                text(user(reference.name()))
                    .size(TS.dense)
                    .font(mono())
                    .boxed(),
                text(look.t(kind_label(reference)))
                    .size(TS.caption)
                    .color(resolve(look.tokens).ink3)
                    .boxed(),
            ]
            .spacing(SP.s)
            .padding(crate::kit::inset::horizontal(SP.xs))
            .boxed(),
        );
    }
    list.boxed()
}

/// The references grouped as the read resolved them (#3095).
fn resolved_references<'a>(
    look: Look<'a>,
    report: &'a ReferenceReport,
) -> Element<'a, NotebookMsg> {
    if report.references.is_empty() {
        return quiet(look, ids::NOTEBOOK_TAB_REFERENCES_EMPTY);
    }
    super::references::grouped(look, report)
}

pub(super) fn kind_label(reference: &Reference) -> MessageId {
    match reference {
        Reference::Component(_) => ids::NOTEBOOK_TAB_KIND_COMPONENT,
        Reference::Pin { .. } => ids::NOTEBOOK_TAB_KIND_PIN,
        Reference::Net(_) => ids::NOTEBOOK_TAB_KIND_NET,
    }
}

fn group<'a>(look: Look<'a>, label: MessageId) -> Element<'a, NotebookMsg> {
    group_line(look, look.t(label))
}

fn group_line<'a>(look: Look<'a>, line: Localized) -> Element<'a, NotebookMsg> {
    text(line)
        .size(TS.section)
        .color(resolve(look.tokens).ink3)
        .boxed()
}

fn quiet<'a>(look: Look<'a>, label: MessageId) -> Element<'a, NotebookMsg> {
    text(look.t(label))
        .size(TS.dense)
        .color(resolve(look.tokens).ink3)
        .boxed()
}

/// The side panel folded to its strip (#3099, Q25): a button per panel;
/// one opens that panel over the editor, the open one's closes it.
pub(super) fn strip<'a>(look: Look<'a>, tab: &'a NotebookTab) -> Element<'a, NotebookMsg> {
    let mut buttons: Column<Element<'a, NotebookMsg>> =
        column![].spacing(SP.xs).align_x(Alignment::Center);
    for panel in SidePanel::ALL {
        let open = tab.panes.side_open && tab.panel == panel;
        let ink = if open {
            ti(look.tokens.accent)
        } else {
            ti(look.tokens.text_secondary)
        };
        let face = button(text(look.t(strip_label(panel))).size(TS.body).color(ink))
            .padding([SP.xs, SP.s])
            .style(crate::styles::ghost_button(look.tokens))
            .on_press(NotebookMsg::SideStripPicked {
                project_id: look.id,
                panel,
            });
        buttons = buttons.push(hint_tooltip(
            face.boxed(),
            look.t(panel_label(panel)),
            look.tokens,
            iced::widget::tooltip::Position::Right,
        ));
    }
    container(buttons)
        .padding([SP.s, SP.xs])
        .height(Length::Fill)
        .boxed()
}

fn strip_label(panel: SidePanel) -> MessageId {
    match panel {
        SidePanel::Outline => ids::NOTEBOOK_TAB_STRIP_OUTLINE,
        SidePanel::Pages => ids::NOTEBOOK_TAB_STRIP_PAGES,
        SidePanel::References => ids::NOTEBOOK_TAB_STRIP_REFERENCES,
    }
}
