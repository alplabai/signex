//! The pin mapping of the compare step (mockup row 214, #3143): each old
//! pin, its net and the new pin it maps to, picked from the new part's pins
//! or left unconnected. A row whose net would lose the part is tinted and
//! tagged; the footer counts the mapping and resets it to the match by
//! number.

use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{Space, column, container, pick_list, row};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget};
use signex_engine::{PinMapRow, net_dropped};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::{button, text, theme_ext};

use crate::library::messages::{LibraryMessage, PlacedPartMsg};
use crate::library::picker::mono;
use crate::library::state::ChangePreview;
use crate::styles::{PillTone, ti};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// One entry of a New pin dropdown: a pin of the new part, or none.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PinOption {
    key: Option<String>,
    label: String,
}

/// How many old pins map to a new pin, and how many are left unconnected.
pub(super) fn counts(change: &ChangePreview) -> (usize, usize) {
    let mapped = change.pins.iter().filter(|r| r.new.is_some()).count();
    (mapped, change.pins.len() - mapped)
}

/// The section: heading, table, footer and caption; nothing while the swap
/// has no pins to map.
pub(super) fn view<'a>(
    change: &'a ChangePreview,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Option<Element<'a, LibraryMessage>> {
    if change.pins.is_empty() {
        return None;
    }
    let r = crate::styles::tokens::resolve(tokens);
    let options = options(change, i18n);
    let mut head = row![];
    for (column, id) in [
        ids::LIBRARY_CHANGE_COMPONENT_COLUMN_OLD_PIN,
        ids::LIBRARY_CHANGE_COMPONENT_COLUMN_NET,
        ids::LIBRARY_CHANGE_COMPONENT_COLUMN_NEW_PIN,
    ]
    .into_iter()
    .enumerate()
    {
        head = head.push(cell(
            text(t!(i18n, id)).size(TS.caption).color(r.ink3).boxed(),
            column,
        ));
    }
    let mut lines = column![head];
    for line in &change.pins {
        lines = lines.push(table_row(line, change, &options, tokens, i18n));
    }
    lines = lines.push(footer(change, tokens, i18n));
    let edge = ti(tokens.border);
    let table = container(lines)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            border: Border {
                width: 1.0,
                color: edge,
                radius: crate::styles::Radii::GRAPHITE.button.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let help = text(t!(i18n, ids::LIBRARY_CHANGE_COMPONENT_PIN_HELP))
        .size(TS.caption)
        .color(r.ink3);
    Some(column![table, help].spacing(SP.xs).boxed())
}

/// The New pin choices: every pin of the new part, then none.
fn options(change: &ChangePreview, i18n: &I18n) -> Vec<PinOption> {
    let mut options: Vec<PinOption> = change
        .pin_choices
        .iter()
        .map(|choice| PinOption {
            key: Some(choice.key.clone()),
            label: pin_label(&choice.key, &choice.name),
        })
        .collect();
    options.push(PinOption {
        key: None,
        label: t!(i18n, ids::LIBRARY_CHANGE_COMPONENT_PIN_UNCONNECTED).into_string(),
    });
    options
}

/// A pin as "1", or "1 · VIN" when its name says more than its number.
/// "~" is the library's "no name" placeholder, never shown as a name.
pub(super) fn pin_label(key: &str, name: &str) -> String {
    if name.is_empty() || name == "~" || name == key {
        key.to_string()
    } else {
        format!("{key} · {name}")
    }
}

/// Column widths as the mockup draws them: 18 %, 30 %, the rest.
fn cell_width(column: usize) -> Length {
    match column {
        0 => Length::FillPortion(18),
        1 => Length::FillPortion(30),
        _ => Length::FillPortion(52),
    }
}

fn cell<'a>(content: Element<'a, LibraryMessage>, column: usize) -> Element<'a, LibraryMessage> {
    container(content)
        .padding([SP.xs, SP.s])
        .width(cell_width(column))
        .clip(true)
        .boxed()
}

fn mono_text<'a>(value: String, ink: iced::Color) -> Element<'a, LibraryMessage> {
    text(UserText::new(value))
        .size(TS.body)
        .font(mono())
        .color(ink)
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End)
        .boxed()
}

/// The Net cell: the net's name, or a muted word for an unnamed net or none.
fn net_cell<'a>(
    line: &PinMapRow,
    dropped: bool,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let r = crate::styles::tokens::resolve(tokens);
    let name: Element<'a, LibraryMessage> = match line.net.as_deref() {
        Some(net) if !line.unnamed => mono_text(net.to_string(), theme_ext::text_primary(tokens)),
        Some(_) => text(t!(i18n, ids::LIBRARY_CHANGE_COMPONENT_PIN_UNNAMED_NET))
            .size(TS.body)
            .color(r.ink4)
            .boxed(),
        None => text(t!(i18n, ids::LIBRARY_CHANGE_COMPONENT_PIN_NO_NET))
            .size(TS.body)
            .color(r.ink4)
            .boxed(),
    };
    if !dropped {
        return name;
    }
    let (_, ink) = crate::styles::pill_colors(tokens, PillTone::Warn);
    let tag = container(
        text(t!(i18n, ids::LIBRARY_CHANGE_COMPONENT_NET_DROPPED))
            .size(TS.caption)
            .color(ink)
            .wrapping(Wrapping::None),
    )
    .padding(crate::kit::inset::horizontal(SP.s))
    .style(crate::styles::pill(tokens, PillTone::Warn));
    row![name, tag]
        .spacing(SP.xs)
        .align_y(Alignment::Center)
        .boxed()
}

fn table_row<'a>(
    line: &'a PinMapRow,
    change: &ChangePreview,
    options: &[PinOption],
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let r = crate::styles::tokens::resolve(tokens);
    let dropped = net_dropped(&change.pins, line);
    let ink = if dropped {
        theme_ext::warning_color(tokens)
    } else {
        theme_ext::text_primary(tokens)
    };
    let picked = options
        .iter()
        .find(|o| o.key.as_deref() == line.new.as_ref().map(|(key, _)| key.as_str()))
        .cloned();
    let old = line.old.clone();
    let new_pin = pick_list(picked, options.to_vec(), |o: &PinOption| o.label.clone())
        .graphite()
        .on_select(move |o: PinOption| {
            LibraryMessage::PlacedPart(PlacedPartMsg::ChangePinRemapped {
                old: old.clone(),
                new: o.key,
            })
        })
        .text_size(TS.body)
        .padding([SP.xs, SP.s])
        .width(Length::Fill);
    let tint = dropped.then_some(r.warn_soft);
    let rule = r.line_soft;
    let old_pin = mono_text(pin_label(&line.old, &line.old_name), ink);
    let old_pin = if dropped {
        dropped_old_pin(old_pin, line, change, tokens, i18n)
    } else {
        old_pin
    };
    container(
        row![
            cell(old_pin, 0),
            cell(net_cell(line, dropped, tokens, i18n), 1),
            cell(new_pin.boxed(), 2),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: tint.map(Background::Color),
        border: Border::default().top(iced::border::Side::default().width(1.0).color(rule)),
        ..container::Style::default()
    })
    .boxed()
}

/// The Old pin cell of a net-dropped row (mockup row 214): a warning icon
/// before the pin, and a tooltip naming the net the part drops.
fn dropped_old_pin<'a>(
    pin: Element<'a, LibraryMessage>,
    line: &PinMapRow,
    change: &ChangePreview,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let tip = dropped_tip(line, change, i18n);
    let icon =
        crate::styles::DialogIcon::Warn.glyph_element(TS.body, theme_ext::warning_color(tokens));
    let marked = row![icon, pin]
        .spacing(SP.xs)
        .align_y(Alignment::Center)
        .boxed();
    let card = container(text(tip).size(TS.caption))
        .padding([SP.xs, SP.s])
        .style(crate::styles::context_menu(tokens))
        .boxed();
    signex_widgets::tooltip(marked, card, iced::widget::tooltip::Position::Bottom).boxed()
}

/// The dropped row's tooltip: "FB is dropped from R5".
pub(super) fn dropped_tip(line: &PinMapRow, change: &ChangePreview, i18n: &I18n) -> Localized {
    let reference = change.session.reference.as_str();
    match line.net.as_deref() {
        Some(net) if !line.unnamed => t!(
            i18n,
            ids::LIBRARY_CHANGE_COMPONENT_NET_DROPPED_TIP,
            "net" => net,
            "reference" => reference
        ),
        _ => t!(
            i18n,
            ids::LIBRARY_CHANGE_COMPONENT_NET_DROPPED_TIP_UNNAMED,
            "reference" => reference
        ),
    }
}

/// "N pins mapped, M left unconnected" and Reset to match by number, live
/// only while the pins are mapped by hand.
fn footer<'a>(
    change: &ChangePreview,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let r = crate::styles::tokens::resolve(tokens);
    let (mapped, unconnected) = counts(change);
    let count = text(t!(
        i18n,
        ids::LIBRARY_CHANGE_COMPONENT_PIN_COUNTS,
        "mapped" => mapped,
        "unconnected" => unconnected
    ))
    .size(TS.caption)
    .color(r.ink3);
    // No ink of its own: the ghost button greys it while there is no hand
    // mapping to reset.
    let reset = button(text(t!(i18n, ids::LIBRARY_CHANGE_COMPONENT_PIN_RESET)).size(TS.caption))
        .padding(crate::kit::inset::horizontal(SP.xs))
        .on_press_maybe(
            change
                .pin_map
                .is_some()
                .then_some(LibraryMessage::PlacedPart(
                    PlacedPartMsg::ChangePinMappingResetPressed,
                )),
        )
        .style(crate::styles::ghost_button(tokens));
    let rule = r.line_soft;
    container(
        row![count, Space::new().width(Length::Fill), reset]
            .align_y(Alignment::Center)
            .width(Length::Fill),
    )
    .padding([SP.xs, SP.s])
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        border: Border::default().top(iced::border::Side::default().width(1.0).color(rule)),
        ..container::Style::default()
    })
    .boxed()
}
