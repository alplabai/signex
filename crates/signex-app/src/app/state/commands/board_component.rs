//! The one component a board command acts on (`swap_pins`, `swap_gates`,
//! `place_board_reuse_block`, #2326): named by `ids`, its uuid, or by
//! `designator`, exactly one of the two. The board menu names it by uuid, so
//! it acts on the component clicked even where a designator is shared.

use std::path::Path;

use signex_i18n_ids::{Translatable, ids};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::PlanRefusal;
use super::footprints::footprint_by_designator;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

impl DocumentState {
    /// The component `operands` name on `board`, held at `path`.
    pub(crate) fn board_component(
        &self,
        path: &Path,
        board: &PcbBoard,
        operands: &OperandValues,
    ) -> Result<Uuid, PlanRefusal> {
        if let Some(id) = component_by_uuid(board, operands).map_err(PlanRefusal::Named)? {
            return Ok(id);
        }
        let typed = text(operands, "designator").unwrap_or_default();
        Ok(footprint_by_designator(self, path, typed)?)
    }
}

/// The component named on `board`: `Some(uuid)` by `ids`, `None` by
/// `designator`, still to be looked up. Refused when both or neither are
/// given, when `ids` names more than one item, or when its uuid is no
/// footprint of `board`. A blank `designator` is not given.
fn component_by_uuid(
    board: &PcbBoard,
    operands: &OperandValues,
) -> Result<Option<Uuid>, Translatable> {
    let by_designator = text(operands, "designator").is_some_and(|text| !text.trim().is_empty());
    let named = match operands.get("ids") {
        Some(OperandValue::Targets(ids)) => Some(ids.as_slice()),
        _ => None,
    };
    match (named, by_designator) {
        (Some(_), true) => Err(Translatable::new(ids::BOARD_COMPONENT_BOTH)),
        (None, false) => Err(Translatable::new(ids::BOARD_COMPONENT_NONE)),
        (None, true) => Ok(None),
        (Some([id]), false) if board.footprints.iter().any(|fp| fp.uuid == *id) => Ok(Some(*id)),
        (Some([id]), false) => {
            Err(Translatable::new(ids::BOARD_TARGET_UNKNOWN).arg("id", id.to_string()))
        }
        (Some(many), false) => {
            Err(Translatable::new(ids::BOARD_COMPONENT_MANY).arg("count", many.len()))
        }
    }
}

#[cfg(test)]
mod tests {
    use signex_i18n::RenderTranslatable;

    use super::*;

    const FP: Uuid = Uuid::from_u128(0xf0);

    fn board() -> PcbBoard {
        serde_json::from_value(serde_json::json!({
            "uuid": Uuid::from_u128(1),
            "footprints": [{
                "uuid": FP, "reference": "U1", "value": "X", "footprint_id": "SO8",
                "position": {"x": 0.0, "y": 0.0}, "rotation": 0.0, "layer": "TopCopper",
                "pads": []
            }]
        }))
        .unwrap()
    }

    fn named(ids: Option<&[Uuid]>, designator: Option<&str>) -> Result<Option<Uuid>, String> {
        let ids = ids.map(|ids| ("ids", OperandValue::Targets(ids.to_vec())));
        let designator = designator.map(|text| ("designator", OperandValue::Text(text.into())));
        let operands = (ids.into_iter().chain(designator))
            .map(|(name, value)| (name.to_string(), value))
            .collect();
        component_by_uuid(&board(), &operands).map_err(|reason| reason.render_en_us())
    }

    #[test]
    fn ids_names_the_footprint_and_designator_leaves_it_to_the_caller() {
        assert_eq!(named(Some(&[FP]), None), Ok(Some(FP)));
        assert_eq!(named(None, Some("U1")), Ok(None));
    }

    #[test]
    fn both_neither_many_or_an_unknown_uuid_are_refused() {
        let both = named(Some(&[FP]), Some("U1")).unwrap_err();
        assert!(both.contains("not both"), "{both}");
        let neither = named(None, None).unwrap_err();
        assert!(
            neither.contains("by ids (its uuid) or by designator"),
            "{neither}"
        );
        let blank = named(None, Some(" ")).unwrap_err();
        assert_eq!(blank, neither, "a blank designator is not given");
        let other = Uuid::from_u128(0xf1);
        let many = named(Some(&[FP, other]), None).unwrap_err();
        assert!(many.contains("names 2 items"), "{many}");
        let unknown = named(Some(&[other]), None).unwrap_err();
        assert!(
            unknown.contains(&other.to_string()) && unknown.contains("names nothing"),
            "{unknown}"
        );
    }
}
