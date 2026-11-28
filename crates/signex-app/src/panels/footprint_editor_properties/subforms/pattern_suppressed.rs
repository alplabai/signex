//! The suppressed instances of a pattern as chips, and the pin hint (mockup
//! row 221). A chip names the instance by row and column (a line or a ring
//! by its pad number); clicking it restores the instance.

use iced::widget::{Column, Row};
use iced::{Element, Length, Widget as _};
use signex_bake::array::ArrayPreview;
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::theme::ThemeTokens;

use super::super::super::{ArraySummary, PanelMsg};
use super::helpers::{SP, field_row, ghost_action, note};
use super::pattern::{PatternKind, kind_of, suppressed_cells};

/// Chips on one line of the Suppressed row.
const CHIPS_PER_LINE: usize = 3;

/// The chip's text: "R2 C3" on a grid, "No. 6" on a line or a ring.
fn chip_label(pattern: &ArraySummary, (i, j): (u32, u32), i18n: &I18n) -> Localized {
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
