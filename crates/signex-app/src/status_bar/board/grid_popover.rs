//! The board's Grid & Snap popover (mockup rows 164 and 6): the cycle key, a
//! modest line-art drawing of the board's grid and snap (#2698), the pitch
//! presets and the current pitch with it checked, a Custom… row whose field
//! takes any pitch in mm on Enter, the Visible grid switch, and the footer's
//! Snap to grid switch and Grids…. The drawing has no handle and no editing:
//! editable drawings stay in document tabs, dialogs and the Rules tab.

use iced::widget::{Space, Widget, row};
use iced::{Background, Border, Color, Element, Length, Theme};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::property_illustration::{IllustrationHover, property_illustration};
use signex_widgets::text;

use super::super::graphite::{TS, mono_font};
use super::grid_drawing::{self, GridDrawing};
use super::kit::{
    PX, caption, card, card_width, check, cycles, footer_row, header, list_row, small_button,
};
use super::{BOARD_GRID_PRESETS_MM, BoardPopoverEvent, BoardPopoverKind, GridChoice};
use crate::styles::tokens::{input_bg, input_border, resolve};
use crate::styles::{Radii, ti};

/// Width of the Custom… field: room for "12.700" in the mono face.
const FIELD_W: f32 = 64.0 * PX;
/// How close a pitch must be to a preset to be that preset, in mm.
const SAME_PITCH_MM: f32 = 1e-4;
const MM_PER_MIL: f32 = 0.0254;

/// The pitch in whole mil, if it is one (1.270 mm is 50 mil).
pub(super) fn whole_mil(mm: f32) -> Option<u32> {
    let mil = mm / MM_PER_MIL;
    ((mil - mil.round()).abs() < 1e-3).then_some(mil.round() as u32)
}

/// The pitch a Custom… entry asks for: a number of mm above zero.
pub(crate) fn custom_pitch(entry: &str) -> Option<f32> {
    entry
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|mm| mm.is_finite() && *mm > 0.0)
}

/// The pitches the popover lists, smallest first: the presets, and the
/// current pitch in its place when it is none of them, so the current grid
/// is always a checked row (#3062).
pub(super) fn listed_pitches(current_mm: f32) -> Vec<f32> {
    let mut pitches = BOARD_GRID_PRESETS_MM.to_vec();
    let listed = pitches
        .iter()
        .any(|mm| (current_mm - mm).abs() < SAME_PITCH_MM);
    if !listed && current_mm.is_finite() && current_mm > 0.0 {
        pitches.push(current_mm);
        pitches.sort_by(f32::total_cmp);
    }
    pitches
}

/// The preset `G` (or Shift+G, `forward` false) steps to from `current_mm`,
/// wrapping. A pitch between presets steps to its neighbour, as the list
/// shows it in its place.
pub(crate) fn stepped_pitch(current_mm: f32, forward: bool) -> f32 {
    let presets = BOARD_GRID_PRESETS_MM;
    if forward {
        let next = presets.iter().find(|mm| **mm > current_mm + SAME_PITCH_MM);
        next.copied().unwrap_or(presets[0])
    } else {
        let previous = presets
            .iter()
            .rev()
            .find(|mm| **mm < current_mm - SAME_PITCH_MM);
        previous.copied().unwrap_or(presets[presets.len() - 1])
    }
}

pub(super) fn view<'a>(
    grid: &GridChoice,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, BoardPopoverEvent> {
    let ink = ti(tokens.text);
    let keys = cycles(&grid.cycle_key, "", i18n).map(|keys| caption(keys, tokens));
    let mut parts = vec![
        header(t!(i18n, ids::BOARD_STATUS_GRID_TITLE), keys, tokens),
        drawing(grid, tokens, i18n),
    ];
    for mm in listed_pitches(grid.current_mm) {
        let value = t!(i18n, ids::BOARD_STATUS_GRID_PRESET, "value" => format!("{mm:.3}"));
        let mut body = row![
            text(value)
                .size(TS.body)
                .font(mono_font())
                .color(ink)
                .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(4.0 * PX)
        .align_y(iced::Alignment::Center);
        if let Some(mil) = whole_mil(mm) {
            body = body.push(caption(
                t!(i18n, ids::BOARD_STATUS_GRID_MIL, "mil" => mil),
                tokens,
            ));
        }
        let current = (grid.current_mm - mm).abs() < SAME_PITCH_MM;
        parts.push(list_row(
            None,
            body.boxed(),
            Some(check(current, tokens)),
            Some(BoardPopoverEvent::GridPresetPicked(mm)),
            tokens,
        ));
    }
    parts.push(custom_row(grid, tokens, i18n));
    let visible = row![
        signex_widgets::toggle_switch(
            grid.visible,
            switch_style(tokens),
            Some(BoardPopoverEvent::GridVisibilityToggled)
        ),
        text(t!(i18n, ids::BOARD_STATUS_VISIBLE_GRID))
            .size(TS.body)
            .color(ink),
    ]
    .spacing(8.0 * PX)
    .align_y(iced::Alignment::Center);
    parts.push(list_row(None, visible.boxed(), None, None, tokens));
    let snap = row![
        signex_widgets::toggle_switch(
            grid.snap,
            switch_style(tokens),
            Some(BoardPopoverEvent::SnapToggled)
        ),
        text(t!(i18n, ids::BOARD_STATUS_SNAP_TO_GRID))
            .size(TS.body)
            .color(ink),
    ]
    .spacing(8.0 * PX)
    .align_y(iced::Alignment::Center)
    .width(Length::Fill);
    parts.push(footer_row(
        vec![
            snap.boxed(),
            small_button(
                t!(i18n, ids::BOARD_STATUS_GRIDS),
                None,
                false,
                Some(BoardPopoverEvent::GridSettingsOpened),
                tokens,
            ),
        ],
        tokens,
    ));
    card(card_width(BoardPopoverKind::Grid), parts, tokens)
}

/// What the drawing of `grid` shows.
fn drawing_of(grid: &GridChoice) -> GridDrawing {
    GridDrawing {
        pitch_mm: grid.current_mm,
        visible: grid.visible,
        snap: grid.snap,
        track: grid.track,
    }
}

/// The line-art drawing under the header. It is linked to no row, so it
/// keeps no hover.
fn drawing<'a>(
    grid: &GridChoice,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, BoardPopoverEvent> {
    let ill = grid_drawing::illustration(&drawing_of(grid), i18n);
    property_illustration(ill, &IllustrationHover::default(), tokens, TS.caption)
        .map(|_| BoardPopoverEvent::GridDrawingHovered)
}

/// The Custom… row: the label, then the field and its unit at the right. A
/// refused entry shows in the error ink until it is edited.
fn custom_row<'a>(
    grid: &GridChoice,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, BoardPopoverEvent> {
    let ink = ti(tokens.text);
    let refused = grid.refused;
    let (field_bg, line, accent, err, muted) = (
        input_bg(tokens),
        input_border(tokens),
        ti(tokens.accent),
        ti(tokens.error),
        resolve(tokens).ink3,
    );
    let field = signex_widgets::text_input(
        t!(i18n, ids::BOARD_STATUS_GRID_CUSTOM_PLACEHOLDER),
        grid.custom.clone(),
    )
    .on_input(BoardPopoverEvent::CustomGridEdited)
    .on_submit(BoardPopoverEvent::CustomGridSubmitted)
    .font(mono_font())
    .size(TS.body)
    .padding([1.0 * PX, 4.0 * PX])
    .width(FIELD_W)
    .style(move |_: &Theme, status| signex_widgets::text_input::Style {
        background: Background::Color(field_bg),
        border: Border {
            width: 1.0,
            color: match (refused, status) {
                (true, _) => err,
                (false, signex_widgets::text_input::Status::Focused { .. }) => accent,
                _ => line,
            },
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        placeholder: muted,
        value: if refused { err } else { ink },
        selection: Color { a: 0.4, ..accent },
    });
    let body = row![
        text(t!(i18n, ids::BOARD_STATUS_GRID_CUSTOM))
            .size(TS.body)
            .color(ink),
        Space::new().width(Length::Fill),
        field,
        text(t!(i18n, ids::BOARD_STATUS_GRID_UNIT))
            .size(TS.body)
            .font(mono_font())
            .color(muted),
    ]
    .spacing(4.0 * PX)
    .align_y(iced::Alignment::Center);
    list_row(None, body.boxed(), None, None, tokens)
}

/// The switch: the accent track when on, the strong line when off.
fn switch_style(tokens: &ThemeTokens) -> signex_widgets::ToggleSwitchStyle {
    let r = resolve(tokens);
    signex_widgets::ToggleSwitchStyle::new(ti(tokens.accent), r.line_strong, r.raised)
}
