//! The suppressed instances of a pattern as chips, and the pin hint (mockup
//! row 221). A chip names the instance by row and column (a line or a ring
//! by its pad number), or under Close up by the place the Numbering Mask
//! writes (#3280); clicking it restores the instance.

use iced::widget::{Column, Row};
use iced::{Element, Length, Theme, Widget as _};
use signex_bake::array::{
    ArrayPreview, InstancePreview, SuppressedPads, numbered_by, pads_changing_number,
};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::super::super::{ArraySummary, PanelMsg, form_look};
use super::helpers::{SP, Segment, TS, field_row, ghost_action, note, segmented};
use super::pattern::{PatternKind, kind_of, number_mask, suppressed_cells};

/// The most instances the two side-by-side previews write out.
const MAX_PREVIEW_INSTANCES: usize = 64;

/// Chips on one line of the Suppressed row.
const CHIPS_PER_LINE: usize = 3;

/// The chip's text: under Close up the place the Numbering Mask writes
/// ("c8", "r2c3"; #3280), so the chip and the field never disagree; under
/// Skip "R2 C3" on a grid, "No. 6" on a line or a ring.
fn chip_label(pattern: &ArraySummary, (i, j): (u32, u32), i18n: &I18n) -> Localized {
    if pattern.suppressed_pads == SuppressedPads::CloseUp {
        let suppressed = suppressed_cells(pattern);
        if let Some(place) = number_mask(pattern, &suppressed).written((i, j)) {
            return t!(
                i18n,
                ids::EDITORS_ROLE_PATTERN_SUPPRESSED_CHIP_PLACE,
                "place" => place.as_str()
            );
        }
    }
    if kind_of(pattern) == PatternKind::Grid {
        return t!(
            i18n,
            ids::EDITORS_ROLE_PATTERN_SUPPRESSED_CHIP_CELL,
            "row" => (j + 1) as usize,
            "col" => (i + 1) as usize
        );
    }
    let number = match &pattern.preview {
        ArrayPreview::Instances(all) => all
            .iter()
            .find(|c| (c.i as u32, c.j as u32) == (i, j))
            .map(|c| c.number.clone()),
        _ => None,
    }
    .unwrap_or_else(|| (i + 1).to_string());
    t!(
        i18n,
        ids::EDITORS_ROLE_PATTERN_SUPPRESSED_CHIP_NUMBER,
        "number" => number.as_str()
    )
}

/// The Suppressed row: one chip per suppressed instance in the pattern's
/// order, each restoring it. Empty while nothing is suppressed.
pub(super) fn suppressed_row<'a>(
    pattern: &ArraySummary,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Option<Element<'a, PanelMsg>> {
    let mut cells = suppressed_cells(pattern);
    if cells.is_empty() {
        return None;
    }
    cells.sort_unstable_by_key(|&(i, j)| (j, i));
    let array_id = pattern.array_id;
    let mut lines = Column::<Element<'a, PanelMsg>>::new().spacing(SP.xs);
    for line in cells.chunks(CHIPS_PER_LINE) {
        let mut chips = Row::<Element<'a, PanelMsg>>::new().spacing(SP.xs);
        for &cell in line {
            chips = chips.push(ghost_action(
                chip_label(pattern, cell, i18n),
                PanelMsg::FpEditorToggleArrayInstance {
                    array_id,
                    i: cell.0,
                    j: cell.1,
                    value: true,
                },
            ));
        }
        lines = lines.push(chips.boxed());
    }
    Some(field_row(
        t!(i18n, ids::EDITORS_ROLE_PATTERN_SUPPRESSED),
        lines.width(Length::Fill).boxed(),
        tokens,
    ))
}

/// "Pad numbers map to symbol pins by number."
pub(super) fn pin_hint<'a>(tokens: &ThemeTokens, i18n: &I18n) -> Element<'a, PanelMsg> {
    note(t!(i18n, ids::EDITORS_ROLE_PATTERN_PIN_HINT), tokens)
}

/// What an instance reads in the drawing and the previews: its number; a
/// suppressed one reads "(n)" for the gap, a dash once closed up, so no
/// number is written twice.
pub(super) fn instance_text(instance: &InstancePreview, mode: SuppressedPads) -> String {
    match (instance.is_skipped, mode) {
        (false, _) => instance.number.clone(),
        (true, SuppressedPads::Skip) => format!("({})", instance.number),
        (true, SuppressedPads::CloseUp) => "–".to_owned(),
    }
}

/// The numbers of `shown` as lines of text, one per row of the pattern.
fn number_lines(shown: &ArrayPreview, mode: SuppressedPads) -> Vec<String> {
    let ArrayPreview::Instances(all) = shown else {
        return Vec::new();
    };
    let mut lines: Vec<String> = Vec::new();
    let mut row = None;
    for instance in all {
        let cell = instance_text(instance, mode);
        if row == Some(instance.j) {
            if let Some(line) = lines.last_mut() {
                line.push(' ');
                line.push_str(&cell);
            }
        } else {
            row = Some(instance.j);
            lines.push(cell);
        }
    }
    lines
}

/// One of the two side-by-side previews: the pattern numbered under `mode`,
/// lit when it is the pattern's choice; a click makes it so.
fn preview_card<'a>(
    pattern: &ArraySummary,
    mode: SuppressedPads,
    i18n: &I18n,
) -> Element<'a, PanelMsg> {
    let is_active = pattern.suppressed_pads == mode;
    let shown = numbered_by(mode, &pattern.preview, pattern.sweep.unwrap_or_default());
    let mut body = Column::<Element<'a, PanelMsg>>::new().spacing(SP.xs / 2.0);
    for line in number_lines(&shown, mode) {
        body = body.push(text(UserText::new(line)).size(TS.caption).boxed());
    }
    let title = match mode {
        SuppressedPads::Skip => t!(i18n, ids::EDITORS_ROLE_PATTERN_SUPPRESSED_PREVIEW_SKIP),
        SuppressedPads::CloseUp => t!(i18n, ids::EDITORS_ROLE_PATTERN_SUPPRESSED_PREVIEW_CLOSE),
    };
    body = body.push(text(title).size(TS.caption).boxed());
    button(body.boxed())
        .padding(SP.s)
        .width(Length::FillPortion(1))
        .on_press(PanelMsg::FpEditorSetArraySuppressedPads {
            array_id: pattern.array_id,
            mode,
        })
        .style(move |theme: &Theme, status: button::Status| {
            let hovered = matches!(status, button::Status::Hovered);
            form_look::segment_cell(theme, is_active, hovered && !is_active)
        })
        .boxed()
}

/// The Suppressed pads choice, its two previews side by side and, under
/// Close up, the pins warning (mockup row 221). Nothing while the pattern
/// does not resolve. A pattern of a pattern is always drawn with the gaps,
/// so there Close up is not offered and a note says why, with no previews.
pub(super) fn suppressed_pads_rows<'a>(
    pattern: &ArraySummary,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Vec<Element<'a, PanelMsg>> {
    let ArrayPreview::Instances(all) = &pattern.preview else {
        return Vec::new();
    };
    let array_id = pattern.array_id;
    let can_close_up = !pattern.is_pattern_of_pattern;
    let option = |mode: SuppressedPads, name| Segment {
        label: t!(i18n, name),
        active: pattern.suppressed_pads == mode,
        msg: (mode == SuppressedPads::Skip || can_close_up)
            .then_some(PanelMsg::FpEditorSetArraySuppressedPads { array_id, mode }),
    };
    let mut rows = vec![field_row(
        t!(i18n, ids::EDITORS_ROLE_PATTERN_SUPPRESSED_PADS),
        segmented(vec![
            option(
                SuppressedPads::Skip,
                ids::EDITORS_ROLE_PATTERN_SUPPRESSED_SKIP,
            ),
            option(
                SuppressedPads::CloseUp,
                ids::EDITORS_ROLE_PATTERN_SUPPRESSED_CLOSE,
            ),
        ]),
        tokens,
    )];
    if !can_close_up {
        rows.push(note(
            t!(
                i18n,
                ids::EDITORS_ROLE_PATTERN_SUPPRESSED_CLOSE_NOT_APPLICABLE
            ),
            tokens,
        ));
        return rows;
    }
    if all.len() <= MAX_PREVIEW_INSTANCES {
        rows.push(
            Row::<Element<'a, PanelMsg>>::new()
                .spacing(SP.xs)
                .padding([0.0, SP.m])
                .push(preview_card(pattern, SuppressedPads::Skip, i18n))
                .push(preview_card(pattern, SuppressedPads::CloseUp, i18n))
                .boxed(),
        );
    }
    if pattern.suppressed_pads == SuppressedPads::CloseUp {
        let skip = numbered_by(
            SuppressedPads::Skip,
            &pattern.preview,
            pattern.sweep.unwrap_or_default(),
        );
        let closed = numbered_by(
            SuppressedPads::CloseUp,
            &pattern.preview,
            pattern.sweep.unwrap_or_default(),
        );
        let changing = pads_changing_number(&skip, &closed);
        if changing > 0 {
            rows.push(note(
                t!(
                    i18n,
                    ids::EDITORS_ROLE_PATTERN_SUPPRESSED_CHANGES,
                    "count" => changing
                ),
                tokens,
            ));
        }
    }
    rows
}
