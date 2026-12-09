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

const ALT2: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-00000000000b";

#[test]
fn a_batch_of_adds_is_one_step_in_order_and_skips_what_is_listed() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let first = ProjectBomCommand::AddAlternate {
        line: LINE.into(),
        row: ALT.into(),
    };
    assert_eq!(history.apply_bom_alternate(&mut data, &first), Ok(true));
    let batch = ProjectBomCommand::AddAlternates {
        adds: vec![
            (LINE.into(), ALT2.into()),
            (LINE.into(), ALT.into()),
            (LINE.into(), LINE.into()),
        ],
    };
    assert_eq!(history.apply_bom_alternate(&mut data, &batch), Ok(true));
    assert_eq!(data.bom_alternates_of(LINE), [ALT, ALT2]);
    assert!(history.undo(&mut data), "one undo takes the whole batch");
    assert_eq!(data.bom_alternates_of(LINE), [ALT]);
}

#[test]
fn steps_are_one_undo_step_and_a_refused_one_puts_every_step_back() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let seed = ProjectBomCommand::AddAlternates {
        adds: vec![("mpn:OLD".into(), ALT.into())],
    };
    assert_eq!(history.apply_bom_alternate(&mut data, &seed), Ok(true));
    // The list follows the MPN, then another part takes the place of ALT.
    let steps = ProjectBomCommand::Steps(vec![
        ProjectBomCommand::MoveList {
            from: "mpn:OLD".into(),
            to: "mpn:NEW".into(),
        },
        ProjectBomCommand::AddAlternate {
            line: "mpn:NEW".into(),
            row: ALT2.into(),
        },
        ProjectBomCommand::RemoveAlternate {
            line: "mpn:NEW".into(),
            row: ALT.into(),
        },
    ]);
    assert_eq!(history.apply_bom_alternate(&mut data, &steps), Ok(true));
    assert_eq!(data.bom_alternates_of("mpn:NEW"), [ALT2]);
    assert!(data.bom_alternates_of("mpn:OLD").is_empty());
    assert!(history.undo(&mut data), "one undo takes all three");
    assert_eq!(data.bom_alternates_of("mpn:OLD"), [ALT]);
    assert!(data.bom_alternates_of("mpn:NEW").is_empty());
    // A step that is refused puts the ones before it back.
    let bad = ProjectBomCommand::Steps(vec![
        ProjectBomCommand::AddAlternate {
            line: "mpn:OLD".into(),
            row: ALT2.into(),
        },
        ProjectBomCommand::RemoveAlternate {
            line: "mpn:OLD".into(),
            row: "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-0000000000ff".into(),
        },
    ]);
    assert!(matches!(
        history.apply_bom_alternate(&mut data, &bad),
        Err(BomAlternateProblem::NotListed { .. })
    ));
    assert_eq!(data.bom_alternates_of("mpn:OLD"), [ALT]);
}

#[test]
fn a_batch_with_a_bad_key_changes_nothing() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let batch = ProjectBomCommand::AddAlternates {
        adds: vec![(LINE.into(), ALT.into()), ("refs:R1".into(), ALT2.into())],
    };
    assert!(matches!(
        history.apply_bom_alternate(&mut data, &batch),
        Err(BomAlternateProblem::BadLine(_))
    ));
    assert!(data.bom_alternates.is_empty(), "the first add was put back");
    assert!(!history.can_undo());
}

#[test]
fn moving_a_list_renames_it_and_is_one_undo_step() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let add = ProjectBomCommand::AddAlternates {
        adds: vec![
            ("mpn:OLD".into(), ALT.into()),
            ("mpn:OLD".into(), ALT2.into()),
        ],
    };
    assert_eq!(history.apply_bom_alternate(&mut data, &add), Ok(true));
    let mv = ProjectBomCommand::MoveList {
        from: "mpn:OLD".into(),
        to: "mpn:NEW".into(),
    };
    assert_eq!(history.apply_bom_alternate(&mut data, &mv), Ok(true));
    assert!(data.bom_alternates_of("mpn:OLD").is_empty());
    assert_eq!(data.bom_alternates_of("mpn:NEW"), [ALT, ALT2]);
    assert!(history.undo(&mut data));
    assert_eq!(data.bom_alternates_of("mpn:OLD"), [ALT, ALT2]);
    // Nothing to move changes nothing and records nothing.
    let none = ProjectBomCommand::MoveList {
        from: "mpn:GONE".into(),
        to: "mpn:NEW".into(),
    };
    assert_eq!(history.apply_bom_alternate(&mut data, &none), Ok(false));
}

#[test]
fn moving_into_a_list_keeps_its_order_and_adds_no_duplicate() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let add = ProjectBomCommand::AddAlternates {
        adds: vec![
            ("mpn:NEW".into(), ALT2.into()),
            ("mpn:OLD".into(), ALT.into()),
            ("mpn:OLD".into(), ALT2.into()),
        ],
    };
    assert_eq!(history.apply_bom_alternate(&mut data, &add), Ok(true));
    let mv = ProjectBomCommand::MoveList {
        from: "mpn:OLD".into(),
        to: "mpn:NEW".into(),
    };
    assert_eq!(history.apply_bom_alternate(&mut data, &mv), Ok(true));
    assert_eq!(data.bom_alternates_of("mpn:NEW"), [ALT2, ALT]);
    assert!(data.bom_alternates_of("mpn:OLD").is_empty());
    assert_eq!(data.bom_alternates.len(), 1);
}

fn cell(mpn: &str, distributor: &str) -> signex_types::project::BomFixedCell {
    signex_types::project::BomFixedCell {
        mpn: mpn.into(),
        distributor: distributor.into(),
        unknown: Default::default(),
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

/// #3715: each BOM Studio setting is one undo step; a batch of them (the
/// move from the preferences) is one, and a refused step in it puts every
/// one back.
#[test]
fn the_bom_studio_settings_are_each_one_undo_step() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let edits = [
        ProjectBomCommand::SetOverage(350),
        ProjectBomCommand::SetBuildQuantity(25),
        ProjectBomCommand::SetLineOverage {
            line: "refs:R1".into(),
            overage: Some(500),
        },
    ];
    for edit in &edits {
        assert_eq!(history.apply_bom_alternate(&mut data, edit), Ok(true));
        assert_eq!(history.apply_bom_alternate(&mut data, edit), Ok(false));
    }
    assert_eq!(data.bom_overage(), 350);
    assert_eq!(data.bom_build_quantity(), 25);
    assert_eq!(data.bom_line_overage("refs:R1"), Some(500));
    assert!(history.undo(&mut data));
    assert_eq!(data.bom_line_overage("refs:R1"), None);
    assert!(history.undo(&mut data));
    assert_eq!(data.bom_build_quantity(), 1);
    assert!(history.undo(&mut data));
    assert_eq!(data.bom_overage(), 200);
    assert!(!history.can_undo());

    let batch = ProjectBomCommand::Steps(edits.to_vec());
    assert_eq!(history.apply_bom_alternate(&mut data, &batch), Ok(true));
    assert!(history.undo(&mut data), "the batch, in one step");
    assert!(!data.holds_bom_settings() && data.bom_alternates.is_empty());

    let mut refused = edits.to_vec();
    refused.push(ProjectBomCommand::SetBuildQuantity(0));
    assert!(
        history
            .apply_bom_alternate(&mut data, &ProjectBomCommand::Steps(refused))
            .is_err()
    );
    assert!(!data.holds_bom_settings(), "every step put back");
    assert!(data.bom_alternates.is_empty());
}

/// The edit of BOM Studio box `at` (Build quantity, overage, a line's
/// overage) to `value`, and what that box holds in `data`.
fn typed_in(at: usize, value: u32) -> ProjectBomCommand {
    match at {
        0 => ProjectBomCommand::SetBuildQuantity(value),
        1 => ProjectBomCommand::SetOverage(value),
        _ => ProjectBomCommand::SetLineOverage {
            line: "refs:R1".into(),
            overage: Some(value),
        },
    }
}

fn held_in(at: usize, data: &ProjectData) -> u32 {
    match at {
        0 => data.bom_build_quantity(),
        1 => data.bom_overage(),
        _ => data.bom_line_overage("refs:R1").unwrap_or(0),
    }
}

/// #3715 (the Laptop's ruling): "2", "25", "250" typed in a BOM Studio box
/// is one undo step back to the value before; once the run is closed (a
/// save, Enter) or another edit comes between, the next typing is a step of
/// its own.
#[test]
fn typing_in_a_bom_studio_box_is_one_undo_step() {
    for at in 0..3 {
        let mut data = project();
        let mut history = ProjectGeneralHistory::default();
        let before = held_in(at, &data);
        for value in [2, 25, 250] {
            assert_eq!(
                history.apply_bom_alternate(&mut data, &typed_in(at, value)),
                Ok(true)
            );
        }
        assert_eq!(held_in(at, &data), 250);
        history.close_run();
        assert_eq!(
            history.apply_bom_alternate(&mut data, &typed_in(at, 300)),
            Ok(true)
        );
        assert!(history.undo(&mut data), "box {at}");
        assert_eq!(held_in(at, &data), 250, "the later edit is its own step");
        assert!(history.undo(&mut data));
        assert_eq!(held_in(at, &data), before, "one step for the typing");
        assert!(!history.can_undo(), "box {at}");
    }
    // Another box typed in between ends the run.
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    for at in [1, 0, 1] {
        history
            .apply_bom_alternate(&mut data, &typed_in(at, 5 + at as u32))
            .unwrap();
        history
            .apply_bom_alternate(&mut data, &typed_in(at, 50 + at as u32))
            .unwrap();
    }
    for _ in 0..3 {
        assert!(history.undo(&mut data));
    }
    assert!(!history.can_undo(), "three runs, three steps");
}

/// A step of its own: the edit `n` wrapped so it never joins a run.
fn own_step(n: u32) -> ProjectBomCommand {
    ProjectBomCommand::Steps(vec![ProjectBomCommand::SetOverage(n)])
}

/// #3715: a recorded step is found again after undos and redos. It is
/// applied while on the undo stack or pushed off it by the depth cap, and
/// not once undone, nor when a later edit cut its redo.
#[test]
fn a_step_is_found_again_through_undo_and_redo() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    history
        .apply_bom_alternate(&mut data, &own_step(1))
        .unwrap();
    let from = crate::step_mark();
    history
        .apply_bom_alternate(&mut data, &own_step(2))
        .unwrap();
    let step = history.step_since(from).expect("a step was recorded");
    assert!(history.is_applied(step));
    // A later edit, undone: the step stays applied.
    history
        .apply_bom_alternate(&mut data, &own_step(3))
        .unwrap();
    assert!(history.undo(&mut data));
    assert!(history.is_applied(step));
    // The step itself undone, then redone.
    assert!(history.undo(&mut data));
    assert!(!history.is_applied(step), "undone");
    assert!(history.redo(&mut data));
    assert!(history.is_applied(step), "redone");
    // Undone, then a new edit cuts the redo branch.
    assert!(history.undo(&mut data));
    history
        .apply_bom_alternate(&mut data, &own_step(4))
        .unwrap();
    assert!(!history.is_applied(step), "its redo was cut");
    // An edit that changes nothing records no step.
    let from = crate::step_mark();
    history
        .apply_bom_alternate(&mut data, &own_step(4))
        .unwrap();
    assert_eq!(history.step_since(from), None);
}

/// A step the depth cap pushes off the undo stack is still applied.
#[test]
fn a_step_pushed_off_by_the_depth_cap_is_still_applied() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::with_depth(2);
    let from = crate::step_mark();
    history
        .apply_bom_alternate(&mut data, &own_step(1))
        .unwrap();
    let step = history.step_since(from).expect("a step was recorded");
    for n in 2..6 {
        history
            .apply_bom_alternate(&mut data, &own_step(n))
            .unwrap();
    }
    assert!(history.is_applied(step));
}

/// A step undone and then cut by a new edit stays not applied after more
/// edits than the cap keeps: the cut is recorded, not guessed from counts.
#[test]
fn a_cut_step_stays_not_applied_past_the_depth_cap() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::with_depth(2);
    history
        .apply_bom_alternate(&mut data, &own_step(1))
        .unwrap();
    let from = crate::step_mark();
    history
        .apply_bom_alternate(&mut data, &own_step(2))
        .unwrap();
    let step = history.step_since(from).expect("a step was recorded");
    assert!(history.undo(&mut data));
    history
        .apply_bom_alternate(&mut data, &own_step(3))
        .unwrap();
    assert!(!history.is_applied(step), "cut");
    for n in 4..10 {
        history
            .apply_bom_alternate(&mut data, &own_step(n))
            .unwrap();
    }
    assert!(!history.is_applied(step), "cut, not evicted");
    // Lowering the depth drops the far end of the redo stack: cut too.
    history
        .apply_bom_alternate(&mut data, &own_step(20))
        .unwrap();
    let from = crate::step_mark();
    history
        .apply_bom_alternate(&mut data, &own_step(21))
        .unwrap();
    let dropped = history.step_since(from).expect("a step was recorded");
    assert!(history.undo(&mut data));
    assert!(history.undo(&mut data));
    history.set_undo_depth(1);
    assert!(!history.is_applied(dropped));
}
