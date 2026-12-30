//! The General tab's entry point and the Pin Map tab, built from the shared
//! dialog kit ([`super::kit`]). The General layout itself (Symbol,
//! Footprint, PIN TO PAD) lives in [`super::general`]; this file keeps the
//! pin-to-pad lines, the Pin Map tab with its override editor and the
//! primitive paths both tabs use.
//!
//! Symbol and footprint are read-only here: Open fires
//! [`crate::library::messages::LibraryMessage::OpenPrimitiveEditor`] to
//! open the standalone `.snxsym` / `.snxfpt` document tab.

use iced::widget::{Column, Space, Widget, column, container, row, scrollable};
use iced::{Element, Length};
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::theme::{CanvasColors, ThemeTokens};
use signex_widgets::text;
use signex_widgets::theme_ext;

use crate::panels::components_panel::details::symbol_canvas::SheetGrid;

use super::super::messages::{EditorMsg, LibraryMessage};
use super::super::state::{EditorAddress, LibraryState, RowEditor};
use super::general::{PadMatch, pad_match};
use super::kit::{self, SP, TS};

/// The General tab (mockup row 128): see [`super::general::view`].
#[expect(
    clippy::too_many_arguments,
    reason = "the editor views take the language handle beside their existing seven inputs (#2225)"
)]
pub(crate) fn view<'a>(
    state: RowEditor<'a>,
    library_state: &'a LibraryState,
    tokens: &'a ThemeTokens,
    canvas_colors: &CanvasColors,
    grid: SheetGrid,
    device_px_per_logical_px: f32,
    address: EditorAddress,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    super::general::view(
        state,
        library_state,
        tokens,
        canvas_colors,
        grid,
        device_px_per_logical_px,
        address,
        i18n,
    )
}

/// The Graphite Pin Map tab: the pin-to-pad table on its own.
pub(crate) fn pin_map_tab<'a>(
    state: RowEditor<'a>,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    address: &EditorAddress,
    read_only: bool,
) -> Element<'a, LibraryMessage> {
    let veil = super::read_only_veil(tokens);
    scrollable(signex_widgets::inert::unless_read_only_veiled(
        read_only,
        veil,
        pin_map_subsection(state, tokens, i18n, address),
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

/// (pins with a pad, pins) of the symbol; `None` before the symbol loads
/// or when it has no pins. A pin has a pad when it is overridden or the
/// footprint carries a pad of its number.
pub(crate) fn pin_map_counts(state: RowEditor<'_>) -> Option<(usize, usize)> {
    let lines = row_pin_lines(state)?;
    Some(mapped_count(&lines)).filter(|&(_, total)| total > 0)
}

/// (lines with a pad, lines): a line has a pad when it is overridden or the
/// footprint carries its pad.
pub(super) fn mapped_count(lines: &[PinLine]) -> (usize, usize) {
    let mapped = lines
        .iter()
        .filter(|l| l.is_override || l.has_pad == Some(true))
        .count();
    (mapped, lines.len())
}

pub(super) fn editor_event(address: &EditorAddress, msg: EditorMsg) -> LibraryMessage {
    LibraryMessage::EditorEvent {
        library_path: address.library_path.clone(),
        table: address.table.clone(),
        row_id: address.row_id,
        msg,
    }
}

/// The `.snxsym` a row's symbol ref points at, resolved through the
/// library named by `PrimitiveRef.library_id` (it may not be the row's own
/// library). `None` when that library is not open.
pub(super) fn symbol_path(
    state: RowEditor<'_>,
    library_state: &LibraryState,
) -> Option<std::path::PathBuf> {
    library_state.primitive_file(&state.draft.row.symbol_ref, "symbols", "snxsym")
}

pub(super) fn footprint_path(
    state: RowEditor<'_>,
    library_state: &LibraryState,
) -> Option<std::path::PathBuf> {
    library_state.primitive_file(
        state.draft.row.footprint_ref.as_ref()?,
        "footprints",
        "snxfpt",
    )
}

/// One Pin Map table line: the pad a symbol pin lands on.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct PinLine {
    pub(super) number: String,
    pub(super) name: String,
    pub(super) pad: String,
    pub(super) is_override: bool,
    /// The electrical type of this line's own pin.
    pub(super) electrical: signex_library::PinDirection,
    /// Whether the footprint has `pad`; `None` while no footprint is loaded.
    pub(super) has_pad: Option<bool>,
}

/// Table lines for `pins`: a pin's pad is its override, else its own number.
/// A pin that lists several pads (`1,10`, #4424) is a line per pad, as the
/// netlist makes a terminal per pad. The footprint's pad numbers go into one
/// set, so each line is a lookup.
fn pin_lines(
    pins: &[signex_library::SymbolPin],
    overrides: &[signex_library::PinPadOverride],
    footprint: Option<&signex_library::Footprint>,
) -> Vec<PinLine> {
    let pads: Option<std::collections::HashSet<&str>> =
        footprint.map(|f| f.pads.iter().map(|p| p.number.as_str()).collect());
    pins.iter()
        .flat_map(|pin| {
            let pads = &pads;
            signex_types::schematic::designator_pads(&pin.number)
                .into_iter()
                .map(move |number| {
                    let (pad, is_override) =
                        signex_library::PinPadOverride::pad_for_pin(overrides, number);
                    PinLine {
                        number: number.to_string(),
                        name: pin.name.clone(),
                        pad: pad.to_string(),
                        is_override,
                        electrical: pin.electrical,
                        has_pad: pads.as_ref().map(|set| set.contains(pad)),
                    }
                })
        })
        .collect()
}

/// The lines of the row's symbol against its footprint; `None` before the
/// symbol loads.
pub(super) fn row_pin_lines(state: RowEditor<'_>) -> Option<Vec<PinLine>> {
    let sym = state.gui.symbol.as_ref()?;
    Some(pin_lines(
        &sym.pins,
        &state.draft.row.pin_map_overrides,
        state.gui.footprint.as_ref(),
    ))
}

/// The Pin Map Match cell's pill text and tone; `None` when no footprint is
/// loaded to match against, which shows a dash instead.
fn pin_map_pill(
    matched: &PadMatch,
    pad: &str,
    i18n: &I18n,
) -> Option<(String, crate::styles::PillTone)> {
    use crate::styles::PillTone;
    let (id, tone) = match matched {
        PadMatch::Override => (ids::EDITORS_COMPONENT_PIN_MAP_PILL_OVERRIDE, PillTone::Info),
        PadMatch::ByNumber => (ids::EDITORS_COMPONENT_PIN_MAP_PILL_BY_NUMBER, PillTone::Ok),
        PadMatch::NoPad => (ids::EDITORS_COMPONENT_PIN_MAP_PILL_NO_PAD, PillTone::Warn),
        PadMatch::NoFootprint => return None,
    };
    Some((t!(i18n, id, "pad" => pad).to_string(), tone))
}

/// Pin Map Match cell: how the pin's pad was found.
fn match_pill<'a>(
    line: &PinLine,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    match pin_map_pill(&pad_match(line.is_override, line.has_pad), &line.pad, i18n) {
        Some((label, tone)) => kit::toned_pill(label, tone, tokens),
        None => text(t!(i18n, ids::EDITORS_COMPONENT_NO_MATCH))
            .size(TS.body)
            .boxed(),
    }
}

fn pin_map_subsection<'a>(
    state: RowEditor<'a>,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    address: &EditorAddress,
) -> Element<'a, LibraryMessage> {
    let lines = row_pin_lines(state);
    let counts = lines
        .as_deref()
        .map(mapped_count)
        .filter(|&(_, total)| total > 0);
    let summary = counts.map(|(mapped, total)| {
        kit::toned_pill(
            format!("{mapped} of {total} mapped"),
            if mapped == total {
                crate::styles::PillTone::Ok
            } else {
                crate::styles::PillTone::Warn
            },
            tokens,
        )
    });
    let header = kit::section_header(
        t!(i18n, ids::EDITORS_COMPONENT_PIN_TO_PAD_HEADING),
        summary,
        tokens,
    );

    let Some(lines) = lines else {
        return column![
            header,
            kit::empty_state(
                t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_PENDING),
                None,
                tokens
            ),
        ]
        .boxed();
    };
    if lines.is_empty() {
        return column![
            header,
            kit::empty_state(
                t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_NO_PINS),
                None,
                tokens,
            ),
        ]
        .boxed();
    }

    let muted = theme_ext::text_secondary(tokens);
    let text_c = theme_ext::text_primary(tokens);
    let widths = [
        Length::FillPortion(1),
        Length::FillPortion(2),
        Length::FillPortion(2),
        Length::FillPortion(2),
    ];
    let table_header = kit::table_header(
        &[
            (Some(ids::EDITORS_COMPONENT_COLUMN_PIN), widths[0]),
            (Some(ids::EDITORS_COMPONENT_COLUMN_NAME), widths[1]),
            (Some(ids::EDITORS_COMPONENT_COLUMN_TYPE), widths[1]),
            (Some(ids::EDITORS_COMPONENT_COLUMN_PAD), widths[0]),
            (Some(ids::EDITORS_COMPONENT_COLUMN_MATCH), widths[2]),
            (None, widths[3]),
        ],
        i18n,
        tokens,
    );
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let mut table: Column<Element<'a, LibraryMessage>> = column![table_header].width(Length::Fill);

    for (index, line) in lines.into_iter().enumerate() {
        let label = if line.is_override {
            "Edit override"
        } else {
            "Override"
        };
        let action = kit::secondary_button(
            label,
            Some(editor_event(
                address,
                EditorMsg::PinMapOpenOverrideEdit(line.number.clone()),
            )),
            tokens,
        );
        let direction: Element<'a, LibraryMessage> = text(t!(
            i18n,
            super::pin_labels::direction_message(line.electrical)
        ))
        .size(TS.body)
        .color(muted)
        .boxed();
        let cells = vec![
            (
                text(signex_i18n::UserText::new(line.number.clone()))
                    .size(TS.body)
                    .font(mono)
                    .color(text_c)
                    .boxed(),
                widths[0],
            ),
            (
                text(signex_i18n::UserText::new(line.name.clone()))
                    .size(TS.body)
                    .font(mono)
                    .color(text_c)
                    .boxed(),
                widths[1],
            ),
            (direction, widths[1]),
            (
                text(signex_i18n::UserText::new(line.pad.clone()))
                    .size(TS.body)
                    .font(mono)
                    .color(text_c)
                    .boxed(),
                widths[0],
            ),
            (match_pill(&line, tokens, i18n), widths[2]),
            (action, widths[3]),
        ];
        table = table.push(kit::table_row(cells, index, None, tokens));

        // Inline override editor for the expanded row.
        if state.gui.pin_map_state.expanded_row.as_deref() == Some(line.number.as_str()) {
            table = table.push(override_editor_row(
                &line.number,
                &state.gui.pin_map_state.override_buf,
                tokens,
                i18n,
                address,
            ));
        }
    }

    column![header, kit::card(table.boxed(), tokens)].boxed()
}

/// The inline override editor under a pin's row: the pad number input,
/// Save, Cancel and Remove. Shared by the Pin Map tab and the General
/// tab's pin-to-pad table.
pub(super) fn override_editor_row<'a>(
    pin_number: &str,
    buf: &'a str,
    tokens: &ThemeTokens,
    i18n: &I18n,
    address: &EditorAddress,
) -> Element<'a, LibraryMessage> {
    let muted = theme_ext::text_secondary(tokens);

    let pin_for_input = pin_number.to_string();
    let address_for_input = address.clone();
    let input = signex_widgets::text_input(t!(i18n, ids::LIBRARY_PREVIEW_PAD_PLACEHOLDER), buf)
        .on_input(move |s| {
            editor_event(
                &address_for_input,
                EditorMsg::PinMapOverrideBufChanged {
                    pin: pin_for_input.clone(),
                    value: s,
                },
            )
        })
        .padding([SP.s, SP.m])
        .size(TS.body)
        .width(Length::FillPortion(2))
        .boxed();

    let save = kit::primary_button(
        "Save",
        Some(editor_event(
            address,
            EditorMsg::PinMapAddOverride {
                pin: pin_number.to_string(),
                pad: buf.to_string(),
            },
        )),
        tokens,
    );
    let cancel = kit::secondary_button(
        "Cancel",
        Some(editor_event(address, EditorMsg::PinMapCancelOverrideEdit)),
        tokens,
    );
    let remove = kit::danger_button(
        "Remove",
        Some(editor_event(
            address,
            EditorMsg::PinMapRemoveOverride {
                pin: pin_number.to_string(),
            },
        )),
        tokens,
    );

    container(
        row![
            text(t!(i18n, ids::LIBRARY_PREVIEW_OVERRIDE_PIN, "pin" => pin_number))
                .size(TS.body)
                .color(muted)
                .boxed(),
            input,
            Space::new().width(Length::Fill).boxed(),
            save,
            cancel,
            remove,
        ]
        .spacing(SP.m)
        .align_y(iced::Alignment::Center)
        .boxed(),
    )
    .padding([SP.s, SP.m])
    .boxed()
}

/// "Used by N sheet(s) in M project(s)."
pub(super) fn where_used_label(i18n: &I18n, sheets: usize, projects: usize) -> Localized {
    t!(
        i18n,
        ids::LIBRARY_PREVIEW_WHERE_USED,
        "sheets" => sheets,
        "projects" => projects
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Pin Map pill keeps the pad number and its words.
    #[test]
    fn the_pin_map_pill_names_the_pad_it_did_not_find() {
        let i18n = I18n::en_us();
        let words = |matched: PadMatch| {
            pin_map_pill(&matched, "B2", &i18n)
                .map(|(label, _)| label.replace(['\u{2068}', '\u{2069}'], ""))
        };
        assert_eq!(words(PadMatch::NoPad).as_deref(), Some("No pad 'B2'"));
        assert_eq!(words(PadMatch::ByNumber).as_deref(), Some("By number"));
        assert_eq!(words(PadMatch::Override).as_deref(), Some("Override"));
        assert_eq!(words(PadMatch::NoFootprint), None);
    }

    fn pins(rows: &[(&str, &str, signex_library::PinDirection)]) -> Vec<signex_library::SymbolPin> {
        rows.iter()
            .map(|(number, name, electrical)| {
                let mut pin = signex_library::SymbolPin::new(*number, *name);
                pin.electrical = *electrical;
                pin
            })
            .collect()
    }

    fn footprint(pads: &[&str]) -> signex_library::Footprint {
        let mut fp = signex_library::Footprint::empty("t");
        for number in pads {
            fp.pads.push(signex_library::Pad {
                number: (*number).into(),
                ..signex_library::Pad::default()
            });
        }
        fp
    }

    #[test]
    fn pin_lines_one_per_pin_with_overrides_marked() {
        use signex_library::PinDirection::{Input, Output};
        let overrides = [signex_library::PinPadOverride::new("2", "B2")];
        let lines = pin_lines(
            &pins(&[("1", "IN", Input), ("2", "OUT", Output)]),
            &overrides,
            None,
        );
        assert_eq!(lines.len(), 2);
        assert_eq!((lines[0].pad.as_str(), lines[0].is_override), ("1", false));
        assert_eq!((lines[1].pad.as_str(), lines[1].is_override), ("B2", true));
    }

    /// Two pins that share a number each show their own type; the table
    /// used to look the type up by number and showed the first pin's twice.
    #[test]
    fn each_line_carries_its_own_pins_type() {
        use signex_library::PinDirection::{Input, PowerInput};
        let lines = pin_lines(
            &pins(&[("1", "VCC", PowerInput), ("1", "EN", Input)]),
            &[],
            None,
        );
        let types: Vec<_> = lines.iter().map(|l| l.electrical).collect();
        assert_eq!(types, vec![PowerInput, Input]);
    }

    /// The pad match is read from one set of the footprint's pad numbers:
    /// `None` with no footprint, else whether the line's pad is there.
    #[test]
    fn each_line_knows_whether_the_footprint_has_its_pad() {
        use signex_library::PinDirection::Passive;
        let symbol_pins = pins(&[
            ("1", "A", Passive),
            ("2", "B", Passive),
            ("3", "C", Passive),
        ]);
        let overrides = [signex_library::PinPadOverride::new("3", "EP")];
        let has = |fp: Option<&signex_library::Footprint>| -> Vec<Option<bool>> {
            pin_lines(&symbol_pins, &overrides, fp)
                .iter()
                .map(|l| l.has_pad)
                .collect()
        };
        assert_eq!(has(None), vec![None, None, None]);
        let fp = footprint(&["1", "EP", "MOUNT"]);
        assert_eq!(has(Some(&fp)), vec![Some(true), Some(false), Some(true)]);
        let lines = pin_lines(&symbol_pins, &overrides, Some(&fp));
        assert_eq!(mapped_count(&lines), (2, 3));
    }

    /// #4424: a pin that lists several pads is a line per pad, each with its
    /// own override and its own pad match.
    #[test]
    fn a_pin_listing_several_pads_is_a_line_per_pad() {
        use signex_library::PinDirection::PowerInput;
        let overrides = [signex_library::PinPadOverride::new("10", "EP")];
        let fp = footprint(&["1", "EP"]);
        let lines = pin_lines(
            &pins(&[("1, 10", "GND", PowerInput)]),
            &overrides,
            Some(&fp),
        );
        let found: Vec<(&str, &str, bool, Option<bool>)> = (lines.iter())
            .map(|l| (l.number.as_str(), l.pad.as_str(), l.is_override, l.has_pad))
            .collect();
        assert_eq!(
            found,
            [
                ("1", "1", false, Some(true)),
                ("10", "EP", true, Some(true))
            ]
        );
        assert!(lines.iter().all(|l| l.name == "GND"));
    }

    #[test]
    fn where_used_pluralises() {
        // The counts are catalog arguments, wrapped in isolation marks.
        let i18n = I18n::en_us();
        let label = |sheets, projects| {
            where_used_label(&i18n, sheets, projects)
                .to_string()
                .replace(['\u{2068}', '\u{2069}'], "")
        };
        assert_eq!(label(0, 0), "Used by 0 sheets in 0 projects.");
        assert_eq!(label(1, 1), "Used by 1 sheet in 1 project.");
        assert_eq!(label(3, 2), "Used by 3 sheets in 2 projects.");
    }
}
