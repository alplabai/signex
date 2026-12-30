//! What the `ids` of a command name on a sheet (#2326), and the name of a
//! selected object, its inverse.

use signex_engine::Engine;
use signex_i18n_ids::{Translatable, ids};
use signex_types::schematic::{SelectedItem, SelectedKind};
use uuid::Uuid;

use super::PlanRefusal;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::sheet_target::{PartText, SheetTarget};

/// The objects `targets` names on the sheet, in that order; a uuid that names
/// none refuses the whole command.
pub(super) fn sheet_items(
    engine: &Engine,
    targets: &[Uuid],
) -> Result<Vec<SelectedItem>, PlanRefusal> {
    (targets.iter())
        .map(|id| (engine.item_by_uuid(*id)).ok_or_else(|| unknown_on_sheet(id)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(PlanRefusal::Named)
}

/// The refusal of a target that names nothing on the sheet.
pub(super) fn unknown_on_sheet(target: impl std::fmt::Display) -> Translatable {
    Translatable::new(ids::SHEET_TARGET_UNKNOWN).arg("id", target.to_string())
}

/// What `ids` names for a command that also takes the texts of parts; none
/// when it was not given.
pub(super) fn named_targets(operands: &OperandValues) -> Vec<SheetTarget> {
    match operands.get("ids") {
        Some(OperandValue::Targets(ids)) => ids.iter().copied().map(SheetTarget::Object).collect(),
        Some(OperandValue::SheetTargets(targets)) => targets.clone(),
        _ => Vec::new(),
    }
}

/// The footprints `ids` names on a board, which has no texts of parts to
/// name: one refuses the whole command.
pub(super) fn footprint_targets(operands: &OperandValues) -> Result<&[Uuid], PlanRefusal> {
    if let Some(OperandValue::SheetTargets(targets)) = operands.get("ids") {
        let text = (targets.iter()).find(|t| matches!(t, SheetTarget::PartText { .. }));
        let named = text.map(ToString::to_string).unwrap_or_default();
        let reason = Translatable::new(ids::BOARD_TARGET_UNKNOWN).arg("id", named);
        return Err(PlanRefusal::Named(reason));
    }
    Ok(super::targets(operands))
}

/// The items `targets` names on the sheet, one each and in that order; one
/// that names nothing refuses the whole command.
pub(super) fn named_items(
    engine: &Engine,
    targets: &[SheetTarget],
) -> Result<Vec<SelectedItem>, PlanRefusal> {
    (targets.iter())
        .map(|target| item_of(engine, target).ok_or_else(|| unknown_on_sheet(target)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(PlanRefusal::Named)
}

/// The names of the `items` that `stays` picks, `targets` naming them one for
/// one ([`named_items`]).
pub(super) fn names_where(
    targets: &[SheetTarget],
    items: &[SelectedItem],
    stays: impl Fn(&SelectedItem) -> bool,
) -> Vec<String> {
    (targets.iter().zip(items))
        .filter(|(_, item)| stays(item))
        .map(|(target, _)| target.to_string())
        .collect()
}

/// The name of `item` in an `ids` list; `None` when the sheet does not hold
/// it. The inverse of what [`named_items`] reads.
pub(crate) fn target_of(engine: &Engine, item: &SelectedItem) -> Option<SheetTarget> {
    let sheet = engine.document();
    let text = |part, which| SheetTarget::PartText { part, which };
    let target = match item.kind {
        SelectedKind::SymbolRefField => text(item.uuid, PartText::Designator),
        SelectedKind::SymbolValField => text(item.uuid, PartText::Value),
        SelectedKind::SymbolParamField => {
            let (part, shown) = sheet.field_text_by_id(item.uuid)?;
            text(part.uuid, PartText::Parameter(shown.name.clone()))
        }
        _ => SheetTarget::Object(item.uuid),
    };
    (item_of(engine, &target).as_ref() == Some(item)).then_some(target)
}

/// The item `target` names. A text the part does not draw is none, and so is
/// the name or the value of a power port, which is fixed to the port.
fn item_of(engine: &Engine, target: &SheetTarget) -> Option<SelectedItem> {
    let (part, which) = match target {
        SheetTarget::Object(id) => return engine.item_by_uuid(*id),
        SheetTarget::PartText { part, which } => (part, which),
    };
    let symbol = (engine.document().symbols.iter()).find(|s| s.uuid == *part)?;
    let own = |drawn: bool, kind| {
        (drawn && !symbol.is_power).then(|| SelectedItem::new(symbol.uuid, kind))
    };
    match which {
        PartText::Designator => own(symbol.ref_text.is_some(), SelectedKind::SymbolRefField),
        PartText::Value => own(symbol.val_text.is_some(), SelectedKind::SymbolValField),
        PartText::Parameter(name) => (symbol.field_text(name))
            .map(|text| SelectedItem::new(text.uuid, SelectedKind::SymbolParamField)),
    }
}

#[cfg(test)]
#[path = "sheet_targets_tests.rs"]
mod tests;
