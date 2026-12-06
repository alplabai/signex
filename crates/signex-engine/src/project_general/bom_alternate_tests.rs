//! #2938: each BOM alternates edit is one undo step of the General history,
//! a refused one records nothing, and undo leaves other fields alone.

use signex_types::project::{BomAlternateProblem, ProjectData};

use super::*;

const LINE: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-000000000001";
const ALT: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-00000000000a";

fn project() -> ProjectData {
    serde_json::from_str(r#"{"name":"P","dir":"","schematic_root":null,"pcb_file":null}"#).unwrap()
}

#[test]
fn an_alternate_edit_is_one_undo_step_and_a_refused_one_records_nothing() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let add = ProjectBomCommand::AddAlternate {
        line: LINE.into(),
        row: ALT.into(),
    };
    assert_eq!(history.apply_bom_alternate(&mut data, &add), Ok(true));
    assert_eq!(data.bom_alternates_of(LINE), [ALT]);
    assert!(matches!(
        history.apply_bom_alternate(&mut data, &add),
        Err(BomAlternateProblem::AlreadyListed { .. })
    ));
    // Another writer's field is not put back by the undo.
    let power = signex_types::net_class::NetClass::named("Power");
    data.net_classes.push(power.clone());
    assert!(history.undo(&mut data), "the refused edit recorded no step");
    assert!(data.bom_alternates.is_empty());
    assert_eq!(data.net_classes, [power]);
    assert!(!history.can_undo());
    assert!(history.redo(&mut data));
    assert_eq!(data.bom_alternates_of(LINE), [ALT]);

    let remove = ProjectBomCommand::RemoveAlternate {
        line: LINE.into(),
        row: ALT.into(),
    };
    assert_eq!(history.apply_bom_alternate(&mut data, &remove), Ok(true));
    assert!(data.bom_alternates.is_empty());
    assert!(history.undo(&mut data));
    assert_eq!(data.bom_alternates_of(LINE), [ALT]);
}

fn cell(mpn: &str, distributor: &str) -> signex_types::project::BomFixedCell {
    signex_types::project::BomFixedCell {
        mpn: mpn.into(),
        distributor: distributor.into(),
    }
}

/// #2793: a pick rule, a fixed cell and a bulk pick are each one undo step;
/// a bulk pick with one refused cell changes and records nothing.
#[test]
fn pick_edits_are_undo_steps_and_a_bulk_pick_is_one() {
    use signex_types::project::BomPickRule;
    let other = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-000000000002";
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let set = ProjectBomCommand::SetPick {
        line: LINE.into(),
        pick: BomPickRule::CheapestInStock,
    };
    assert_eq!(history.apply_bom_alternate(&mut data, &set), Ok(true));
    assert_eq!(data.bom_pick_of(LINE).0, BomPickRule::CheapestInStock);
    assert_eq!(history.apply_bom_alternate(&mut data, &set), Ok(false));

    let bulk = ProjectBomCommand::FixCells {
        cells: vec![
            (LINE.into(), cell("A-1", "Mouser")),
            (other.into(), cell("B-2", "LCSC")),
        ],
    };
    assert_eq!(history.apply_bom_alternate(&mut data, &bulk), Ok(true));
    assert_eq!(data.bom_pick_of(other).0, BomPickRule::Fixed);
    let refused = ProjectBomCommand::FixCells {
        cells: vec![
            (LINE.into(), cell("C-3", "DigiKey")),
            (other.into(), cell("", "LCSC")),
        ],
    };
    let before = data.bom_alternates.clone();
    assert!(history.apply_bom_alternate(&mut data, &refused).is_err());
    assert_eq!(data.bom_alternates, before);

    // A pick made in a variant is its own undo step and writes the override.
    let in_lite = ProjectBomCommand::InVariant {
        variant: "Lite".into(),
        edit: Box::new(ProjectBomCommand::FixCell {
            line: LINE.into(),
            cell: cell("L-9", "DigiKey"),
        }),
    };
    let base_before = data.bom_pick_of(LINE).0;
    assert_eq!(history.apply_bom_alternate(&mut data, &in_lite), Ok(true));
    assert_eq!(data.bom_pick_in(Some("Lite"), LINE).0, BomPickRule::Fixed);
    assert_eq!(data.bom_pick_of(LINE).0, base_before);
    assert!(history.undo(&mut data));
    assert!(data.bom_alternates[0].variants.is_empty());

    assert!(history.undo(&mut data), "the bulk pick, in one step");
    assert_eq!(data.bom_pick_of(LINE).0, BomPickRule::CheapestInStock);
    assert!(data.bom_pick_of(other).1.is_none());
    assert!(history.undo(&mut data));
    assert!(data.bom_alternates.is_empty());
    assert!(!history.can_undo());
}
