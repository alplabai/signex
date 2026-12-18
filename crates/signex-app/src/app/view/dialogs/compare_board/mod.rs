//! The Compare Board with Schematic dialog (#2462, mockup row 162): the kit
//! title bar, the kind chips and "Set shown rows", the table (`table.rs`),
//! the in-sync card, and the kit footer: Compare again and Export report…
//! with the counts at the left, Close / Apply at the right. The
//! confirmation listing board deletions: `confirm.rs`. State and rules:
//! `app/compare_board/`.

use std::sync::LazyLock;

use iced::widget::{Column, Row, Space, column, container, row, svg};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_engine::pcb::eco::{CompareKind, CompareReport, Direction};
use signex_i18n::{I18n, Localized, MessageId, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::chips::{ChipMetrics, chip};
use signex_widgets::segmented::segmented_disabled;
use signex_widgets::{Label, button, segmented, text};

use crate::app::compare_board::CompareBoardState;
use crate::app::{CompareBoardMsg, Message, Signex};
use crate::kit::dialog_footer::{FooterAction, FooterKind, dialog_footer_with};
use crate::kit::metrics::DIALOG_FOOTER_GAP;
use crate::styles::{Spacing, TypeScale, chip_style, ti, tokens};

#[cfg(test)]
mod card_tests;
mod confirm;
#[cfg(test)]
mod link_row_tests;
#[cfg(test)]
mod schematic_side_tests;
mod staged;
#[cfg(test)]
mod staged_tests;
mod table;

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Design size of the dialog (mockup row 162).
const SIZE: (f32, f32) = (1060.0, 640.0);
/// Side of a button glyph (13 px at the 12 px body).
const BUTTON_GLYPH: f32 = TS.body * 13.0 / 12.0;

fn cb(msg: CompareBoardMsg) -> Message {
    Message::from(msg)
}

/// The kinds' chip labels, in report order.
fn kind_chip_id(kind: CompareKind) -> MessageId {
    match kind {
        CompareKind::MissingOnBoard => ids::COMPARE_BOARD_KIND_MISSING,
        CompareKind::ExtraOnBoard => ids::COMPARE_BOARD_KIND_EXTRA,
        CompareKind::NetDifference => ids::COMPARE_BOARD_KIND_NETS,
        CompareKind::FootprintMismatch => ids::COMPARE_BOARD_KIND_FOOTPRINTS,
        CompareKind::ValueChange => ids::COMPARE_BOARD_KIND_VALUES,
    }
}

fn direction_id(direction: Direction) -> MessageId {
    match direction {
        Direction::UpdatePcb => ids::COMPARE_BOARD_UPDATE_PCB,
        Direction::UpdateSchematic => ids::COMPARE_BOARD_UPDATE_SCHEMATIC,
        Direction::Skip => ids::COMPARE_BOARD_SKIP,
    }
}

/// The dialog's stroke glyphs (16 x 16, mockup row 162's sprite), drawn in the ink
/// they are given.
#[derive(Debug, Clone, Copy)]
enum Glyph {
    Refresh,
    Down,
    Ok,
    Schematic,
    Board,
    Route,
    Edit,
    ArrowRight,
    ArrowLeft,
}

const GLYPH_REFRESH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="M13 8a5 5 0 11-1.5-3.6M13 2.5v3h-3"/></svg>"##;
const GLYPH_DOWN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="M8 2.5v8M4.5 7.5L8 11l3.5-3.5M3 13.5h10"/></svg>"##;
const GLYPH_OK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8" r="5.8" stroke-width="1.3"/><path d="M5.5 8.2l1.8 1.8 3.3-3.6" stroke-width="1.4"/></svg>"##;
const GLYPH_SCHEMATIC: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.3" stroke-linecap="round"><path d="M2 8h3M11 8h3"/><rect x="5" y="5" width="6" height="6" rx="1"/></svg>"##;
const GLYPH_BOARD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.3"><rect x="2" y="2.5" width="12" height="11" rx="1.5"/><circle cx="5" cy="5.5" r="1" fill="#000" stroke="none"/><path d="M5 5.5h3.5v5H11" stroke-width="1.2"/></svg>"##;
const GLYPH_ROUTE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 12.5h4l3-6h4"/><circle cx="2.5" cy="12.5" r="1.3" fill="#000" stroke="none"/><circle cx="13.5" cy="6.5" r="1.3" fill="#000" stroke="none"/></svg>"##;
const GLYPH_EDIT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.3" stroke-linejoin="round"><path d="M3 13l.6-2.8 7-7 2.2 2.2-7 7z"/></svg>"##;
const GLYPH_ARROW_RIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M3 8h9.5M9.5 5l3 3-3 3"/></svg>"##;
const GLYPH_ARROW_LEFT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M13 8H3.5M6.5 5l-3 3 3 3"/></svg>"##;

/// The glyphs parsed once, in [`Glyph`] order.
static GLYPHS: LazyLock<[svg::Handle; 9]> = LazyLock::new(|| {
    [
        GLYPH_REFRESH,
        GLYPH_DOWN,
        GLYPH_OK,
        GLYPH_SCHEMATIC,
        GLYPH_BOARD,
        GLYPH_ROUTE,
        GLYPH_EDIT,
        GLYPH_ARROW_RIGHT,
        GLYPH_ARROW_LEFT,
    ]
    .map(svg::Handle::from_memory)
});

/// `which` at `side` px in `ink`.
fn glyph<'a>(which: Glyph, side: f32, ink: Color) -> Element<'a, Message> {
    crate::styles::tinted_glyph(GLYPHS[which as usize].clone(), side, ink)
}

impl Signex {
    pub(in crate::app::view) fn view_compare_board_dialog(&self) -> Element<'_, Message> {
        view_compare_board_dialog(self)
    }

    fn view_compare_board_card(&self) -> Element<'_, Message> {
        view_compare_board_card(self)
    }

    /// Why Apply did nothing (or only the board side), else why it cannot
    /// run now; `None` when it can.
    fn compare_board_banner<'a>(
        &self,
        state: &CompareBoardState,
        tokens: &ThemeTokens,
    ) -> Option<Element<'a, Message>> {
        compare_board_banner(self, state, tokens)
    }

    /// The kit footer: Compare again, Export report… and the counts at the
    /// left; Close and Apply at the right. With no rows (in sync, reading,
    /// failed) Compare again and Close only.
    fn compare_board_footer<'a>(
        &self,
        state: &CompareBoardState,
        report: Option<&CompareReport>,
        i18n: &I18n,
        tokens: &ThemeTokens,
    ) -> Element<'a, Message> {
        compare_board_footer(self, state, report, i18n, tokens)
    }
}

fn view_compare_board_dialog(app: &Signex) -> Element<'_, Message> {
    app.wrap_centred_dialog(app.view_compare_board_card(), SIZE)
}

fn view_compare_board_card(app: &Signex) -> Element<'_, Message> {
    let Some(state) = app.ui_state.compare_board.as_ref() else {
        return container(Space::new()).boxed();
    };
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let report = state.report().filter(|_| state.failure().is_none());
    let in_sync = report.is_some_and(CompareReport::in_sync) && state.is_ready();
    let mut body = Column::new().width(Length::Fill).height(Length::Fill);
    match report {
        Some(report) if !in_sync => {
            body = body
                .push(chips_bar(state, report, i18n, tokens))
                .push(crate::kit::divider::horizontal(tokens));
            if let Some(line) = app.compare_board_banner(state, tokens) {
                body = body.push(line);
            }
            body = body.push(table::view(state, report, i18n, tokens));
        }
        Some(report) => body = body.push(in_sync_card(report, i18n, tokens)),
        None => body = body.push(phase_card(state, i18n, tokens)),
    }
    let rows = report.filter(|_| !in_sync);
    // The title bar's X and Esc close the dialog; no Enter is claimed
    // (Apply writes the board, so it is never a key's default).
    let spec = app
        .kit_sized_spec(
            "compare-board",
            t!(i18n, ids::COMPARE_BOARD_TITLE).into(),
            cb(CompareBoardMsg::CloseRequested),
            SIZE,
        )
        .subtitle(subtitle(state, i18n).into())
        .footer_element(app.compare_board_footer(state, rows, i18n, tokens));
    crate::kit::modal_card(tokens, spec, body.boxed(), None)
}

fn compare_board_banner<'a>(
    app: &Signex,
    state: &CompareBoardState,
    tokens: &ThemeTokens,
) -> Option<Element<'a, Message>> {
    let (why, ink) = match state.error() {
        Some(why) => (why.to_string(), tokens::danger(tokens)),
        None if state.is_ready() => (app.compare_board_apply_block()?, ti(tokens.warning)),
        None => return None,
    };
    Some(
        container(
            text(signex_i18n::UserText::new(why))
                .size(TS.body)
                .color(ink),
        )
        .padding([SP.s, SP.l])
        .width(Length::Fill)
        .boxed(),
    )
}

fn compare_board_footer<'a>(
    app: &Signex,
    state: &CompareBoardState,
    report: Option<&CompareReport>,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let again = FooterAction {
        kind: FooterKind::Secondary,
        label: t!(i18n, ids::COMPARE_BOARD_AGAIN).into(),
        on_press: (!state.checking).then(|| cb(CompareBoardMsg::CompareAgainRequested)),
        icon: Some(GLYPHS[Glyph::Refresh as usize].clone()),
    };
    let close = FooterAction {
        kind: FooterKind::Cancel,
        label: t!(i18n, ids::COMPARE_BOARD_CLOSE).into(),
        on_press: Some(cb(CompareBoardMsg::CloseRequested)),
        icon: None,
    };
    let Some(report) = report else {
        return dialog_footer_with(tokens, vec![again, close], None, None);
    };
    let ready = state.is_ready() && !state.checking;
    let counts = report.counts();
    let can_apply = ready && counts.applied() > 0 && app.compare_board_apply_block().is_none();
    let apply = FooterAction {
        kind: FooterKind::Primary,
        label: t!(i18n, ids::COMPARE_BOARD_APPLY, "count" => counts.applied()).into(),
        on_press: can_apply.then(|| cb(CompareBoardMsg::ApplyRequested)),
        icon: None,
    };
    // The counts are the footer's left note, after Export report….
    let caption = text(footer_caption(state, report, i18n))
        .size(TS.caption)
        .color(tokens::resolve(tokens).ink3)
        .boxed();
    let lead = Row::<Element<'a, Message>>::new()
        .spacing(DIALOG_FOOTER_GAP)
        .align_y(Alignment::Center)
        .push(export_button(i18n, tokens, ready))
        .push(caption);
    dialog_footer_with(tokens, vec![again, close, apply], Some(lead.boxed()), None)
}

/// `[n of N shown · ]X to PCB · Y to schematic[ · Z skipped]`.
fn footer_caption(state: &CompareBoardState, report: &CompareReport, i18n: &I18n) -> Localized {
    let counts = report.counts();
    let (to_pcb, to_schematic, skipped) = (counts.to_pcb, counts.to_schematic, counts.skipped);
    match (state.filter(), skipped > 0) {
        (None, false) => t!(
            i18n,
            ids::COMPARE_BOARD_FOOTER,
            "to_pcb" => to_pcb,
            "to_schematic" => to_schematic
        ),
        (None, true) => t!(
            i18n,
            ids::COMPARE_BOARD_FOOTER_SKIPPED,
            "to_pcb" => to_pcb,
            "to_schematic" => to_schematic,
            "skipped" => skipped
        ),
        (Some(kind), false) => t!(
            i18n,
            ids::COMPARE_BOARD_FOOTER_SHOWN,
            "shown" => report.kind_count(Some(kind)),
            "total" => counts.total,
            "to_pcb" => to_pcb,
            "to_schematic" => to_schematic
        ),
        (Some(kind), true) => t!(
            i18n,
            ids::COMPARE_BOARD_FOOTER_SHOWN_SKIPPED,
            "shown" => report.kind_count(Some(kind)),
            "total" => counts.total,
            "to_pcb" => to_pcb,
            "to_schematic" => to_schematic,
            "skipped" => skipped
        ),
    }
}

/// The ghost Export report… button with its down glyph.
fn export_button<'a>(i18n: &I18n, tokens: &ThemeTokens, live: bool) -> Element<'a, Message> {
    let r = tokens::resolve(tokens);
    let ink = if live { r.accent_text } else { r.ink4 };
    let face = row![
        glyph(Glyph::Down, BUTTON_GLYPH, ink),
        text(t!(i18n, ids::COMPARE_BOARD_EXPORT))
            .size(TS.body)
            .color(ink)
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    button(face)
        .padding([SP.xs, SP.m])
        .on_press_maybe(live.then(|| cb(CompareBoardMsg::ExportRequested)))
        .style(crate::styles::link_button(tokens))
        .boxed()
}

/// The title bar's line after the title:
/// `<root sheet> ↔ <board> · compared HH:MM:SS`.
fn subtitle(state: &CompareBoardState, i18n: &I18n) -> Localized {
    match &state.compared_at {
        Some(time) => t!(
            i18n,
            ids::COMPARE_BOARD_SUBTITLE,
            "schematic" => state.schematic_name.clone(),
            "board" => state.board_name(),
            "time" => time.clone()
        ),
        None => t!(
            i18n,
            ids::COMPARE_BOARD_SUBTITLE_READING,
            "schematic" => state.schematic_name.clone(),
            "board" => state.board_name()
        ),
    }
}

/// The kind chips (All and the five kinds, each with its count), then
/// "Set shown rows:" and the three directions.
fn chips_bar<'a>(
    state: &CompareBoardState,
    report: &CompareReport,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let metrics = ChipMetrics::from_text_size(TS.body);
    let style = chip_style(tokens);
    let count = |kind| u32::try_from(report.kind_count(kind)).unwrap_or(u32::MAX);
    let filter = state.filter();
    let mut chips = Row::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(chip(
            t!(i18n, ids::COMPARE_BOARD_ALL),
            Some(count(None)),
            filter.is_none(),
            style,
            metrics,
            i18n,
            Some(cb(CompareBoardMsg::KindFilterPicked(None))),
        ));
    for kind in CompareKind::ALL {
        chips = chips.push(chip(
            t!(i18n, kind_chip_id(kind)),
            Some(count(Some(kind))),
            filter == Some(kind),
            style,
            metrics,
            i18n,
            Some(cb(CompareBoardMsg::KindFilterPicked(Some(kind)))),
        ));
    }
    let r = tokens::resolve(tokens);
    let choices = Direction::ALL.map(|d| (Some(d), Label::from(t!(i18n, direction_id(d)))));
    let shown = if state.directions_live() {
        segmented(choices, state.shown_choice, r.segmented(TS.caption), |d| {
            cb(CompareBoardMsg::ShownRowsDirectionPicked(
                d.unwrap_or(Direction::Skip),
            ))
        })
    } else {
        let grey = Color {
            a: crate::styles::DISABLED_OPACITY,
            ..r.ink4
        };
        let mut style = r.segmented(TS.caption).resting_ink(grey);
        style.active_ink = grey;
        segmented_disabled(choices, state.shown_choice, style)
    };
    let line = chips
        .push(Space::new().width(Length::Fill).boxed())
        .push(
            text(t!(i18n, ids::COMPARE_BOARD_SET_SHOWN))
                .size(TS.caption)
                .color(r.ink4)
                .boxed(),
        )
        .push(shown);
    container(line)
        .padding([SP.m, SP.l])
        .width(Length::Fill)
        .boxed()
}

/// Board and schematic match: the ok card, centred.
fn in_sync_card<'a>(
    report: &CompareReport,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = tokens::resolve(tokens);
    let compared = report.compared;
    let title = row![
        glyph(Glyph::Ok, TS.body * 16.0 / 12.0, ti(tokens.success)),
        text(t!(i18n, ids::COMPARE_BOARD_IN_SYNC_TITLE))
            .size(TS.body)
            .color(ti(tokens.text))
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    let body = text(t!(
        i18n,
        ids::COMPARE_BOARD_IN_SYNC_BODY,
        "parts" => compared.parts,
        "nets" => compared.nets,
        "footprints" => compared.footprints
    ))
    .size(TS.body)
    .color(r.ink3)
    .align_x(iced::alignment::Horizontal::Center);
    let radius = crate::styles::Radii::GRAPHITE.card;
    let fill = r.ok_soft;
    let card = container(
        column![title, body]
            .spacing(SP.xs)
            .width(Length::Fill)
            .align_x(Alignment::Center),
    )
    .padding(SP.l + SP.xs)
    .width(Length::Fixed(TS.body * 420.0 / 12.0))
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    });
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .boxed()
}

/// While reading, or why the read failed, centred.
fn phase_card<'a>(
    state: &CompareBoardState,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let line = match state.failure() {
        Some(why) => text(signex_i18n::UserText::new(why.to_string()))
            .size(TS.body)
            .color(tokens::danger(tokens)),
        None => text(t!(i18n, ids::COMPARE_BOARD_READING))
            .size(TS.body)
            .color(tokens::resolve(tokens).ink3),
    };
    container(line)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .boxed()
}
