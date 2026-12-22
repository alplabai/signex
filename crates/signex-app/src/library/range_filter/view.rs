//! The range-filter bar both surfaces draw. Pure: it reads the model and
//! turns interaction into [`RangeFilterMsg`], mapped by the caller.

use signex_widgets::dropdown_style::GraphiteDropdown as _;
use std::collections::BTreeMap;
use std::rc::Rc;

use iced::widget::{Row, Widget, column, container, pick_list, row};
use iced::{Element, Length};
use signex_i18n::{I18n, UserText, ids, t};
use signex_library::RangeOp;
use signex_types::quantity::Unit;
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::chips::ChipMetrics;
use signex_widgets::theme_ext;
use signex_widgets::{Label, button, raw, text};

use super::draft::{BoundDraft, RangeFilterDraft, RangeFilters};
use crate::kit::DropdownItem;
use crate::library::measurement_slot::{SlotNumber, measurement_slot, unit_label};
use crate::library::messages::{RangeBound, RangeFilterMsg};
use crate::library::prefix_choice::effective_prefix;
use crate::library::unit_menu::{UnitMenu, prefix_menu};
use crate::panels::field_dropdown::FieldDropdown;

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;
/// Width of one bound's slot (the number and its prefix segment), in em of
/// the body size, as the unit menu's list width is.
const BOUND_WIDTH_EM: f32 = 11.5;
/// Width of the "Add range filter…" column list, in em of the body size.
const ADD_MENU_WIDTH_EM: f32 = 16.0;

/// A column a range filter can be put on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FilterColumn {
    pub key: String,
    pub label: String,
    pub unit: Unit,
}

impl std::fmt::Display for FilterColumn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.label, self.unit.glyph())
    }
}

/// The label a parameter key gets as a grid column, and so in both range
/// filter pickers: the key, cut to 13 bytes plus `…` past 14.
pub(crate) fn parameter_label(key: &str) -> String {
    if key.len() <= 14 {
        key.to_string()
    } else {
        format!("{}…", crate::text_trunc::prefix_within_bytes(key, 13))
    }
}

/// A parameter name as a column caption: its first letter in capitals
/// ("value" shows as "Value"), cased for the UI language.
pub(crate) fn parameter_caption(i18n: &signex_i18n::I18n, name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => i18n.upper_for_display(first.encode_utf8(&mut [0; 4])) + chars.as_str(),
        None => String::new(),
    }
}

/// The bar: one row per filtered column, and a picker to add another.
/// `None` when there is nothing to filter and no filter to show.
///
/// `excluded` is how many rows each column's filter dropped because their
/// cell is not a measurement in the column's unit.
pub(crate) fn range_filter_bar<'a, M: Clone + 'a>(
    filters: &'a RangeFilters,
    columns: &[FilterColumn],
    excluded: &BTreeMap<String, usize>,
    tokens: &'a ThemeTokens,
    i18n: &'a signex_i18n::I18n,
    wrap: impl Fn(RangeFilterMsg) -> M + 'a,
) -> Option<Element<'a, M>> {
    let free: Vec<FilterColumn> = columns
        .iter()
        .filter(|c| filters.get(&c.key).is_none())
        .cloned()
        .collect();
    if filters.is_empty() && free.is_empty() {
        return None;
    }
    let wrap: Rc<dyn Fn(RangeFilterMsg) -> M + 'a> = Rc::new(wrap);
    // Applied filters are compact chips on one line with "Add range
    // filter…" (mockup row 118); a filter being edited is a full row under
    // that line.
    let mut chips: Row<Element<'a, M>> = row![].spacing(SP.s).align_y(iced::Alignment::Center);
    let mut has_chips = false;
    let mut editors: Vec<Element<'a, M>> = Vec::new();
    for (key, draft) in filters.iter() {
        let label = columns
            .iter()
            .find(|c| &c.key == key)
            .map_or(key.as_str(), |c| c.label.as_str());
        let label = parameter_caption(i18n, label);
        let dropped = excluded.get(key).copied().unwrap_or(0);
        let chip_text = chip_label(i18n, &label, draft).filter(|_| filters.shows_as_chip(key));
        match chip_text {
            Some(chip_text) => {
                let chip = filter_chip(key, chip_text, draft, dropped, tokens, i18n, &wrap);
                chips = chips.push(chip);
                has_chips = true;
            }
            None => {
                let open_menu = filters.open_prefix_menu(key);
                editors.push(filter_row(
                    key, &label, draft, open_menu, dropped, tokens, i18n, &wrap,
                ));
            }
        }
    }
    let mut bar = column![].spacing(SP.s);
    if !free.is_empty() {
        has_chips = true;
        let is_open = filters.is_add_menu_open();
        chips = chips.push(add_filter_chip(free, is_open, tokens, i18n, &wrap));
    }
    if has_chips {
        bar = bar.push(chips.boxed());
    }
    for editor in editors {
        bar = bar.push(editor);
    }
    Some(bar.boxed())
}

/// "Add range filter…" when no listed part has a measurement column, so the
/// search row keeps its shape (mockup row 129): the chip disabled, faded
/// and inert, so a click on it opens nothing and holds no state.
pub(crate) fn range_filter_add_unavailable<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, M> {
    add_chip(tokens, i18n, None)
}

/// The "Add range filter…" chip led by a plus (mockup row 129, `.chip`);
/// disabled without `on_press`.
fn add_chip<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    on_press: Option<M>,
) -> Element<'a, M> {
    crate::kit::icon_chip(
        tokens,
        i18n,
        // The chip tints the glyph with its own ink.
        crate::icons::icon_plus(ThemeId::DEFAULT),
        t!(i18n, ids::LIBRARY_RANGE_FILTER_ADD),
        None,
        false,
        on_press,
    )
}

/// The chip of [`add_chip`] that opens the `free` columns' list under it;
/// a pick starts that column's filter, a press outside closes the list.
fn add_filter_chip<'a, M: Clone + 'a>(
    free: Vec<FilterColumn>,
    is_open: bool,
    tokens: &ThemeTokens,
    i18n: &'a I18n,
    wrap: &Rc<dyn Fn(RangeFilterMsg) -> M + 'a>,
) -> Element<'a, M> {
    let chip = add_chip(tokens, i18n, Some(wrap(RangeFilterMsg::AddMenuToggled)));
    if !is_open {
        return chip;
    }
    let items = free
        .into_iter()
        .map(|c| {
            let label = format!("{} ({})", parameter_caption(i18n, &c.label), c.unit.glyph());
            DropdownItem::entry(c, UserText::new(label))
        })
        .collect();
    let w = Rc::clone(wrap);
    let scale = crate::kit::dropdown::UNTHREADED_SCALE;
    let list = crate::kit::dropdown::menu_list(tokens, scale, items, move |c: FilterColumn| {
        w(RangeFilterMsg::ColumnPicked {
            key: c.key,
            unit: c.unit,
        })
    });
    let card = container(list).width(TS.body * ADD_MENU_WIDTH_EM);
    FieldDropdown::new(chip, card.boxed(), SP.xs)
        .on_outside_press(wrap(RangeFilterMsg::AddMenuDismissed))
        .boxed()
}

/// The text of an applied filter's chip: "Value ≥ 1k Ω", "Resistance
/// 1k – 100k Ω". `None` while the filter is not complete.
pub(crate) fn chip_label(
    i18n: &I18n,
    column: &str,
    draft: &RangeFilterDraft,
) -> Option<signex_i18n::Localized> {
    draft.filter()?;
    let unit = draft.unit.glyph();
    let low = bound_text(&draft.low, &draft.unit);
    Some(if draft.op.is_between() {
        t!(
            i18n,
            ids::LIBRARY_RANGE_FILTER_CHIP_BETWEEN,
            "column" => column,
            "low" => low,
            "high" => bound_text(&draft.high, &draft.unit),
            "unit" => unit
        )
    } else {
        t!(
            i18n,
            ids::LIBRARY_RANGE_FILTER_CHIP,
            "column" => column,
            "op" => draft.op.to_string(),
            "value" => low,
            "unit" => unit
        )
    })
}

/// A bound as the chip shows it: the number and its prefix, "1k", "4.7".
fn bound_text(b: &BoundDraft, unit: &Unit) -> String {
    format!("{}{}", b.text, effective_prefix(unit, b.prefix).symbol())
}

/// The chip of an applied filter: a press on its text opens the editor,
/// the × removes the filter. Sizes follow the body text size.
fn filter_chip<'a, M: Clone + 'a>(
    key: &str,
    chip_text: signex_i18n::Localized,
    draft: &'a RangeFilterDraft,
    dropped: usize,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    wrap: &Rc<dyn Fn(RangeFilterMsg) -> M + 'a>,
) -> Element<'a, M> {
    let r = crate::styles::tokens::resolve(tokens);
    let (fill, ink) = (r.selected, r.selected_ink);
    let metrics = ChipMetrics::from_text_size(TS.body);
    let open = button(
        text(chip_text)
            .size(metrics.text_size)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding(iced::Padding::ZERO)
    .style(crate::kit::button::flat_ink(ink))
    .on_press(wrap(RangeFilterMsg::ChipPressed {
        key: key.to_string(),
    }));
    let mut tip = column![
        text(t!(i18n, ids::LIBRARY_RANGE_FILTER_CHIP_TIP))
            .size(TS.caption)
            .boxed()
    ]
    .spacing(crate::kit::metrics::CAPTION_GAP);
    if dropped > 0 {
        tip = tip.push(
            text(t!(
                i18n,
                ids::LIBRARY_RANGE_FILTER_EXCLUDED,
                "count" => dropped,
                "unit" => draft.unit.glyph()
            ))
            .size(TS.caption)
            .boxed(),
        );
    }
    let remove = button(
        text(t!(i18n, ids::LIBRARY_RANGE_FILTER_REMOVE))
            .size(metrics.caption_size)
            .color(ink),
    )
    .padding(iced::Padding::ZERO)
    .style(crate::kit::button::flat_ink(ink))
    .on_press(wrap(RangeFilterMsg::Cleared {
        key: key.to_string(),
    }));
    let content: Row<Element<'a, M>> = row![
        chip_tooltip(open.boxed(), tip.boxed(), tokens),
        chip_tooltip(
            remove.boxed(),
            text(t!(i18n, ids::LIBRARY_RANGE_FILTER_REMOVE_TIP))
                .size(TS.caption)
                .boxed(),
            tokens
        ),
    ]
    .spacing(metrics.gap)
    .height(Length::Fill)
    .align_y(iced::Alignment::Center);
    let radius = ChipMetrics::pill_radius(metrics.height);
    container(content)
        .padding(crate::kit::inset::horizontal(metrics.pad_h))
        .height(metrics.height)
        .style(crate::kit::surface::rounded_fill(Some(fill), radius))
        .boxed()
}

/// `content` with `tip` in the context-menu card under it on hover.
fn chip_tooltip<'a, M: 'a>(
    content: Element<'a, M>,
    tip: Element<'a, M>,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    signex_widgets::tooltip(
        content,
        container(tip)
            .padding([SP.xs, SP.s])
            .style(crate::styles::context_menu(tokens)),
        iced::widget::tooltip::Position::Bottom,
    )
    .boxed()
}

#[allow(clippy::too_many_arguments)]
fn filter_row<'a, M: Clone + 'a>(
    key: &str,
    label: &str,
    draft: &'a RangeFilterDraft,
    open_menu: Option<RangeBound>,
    dropped: usize,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    wrap: &Rc<dyn Fn(RangeFilterMsg) -> M + 'a>,
) -> Element<'a, M> {
    let text_c = theme_ext::text_primary(tokens);
    let muted = theme_ext::text_secondary(tokens);
    let error_c = theme_ext::error_color(tokens);

    let op = {
        let (w, key) = (Rc::clone(wrap), key.to_string());
        pick_list(Some(draft.op), RangeOp::ALL.to_vec(), |op: &RangeOp| {
            op.to_string()
        })
        .graphite()
        .on_select(move |op: RangeOp| {
            w(RangeFilterMsg::OperatorPicked {
                key: key.clone(),
                op,
            })
        })
        .padding(crate::kit::inset::value_box())
    };

    let mut line = row![
        text(raw(label.to_string())).size(TS.body).color(text_c),
        op,
        bound(
            key,
            RangeBound::Low,
            draft,
            open_menu == Some(RangeBound::Low),
            tokens,
            i18n,
            wrap
        ),
    ]
    .spacing(SP.m)
    .align_y(iced::Alignment::Center);
    if draft.op.is_between() {
        line = line
            .push(
                text(t!(i18n, ids::LIBRARY_RANGE_FILTER_AND))
                    .size(TS.body)
                    .color(muted)
                    .boxed(),
            )
            .push(bound(
                key,
                RangeBound::High,
                draft,
                open_menu == Some(RangeBound::High),
                tokens,
                i18n,
                wrap,
            ));
    }
    // Done folds a complete filter into its chip; Enter in a number field
    // does the same.
    if draft.filter().is_some() {
        let done = button(text(t!(i18n, ids::LIBRARY_RANGE_FILTER_DONE)).size(TS.body))
            .padding(crate::kit::inset::compact_button_tall())
            .style(button::text)
            .on_press(wrap(RangeFilterMsg::EditingFinished {
                key: key.to_string(),
            }));
        line = line.push(done.boxed());
    }
    let clear = {
        let (w, key) = (Rc::clone(wrap), key.to_string());
        button(text(raw("✕")).size(TS.body).color(muted))
            .padding(crate::kit::inset::compact_button_tall())
            .style(button::text)
            .on_press(w(RangeFilterMsg::Cleared { key }))
    };
    line = line.push(clear.boxed());

    let status: Option<(Label<'a>, iced::Color)> = [&draft.low, &draft.high]
        .into_iter()
        .find_map(|b| b.refusal.clone())
        .map(|why| (raw(why), error_c))
        .or_else(|| match draft.filter() {
            None => Some((
                t!(i18n, ids::LIBRARY_RANGE_FILTER_ENTER_NUMBER).into(),
                muted,
            )),
            Some(_) if dropped > 0 => Some((
                t!(
                    i18n,
                    ids::LIBRARY_RANGE_FILTER_EXCLUDED,
                    "count" => dropped,
                    "unit" => draft.unit.glyph()
                )
                .into(),
                muted,
            )),
            Some(_) => None,
        });
    let mut out = column![line].spacing(crate::kit::metrics::CAPTION_GAP);
    if let Some((msg, color)) = status {
        out = out.push(text(msg).size(TS.caption).color(color).boxed());
    }
    container(out).width(Length::Shrink).boxed()
}

/// One bound: the joined measurement slot of the editors (mockup row
/// 139), the number with the unit's Prefix menu, or the plain unit for a
/// unit that takes no prefix (#2573).
fn bound<'a, M: Clone + 'a>(
    key: &str,
    which: RangeBound,
    draft: &'a RangeFilterDraft,
    is_menu_open: bool,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    wrap: &Rc<dyn Fn(RangeFilterMsg) -> M + 'a>,
) -> Element<'a, M> {
    let b = match which {
        RangeBound::Low => &draft.low,
        RangeBound::High => &draft.high,
    };
    let unit = &draft.unit;
    let (w, edit_key) = (Rc::clone(wrap), key.to_string());
    let number = SlotNumber {
        value: b.text.clone(),
        placeholder: t!(i18n, ids::LIBRARY_RANGE_FILTER_NUMBER_PLACEHOLDER),
        on_input: Box::new(move |text| {
            w(RangeFilterMsg::NumberEdited {
                key: edit_key.clone(),
                bound: which,
                text,
            })
        }),
        on_submit: Some(wrap(RangeFilterMsg::EditingFinished {
            key: key.to_string(),
        })),
        id: None,
        is_refused: false,
    };
    let menu = UnitMenu {
        title: Some(parameter_caption(i18n, key)),
        selected: Some(unit.clone()),
        offers_no_unit: false,
        is_open: is_menu_open,
        on_open: wrap(RangeFilterMsg::PrefixMenuOpened {
            key: key.to_string(),
            bound: which,
        }),
        on_dismiss: wrap(RangeFilterMsg::PrefixMenuDismissed),
    };
    let on_prefix = |prefix| {
        wrap(RangeFilterMsg::PrefixPicked {
            key: key.to_string(),
            bound: which,
            prefix,
        })
    };
    let picker = prefix_menu(menu, b.prefix, on_prefix, tokens, i18n)
        .unwrap_or_else(|| unit_label(unit.glyph(), tokens));
    // The bound is a number: the keypad's decimal key types `.` on a comma
    // layout too (#2182).
    let slot =
        signex_widgets::numpad_point::numpad_point(measurement_slot(number, Some(picker), tokens));
    container(slot).width(TS.body * BOUND_WIDTH_EM).boxed()
}
