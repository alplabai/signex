//! Match by name on the General tab's PIN TO PAD column (mockup row 227,
//! #3507): the toolbar over the table and, after a run, its report, the
//! suggested matches with Accept and Accept all, and the note that matched
//! pads are stored as overrides. The matching itself is
//! `signex_library::match_pins_by_name`.

use iced::widget::tooltip::Position;
use iced::widget::{Column, Widget, column, row};
use iced::{Alignment, Element, Length};
use signex_i18n::{Arg, I18n, ListKind, Localized, MessageId, UserText, ids, t};
use signex_library::{Ambiguity, AmbiguousName, NameMatch, NearMatch, PinPadSuggestion};
use signex_types::theme::ThemeTokens;
use signex_widgets::{text, theme_ext};

use super::super::messages::{EditorMsg, LibraryMessage};
use super::super::state::{EditorAddress, RowEditor};
use super::kit::{self, SP, TS};
use super::preview::editor_event;
use crate::styles::PillTone;

/// Did the last Match by name run set `pin`'s pad?
pub(super) fn name_matched(state: RowEditor<'_>, pin: &str) -> bool {
    state
        .gui
        .pin_map_state
        .name_match
        .as_ref()
        .is_some_and(|run| run.exact.iter().any(|o| o.symbol_pin_number == pin))
}

/// Match by number, Match by name and Clear overrides, under the heading.
pub(super) fn toolbar<'a>(
    state: RowEditor<'a>,
    tokens: &ThemeTokens,
    i18n: &I18n,
    address: &EditorAddress,
    read_only: bool,
) -> Element<'a, LibraryMessage> {
    let has_overrides = !read_only && !state.draft.row.pin_map_overrides.is_empty();
    let can_match = !read_only && state.gui.symbol.is_some() && state.gui.footprint.is_some();
    let send = |on: bool, msg: EditorMsg| on.then(|| editor_event(address, msg));
    let by_number = hint(
        kit::small_action(
            t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_MATCH_BY_NUMBER),
            send(has_overrides, EditorMsg::PinMapAutoMatchByNumber),
            tokens,
        ),
        t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_MATCH_BY_NUMBER_TIP),
        tokens,
    );
    let by_name = hint(
        kit::small_action(
            t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_MATCH_BY_NAME),
            send(
                can_match,
                EditorMsg::PinMapAutoMatchByName {
                    replace_overrides: false,
                },
            ),
            tokens,
        ),
        t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_MATCH_BY_NAME_TIP),
        tokens,
    );
    let clear = kit::small_action(
        t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_CLEAR_OVERRIDES),
        send(has_overrides, EditorMsg::PinMapClearOverrides),
        tokens,
    );
    // Wraps in a narrow tab, as the mockup's toolbar does.
    row![by_number, by_name, clear]
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .wrap()
        .boxed()
}

/// The report of `run`: the result banner, the suggested matches and the
/// stored-as-overrides note.
pub(super) fn report<'a>(
    run: &'a NameMatch,
    tokens: &ThemeTokens,
    i18n: &I18n,
    address: &EditorAddress,
    read_only: bool,
) -> Element<'a, LibraryMessage> {
    let tone = if run.left.is_empty() {
        PillTone::Info
    } else {
        PillTone::Warn
    };
    let ink = crate::styles::pill_colors(tokens, tone).1;
    let lines: Vec<Element<'a, LibraryMessage>> = report_lines(run, i18n)
        .into_iter()
        .map(|line| text(line).size(TS.caption).color(ink).boxed())
        .collect();
    let banner = crate::library::modal_chrome::notice_banner(
        tone,
        Column::with_children(lines).spacing(SP.xs).boxed(),
        Vec::new(),
        tokens,
    );
    let mut parts: Column<Element<'a, LibraryMessage>> = column![banner].spacing(SP.s);
    if !run.suggestions.is_empty() {
        parts = parts.push(suggestions(run, tokens, i18n, address, read_only));
    }
    if let Some(note) = note_line(run, tokens, i18n, address, read_only) {
        parts = parts.push(note);
    }
    parts.boxed()
}

/// The banner's sentences: what was matched, what is left and why, the
/// suggestions waiting and the overrides kept.
pub(super) fn report_lines(run: &NameMatch, i18n: &I18n) -> Vec<Localized> {
    let mut lines = vec![if !run.exact.is_empty() {
        t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_NAME_MATCHED, "count" => run.exact.len())
    } else if !run.in_place.is_empty() {
        t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_NAME_IN_PLACE)
    } else {
        t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_NAME_NONE)
    }];
    if !run.left.is_empty() {
        lines.push(t!(
            i18n,
            ids::EDITORS_COMPONENT_PIN_MAP_NAME_LEFT,
            "count" => run.left.len()
        ));
    }
    lines.extend(run.ambiguous.iter().map(|a| ambiguity_line(a, i18n)));
    if !run.suggestions.is_empty() {
        lines.push(t!(
            i18n,
            ids::EDITORS_COMPONENT_PIN_MAP_SUGGESTED_COUNT,
            "count" => run.suggestions.len()
        ));
    }
    if !run.kept.is_empty() {
        let pairs: Vec<String> = run
            .kept
            .iter()
            .map(|o| {
                i18n.message_plain(
                    ids::EDITORS_COMPONENT_PIN_MAP_KEPT_PAIR,
                    &[
                        ("pin", Arg::from(o.symbol_pin_number.as_str())),
                        ("pad", Arg::from(o.footprint_pad_number.as_str())),
                    ],
                )
            })
            .collect();
        lines.push(t!(
            i18n,
            ids::EDITORS_COMPONENT_PIN_MAP_KEPT,
            "count" => run.kept.len(),
            "list" => i18n.list(pairs.as_slice(), ListKind::And)
        ));
    }
    lines
}

/// Why one name was not matched, naming its pins and pads.
fn ambiguity_line(a: &AmbiguousName, i18n: &I18n) -> Localized {
    let pins = i18n.list(a.pins.as_slice(), ListKind::And);
    let pads = i18n.list(a.pads.as_slice(), ListKind::And);
    let first_pin = a.pins.first().map_or("", String::as_str);
    match a.why {
        Ambiguity::SharedPinName => t!(
            i18n,
            ids::EDITORS_COMPONENT_PIN_MAP_SHARED_PIN_NAME,
            "count" => a.pins.len(),
            "pins" => pins,
            "name" => a.name.as_str()
        ),
        Ambiguity::SeveralPads => t!(
            i18n,
            ids::EDITORS_COMPONENT_PIN_MAP_SEVERAL_PADS,
            "pin" => first_pin,
            "name" => a.name.as_str(),
            "pads" => pads
        ),
        Ambiguity::SeveralNearPads => t!(
            i18n,
            ids::EDITORS_COMPONENT_PIN_MAP_SEVERAL_NEAR_PADS,
            "pin" => first_pin,
            "name" => a.name.as_str(),
            "pads" => pads
        ),
        Ambiguity::SharedNearPad => t!(
            i18n,
            ids::EDITORS_COMPONENT_PIN_MAP_SHARED_NEAR_PAD,
            "pins" => pins,
            "pad" => a.name.as_str()
        ),
        Ambiguity::PadTaken => taken_line(a, ids::EDITORS_COMPONENT_PIN_MAP_PAD_TAKEN, i18n),
        Ambiguity::SuggestionTaken => {
            taken_line(a, ids::EDITORS_COMPONENT_PIN_MAP_SUGGESTION_TAKEN, i18n)
        }
    }
}

/// A pin left off its pad because other pins are on it: the pin first in
/// `a.pins`, then those on the pad.
fn taken_line(a: &AmbiguousName, id: MessageId, i18n: &I18n) -> Localized {
    let others = a.pins.get(1..).unwrap_or_default();
    t!(
        i18n,
        id,
        "pin" => a.pins.first().map_or("", String::as_str),
        "name" => a.name.as_str(),
        "pad" => a.pads.first().map_or("", String::as_str),
        "count" => others.len(),
        "others" => i18n.list(others, ListKind::And)
    )
}

/// The catalog word for why a pad is suggested.
fn why_label(why: NearMatch) -> MessageId {
    match why {
        NearMatch::Punctuation => ids::EDITORS_COMPONENT_PIN_MAP_WHY_PUNCTUATION,
        NearMatch::LeadingZero => ids::EDITORS_COMPONENT_PIN_MAP_WHY_LEADING_ZERO,
        NearMatch::Prefix => ids::EDITORS_COMPONENT_PIN_MAP_WHY_PREFIX,
        NearMatch::Abbreviation => ids::EDITORS_COMPONENT_PIN_MAP_WHY_ABBREVIATION,
    }
}

/// The widths of the suggestion table's Pin | Name | Pad | Why | Accept
/// columns.
const SUGGESTION_WIDTHS: [Length; 5] = [
    Length::FillPortion(2),
    Length::FillPortion(3),
    Length::FillPortion(3),
    Length::FillPortion(3),
    Length::FillPortion(3),
];

/// SUGGESTED MATCHES with Accept all, over a Pin | Name | Pad | Why table
/// whose rows each have Accept.
fn suggestions<'a>(
    run: &'a NameMatch,
    tokens: &ThemeTokens,
    i18n: &I18n,
    address: &EditorAddress,
    read_only: bool,
) -> Element<'a, LibraryMessage> {
    let widths = SUGGESTION_WIDTHS;
    let accept_all = hint(
        kit::small_action(
            t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_ACCEPT_ALL),
            (!read_only).then(|| editor_event(address, EditorMsg::PinMapSuggestionsAllAccepted)),
            tokens,
        ),
        t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_ACCEPT_ALL_TIP),
        tokens,
    );
    let head = row![
        text(t!(
            i18n,
            ids::EDITORS_COMPONENT_PIN_MAP_SUGGESTED_HEADING,
            "count" => run.suggestions.len()
        ))
        .size(TS.caption)
        .color(crate::styles::tokens::resolve(tokens).ink4)
        .width(Length::Fill)
        .boxed(),
        accept_all,
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    let mut table: Column<Element<'a, LibraryMessage>> = column![kit::table_header(
        &[
            (Some(ids::EDITORS_COMPONENT_COLUMN_PIN), widths[0]),
            (Some(ids::EDITORS_COMPONENT_COLUMN_NAME), widths[1]),
            (Some(ids::EDITORS_COMPONENT_COLUMN_PAD), widths[2]),
            (Some(ids::EDITORS_COMPONENT_COLUMN_WHY), widths[3]),
            (None, widths[4]),
        ],
        i18n,
        tokens,
    )]
    .width(Length::Fill);
    for (index, s) in run.suggestions.iter().enumerate() {
        table = table.push(suggestion_row(s, index, tokens, i18n, address, read_only));
    }
    column![head.boxed(), kit::card(table.boxed(), tokens)]
        .spacing(SP.s)
        .boxed()
}

/// One suggestion's Pin | Name | Pad | Why row, with its Accept button.
fn suggestion_row<'a>(
    s: &PinPadSuggestion,
    index: usize,
    tokens: &ThemeTokens,
    i18n: &I18n,
    address: &EditorAddress,
    read_only: bool,
) -> Element<'a, LibraryMessage> {
    let widths = SUGGESTION_WIDTHS;
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let text_c = theme_ext::text_primary(tokens);
    let cell = |value: &str| -> Element<'a, LibraryMessage> {
        text(UserText::new(value.to_string()))
            .size(TS.body)
            .font(mono)
            .color(text_c)
            .wrapping(iced::widget::text::Wrapping::None)
            .boxed()
    };
    let accept = hint(
        kit::small_action(
            t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_ACCEPT),
            (!read_only).then(|| {
                editor_event(
                    address,
                    EditorMsg::PinMapSuggestionAccepted { pin: s.pin.clone() },
                )
            }),
            tokens,
        ),
        t!(
            i18n,
            ids::EDITORS_COMPONENT_PIN_MAP_ACCEPT_TIP,
            "pin" => s.pin.as_str(),
            "pad" => s.pad.as_str()
        ),
        tokens,
    );
    let why = text(t!(i18n, why_label(s.why)))
        .size(TS.body)
        .color(theme_ext::text_secondary(tokens))
        .boxed();
    let cells = vec![
        (cell(&s.pin), widths[0]),
        (cell(&s.name), widths[1]),
        (cell(&s.pad), widths[2]),
        (why, widths[3]),
        (accept, widths[4]),
    ];
    kit::table_row(cells, index, None, tokens)
}

/// "The matched pads are stored as overrides…" once the run set or offered
/// a pad, with "Replace my overrides too" while it kept a typed override.
fn note_line<'a>(
    run: &NameMatch,
    tokens: &ThemeTokens,
    i18n: &I18n,
    address: &EditorAddress,
    read_only: bool,
) -> Option<Element<'a, LibraryMessage>> {
    let shows_note = !run.exact.is_empty() || !run.suggestions.is_empty();
    let offers_replace = !read_only && !run.kept.is_empty();
    if !shows_note && !offers_replace {
        return None;
    }
    let mut line: iced::widget::Row<Element<'a, LibraryMessage>> = row![]
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .width(Length::Fill);
    let note: Element<'a, LibraryMessage> = if shows_note {
        text(t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_STORED_NOTE))
            .size(TS.caption)
            .color(crate::styles::tokens::resolve(tokens).ink4)
            .width(Length::Fill)
            .boxed()
    } else {
        iced::widget::Space::new().width(Length::Fill).boxed()
    };
    line = line.push(note);
    if offers_replace {
        line = line.push(hint(
            kit::small_action(
                t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_REPLACE_OVERRIDES),
                Some(editor_event(
                    address,
                    EditorMsg::PinMapAutoMatchByName {
                        replace_overrides: true,
                    },
                )),
                tokens,
            ),
            t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_REPLACE_OVERRIDES_TIP),
            tokens,
        ));
    }
    Some(line.boxed())
}

/// `content` with the shared hover hint below it.
fn hint<'a>(
    content: Element<'a, LibraryMessage>,
    tip: Localized,
    tokens: &ThemeTokens,
) -> Element<'a, LibraryMessage> {
    crate::kit::tooltip::tooltip(content, tip, tokens, Position::Bottom)
}

#[cfg(test)]
#[path = "pin_match_tests.rs"]
mod tests;
