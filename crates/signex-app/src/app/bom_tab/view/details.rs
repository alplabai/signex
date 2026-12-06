//! The details column (mockup row 113): the selected line's value and
//! designators, its status, "Line N · q per board · Q for ×B", the
//! cross-probe link, a note for a line with no MPN, and its parameters.
//! With no line to show it says so.

use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Element, Font, Length, Widget as _, font::Weight};
use signex_i18n::{UserText, ids, t};
use signex_output::bom::studio::StudioLine;
use signex_widgets::{Label, text};

use super::{SP, Studio, TS, table};
use crate::app::Message;
use crate::app::bom_tab::msg::TabEvent;
use crate::kit::button as kit_button;
use crate::kit::callout::callout;
use crate::kit::pane_scroll::pane_scroll_room;
use crate::kit::{EmptyState, empty_state};
use crate::styles::tokens::resolve;
use crate::styles::{DialogIcon, ti};

/// Width of a parameter's name.
const KEY_WIDTH: f32 = 96.0;

/// The details of the selected line, or the empty state.
pub(super) fn view<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    // Approved lists with no line are shown above whatever else the column
    // shows, so none is ever out of sight.
    let main = shown(s);
    match crate::app::bom_tab::edit::stranded_block(s) {
        Some(block) => Column::<Element<'a, Message>>::new()
            .push(container(block).width(Length::Fill).boxed())
            .push(main)
            .boxed(),
        None => main,
    }
}

fn shown<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    // The Find alternates review takes the column's place.
    if let Some(review) = crate::app::bom_tab::edit::review_panel(s) {
        return pane_scroll_room(s.tokens, review).boxed();
    }
    match s.tab.selected_line() {
        Some(line) => pane_scroll_room(s.tokens, of_line(s, line)).boxed(),
        None => empty_state(
            s.tokens,
            EmptyState {
                title: s.words(ids::BOM_STUDIO_NO_LINE_TITLE).into(),
                hint: Some(s.words(ids::BOM_STUDIO_NO_LINE_TEXT).into()),
                actions: Vec::new(),
            },
        ),
    }
}

fn of_line<'a>(s: &Studio<'a>, line: &StudioLine) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let boards = s.tab.model().map_or(s.tab.boards, |m| m.build_quantity);
    let semibold = Font {
        weight: Weight::Semibold,
        ..signex_widgets::ui_font::regular()
    };
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let title = Column::<Element<'a, Message>>::new()
        .push(
            text(UserText::new(line.value.clone()))
                .size(TS.label)
                .color(ti(s.tokens.text))
                .font(semibold)
                .boxed(),
        )
        .push(
            text(UserText::new(line.designators.join(", ")))
                .size(TS.caption)
                .color(r.ink3)
                .font(mono)
                .boxed(),
        );
    let header = Row::<Element<'a, Message>>::new()
        .align_y(Alignment::Start)
        .push(title.boxed())
        .push(Space::new().width(Length::Fill).boxed())
        .push(table::status_mark(s, line));
    let summary = t!(
        s.i18n,
        ids::BOM_STUDIO_DETAIL_LINE,
        "line" => line.index,
        "per" => line.per_board,
        "need" => line.need,
        "boards" => boards
    );
    let mut column = Column::<Element<'a, Message>>::new()
        .width(Length::Fill)
        .spacing(SP.m)
        .push(header.boxed())
        .push(text(summary).size(TS.caption).color(r.ink3).boxed())
        .push(kit_button::small_labelled(
            s.words(ids::BOM_STUDIO_CROSS_PROBE).into(),
            kit_button::link(s.tokens),
            Some(s.send(TabEvent::CrossProbeRequested(line.id.clone()))),
        ));
    if let Some(approved) = crate::app::bom_tab::edit::approved_block(s, line) {
        column = column.push(approved);
    }
    if line.mpn.is_none() && !line.dnp {
        column = column.push(no_mpn_note(s));
    }
    column
        .push(
            text(s.words(ids::BOM_STUDIO_PARAMETERS))
                .size(TS.label)
                .color(ti(s.tokens.text))
                .font(semibold)
                .boxed(),
        )
        .push(parameters(s, line))
        .boxed()
}

/// The warning for a line with no MPN, and Search suppliers…, which a later
/// unit enables.
fn no_mpn_note<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    Column::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .push(callout(
            s.tokens,
            DialogIcon::Warn,
            s.words(ids::BOM_STUDIO_NO_MPN_NOTE),
        ))
        .push(kit_button::small_labelled(
            s.words(ids::BOM_STUDIO_SEARCH_SUPPLIERS).into(),
            kit_button::small(s.tokens),
            None,
        ))
        .boxed()
}

/// Value, Footprint, Description, MPN, Manufacturer and the sheets of the
/// line's parts, a name and its value on each row.
fn parameters<'a>(s: &Studio<'a>, line: &StudioLine) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let user = |value: &str| -> Label<'a> { UserText::new(value.to_string()).into() };
    let dash = || -> Label<'a> { s.words(ids::BOM_STUDIO_NONE).into() };
    let sheets = sheets_of(s, line);
    let mpn_missing = line.mpn.is_none();
    // (name, value, mono face, warning ink)
    let rows: Vec<(signex_i18n::MessageId, Label<'a>, bool, bool)> = vec![
        (ids::BOM_STUDIO_PARAM_VALUE, user(&line.value), false, false),
        (
            ids::BOM_STUDIO_PARAM_FOOTPRINT,
            if line.footprint.trim().is_empty() {
                s.words(ids::BOM_STUDIO_ISSUE_NO_FOOTPRINT).into()
            } else {
                user(&line.footprint)
            },
            true,
            false,
        ),
        (
            ids::BOM_STUDIO_PARAM_DESCRIPTION,
            user(&line.description),
            false,
            false,
        ),
        (
            ids::BOM_STUDIO_PARAM_MPN,
            match &line.mpn {
                Some(mpn) => user(mpn),
                None => s.words(ids::BOM_STUDIO_PARAM_MISSING).into(),
            },
            !mpn_missing,
            mpn_missing,
        ),
        (
            ids::BOM_STUDIO_PARAM_MANUFACTURER,
            line.manufacturer.as_deref().map_or_else(dash, user),
            false,
            false,
        ),
        (
            ids::BOM_STUDIO_PARAM_SHEETS,
            if sheets.is_empty() {
                dash()
            } else {
                user(&sheets)
            },
            true,
            false,
        ),
    ];
    let mut grid = Column::<Element<'a, Message>>::new()
        .width(Length::Fill)
        .spacing(SP.s);
    for (name, value, is_mono, is_warned) in rows {
        let ink = if is_warned {
            ti(s.tokens.warning)
        } else {
            ti(s.tokens.text)
        };
        let mut shown = text(value)
            .size(TS.body)
            .color(ink)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill);
        if is_mono {
            shown = shown.font(mono);
        }
        grid = grid.push(
            Row::<Element<'a, Message>>::new()
                .spacing(SP.m)
                .align_y(Alignment::Start)
                .push(
                    container(text(s.words(name)).size(TS.body).color(r.ink3))
                        .width(Length::Fixed(KEY_WIDTH))
                        .boxed(),
                )
                .push(shown.boxed())
                .boxed(),
        );
    }
    grid.boxed()
}

/// The sheets of the line's parts, each named once, in the line's order.
fn sheets_of(s: &Studio<'_>, line: &StudioLine) -> String {
    let Some(built) = s.tab.built.as_ref() else {
        return String::new();
    };
    let mut names: Vec<&str> = Vec::new();
    for designator in &line.designators {
        if let Some(place) = built.places.get(designator)
            && !names.contains(&place.sheet.as_str())
        {
            names.push(place.sheet.as_str());
        }
    }
    names.join(", ")
}
