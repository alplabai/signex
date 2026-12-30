//! The drawing order of objects on a sheet, and where an alignment puts them.
//!
//! `bring_drawings_forward document=.. ids=<drawings>` and its three siblings
//! (#1583) move the drawings `ids` names, by uuid, on the sheet named, and
//! `bring_to_front` and its siblings any objects (#2326); never the person's
//! selection. The Align rows' own plan is `align.rs`.

use signex_engine::pcb::align::AlignTo;
use signex_engine::{Command, DrawingArrange, Engine, ReorderDirection, SelectionAnchor};
use signex_types::corner::DragWiringMode;
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::selection::{answer, answer_passing_over};
use super::sheet_targets::{sheet_items, unknown_on_sheet};
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, named,
    targets,
};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

/// A move shorter than this, in mm, is none.
const SAME_PLACE_MM: f64 = 0.001;

impl DocumentState {
    pub(super) fn plan_bring_drawings_forward(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_drawing_order(call, operands, DrawingArrange::Forward)
    }

    pub(super) fn plan_bring_drawings_to_front(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_drawing_order(call, operands, DrawingArrange::ToFront)
    }

    pub(super) fn plan_send_drawings_backward(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_drawing_order(call, operands, DrawingArrange::Backward)
    }

    pub(super) fn plan_send_drawings_to_back(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_drawing_order(call, operands, DrawingArrange::ToBack)
    }

    /// Move the drawings `ids` names per `arrange`; a uuid that is no drawing
    /// of the sheet refuses the whole command.
    fn plan_drawing_order(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        arrange: DrawingArrange,
    ) -> Result<CommandPlan, PlanRefusal> {
        let sheet = named(call)?.sheet("the drawing order")?;
        let targets = targets(operands);
        let unknown = self.engines.get(sheet).and_then(|engine| {
            let drawings = &engine.document().drawings;
            (targets.iter()).find(|id| !drawings.iter().any(|d| d.uuid() == **id))
        });
        if let Some(id) = unknown {
            return Err(PlanRefusal::Named(unknown_on_sheet(*id)));
        }
        Ok(CommandPlan::Sheet(SheetPlan {
            sheet: sheet.to_path_buf(),
            commands: vec![Command::ArrangeDrawings {
                ids: targets.to_vec(),
                arrange,
            }],
            answer: SheetAnswer::Planned(answer(sheet, targets)),
            shown: RunShown::ONE_EDIT_OVERLAY_KEPT,
            asked: AskedAs::Click,
            notices: Vec::new(),
        }))
    }

    pub(super) fn plan_bring_to_front(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_order(call, operands, ReorderDirection::ToFront)
    }

    pub(super) fn plan_send_to_back(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_order(call, operands, ReorderDirection::ToBack)
    }

    /// Move the objects `ids` names per `direction`, each within its own
    /// kind, in the order named. A locked object moves too: whether the lock
    /// should hold the drawing order is asked (#2326), and here is the one
    /// place to change it. An object of a kind drawn in no order is passed
    /// over, and the answer names it.
    fn plan_order(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        direction: ReorderDirection,
    ) -> Result<CommandPlan, PlanRefusal> {
        let sheet = named(call)?.sheet("the drawing order")?;
        let targets = targets(operands);
        let items = (self.engines.get(sheet))
            .map(|engine| sheet_items(engine, targets))
            .transpose()?
            .unwrap_or_default();
        let skipped: Vec<String> = (items.iter())
            .filter(|item| !has_drawing_order(item.kind))
            .map(|item| item.uuid.to_string())
            .collect();
        Ok(CommandPlan::Sheet(SheetPlan {
            sheet: sheet.to_path_buf(),
            commands: vec![Command::ReorderObjects { items, direction }],
            answer: SheetAnswer::Planned(answer_passing_over(sheet, targets, &skipped)),
            shown: RunShown::ONE_EDIT_OVERLAY_KEPT,
            asked: AskedAs::Click,
            notices: Vec::new(),
        }))
    }
}

/// Whether [`Command::ReorderObjects`] moves an object of `kind`.
fn has_drawing_order(kind: SelectedKind) -> bool {
    matches!(
        kind,
        SelectedKind::Symbol
            | SelectedKind::Wire
            | SelectedKind::Label
            | SelectedKind::TextNote
            | SelectedKind::Drawing
    )
}

/// The one command that lines `items` up by their anchors, `grid_mm` being
/// the grid of [`AlignTo::Grid`]; `None` when nothing would move. Fewer than
/// two objects (three to distribute) is nothing to do, except on the grid.
/// One command, so a wire between two parts that move alike moves whole.
pub(crate) fn align_command(
    engine: &Engine,
    items: &[SelectedItem],
    to: AlignTo,
    keep_wires: bool,
    grid_mm: f64,
) -> Option<Command> {
    if items.len() < 2 && to != AlignTo::Grid {
        return None;
    }
    let moves: Vec<_> = targets_of(engine.selection_anchors(items), to, grid_mm)
        .into_iter()
        .map(|(anchor, x, y)| {
            let item = SelectedItem::new(anchor.uuid, anchor.kind);
            (item, x - anchor.x, y - anchor.y)
        })
        .filter(|(_, dx, dy)| dx.abs() > SAME_PLACE_MM || dy.abs() > SAME_PLACE_MM)
        .collect();
    (!moves.is_empty()).then_some(Command::MoveEach {
        moves,
        keep_wires,
        wiring: DragWiringMode::Auto,
    })
}

/// Where each of `anchors` goes.
fn targets_of(
    anchors: Vec<SelectionAnchor>,
    to: AlignTo,
    grid_mm: f64,
) -> Vec<(SelectionAnchor, f64, f64)> {
    let (min_x, max_x) = span(&anchors, |anchor| anchor.x);
    let (min_y, max_y) = span(&anchors, |anchor| anchor.y);
    let on_grid = |v: f64| (v / grid_mm).round() * grid_mm;
    let place = |anchor: SelectionAnchor| match to {
        AlignTo::Left => (anchor, min_x, anchor.y),
        AlignTo::Right => (anchor, max_x, anchor.y),
        AlignTo::Top => (anchor, anchor.x, min_y),
        AlignTo::Bottom => (anchor, anchor.x, max_y),
        AlignTo::HorizontalCenters => (anchor, (min_x + max_x) / 2.0, anchor.y),
        AlignTo::VerticalCenters => (anchor, anchor.x, (min_y + max_y) / 2.0),
        AlignTo::Grid => (anchor, on_grid(anchor.x), on_grid(anchor.y)),
        AlignTo::DistributeHorizontally | AlignTo::DistributeVertically => {
            (anchor, anchor.x, anchor.y)
        }
    };
    match to {
        AlignTo::DistributeHorizontally => spread(anchors, |anchor| anchor.x)
            .map(|(anchor, x)| (anchor, x, anchor.y))
            .collect(),
        AlignTo::DistributeVertically => spread(anchors, |anchor| anchor.y)
            .map(|(anchor, y)| (anchor, anchor.x, y))
            .collect(),
        _ => anchors.into_iter().map(place).collect(),
    }
}

/// The smallest and the largest coordinate `at` reads.
fn span(anchors: &[SelectionAnchor], at: fn(&SelectionAnchor) -> f64) -> (f64, f64) {
    (anchors.iter().map(at)).fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), v| {
        (min.min(v), max.max(v))
    })
}

/// `anchors` in the order of the coordinate `at` reads, each with its evenly
/// spaced coordinate between the outermost two. Two or fewer stay.
fn spread(
    mut anchors: Vec<SelectionAnchor>,
    at: fn(&SelectionAnchor) -> f64,
) -> impl Iterator<Item = (SelectionAnchor, f64)> {
    let (min, max) = span(&anchors, at);
    anchors.sort_by(|a, b| at(a).total_cmp(&at(b)));
    let count = anchors.len();
    let step = (max - min) / count.saturating_sub(1).max(1) as f64;
    (anchors.into_iter().enumerate()).map(move |(index, anchor)| {
        let to = if count > 2 {
            min + step * index as f64
        } else {
            at(&anchor)
        };
        (anchor, to)
    })
}

#[cfg(test)]
#[path = "arrange_tests.rs"]
mod tests;
