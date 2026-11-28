//! The Suppressed constraints section of the footprint sketch (#2687, Caner
//! 2026-11-28): every suppressed constraint, named as a conflict row names
//! a constraint (its kind, a dimension with its value), each with its
//! Suppressed check box. Unticking it switches the constraint on again as
//! one undo step, with the menu row's over-constraint revert. Shown only
//! while a constraint is suppressed, and only on a footprint sketch.

use iced::widget::{Column, container, row};
use iced::{Element, Length, Widget as _};
use signex_i18n::{ids, t};

use super::super::{PanelMsg, SuppressedConstraintSummary};
use super::body::{Ctx, is_open, pill, section};
use super::conflicts;
use crate::styles::{PillTone, Spacing};

const SP: Spacing = Spacing::DEFAULT;

const SUPPRESSED_KEY: &str = "fp_suppressed_constraints";

/// The section, after the solve section; nothing while no constraint is
/// suppressed or on a board sketch.
pub(super) fn view<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
) -> Column<Element<'a, PanelMsg>> {
    let Ctx {
        fp, tokens, i18n, ..
    } = cx;
    if fp.suppressed_constraints.is_empty() || !fp.sketch_host.can_suppress_constraints() {
        return col;
    }
    let count = pill(
        t!(i18n, ids::EDITORS_FP_PROPS_COUNT, "count" => fp.suppressed_constraints.len()),
        PillTone::Neutral,
        tokens,
    );
    let title = t!(i18n, ids::EDITORS_FP_PROPS_SECTION_SUPPRESSED);
    col = col.push(section(
        SUPPRESSED_KEY,
        &title,
        Some(count),
        cx.collapsed,
        tokens,
        i18n,
    ));
    if !is_open(SUPPRESSED_KEY, cx.collapsed) {
        return col;
    }
    for summary in &fp.suppressed_constraints {
        col = col.push(suppressed_row(summary, cx));
    }
    col
}

/// The text a row names its constraint by: the kind, then the value of a
/// dimension, as a conflict row reads.
pub(super) fn row_label(summary: &SuppressedConstraintSummary) -> String {
    match &summary.value {
        Some(value) => format!("{} — {value}", summary.kind_label),
        None => summary.kind_label.to_string(),
    }
}

fn suppressed_row<'a>(
    summary: &SuppressedConstraintSummary,
    cx: Ctx<'a, '_>,
) -> Element<'a, PanelMsg> {
    let name = container(conflicts::row_text(row_label(summary), false))
        .padding([SP.xs, SP.m])
        .width(Length::Fill);
    row![
        name,
        conflicts::suppressed_box(summary.constraint_id, true, cx.i18n)
    ]
    .align_y(iced::Alignment::Center)
    .width(Length::Fill)
    .boxed()
}

#[cfg(test)]
#[path = "suppressed_section_tests.rs"]
mod tests;
