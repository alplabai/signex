//! The footprint Properties body for every state but a selected pad in Pads
//! mode and pad placement (mockup row 124): its own object header, then the body.
//!
//! - Nothing selected: a page switch (Footprint | Snap & Grid | Sketch) under
//!   the header and the pad stack check, then the one page picked; in Sketch
//!   mode the panel opens on the Sketch page (mockup rows 124 and 187).
//! - A sketch entity: its role sub-form or header, in Sketch mode the
//!   Sketch solve section, the Entity section, Parameters, then Snap Options
//!   and the Solve warnings.
//! - A silk graphic: the silk form, then Snap Options.
//! - A board sketch with nothing selected: the Sketch DOF, Parameters and
//!   Bake as sections, the board summary and the sections the board showed
//!   before (#2234; its redesign is mockup row 110). Under a board
//!   selection, the Sketch DOF section follows the selection's header and
//!   Parameters and Bake as its section (mockup row 179).
//! - A board sketch with its bake preview open: the Bake panel (mockup row
//!   179), above any selection. A footprint sketch's open preview shows its
//!   Bake panel the same way (mockup row 190).
//!
//! Un-scrolled: the parent wraps the column in the scrollable.

mod footprint_illustration;
mod footprint_sections;
mod generated_sections;
mod header;
mod model_section;
#[cfg(test)]
mod model_section_tests;
mod sketch_sections;
mod snap_illustration;
mod snap_sections;

#[cfg(test)]
mod grid_manager_tests;
// The Guides list under the Grid Manager (#2727).
#[cfg(test)]
mod guides_tests;
#[cfg(test)]
mod tests;
// The header notes and the snap label clear their neighbours (#3008).
#[cfg(test)]
mod clearance_tests;
// The pad stack check card keeps its buttons on one line (mockup row 125).
#[cfg(test)]
mod pad_stack_card_tests;
// The Footprint | Snap & Grid | Sketch pages (mockup row 124).
#[cfg(test)]
mod page_tests;
// The pin 1 callout and the indented switch fields (mockup row 124, #3995).
#[cfg(test)]
mod mockup_gap_tests;

use iced::widget::Column;
use iced::{Element, Length};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::Label;

use super::super::{
    BoardBakePreview, BoardSketchProps, CollapsedSections, FootprintEditorPanelContext,
    FootprintModeKind, FootprintPadSummary, FootprintSelectedSilkSummary,
    FootprintSketchEntitySummary, PanelMsg, PanelPalette, RenumberPanel, SketchDof,
};
use crate::library::editor::standalone::sketch_exit::FootprintBakeCard;
use crate::panels::FootprintPropsPage;
use crate::styles::PillTone;

pub(super) use header::{
    banner, caption, check_cell, check_grid, full_width_segment, gated, ghost, is_open, kv_row,
    link, mini_head, object_header, pill, rule, section, section_shown, section_toggle,
};

/// The field ids that link the illustrations to their rows.
pub(super) mod fields {
    use signex_widgets::property_illustration::FieldId;

    /// The generated courtyard (its enable header and its outline).
    pub const COURTYARD: FieldId = FieldId::new("fp.courtyard");
    pub const EXPANSION: FieldId = FieldId::new("fp.courtyard.expansion");
    /// Snapping is not Off.
    pub const SNAPPING_ON: FieldId = FieldId::new("fp.snap.on");
    pub const AXES: FieldId = FieldId::new("fp.snap.axes");
    pub const SNAP_DISTANCE: FieldId = FieldId::new("fp.snap.distance");
    pub const AXIS_SNAP_RANGE: FieldId = FieldId::new("fp.snap.axis-range");
    /// The active grid's step.
    pub const GRID_STEP: FieldId = FieldId::new("fp.snap.grid-step");
}

/// What the body draws from: the panel context and the panel's look.
#[derive(Clone, Copy)]
pub(super) struct Ctx<'a, 'i> {
    pub fp: &'a FootprintEditorPanelContext,
    pub palette: PanelPalette,
    pub tokens: &'a ThemeTokens,
    pub collapsed: &'a CollapsedSections,
    pub unit: signex_types::coord::Unit,
    pub i18n: &'i I18n,
}

/// Which body the panel shows.
#[derive(Debug, Clone, Copy)]
enum BodyState<'a> {
    /// A board sketch with its bake preview open (mockup row 179): the Bake
    /// panel, whatever is selected; a selection only highlights on the canvas.
    Bake(&'a BoardSketchProps, &'a BoardBakePreview),
    /// A footprint sketch with its bake preview open (mockup row 190): the
    /// Bake panel with the card, whatever is selected.
    FootprintBake(&'a FootprintBakeCard),
    /// The Renumber Pads tool (mockup row 220): its panel, whatever is selected.
    Renumber(&'a RenumberPanel),
    SketchEntity(&'a FootprintSketchEntitySummary),
    SelectedPad(&'a FootprintPadSummary),
    Silk(&'a FootprintSelectedSilkSummary),
    Board(&'a BoardSketchProps),
    NothingSelected,
}

fn body_state(fp: &FootprintEditorPanelContext) -> BodyState<'_> {
    if fp.mode_kind == FootprintModeKind::Pads
        && let Some(panel) = fp.renumber.as_ref()
    {
        return BodyState::Renumber(panel);
    }
    if fp.mode_kind == FootprintModeKind::Sketch
        && let Some(board) = fp.board.as_ref()
        && let Some(preview) = board.bake.as_ref()
    {
        return BodyState::Bake(board, preview);
    }
    if fp.mode_kind == FootprintModeKind::Sketch
        && let Some(card) = fp.footprint_bake.as_ref()
    {
        return BodyState::FootprintBake(card);
    }
    if fp.mode_kind == FootprintModeKind::Sketch
        && let Some(entity) = fp.selected_sketch_entity.as_ref()
    {
        return BodyState::SketchEntity(entity);
    }
    if fp.mode_kind == FootprintModeKind::Pads
        && !fp.placement_active
        && !fp.placement_paused
        && let Some(pad) = fp.selected_pad.as_ref()
    {
        return BodyState::SelectedPad(pad);
    }
    if let Some(silk) = fp.selected_silk_summary.as_ref() {
        return BodyState::Silk(silk);
    }
    if let Some(board) = fp.board.as_ref() {
        return BodyState::Board(board);
    }
    BodyState::NothingSelected
}

/// The header and body of the footprint Properties panel.
pub(super) fn view_body<'a>(
    fp: &'a FootprintEditorPanelContext,
    palette: PanelPalette,
    tokens: &'a ThemeTokens,
    collapsed_sections: &'a CollapsedSections,
    unit: signex_types::coord::Unit,
    i18n: &signex_i18n::I18n,
) -> Column<Element<'a, PanelMsg>> {
    let cx = Ctx {
        fp,
        palette,
        tokens,
        collapsed: collapsed_sections,
        unit,
        i18n,
    };
    let col = Column::new().width(Length::Fill);
    let col = match fp.bake_outcome.as_ref() {
        Some(outcome) => super::bake_outcome::view_bake_outcome(col, cx, outcome),
        None => col,
    };
    match body_state(fp) {
        BodyState::Bake(board, preview) => {
            let col = super::bake_panel::view_bake_panel(col, cx, board, preview);
            // Bake as: one role picker per closed profile (mockup row 179).
            let col = super::roles::view_board_bake_as(col, cx);
            super::bake_panel::view_bake_panel_tail(col, cx)
        }
        BodyState::FootprintBake(card) => {
            super::bake_panel::view_footprint_bake_panel(col, cx, card)
        }
        BodyState::Renumber(panel) => col.push(super::subforms::view_renumber(
            cx.fp, panel, cx.tokens, cx.i18n,
        )),
        BodyState::SketchEntity(entity) => {
            let col = super::selection::view_sketch_entity(col, cx, entity);
            selection_tail(col, cx, super::sections::leads_with_solve(cx))
        }
        BodyState::SelectedPad(pad) => super::selection::view_selected_pad(col, cx, pad),
        BodyState::Silk(silk) => {
            let col = super::silk::view_silk_selection(col, cx, silk);
            selection_tail(col, cx, false)
        }
        BodyState::Board(board) => view_board(col, cx, board),
        BodyState::NothingSelected => view_nothing_selected(col, cx),
    }
}

/// Below a selection: the board section, the pad stack check, Snap Options
/// and, in Sketch mode, the sketch sections, as they showed before. When the
/// selection already led with the solve section (`solve_shown`, a board
/// sketch), Parameters and Bake as come first and only Solve warnings stays
/// at the bottom (mockup row 179).
fn selection_tail<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
    solve_shown: bool,
) -> Column<Element<'a, PanelMsg>> {
    if solve_shown {
        col = super::sections::view_parameters_and_bake_as(col, cx);
    }
    col = super::board::view_board_section(col, cx.fp, cx.palette, cx.i18n);
    col = super::pad_stack_check::view_pad_stack_check(col, cx.fp, cx.i18n);
    col = super::snap_options::view_snap_options(col, cx, true);
    col = sketch_sections_below(col, cx, solve_shown);
    col.push(hint(cx))
}

/// In Sketch mode, the sketch sections; only Solve warnings when the body
/// already showed the solve section, Parameters and Bake as near the top.
fn sketch_sections_below<'a>(
    col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
    solve_shown: bool,
) -> Column<Element<'a, PanelMsg>> {
    match (cx.fp.mode_kind == FootprintModeKind::Sketch, solve_shown) {
        (false, _) => col,
        (true, true) => super::sections::view_sketch_warnings(col, cx),
        (true, false) => super::sections::view_sketch_sections(col, cx),
    }
}

/// A board sketch with nothing selected: the board header, a failing
/// Outline checks section (mockup row 179d), then the Sketch DOF, Parameters
/// and Bake as sections (mockup row 179), the board summary, then the
/// sections the board showed before (#2234).
fn view_board<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
    board: &'a BoardSketchProps,
) -> Column<Element<'a, PanelMsg>> {
    let i18n = cx.i18n;
    col = col.push(object_header(
        t!(i18n, ids::BOARD_SKETCH_SECTION),
        Some(t!(i18n, ids::BOARD_SKETCH_TITLE).into()),
        cx.tokens,
    ));
    // A failing outline check and its fix lead (mockup row 179d).
    col = super::board::view_failing_outline_checks(col, board, cx.palette, cx.collapsed, i18n);
    let leads = super::sections::leads_with_solve(cx);
    if leads {
        col = super::sections::view_sketch_solve_section(col, cx);
        col = super::sections::view_parameters_and_bake_as(col, cx);
    }
    col = super::board::view_board_summary(
        col,
        cx.fp,
        board,
        cx.palette,
        cx.collapsed,
        cx.unit,
        i18n,
    );
    col = super::pad_stack_check::view_pad_stack_check(col, cx.fp, cx.i18n);
    col = super::snap_options::view_snap_options(col, cx, false);
    col = super::managers::view_grid_manager(col, cx);
    col = super::guides::view_guides(col, cx);
    col = col.push(footprint_sections::units_row(cx));
    col = sketch_sections_below(col, cx, leads);
    col.push(hint(cx))
}

/// Nothing selected: the Footprint header with its DOF count, a page switch
/// under it, the pad stack check, then the one page picked (Caner,
/// 2026-12-02, mockup row 124; it replaced the one long scroll of
/// 2026-11-20):
///
/// - Footprint: the Footprint, Courtyard & Silkscreen and 3D model sections.
/// - Snap & Grid: Snap Options, the Grid Manager and the Guides (#2727).
/// - Sketch: the Sketch solve, Parameters, Roles and Solve warnings sections.
///
/// Before a page is picked the panel opens on Sketch in Sketch mode (row 187,
/// #3242) and on Footprint otherwise.
fn view_nothing_selected<'a>(
    mut col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
) -> Column<Element<'a, PanelMsg>> {
    let i18n = cx.i18n;
    col = col.push(object_header(
        t!(i18n, ids::EDITORS_FP_PROPS_TITLE),
        Some(footprint_status(cx.fp, i18n)),
        cx.tokens,
    ));
    let page = shown_page(cx.fp);
    col = col.push(page_switch(page, cx));
    col = super::pad_stack_check::view_pad_stack_check(col, cx.fp, i18n);
    col = match page {
        FootprintPropsPage::Footprint => {
            let col = footprint_sections::view(col, cx);
            model_section::view(col, cx)
        }
        FootprintPropsPage::SnapGrid => snap_sections::view(col, cx),
        FootprintPropsPage::Sketch if super::sections::leads_with_solve(cx) => {
            let col = super::sections::view_sketch_solve_section(col, cx);
            let col = super::sections::view_parameters_and_bake_as(col, cx);
            let col = super::roles::view_roles(col, cx);
            super::sections::view_sketch_warnings(col, cx)
        }
        FootprintPropsPage::Sketch => sketch_sections::view(col, cx),
    };
    col.push(hint(cx))
}

/// The page the panel shows: the one picked for this tab, else by mode.
pub(super) fn shown_page(fp: &FootprintEditorPanelContext) -> FootprintPropsPage {
    fp.props_page
        .unwrap_or_else(|| FootprintPropsPage::opening(fp.mode_kind == FootprintModeKind::Sketch))
}

/// The Footprint | Snap & Grid | Sketch switch under the header.
fn page_switch<'a>(page: FootprintPropsPage, cx: Ctx<'a, '_>) -> Element<'a, PanelMsg> {
    let i18n = cx.i18n;
    let pages = [
        (
            FootprintPropsPage::Footprint,
            ids::EDITORS_FP_PROPS_PAGE_FOOTPRINT,
        ),
        (
            FootprintPropsPage::SnapGrid,
            ids::EDITORS_FP_PROPS_PAGE_SNAP_GRID,
        ),
        (
            FootprintPropsPage::Sketch,
            ids::EDITORS_FP_PROPS_PAGE_SKETCH,
        ),
    ]
    .map(|(page, label)| (page, Label::from(t!(i18n, label))));
    full_width_segment(pages, page, cx.tokens, PanelMsg::FpEditorSetPropsPage)
}

/// "8 pads", and the solve state with its free degrees of freedom once the
/// sketch was solved (mockup row 124: "8 pads · Under-constrained · DOF 2").
/// An over-constrained solve names its conflicts instead of a DOF figure.
fn footprint_status(fp: &FootprintEditorPanelContext, i18n: &I18n) -> Label<'static> {
    let pads = fp.editor_pad_count;
    if fp.sketch_state.tone == PillTone::Neutral {
        return t!(i18n, ids::EDITORS_FP_PROPS_STATUS, "pads" => pads).into();
    }
    let state = t!(i18n, fp.sketch_state.label).into_string();
    let dof = match fp.sketch_state.dof {
        Some(SketchDof::Under { dof }) => Some(dof),
        Some(SketchDof::Full) => Some(0),
        Some(SketchDof::Over { .. }) => None,
        None => fp
            .last_solve
            .as_ref()
            .filter(|solve| solve.over_constraints.is_empty())
            .map(|solve| solve.dof),
    };
    match dof {
        Some(dof) => t!(
            i18n,
            ids::EDITORS_FP_PROPS_STATUS_SOLVED_DOF,
            "pads" => pads,
            "state" => state,
            "dof" => dof
        )
        .into(),
        None => t!(
            i18n,
            ids::EDITORS_FP_PROPS_STATUS_SOLVED,
            "pads" => pads,
            "state" => state
        )
        .into(),
    }
}

/// The hint at the bottom of the panel, by editor mode.
fn hint<'a>(cx: Ctx<'a, '_>) -> Element<'a, PanelMsg> {
    let id = match cx.fp.mode_kind {
        FootprintModeKind::Pads => ids::EDITORS_FP_PROPS_HINT_PADS,
        FootprintModeKind::Sketch => ids::EDITORS_FP_PROPS_HINT_SKETCH,
        FootprintModeKind::View3d => ids::EDITORS_FP_PROPS_HINT_VIEW3D,
    };
    caption(t!(cx.i18n, id), cx.tokens)
}
