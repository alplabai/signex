//! The preview (mockup row 195): the compiled page in the theme's page
//! colours (decided as drawn: under Graphite Dark the page is dark, the PDF
//! prints white), the zoom readout and the page navigator, and on an error
//! the last good compile under a red banner with Go to error instead of a
//! blank page. The pointer on the page reads the compile's page map
//! (`notebook_tab::page_map`): a click, a hover on a reference, a
//! right-click menu, Ctrl+wheel to zoom.

use iced::widget::{Column, Space, Stack, column, container, image, mouse_area, row, scrollable};
use iced::{Alignment, Background, Border, ContentFit, Element, Length, Size, Theme, Widget as _};
use signex_i18n::{ids, t};
use signex_notebook::{CONTEXT_ACTIONS, DiagnosticSeverity, PagePoint, PageReference};
use signex_widgets::command_wheel::CommandWheel;
use signex_widgets::{button, text};

use super::editor::main_problems;
use super::place::CardPlace;
use super::{Look, SP, TS};
use crate::app::Message;
use crate::app::notebook_tab::open::MAIN_FILE;
use crate::app::notebook_tab::{NotebookMsg, NotebookTab, ShownPage, Zoom};
use crate::styles::tokens::resolve;
use crate::styles::{Radii, ti};

/// The width of the ring around a block landed on, px.
const RING_WIDTH: f32 = 2.0;

/// What the pane's padding, the page's margin and the scrollbar take from
/// the pane's width.
pub(super) const PAGE_INSET: f32 = SP.s * 4.0 + 10.0;

/// The margin lane folded over the page (#3099, Q25): its Hide / Show
/// toggle sits in the navigator row and the lane over the page under the
/// header, so neither covers the navigator or a failed compile's banner
/// (#3388, Q5). The page keeps a strip beside the lane (Q6).
#[derive(Debug, Clone, Copy)]
pub(super) struct FoldedLane {
    /// Where the lane's reference card goes.
    pub card_at: CardPlace,
}

pub(super) fn view<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    folded: Option<FoldedLane>,
) -> Element<'a, Message> {
    iced::widget::responsive(move |size: Size| pane(look, tab, size.width, folded)).boxed()
}

/// The pane at `width` pixels: what the page and the readout scale by.
fn pane<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    width: f32,
    folded: Option<FoldedLane>,
) -> Element<'a, Message> {
    let fit = Fit {
        available: (width - PAGE_INSET).max(1.0),
        page_width_pt: shown_size(tab).map_or(0.0, |size| size.width),
    };
    let mut pane: Column<Element<'a, Message>> = column![].spacing(SP.s).padding(SP.s);
    if let Some(banner) = failed_banner(look, tab) {
        pane = pane.push(banner.map(Message::from).boxed());
    }
    let lane_shown = folded.map(|_| tab.panes.lane_shown(tab));
    pane = pane.push(
        navigator(look, tab, fit, lane_shown)
            .map(Message::from)
            .boxed(),
    );
    let page = page_or_waiting(look, tab, fit).map(Message::from).boxed();
    let page = match folded {
        Some(folded) if lane_shown == Some(true) => lane_over_page(look, tab, page, folded),
        _ => page,
    };
    pane.push(page).height(Length::Fill).boxed()
}

/// The page under the folded lane, which takes the page's right side at
/// the lane's width.
fn lane_over_page<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    page: Element<'a, Message>,
    folded: FoldedLane,
) -> Element<'a, Message> {
    let Some(lane) = super::lane::view(look, tab, folded.card_at) else {
        return page;
    };
    let lane = container(lane)
        .width(Length::Fixed(super::PANE_WIDTHS.lane))
        .height(Length::Fill)
        .style(crate::styles::card(look.tokens));
    let layer = container(lane)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right);
    Stack::new()
        .push(page)
        .push(layer.boxed())
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}

/// The page, or what the preview says before it has one.
fn page_or_waiting<'a>(look: Look<'a>, tab: &'a NotebookTab, fit: Fit) -> Element<'a, NotebookMsg> {
    match (&tab.compile.shown, shown_size(tab)) {
        (Some(shown), Some(size)) => page_view(look, tab, shown, size, fit),
        _ => container(
            text(look.t(waiting_label(tab)))
                .size(TS.body)
                .color(ti(look.tokens.text_secondary)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .boxed(),
    }
}

/// The pane width the page fits and the shown page's width in points.
#[derive(Clone, Copy)]
struct Fit {
    available: f32,
    page_width_pt: f32,
}

impl Fit {
    fn px_per_pt(self, zoom: Zoom) -> f32 {
        zoom.shown_px_per_pt(self.available, self.page_width_pt)
    }
}

/// The size in points of the page the preview shows.
pub(super) fn shown_size(tab: &NotebookTab) -> Option<Size> {
    let shown = tab.compile.shown.as_ref()?;
    let good = tab.compile.last_good.as_ref()?;
    let info = good.status.pages.get(shown.page)?;
    Some(Size::new(info.width_pt as f32, info.height_pt as f32))
}

/// The page at the zoom, under the pointer's messages, scrolled in both
/// directions, with the reference menu over it when one is open.
fn page_view<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    shown: &ShownPage,
    size: Size,
    fit: Fit,
) -> Element<'a, NotebookMsg> {
    let id = look.id;
    let scale = fit.px_per_pt(tab.preview.zoom);
    let page = shown.page;
    let picture = image(shown.handle.clone())
        .content_fit(ContentFit::Fill)
        .width(Length::Fixed(size.width * scale))
        .height(Length::Fixed(size.height * scale));
    let pointed = mouse_area(picture)
        .on_move(move |at| NotebookMsg::PageHovered {
            project_id: id,
            at: Some(PagePoint {
                page,
                x: f64::from(at.x / scale),
                y: f64::from(at.y / scale),
            }),
        })
        .on_exit(NotebookMsg::PageHovered {
            project_id: id,
            at: None,
        })
        .on_press(NotebookMsg::PageClicked { project_id: id })
        .on_right_press(NotebookMsg::PageMenuRequested { project_id: id })
        .boxed();
    let menu = tab
        .preview
        .menu
        .as_ref()
        .filter(|menu| menu.rect.page == page);
    let mut layers = vec![pointed];
    if let Some(ring) = block_ring(look, tab, page, scale) {
        layers.push(ring);
    }
    if let Some(ring) = focus_ring(look, tab, page, scale) {
        layers.push(ring);
    }
    if let Some(menu) = menu {
        layers.push(reference_menu(look, menu, scale));
    }
    // #3522: a timing figure's Copy as SVG, Save SVG… and Show in source.
    if let Some(figure) = tab
        .timing
        .figure_menu
        .as_ref()
        .filter(|figure| figure.at.page == page)
    {
        layers.push(super::timing::figure_menu(look, figure, scale));
    }
    let content = match layers.len() {
        1 => layers.remove(0),
        _ => Stack::with_children(layers).boxed(),
    };
    // A fixed width, as a scrollable that scrolls sideways needs: the pane's
    // when the page is narrower, so it stays centred.
    let across = (size.width * scale).max(fit.available) + SP.s * 2.0;
    let scrolled = scrollable(
        container(content)
            .padding(SP.s)
            .center_x(Length::Fixed(across)),
    )
    .id(crate::app::notebook_tab::landing::PREVIEW_SCROLL_ID)
    // How far it is scrolled places the lane's card (#3094) and is kept
    // for Back to notebook (decision Q10).
    .on_scroll(move |scroll| {
        let at = scroll.viewport.absolute_offset();
        NotebookMsg::PreviewScrolled {
            project_id: id,
            x: at.x,
            y: at.y,
        }
    })
    .direction(crate::styles::thin_both())
    .style(crate::styles::scrollbar_style(look.tokens))
    .width(Length::Fill)
    .height(Length::Fill);
    let zoom = tab.preview.zoom;
    Element::from(CommandWheel::new(scrolled.boxed(), move |up| {
        NotebookMsg::ZoomPicked {
            project_id: id,
            zoom: zoom.stepped(fit.available, fit.page_width_pt, up),
        }
    }))
}

/// The right-click menu of a reference on the page, under the reference.
fn reference_menu<'a>(
    look: Look<'a>,
    menu: &PageReference,
    scale: f32,
) -> Element<'a, NotebookMsg> {
    let rows = CONTEXT_ACTIONS.iter().map(|&action| {
        let label = crate::app::notebook_references::views::action_label(look.i18n, action, 0);
        button(text(label).size(TS.caption))
            .width(Length::Fill)
            .padding([SP.xs, SP.s])
            .style(crate::styles::menu_item(look.tokens))
            .on_press(NotebookMsg::PageMenuPicked {
                project_id: look.id,
                action,
            })
            .boxed()
    });
    let card = container(Column::with_children(rows).width(Length::Fixed(TS.body * 12.0)))
        .padding(SP.xs)
        .style(crate::styles::context_menu(look.tokens));
    let left = menu.rect.x as f32 * scale;
    let top = (menu.rect.y + menu.rect.height) as f32 * scale;
    column![
        Space::new().height(Length::Fixed(top)),
        row![Space::new().width(Length::Fixed(left)), card],
    ]
    .boxed()
}

/// The ring around a block a badge landed on (mockup row 197), where the
/// block prints on `page`; none once its two seconds are up.
fn block_ring<'a>(
    look: Look<'a>,
    tab: &NotebookTab,
    page: usize,
    scale: f32,
) -> Option<Element<'a, NotebookMsg>> {
    let ring = tab.from_schematic.ring?;
    let notebook = tab.compile.last_good.as_ref()?.notebook.as_ref()?;
    let rect = notebook
        .bounds_of(MAIN_FILE, ring.lines.first, ring.lines.last)
        .into_iter()
        .find(|rect| rect.page == page)?;
    Some(ring_round(look, rect, scale, SP.xs))
}

/// The focus ring round the reference Tab moved to (#3212), on `page`. The
/// reference's own drawing, a stale one's amber included, shows through.
fn focus_ring<'a>(
    look: Look<'a>,
    tab: &NotebookTab,
    page: usize,
    scale: f32,
) -> Option<Element<'a, NotebookMsg>> {
    let focus = tab.preview.focus.as_ref().filter(|f| f.rect.page == page)?;
    Some(ring_round(look, focus.rect, scale, 1.0))
}

/// An accent ring `gap` px outside `rect` on the page drawn at `scale`.
fn ring_round<'a>(
    look: Look<'a>,
    rect: signex_notebook::PageRect,
    scale: f32,
    gap: f32,
) -> Element<'a, NotebookMsg> {
    let accent = ti(look.tokens.accent);
    let frame = container(Space::new())
        .width(Length::Fixed(rect.width as f32 * scale + gap * 2.0))
        .height(Length::Fixed(rect.height as f32 * scale + gap * 2.0))
        .style(move |_: &Theme| container::Style {
            border: Border {
                width: RING_WIDTH,
                color: accent,
                radius: Radii::GRAPHITE.control.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let left = (rect.x as f32 * scale - gap).max(0.0);
    let top = (rect.y as f32 * scale - gap).max(0.0);
    column![
        Space::new().height(Length::Fixed(top)),
        row![Space::new().width(Length::Fixed(left)), frame],
    ]
    .boxed()
}

/// What the preview says before it has a page.
fn waiting_label(tab: &NotebookTab) -> signex_i18n::MessageId {
    if tab.compile.running.is_some() && tab.compile.last.is_none() {
        ids::NOTEBOOK_TAB_COMPILING
    } else {
        ids::NOTEBOOK_TAB_PREVIEW_NONE
    }
}

/// "Preview", the zoom readout with −, + and Fit width, and "page 3 of 12"
/// with the previous and next page; it wraps when the pane is narrow. With
/// the lane folded (`lane_shown` given), its Hide / Show toggle ends the
/// row (#3388).
fn navigator<'a>(
    look: Look<'a>,
    tab: &NotebookTab,
    fit: Fit,
    lane_shown: Option<bool>,
) -> Element<'a, NotebookMsg> {
    let r = resolve(look.tokens);
    let count = tab
        .compile
        .last_good
        .as_ref()
        .map_or(0, |good| good.status.pages.len());
    let id = look.id;
    let small = |label, msg: Option<NotebookMsg>| {
        button(text(look.t(label)).size(TS.caption))
            .padding(crate::kit::inset::horizontal(SP.s))
            .style(crate::styles::ghost_button(look.tokens))
            .on_press_maybe(msg)
            .boxed()
    };
    let step = |label, forward: bool, enabled: bool| {
        small(
            label,
            enabled.then_some(NotebookMsg::PageStepped {
                project_id: id,
                forward,
            }),
        )
    };
    let zoom = tab.preview.zoom;
    let zoomed = |larger: bool| {
        Some(NotebookMsg::ZoomPicked {
            project_id: id,
            zoom: zoom.stepped(fit.available, fit.page_width_pt, larger),
        })
    };
    let percent = zoom.percent_text(fit.available, fit.page_width_pt);
    let readout = t!(look.i18n, ids::NOTEBOOK_TAB_ZOOM_PERCENT, "percent" => percent.as_str());
    let fit_width = (zoom != Zoom::FitWidth).then_some(NotebookMsg::ZoomPicked {
        project_id: id,
        zoom: Zoom::FitWidth,
    });
    let zoom_row = row![
        small(ids::NOTEBOOK_TAB_ZOOM_OUT, zoomed(false)),
        text(readout).size(TS.caption).color(r.ink3).boxed(),
        small(ids::NOTEBOOK_TAB_ZOOM_IN, zoomed(true)),
        small(ids::NOTEBOOK_TAB_ZOOM_FIT, fit_width),
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center);
    let shown = if count == 0 { 0 } else { tab.page + 1 };
    let at = t!(
        look.i18n,
        ids::NOTEBOOK_TAB_PREVIEW_PAGE,
        "page" => shown,
        "count" => count
    );
    let page_row = row![
        step(ids::NOTEBOOK_TAB_PREVIOUS_PAGE, false, tab.page > 0),
        text(at).size(TS.caption).color(r.ink3).boxed(),
        step(ids::NOTEBOOK_TAB_NEXT_PAGE, true, tab.page + 1 < count),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    let mut header = row![
        text(look.t(ids::NOTEBOOK_TAB_VIEW_PREVIEW))
            .size(TS.section)
            .color(r.ink3)
            .boxed(),
        zoom_row.boxed(),
        page_row.boxed(),
    ];
    if let Some(shown) = lane_shown {
        let label = if shown {
            ids::NOTEBOOK_TAB_LANE_HIDE
        } else {
            ids::NOTEBOOK_TAB_LANE_SHOW
        };
        header = header.push(
            button(text(look.t(label)).size(TS.caption))
                .padding(crate::kit::inset::horizontal(SP.s))
                .style(crate::styles::outline_button(look.tokens))
                .on_press(NotebookMsg::LaneFoldToggled { project_id: id })
                .boxed(),
        );
    }
    header
        .spacing(SP.m)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(SP.xs)
        .boxed()
}

/// On a failed compile: where it failed, from when the preview is, and Go
/// to error; the button wraps under the message when the pane is narrow.
fn failed_banner<'a>(look: Look<'a>, tab: &NotebookTab) -> Option<Element<'a, NotebookMsg>> {
    if !tab.compile.failed() {
        return None;
    }
    let line = main_problems(tab)
        .find(|d| d.severity == DiagnosticSeverity::Error)
        .map(|d| d.line);
    let time = tab
        .compile
        .last_good
        .as_ref()
        .map(|good| good.finished_at.clone())
        .unwrap_or_default();
    let message = t!(
        look.i18n,
        ids::NOTEBOOK_TAB_FAILED_BANNER,
        "line" => line.unwrap_or(0),
        "time" => time.as_str()
    );
    let mut content = row![text(message).size(TS.caption).boxed()]
        .spacing(SP.s)
        .align_y(Alignment::Center);
    if let Some(line) = line {
        content = content.push(
            button(text(look.t(ids::NOTEBOOK_TAB_GO_TO_ERROR)).size(TS.caption))
                .padding([SP.xs, SP.s])
                .style(crate::styles::outline_button(look.tokens))
                .on_press(NotebookMsg::LinePicked {
                    project_id: look.id,
                    line,
                })
                .boxed(),
        );
    }
    let (fill, ink) = crate::styles::pill_colors(look.tokens, crate::styles::PillTone::Err);
    Some(
        container(content.wrap().vertical_spacing(SP.xs))
            .padding([SP.s, SP.m])
            .width(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(fill)),
                text_color: Some(ink),
                border: Border {
                    radius: Radii::GRAPHITE.control.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .boxed(),
    )
}
