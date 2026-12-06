//! The tab's top bar. Row one is the toolbar slot of the shell: Variant,
//! Build qty, Overage, the currency, the four stat tiles, the cache time and
//! Export. Row two sits over the table: the filter, the state chips, the
//! grouping and the column chooser.

use iced::widget::{Row, Space, container};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_output::bom::studio::{FilterCounts, StudioFilter};
use signex_widgets::doc_tab_shell::Toolbar;
use signex_widgets::{Label, text};

use super::{SP, Studio, TS, columns, text as words};
use crate::app::Message;
use crate::app::bom_tab::msg::{BomStudioMsg, TabEvent};
use crate::app::bom_tab::state::Menu;
use crate::app::bom_tab::update::FILTER_ID;
use crate::kit::{
    DropdownItem, DropdownMenu, SearchLook, button as kit_button, dropdown_menu, search_field_in,
    stat_tile, surface, unit_field,
};
use crate::styles::ti;
use crate::styles::tokens::resolve;

/// Width of the Variant select.
const VARIANT_WIDTH: f32 = 112.0;
/// Width of the Build qty box, with its unit.
const BOARDS_WIDTH: f32 = 72.0;
/// Width of the Overage box, with its unit.
const OVERAGE_WIDTH: f32 = 76.0;
/// Width of the currency select.
const CURRENCY_WIDTH: f32 = 78.0;
/// Width of the filter box.
const FILTER_WIDTH: f32 = 150.0;
/// Width of the grouping field.
const GROUP_WIDTH: f32 = 140.0;

/// A caption: small, muted.
fn caption<'a>(s: &Studio<'a>, label: impl Into<Label<'a>>) -> Element<'a, Message> {
    text(label)
        .size(TS.caption)
        .color(resolve(s.tokens).ink3)
        .boxed()
}

/// Row one: the build's settings, the totals, the cache time and Export.
pub(super) fn top_row<'a>(s: &Studio<'a>) -> Toolbar<'a, Message> {
    let mut bar = Toolbar::new()
        .push(caption(s, s.words(ids::BOM_STUDIO_VARIANT)))
        .push(variant_select(s))
        .push(caption(s, s.words(ids::BOM_STUDIO_BUILD_QTY)))
        .push(build_qty(s))
        .push(caption(s, s.words(ids::BOM_STUDIO_OVERAGE)))
        .push(overage(s))
        .push(currency_select(s))
        .separator()
        .push(stats(s));
    if let Some(cached) = cached_caption(s) {
        bar = bar.push_end(cached);
    }
    bar = bar.push_end(crate::app::bom_tab::refresh::button(s));
    // Export's popover is a later unit: the button is drawn, and inert.
    bar.push_end(s.button(
        s.words(ids::BOM_STUDIO_EXPORT).into(),
        kit_button::primary(s.tokens),
        None,
    ))
}

fn variant_select<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let base = || -> Label<'a> { s.words(ids::BOM_STUDIO_VARIANT_BASE).into() };
    let mut items = vec![DropdownItem::entry(None::<String>, base())];
    items.extend(
        s.variants
            .iter()
            .map(|name| DropdownItem::entry(Some(name.clone()), UserText::new(name.clone()))),
    );
    let shown: Label<'a> = match &s.tab.variant {
        Some(name) => UserText::new(name.clone()).into(),
        None => base(),
    };
    let id = s.project_id;
    let menu = DropdownMenu {
        items,
        shown,
        is_open: s.tab.menu == Some(Menu::Variant),
        on_toggle: s.send(TabEvent::VariantMenuToggled),
        on_close: s.send(TabEvent::VariantMenuToggled),
    };
    let select = dropdown_menu(s.tokens, menu, move |variant| {
        Message::from(BomStudioMsg::Tab {
            project_id: id,
            event: TabEvent::VariantPicked(variant),
        })
    });
    container(select)
        .width(Length::Fixed(VARIANT_WIDTH))
        .boxed()
}

fn build_qty<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let id = s.project_id;
    let typed = s.tab.boards_text.clone();
    let is_refused = !typed.trim().parse::<u32>().is_ok_and(|boards| boards >= 1);
    let field = unit_field(
        s.tokens,
        typed.clone(),
        UserText::new(String::new()),
        is_refused,
        move |text| {
            Message::from(BomStudioMsg::Tab {
                project_id: id,
                event: TabEvent::BuildQtyEdited(text),
            })
        },
        s.send(TabEvent::BuildQtyEdited(typed)),
    );
    affixed(s, ids::BOM_STUDIO_TIMES, field, BOARDS_WIDTH)
}

fn overage<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let id = s.project_id;
    let typed = s.tab.overage_text.clone();
    let is_refused = crate::bom_overage::parse_percent(&typed).is_none();
    let field = unit_field(
        s.tokens,
        typed.clone(),
        s.words(ids::BOM_STUDIO_PERCENT),
        is_refused,
        move |text| {
            Message::from(BomStudioMsg::Tab {
                project_id: id,
                event: TabEvent::OverageEdited(text),
            })
        },
        s.send(TabEvent::OverageEdited(typed)),
    );
    affixed(s, ids::BOM_STUDIO_PLUS, field, OVERAGE_WIDTH)
}

/// `field` in `width`, with the sign `before` it.
fn affixed<'a>(
    s: &Studio<'a>,
    before: signex_i18n::MessageId,
    field: Element<'a, Message>,
    width: f32,
) -> Element<'a, Message> {
    Row::<Element<'a, Message>>::new()
        .spacing(SP.xs)
        .align_y(Alignment::Center)
        .push(caption(s, s.words(before)))
        .push(container(field).width(Length::Fixed(width)).boxed())
        .boxed()
}

/// The currency select: only the currencies the price cache holds, and no
/// conversion between them.
fn currency_select<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let codes = s
        .tab
        .built
        .as_ref()
        .map(|built| built.cache.currencies.clone())
        .unwrap_or_default();
    let current = s
        .tab
        .currency
        .clone()
        .or_else(|| s.currency().map(str::to_owned));
    let shown: Label<'a> = match &current {
        Some(code) => UserText::new(words::currency_option(code)).into(),
        None => s.words(ids::BOM_STUDIO_NONE).into(),
    };
    let items = codes
        .iter()
        .map(|code| DropdownItem::entry(code.clone(), UserText::new(words::currency_option(code))))
        .collect();
    let id = s.project_id;
    let menu = DropdownMenu {
        items,
        shown,
        is_open: s.tab.menu == Some(Menu::Currency) && !codes.is_empty(),
        on_toggle: s.send(TabEvent::CurrencyMenuToggled),
        on_close: s.send(TabEvent::CurrencyMenuToggled),
    };
    let select = dropdown_menu(s.tokens, menu, move |code| {
        Message::from(BomStudioMsg::Tab {
            project_id: id,
            event: TabEvent::CurrencyPicked(code),
        })
    });
    container(select)
        .width(Length::Fixed(CURRENCY_WIDTH))
        .boxed()
}

/// Lines, Parts, Per board and Total for the build; a dash each while there
/// is nothing to total.
fn stats<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let stats = s.tab.model().map(|model| model.stats).unwrap_or_default();
    let currency = s.currency();
    let value = |text: Option<String>| -> Label<'a> {
        match text {
            Some(text) => UserText::new(text).into(),
            None => s.words(ids::BOM_STUDIO_NONE).into(),
        }
    };
    let tile = |text: Option<String>, label: Label<'a>| stat_tile(s.tokens, value(text), label);
    let total_label = t!(s.i18n, ids::BOM_STUDIO_STAT_TOTAL, "boards" => s.tab.boards);
    Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(tile(
            stats.lines.map(|n| n.to_string()),
            s.words(ids::BOM_STUDIO_STAT_LINES).into(),
        ))
        .push(tile(
            stats.parts.map(|n| n.to_string()),
            s.words(ids::BOM_STUDIO_STAT_PARTS).into(),
        ))
        .push(tile(
            stats.per_board.map(|v| words::money(v, 2, currency)),
            s.words(ids::BOM_STUDIO_STAT_PER_BOARD).into(),
        ))
        .push(tile(
            stats.total.map(|v| words::money(v, 2, currency)),
            total_label.into(),
        ))
        .boxed()
}

/// "Prices cached 09:12", when the cache has a time.
fn cached_caption<'a>(s: &Studio<'a>) -> Option<Element<'a, Message>> {
    let at = s.tab.built.as_ref()?.cache.newest?;
    let time = words::stamps(&at.with_timezone(&chrono::Local)).0;
    Some(caption(
        s,
        t!(s.i18n, ids::BOM_STUDIO_CACHED, "time" => time),
    ))
}

/// Row two: the filter box, the state chips, the grouping and the column
/// chooser, on the toolbar band.
pub(super) fn filter_row<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let counts = s
        .tab
        .model()
        .map(|model| model.counts())
        .unwrap_or_default();
    let mut line = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(filter_box(s));
    for filter in StudioFilter::ALL {
        line = line.push(chip(s, filter, counts));
    }
    line = line
        .push(Space::new().width(Length::Fill).boxed())
        .push(caption(s, s.words(ids::BOM_STUDIO_GROUP_BY)))
        .push(group_field(s))
        .push(columns::chooser(s));
    container(line)
        .width(Length::Fill)
        .padding([SP.s, SP.m])
        .style(surface::fill(Some(ti(s.tokens.toolbar_bg))))
        .boxed()
}

fn filter_box<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let id = s.project_id;
    let look = SearchLook {
        id: Some(FILTER_ID),
        ..SearchLook::KIT
    };
    let field = search_field_in(
        s.tokens,
        &look,
        s.words(ids::BOM_STUDIO_FILTER_LINES),
        s.tab.query.text.as_str(),
        true,
        move |text| {
            Message::from(BomStudioMsg::Tab {
                project_id: id,
                event: TabEvent::FilterEdited(text),
            })
        },
        None,
    );
    container(field).width(Length::Fixed(FILTER_WIDTH)).boxed()
}

fn chip<'a>(s: &Studio<'a>, filter: StudioFilter, counts: FilterCounts) -> Element<'a, Message> {
    crate::kit::chip::chip(
        s.tokens,
        s.i18n,
        s.words(words::filter_label(filter)),
        Some(u32::try_from(counts.of(filter)).unwrap_or(u32::MAX)),
        s.tab.query.filter == filter,
        Some(s.send(TabEvent::FilterPicked(filter))),
    )
}

/// "Value + Footprint": the one grouping there is, drawn as the select it
/// will be when a second one exists.
fn group_field<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    container(
        text(s.words(ids::BOM_STUDIO_GROUP_VALUE_FOOTPRINT))
            .size(TS.body)
            .color(ti(s.tokens.text)),
    )
    .width(Length::Fixed(GROUP_WIDTH))
    .padding([SP.xs, SP.m])
    .style(surface::field_box(r.field, ti(s.tokens.border)))
    .boxed()
}
