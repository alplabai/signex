//! The General tab of the component editor (mockup row 128): three columns,
//! Symbol and Footprint (1fr each) and the PIN TO PAD table (1.25fr), with the
//! where-used line under the two drawings. A pad cell opens the existing
//! pin-map override editor under its row; the Pin Map tab keeps the full
//! table with its own actions.

use iced::widget::{Column, Space, Widget, column, container, row, scrollable};
use iced::{Element, Length};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_types::theme::{CanvasColors, ThemeTokens};
use signex_widgets::{button, text, theme_ext, tooltip};

use crate::panels::components_panel::details::symbol_canvas::SheetGrid;

use super::super::messages::{EditorMsg, LibraryMessage};
use super::super::state::{EditorAddress, LibraryState, RowEditor};
use super::kit::{self, SP, TS};
use super::preview::{PinLine, editor_event, pin_lines, pin_map_counts};
use crate::styles::PillTone;

/// Height of the Symbol and Footprint tiles.
const TILE_HEIGHT: f32 = 200.0;

/// Width portions of the two drawing columns together (1fr + 1fr) and of
/// the pin-to-pad column (1.25fr): 8 : 5.
const DRAWINGS_PORTION: u16 = 8;
const PIN_TO_PAD_PORTION: u16 = 5;

/// What a tile shows when it has no drawing.
pub(super) fn pane_message(kind: PaneKind, unbound: bool) -> signex_i18n::MessageId {
    match (kind, unbound) {
        (PaneKind::Symbol, true) => ids::EDITORS_COMPONENT_NO_SYMBOL_BOUND,
        (PaneKind::Footprint, true) => ids::EDITORS_COMPONENT_NO_FOOTPRINT_BOUND,
        (PaneKind::Symbol, false) => ids::EDITORS_COMPONENT_SYMBOL_NOT_LOADED,
        (PaneKind::Footprint, false) => ids::EDITORS_COMPONENT_FOOTPRINT_NOT_LOADED,
    }
}

#[derive(Clone, Copy)]
pub(super) enum PaneKind {
    Symbol,
    Footprint,
}

/// The file name of `path`, for a tile caption.
fn file_name(path: Option<std::path::PathBuf>) -> String {
    path.and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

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
    let read_only = library_state.is_read_only(&address.library_path);
    let symbol = symbol_column(
        state,
        library_state,
        tokens,
        i18n,
        (canvas_colors, grid, device_px_per_logical_px),
        &address,
        read_only,
    );
    let footprint = footprint_column(state, library_state, tokens, i18n, &address, read_only);
    let drawings = column![
        row![
            container(symbol).width(Length::FillPortion(1)).boxed(),
            container(footprint).width(Length::FillPortion(1)).boxed(),
        ]
        .spacing(SP.l)
        .boxed(),
        where_used_line(state, library_state, tokens, i18n),
    ]
    .spacing(SP.l)
    .width(Length::FillPortion(DRAWINGS_PORTION));
    let pins = container(pin_to_pad_column(state, tokens, i18n, &address, read_only))
        .width(Length::FillPortion(PIN_TO_PAD_PORTION))
        .height(Length::Fill);
    row![drawings.boxed(), pins.boxed()]
        .spacing(SP.l)
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}

/// A column's caption in small capitals with its buttons at the right.
fn column_head<'a>(
    caption: Localized,
    buttons: Vec<Element<'a, LibraryMessage>>,
    tokens: &ThemeTokens,
) -> Element<'a, LibraryMessage> {
    let mut line: iced::widget::Row<Element<'a, LibraryMessage>> = row![
        text(caption)
            .size(TS.caption)
            .color(crate::styles::tokens::resolve(tokens).ink4)
            .width(Length::Fill)
            .boxed()
    ]
    .spacing(SP.s)
    .align_y(iced::Alignment::Center);
    for b in buttons {
        line = line.push(b);
    }
    line.boxed()
}

/// A tile caption: one line bounded by its column, cut from the start so the
/// end (the symbol or footprint name) stays, the full text on hover (#3364).
fn mono_caption<'a>(caption: Localized, tokens: &ThemeTokens) -> Element<'a, LibraryMessage> {
    let line = text(caption.clone())
        .size(TS.caption)
        .font(crate::fonts::iced_font_for_family(
            crate::fonts::CHROME_MONO_FONT,
        ))
        .color(crate::styles::tokens::resolve(tokens).ink4)
        .width(Length::Fill)
        .wrapping(iced::widget::text::Wrapping::None)
        .ellipsis(iced::widget::text::Ellipsis::Start);
    tooltip(
        line,
        container(text(caption).size(TS.caption))
            .padding([SP.xs, SP.s])
            .style(crate::styles::context_menu(tokens)),
        iced::widget::tooltip::Position::Top,
    )
    .boxed()
}

fn symbol_column<'a>(
    state: RowEditor<'a>,
    library_state: &LibraryState,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    (canvas_colors, grid, device_px): (&CanvasColors, SheetGrid, f32),
    address: &EditorAddress,
    read_only: bool,
) -> Element<'a, LibraryMessage> {
    let unbound = state.draft.row.is_symbol_unbound();
    let path = (!unbound)
        .then(|| super::preview::symbol_path(state, library_state))
        .flatten();
    // Binding writes the row, so Change… is off on a read-only library;
    // Open stays live (a stock symbol opens the Copy to Library flow).
    let change = (!read_only).then(|| LibraryMessage::OpenPrimitivePicker {
        kind: signex_library::PrimitiveKind::Symbol,
        target: super::super::state::PrimitivePickerTarget::PreviewRow(address.clone()),
    });
    let mut buttons = Vec::new();
    if let Some(path) = path.clone() {
        buttons.push(kit::small_action(
            t!(i18n, ids::EDITORS_COMPONENT_OPEN_PRIMITIVE),
            Some(LibraryMessage::OpenPrimitiveEditor { path }),
            tokens,
        ));
    }
    buttons.push(kit::small_action(
        t!(i18n, ids::EDITORS_COMPONENT_CHANGE),
        change,
        tokens,
    ));
    let loaded = (!unbound).then_some(state.gui.symbol.as_ref()).flatten();
    let drawing: Element<'a, LibraryMessage> = match loaded {
        Some(sym) => crate::panels::components_panel::details::symbol_canvas::symbol_preview(
            sym.to_lib_symbol(sym.name.clone()),
            *canvas_colors,
            grid,
            TILE_HEIGHT - 2.0 * crate::styles::HAIRLINE,
            device_px,
        )
        .map(|()| LibraryMessage::Noop)
        .boxed(),
        None => empty_tile_text(
            t!(i18n, pane_message(PaneKind::Symbol, unbound)),
            unbound,
            tokens,
        ),
    };
    let mut col: Column<Element<'a, LibraryMessage>> = column![
        column_head(
            t!(i18n, ids::EDITORS_COMPONENT_SYMBOL_HEADING),
            buttons,
            tokens
        ),
        kit::preview_tile(drawing, TILE_HEIGHT, None, None, tokens),
    ]
    .spacing(SP.s);
    if let Some(sym) = loaded {
        let file = file_name(path);
        let caption = if sym.part_count > 1 {
            t!(
                i18n,
                ids::EDITORS_COMPONENT_SYMBOL_PART_CAPTION,
                "file" => file,
                "symbol" => sym.name.as_str(),
                "part" => 1,
                "parts" => usize::from(sym.part_count)
            )
        } else {
            t!(
                i18n,
                ids::EDITORS_COMPONENT_SYMBOL_CAPTION,
                "file" => file,
                "symbol" => sym.name.as_str()
            )
        };
        col = col.push(mono_caption(caption, tokens));
    }
    col.boxed()
}

fn footprint_column<'a>(
    state: RowEditor<'a>,
    library_state: &LibraryState,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    address: &EditorAddress,
    read_only: bool,
) -> Element<'a, LibraryMessage> {
    let unbound = state.draft.row.is_footprint_unbound();
    let path = (!unbound)
        .then(|| super::preview::footprint_path(state, library_state))
        .flatten();
    let change = (!read_only).then(|| LibraryMessage::OpenPrimitivePicker {
        kind: signex_library::PrimitiveKind::Footprint,
        target: super::super::state::PrimitivePickerTarget::PreviewRow(address.clone()),
    });
    let mut buttons = Vec::new();
    if let Some(path) = path.clone() {
        buttons.push(kit::small_action(
            t!(i18n, ids::EDITORS_COMPONENT_OPEN_PRIMITIVE),
            Some(LibraryMessage::OpenFootprintEditorFromRow {
                path,
                row: address.clone(),
            }),
            tokens,
        ));
    }
    buttons.push(kit::small_action(
        t!(i18n, ids::EDITORS_COMPONENT_CHANGE),
        change,
        tokens,
    ));
    // The board palette and ground, as the PCB canvas paints them.
    let ground = crate::library::editor::footprint::graphite_look_for(tokens).bg;
    let model = (!unbound)
        .then_some(state.gui.footprint_preview())
        .flatten();
    let drawing: Element<'a, LibraryMessage> = match model {
        Some(model) => {
            let program =
                crate::panels::components_panel::details::footprint_canvas::FootprintPreview::new(
                    model,
                )
                .with_theme_tokens(tokens);
            iced::widget::canvas(program)
                .width(Length::Fill)
                .height(Length::Fill)
                .boxed()
        }
        None => empty_tile_text(
            t!(i18n, pane_message(PaneKind::Footprint, unbound)),
            unbound,
            tokens,
        ),
    };
    let mut col: Column<Element<'a, LibraryMessage>> = column![
        column_head(
            t!(i18n, ids::EDITORS_COMPONENT_FOOTPRINT_HEADING),
            buttons,
            tokens
        ),
        kit::preview_tile(drawing, TILE_HEIGHT, Some(ground), None, tokens),
    ]
    .spacing(SP.s);
    if let Some(fp) = state.gui.footprint.as_ref().filter(|_| !unbound) {
        col = col.push(mono_caption(
            t!(
                i18n,
                ids::EDITORS_COMPONENT_FOOTPRINT_CAPTION,
                "file" => file_name(path),
                "footprint" => fp.name.as_str()
            ),
            tokens,
        ));
    }
    col.boxed()
}

/// The text a tile shows without a drawing: the warning ink for an unbound
/// side, the muted ink for one that could not be loaded.
fn empty_tile_text<'a>(
    message: Localized,
    unbound: bool,
    tokens: &ThemeTokens,
) -> Element<'a, LibraryMessage> {
    let ink = if unbound {
        theme_ext::warning_color(tokens)
    } else {
        theme_ext::text_secondary(tokens)
    };
    container(text(message).size(TS.body).color(ink))
        .padding(SP.l)
        .boxed()
}

fn where_used_line<'a>(
    state: RowEditor<'a>,
    library_state: &'a LibraryState,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let row_id = signex_library::RowId::from_uuid(state.draft.row.row_id);
    let uses = library_state.where_used_for(row_id);
    let projects = uses
        .iter()
        .map(|u| &u.project_path)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    text(super::preview::where_used_label(i18n, uses.len(), projects))
        .size(TS.caption)
        .color(crate::styles::tokens::resolve(tokens).ink4)
        .boxed()
}

/// The PIN TO PAD column: caption with the matched pill, the boxed table
/// (scrolling inside the column) and the override hint.
fn pin_to_pad_column<'a>(
    state: RowEditor<'a>,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    address: &EditorAddress,
    read_only: bool,
) -> Element<'a, LibraryMessage> {
    let summary = pin_map_counts(state).map(|(mapped, total)| {
        kit::toned_pill(
            t!(
                i18n,
                ids::EDITORS_COMPONENT_PIN_TO_PAD_MATCHED,
                "mapped" => mapped,
                "total" => total
            )
            .to_string(),
            if mapped == total {
                PillTone::Ok
            } else {
                PillTone::Warn
            },
            tokens,
        )
    });
    let head = column_head(
        t!(i18n, ids::EDITORS_COMPONENT_PIN_TO_PAD_HEADING),
        summary.into_iter().collect(),
        tokens,
    );
    let Some(sym) = state.gui.symbol.as_ref() else {
        return column![
            head,
            kit::empty_state(
                t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_PENDING),
                None,
                tokens
            ),
        ]
        .spacing(SP.s)
        .boxed();
    };
    if sym.pins.is_empty() {
        return column![
            head,
            kit::empty_state(
                t!(i18n, ids::EDITORS_COMPONENT_PIN_MAP_NO_PINS),
                None,
                tokens
            ),
        ]
        .spacing(SP.s)
        .boxed();
    }
    let lines = pin_lines(
        sym.pins
            .iter()
            .map(|p| (p.number.as_str(), p.name.as_str())),
        &state.draft.row.pin_map_overrides,
    );
    let hint_pin = state
        .gui
        .pin_map_state
        .expanded_row
        .clone()
        .or_else(|| lines.first().map(|l| l.number.clone()))
        .unwrap_or_default();
    let widths = pin_widths();
    let mut table: Column<Element<'a, LibraryMessage>> = column![kit::table_header(
        &[
            (Some(ids::EDITORS_COMPONENT_COLUMN_PIN), widths[0]),
            (Some(ids::EDITORS_COMPONENT_COLUMN_NAME), widths[1]),
            (Some(ids::EDITORS_COMPONENT_COLUMN_TYPE), widths[2]),
            (Some(ids::EDITORS_COMPONENT_COLUMN_PAD), widths[3]),
            (Some(ids::EDITORS_COMPONENT_COLUMN_MATCH), widths[4]),
        ],
        i18n,
        tokens,
    )]
    .width(Length::Fill);
    for (index, line) in lines.iter().enumerate() {
        let direction = sym
            .pins
            .iter()
            .find(|p| p.number == line.number)
            .map(|p| super::pin_labels::direction_message(p.electrical));
        table = table.push(pin_row(
            state, line, direction, index, tokens, i18n, address, read_only,
        ));
        if state.gui.pin_map_state.expanded_row.as_deref() == Some(line.number.as_str()) {
            table = table.push(super::preview::override_editor_row(
                &line.number,
                &state.gui.pin_map_state.override_buf,
                tokens,
                i18n,
                address,
            ));
        }
    }
    let line_c = theme_ext::border_color(tokens);
    let boxed = container(
        scrollable(table)
            .direction(crate::styles::thin_vertical())
            .style(crate::styles::scrollbar_style(tokens))
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(crate::styles::HAIRLINE)
    .clip(true)
    .style(crate::kit::surface::framed(
        None,
        line_c,
        crate::styles::Radii::GRAPHITE.button,
    ));
    // After Match by name its report takes the hint's place (mockup row 227).
    let foot = match state.gui.pin_map_state.name_match.as_ref() {
        Some(run) => super::pin_match::report(run, tokens, i18n, address, read_only),
        None => text(t!(i18n, ids::EDITORS_COMPONENT_PIN_TO_PAD_HINT, "pin" => hint_pin))
            .size(TS.caption)
            .color(crate::styles::tokens::resolve(tokens).ink4)
            .boxed(),
    };
    column![
        head,
        super::pin_match::toolbar(state, tokens, i18n, address, read_only),
        boxed.boxed(),
        foot,
    ]
    .spacing(SP.s)
    .height(Length::Fill)
    .boxed()
}

/// Widths of Pin | Name | Type | Pad | Match.
fn pin_widths() -> [Length; 5] {
    [
        Length::FillPortion(2),
        Length::FillPortion(3),
        Length::FillPortion(4),
        Length::FillPortion(2),
        Length::FillPortion(3),
    ]
}

#[expect(
    clippy::too_many_arguments,
    reason = "one table row over the editor, the pin line and the theme"
)]
fn pin_row<'a>(
    state: RowEditor<'a>,
    line: &PinLine,
    direction: Option<signex_i18n::MessageId>,
    index: usize,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    address: &EditorAddress,
    read_only: bool,
) -> Element<'a, LibraryMessage> {
    let widths = pin_widths();
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let text_c = theme_ext::text_primary(tokens);
    let muted = theme_ext::text_secondary(tokens);
    let cell = |value: &str| -> Element<'a, LibraryMessage> {
        text(UserText::new(value.to_string()))
            .size(TS.body)
            .font(mono)
            .color(text_c)
            .wrapping(iced::widget::text::Wrapping::None)
            .boxed()
    };
    let kind: Element<'a, LibraryMessage> = match direction {
        Some(id) => text(t!(i18n, id))
            .size(TS.body)
            .color(muted)
            .wrapping(iced::widget::text::Wrapping::None)
            .boxed(),
        None => Space::new().boxed(),
    };
    // A pad cell opens the override editor under its row (read-only: inert).
    let hover = crate::styles::tokens::overlay(tokens, crate::styles::tokens::Overlay::Hover);
    // A pad the last Match by name set is tinted (mockup row 227).
    let tint = super::pin_match::name_matched(state, &line.number)
        .then(|| crate::styles::pill_colors(tokens, PillTone::Info).0);
    let pad = button(cell(&line.pad))
        .padding(crate::kit::inset::horizontal(SP.xs))
        .on_press_maybe((!read_only).then(|| {
            editor_event(
                address,
                EditorMsg::PinMapOpenOverrideEdit(line.number.clone()),
            )
        }))
        .style(crate::kit::editor_faces::hover_ink(hover, tint, text_c))
        .boxed();
    let cells = vec![
        (cell(&line.number), widths[0]),
        (cell(&line.name), widths[1]),
        (kind, widths[2]),
        (pad, widths[3]),
        (match_pill(state, line, tokens, i18n), widths[4]),
    ];
    kit::table_row(cells, index, None, tokens)
}

/// How a pin found its pad.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum PadMatch {
    Override,
    ByNumber,
    NoPad,
    NoFootprint,
}

/// `footprint_has_pad` is `None` while no footprint is loaded.
pub(super) fn pad_match(is_override: bool, footprint_has_pad: Option<bool>) -> PadMatch {
    match (is_override, footprint_has_pad) {
        (true, _) => PadMatch::Override,
        (false, None) => PadMatch::NoFootprint,
        (false, Some(true)) => PadMatch::ByNumber,
        (false, Some(false)) => PadMatch::NoPad,
    }
}

/// The General tab's match: with no footprint loaded a pin has no pad.
fn general_pad_match(is_override: bool, footprint_has_pad: Option<bool>) -> PadMatch {
    pad_match(is_override, Some(footprint_has_pad.unwrap_or(false)))
}

/// How the pin found its pad: ok (a pad of its number), override, or no pad.
fn match_pill<'a>(
    state: RowEditor<'_>,
    line: &PinLine,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let has_pad = state
        .gui
        .footprint
        .as_ref()
        .map(|f| f.pads.iter().any(|p| p.number == line.pad));
    let (id, tone) = match general_pad_match(line.is_override, has_pad) {
        PadMatch::Override => (ids::EDITORS_COMPONENT_MATCH_OVERRIDE, PillTone::Info),
        PadMatch::ByNumber => (ids::EDITORS_COMPONENT_MATCH_OK, PillTone::Ok),
        PadMatch::NoPad | PadMatch::NoFootprint => {
            (ids::EDITORS_COMPONENT_MATCH_NO_PAD, PillTone::Warn)
        }
    };
    kit::toned_pill(t!(i18n, id).to_string(), tone, tokens)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::state::ComponentPreviewState;

    #[test]
    fn pane_message_is_plain_language() {
        let english = |kind, unbound| {
            I18n::en_us()
                .message(pane_message(kind, unbound), &[])
                .to_string()
        };
        assert_eq!(english(PaneKind::Symbol, true), "No symbol bound");
        let missing = english(PaneKind::Footprint, false);
        assert_eq!(
            missing,
            "The footprint could not be loaded. It may be missing from the open libraries."
        );
        assert!(!missing.contains("uuid"));
    }

    #[test]
    fn a_pin_without_a_footprint_to_look_in_has_no_match() {
        assert_eq!(pad_match(false, None), PadMatch::NoFootprint);
        assert_eq!(pad_match(true, None), PadMatch::Override);
        assert_eq!(pad_match(false, Some(true)), PadMatch::ByNumber);
        assert_eq!(pad_match(false, Some(false)), PadMatch::NoPad);
    }

    #[test]
    fn the_general_tab_flags_a_pin_with_no_footprint_as_no_pad() {
        assert_eq!(general_pad_match(false, None), PadMatch::NoPad);
        assert_eq!(general_pad_match(true, None), PadMatch::Override);
        assert_eq!(general_pad_match(false, Some(true)), PadMatch::ByNumber);
        assert_eq!(general_pad_match(false, Some(false)), PadMatch::NoPad);
    }

    /// Mockup row 128: the three columns keep the mock's 1fr / 1fr / 1.25fr widths.
    #[test]
    fn the_columns_follow_one_one_and_a_quarter() {
        let ratio = f32::from(PIN_TO_PAD_PORTION) / (f32::from(DRAWINGS_PORTION) / 2.0);
        assert!((ratio - 1.25).abs() < f32::EPSILON);
    }

    /// #3364: a 36-character file name and a footprint name lay out inside
    /// their column, and the tooltip keeps the full text.
    #[test]
    fn a_long_caption_stays_inside_its_column() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteDark);
        let i18n = I18n::en_us();
        let file = "0f8fad5b-d9cb-469f-a165-70867728950e.snxfpt";
        let caption = t!(
            i18n,
            ids::EDITORS_COMPONENT_FOOTPRINT_CAPTION,
            "file" => file,
            "footprint" => "SOIC-8_3.9x4.9mm_P1.27mm"
        );
        let column = 160.0;
        let framed: Element<'_, LibraryMessage> = container(mono_caption(caption, &tokens))
            .width(Length::Fixed(column))
            .boxed();
        let laid = crate::layout_probe::lay_out_texts(framed, iced::Size::new(column, 100.0));
        let line = laid
            .iter()
            .find(|t| {
                t.text
                    .replace(['\u{2068}', '\u{2069}'], "")
                    .ends_with("SOIC-8_3.9x4.9mm_P1.27mm")
            })
            .expect("the caption");
        assert!(
            line.bounds.x + line.bounds.width <= column,
            "{:?} in {column}",
            line.bounds
        );
    }

    fn texts(state: &ComponentPreviewState) -> Vec<String> {
        laid_out(state, 980.0)
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect()
    }

    /// Mockup row 128 (decided 2026-11-22): at the narrowest docked width
    /// the columns shrink and PIN TO PAD stays inside the tab.
    #[test]
    fn pin_to_pad_stays_visible_at_the_narrowest_width() {
        let row = crate::library::component_preview::test_row();
        let state = ComponentPreviewState::from_row(row);
        let width = super::super::MIN_EDITOR_W;
        let texts = laid_out(&state, width);
        let heading = crate::layout_probe::find(&texts, "PIN TO PAD");
        assert!(
            heading.bounds.x + heading.bounds.width <= width,
            "{:?} in {width}",
            heading.bounds
        );
    }

    fn laid_out(
        state: &ComponentPreviewState,
        width: f32,
    ) -> Vec<crate::layout_probe::LaidOutText> {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteDark);
        let library = LibraryState::default();
        let address = EditorAddress::new(
            std::path::PathBuf::from("/tmp/test.snxlib"),
            "t".into(),
            signex_library::RowId::from(state.draft.row.row_id),
        );
        let canvas = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
        crate::layout_probe::lay_out_texts(
            view(
                state.editor(),
                &library,
                &tokens,
                &canvas,
                SheetGrid {
                    visible: true,
                    pitch_mm: 1.27,
                    style: crate::render_config::GridStyle::Dots,
                },
                1.0,
                address,
                &I18n::en_us(),
            ),
            iced::Size::new(width, 480.0),
        )
    }

    /// The General tab shows the three column captions and Change… for both
    /// drawings; an unbound side says so in its tile.
    #[test]
    fn general_shows_symbol_footprint_and_pin_to_pad() {
        let row = crate::library::component_preview::test_row();
        let state = ComponentPreviewState::from_row(row);
        let texts = texts(&state);
        for want in ["SYMBOL", "FOOTPRINT", "PIN TO PAD"] {
            assert!(texts.iter().any(|t| t == want), "{want:?} in {texts:?}");
        }
        assert_eq!(
            texts.iter().filter(|t| t.as_str() == "Change…").count(),
            2,
            "{texts:?}"
        );
    }
}
