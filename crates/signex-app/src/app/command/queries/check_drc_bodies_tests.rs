//! #2939: the component height and 3D body clearance rules, each on a board
//! that passes it and one that breaks it, through `check_drc` and Run DRC:
//! both find the same, and a finding names its parts by designator.

use serde_json::Value;
use signex_drc_dsl::fixture::BaseRule;
use signex_types::pcb::PcbBoard;
use signex_types::project::ProjectRules;

use super::check_drc_tests::{
    BOARD, dsl, open_board, report, rules_and_items, run_drc, run_drc_rules_and_items, set_rules,
    write_board,
};
use crate::app::command::project_name_tests::project_app;

/// Two parts whose 2 mm courtyards are 1 mm apart, standing `heights` mm
/// tall (their stored Height).
fn two_parts(heights: [f64; 2]) -> PcbBoard {
    let mut board = BaseRule::Courtyard.board(false);
    for (footprint, height) in board.footprints.iter_mut().zip(heights) {
        footprint.component.height_mm = height;
    }
    board
}

/// `check_drc`'s report for `board` under `rules`, after checking that Run
/// DRC finds the same.
fn checked(rules: &str, board: PcbBoard) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let path = dir.path().join(BOARD);
    write_board(&path, board);
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    set_rules(
        &mut app,
        ProjectRules {
            drc: dsl(rules),
            ..ProjectRules::default()
        },
    );
    let found = report(&mut app, &path, &[]);
    open_board(&mut app, &path);
    let ran = run_drc(&mut app, &path);
    assert_eq!(
        rules_and_items(&found),
        run_drc_rules_and_items(&ran),
        "{found}"
    );
    found
}

fn rules_of(report: &Value) -> Vec<String> {
    rules_and_items(report)
        .into_iter()
        .map(|(rule, _)| rule)
        .collect()
}

const HEIGHT: &str = "rule tall on component require height <= 5mm then error";

#[test]
fn a_part_over_the_height_limit_is_found_and_one_under_it_passes() {
    assert!(rules_of(&checked(HEIGHT, two_parts([3.0, 4.0]))).is_empty());
    let found = checked(HEIGHT, two_parts([3.0, 7.0]));
    assert_eq!(rules_of(&found), ["user::tall"]);
    let finding = &found["findings"][0];
    assert_eq!(
        finding["evidence"]["designators"],
        serde_json::json!(["U2"])
    );
    assert_eq!(finding["evidence"]["measured_nm"], 7_000_000);
    assert_eq!(finding["evidence"]["required_nm"], 5_000_000);
}

#[test]
fn two_bodies_closer_than_the_limit_are_found_and_farther_ones_pass() {
    let wide = "rule bodies on component require clearance >= 1.5mm then error";
    let found = checked(wide, two_parts([2.0, 2.0]));
    assert_eq!(rules_of(&found), ["user::bodies"]);
    let finding = &found["findings"][0];
    assert_eq!(
        finding["evidence"]["designators"],
        serde_json::json!(["U1", "U2"])
    );
    assert_eq!(finding["evidence"]["measured_nm"], 1_000_000);
    let narrow = "rule bodies on component require clearance >= 0.5mm then error";
    assert!(rules_of(&checked(narrow, two_parts([2.0, 2.0]))).is_empty());
}

/// #2940: `fix_drc` checks the board as `check_drc` does, the parts' 3D
/// bodies included: what it says remains is what `check_drc` finds, and a
/// body clearance finding (no fix) is left as such.
#[test]
fn fix_drc_leaves_what_check_drc_finds_bodies_included() {
    use std::collections::BTreeSet;

    use crate::app::command::{CommandArgs, CommandOutcome};
    use crate::keymap::AppCommandId;

    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let path = dir.path().join(BOARD);
    write_board(&path, two_parts([2.0, 2.0]));
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    let rules = "rule bodies on component require clearance >= 1.5mm then error";
    set_rules(
        &mut app,
        ProjectRules {
            drc: dsl(rules),
            ..ProjectRules::default()
        },
    );
    let found = report(&mut app, &path, &[]);
    open_board(&mut app, &path);
    let id = AppCommandId::new("fix_drc").expect("a catalog id");
    let doc = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&id, &[doc.as_str(), "dry_run=true"]).expect("operands");
    let CommandOutcome::Answered(fixed) = app.run_operands_settled(&id, &args).0 else {
        panic!("fix_drc did not answer");
    };
    let keys = |list: &Value, at: &[&str]| -> BTreeSet<String> {
        list.as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| at.iter().try_fold(f, |v, k| v.get(*k)))
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect()
    };
    let checked = keys(&found["findings"], &["evidence", "waiver_key"]);
    assert!(!checked.is_empty(), "{found}");
    assert_eq!(
        keys(&fixed["remaining"]["findings"], &["id"]),
        checked,
        "{fixed}"
    );
    let left = fixed["left"].as_array().cloned().unwrap_or_default();
    assert!(
        left.iter()
            .any(|f| f["rule"] == "user::bodies" && f["reason"] == "no_fix"),
        "{fixed}"
    );
}

#[test]
fn a_board_with_no_component_rule_reports_as_before() {
    let found = checked("", two_parts([3.0, 70.0]));
    assert!(rules_of(&found).is_empty(), "{found}");
}

/// #2986, #3045: a part whose 3D model cannot be read is judged on its
/// stored height; `fix_drc` names that model in its warnings and gives no
/// remaining count it could not vouch for.
#[test]
fn fix_drc_names_a_model_it_could_not_read_and_gives_no_count() {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use signex_types::part::FootprintSourceRef;
    use uuid::Uuid;

    use crate::app::command::{CommandArgs, CommandOutcome};
    use crate::keymap::AppCommandId;
    use crate::library::state::{LibraryDisplaySettings, OpenLibrary};

    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let path = dir.path().join(BOARD);
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    let rules = "rule bodies on component require clearance >= 1.5mm then error";
    set_rules(
        &mut app,
        ProjectRules {
            drc: dsl(rules),
            ..ProjectRules::default()
        },
    );
    // U1 came from a library that is open but whose file is gone, so its
    // model cannot be read.
    let library = Uuid::from_u128(0x3045);
    let source = FootprintSourceRef {
        library,
        footprint: Uuid::from_u128(0x3046),
        version: "1".into(),
    };
    let mut board = two_parts([2.0, 2.0]);
    board.footprints[0].library_ref = Some(source.clone());
    app.library.open_libraries.push(OpenLibrary {
        root: dir.path().join("gone").join("gone.snxlib"),
        display_name: "gone".into(),
        library_id: library,
        tables: HashMap::new(),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: HashMap::new(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        provenance: Default::default(),
    });
    app.open_pcb_tab(PathBuf::from(&path), BOARD.into(), board);

    let id = AppCommandId::new("fix_drc").expect("a catalog id");
    let doc = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&id, &[doc.as_str(), "dry_run=true"]).expect("operands");
    let CommandOutcome::Answered(fixed) = app.run_operands_settled(&id, &args).0 else {
        panic!("fix_drc did not answer");
    };
    let warnings = fixed["warnings"].as_array().cloned().unwrap_or_default();
    let named = source.to_string();
    assert!(
        warnings.iter().any(|w| w
            .as_str()
            .is_some_and(|w| w.contains(&named) && w.contains("could not be read"))),
        "{fixed}"
    );
    assert_eq!(fixed["remaining"]["count"], Value::Null, "{fixed}");
    assert_eq!(fixed["remaining"]["complete"], false, "{fixed}");
}

/// `set_footprint_rotation designator=<part> rotation=<degrees>` run
/// headless on the open board at `path`; its answer.
fn turned(
    app: &mut crate::app::Signex,
    path: &std::path::Path,
    part: &str,
    degrees: &str,
) -> Value {
    use crate::app::command::{CommandArgs, CommandOutcome};
    use crate::keymap::AppCommandId;

    let id = AppCommandId::new("set_footprint_rotation").expect("a catalog id");
    let doc = format!("document={}", path.display());
    let designator = format!("designator={part}");
    let rotation = format!("rotation={degrees}");
    let args =
        CommandArgs::parse_operands(&id, &[&doc, &designator, &rotation]).expect("operands parse");
    match app.run_headless_command_in_test(&id, args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

/// The angle in degrees, unsigned, that `from` turns through about `origin`
/// to reach `to`.
fn turn_between(origin: pcb_geom::PointNm, from: pcb_geom::PointNm, to: pcb_geom::PointNm) -> f64 {
    let (fx, fy) = ((from.x - origin.x) as f64, (from.y - origin.y) as f64);
    let (tx, ty) = ((to.x - origin.x) as f64, (to.y - origin.y) as f64);
    (fx * ty - fy * tx)
        .atan2(fx * tx + fy * ty)
        .to_degrees()
        .abs()
}

/// #3027: a part turned by any angle from operands takes its pads, its
/// courtyard and its silkscreen round its origin with it.
#[test]
fn a_part_turned_by_any_angle_takes_its_pads_courtyard_and_silk_along() {
    use pcb_geom::{GraphicShape, Placement, Shape};

    let mut board = BaseRule::SilkToPad.board(false);
    let yard = BaseRule::Courtyard.board(false).footprints[0]
        .graphics
        .clone();
    board.footprints[0].graphics.extend(yard);
    let before = board.footprints[0].clone();
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let path = dir.path().join(BOARD);
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    app.open_pcb_tab(path.clone(), BOARD.into(), board);

    let answer = turned(&mut app, &path, "U1", "-330");
    assert_eq!(answer["rotation"], 30.0, "stored in 0..360: {answer}");
    let after = app
        .document_state
        .pcb_board(&path)
        .expect("open")
        .footprints[0]
        .clone();
    assert_eq!(after.rotation, 30.0);
    let origin = Placement::of_footprint(&after).expect("placed").origin;

    let pad = &after.pads[0];
    let pad_turn = pcb_geom::pad_world_rotation_deg(&after, pad).expect("pad");
    assert!((pad_turn - pad.rotation - 30.0).abs() < 1e-9, "{pad_turn}");

    let silk = |fp: &signex_types::pcb::Footprint| {
        let graphic = fp
            .graphics
            .iter()
            .find(|g| g.layer == "TopSilkscreen")
            .expect("the silk line");
        match pcb_geom::footprint_graphic_placement(fp, graphic) {
            Ok(Some(placed)) => match placed.shape {
                GraphicShape::Line { a, b } => (a, b),
                other => panic!("not a line: {other:?}"),
            },
            other => panic!("not placed: {other:?}"),
        }
    };
    let ((a0, b0), (a1, b1)) = (silk(&before), silk(&after));
    for (from, to) in [(a0, a1), (b0, b1)] {
        let turn = turn_between(origin, from, to);
        assert!((turn - 30.0).abs() < 1e-3, "the silk turned {turn}");
    }

    match pcb_geom::courtyard_outline(&after) {
        Ok(Some(Shape::Rect { rotation_deg, .. })) => assert_eq!(rotation_deg, 30.0),
        other => panic!("no turned courtyard: {other:?}"),
    }
}

/// #3027: DRC checks a part turned by any angle as it now stands. U2's
/// 2 mm courtyard square, 1 mm from U1's, reaches about 0.41 mm nearer at
/// 45 degrees, inside a 0.8 mm body clearance.
#[test]
fn a_part_turned_by_any_angle_is_checked_turned() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let path = dir.path().join(BOARD);
    write_board(&path, two_parts([2.0, 2.0]));
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    set_rules(
        &mut app,
        ProjectRules {
            drc: dsl("rule bodies on component require clearance >= 0.8mm then error"),
            ..ProjectRules::default()
        },
    );
    open_board(&mut app, &path);
    let bodies = |report: &signex_drc::DrcReport| {
        run_drc_rules_and_items(report)
            .into_iter()
            .filter(|(rule, _)| rule == "user::bodies")
            .count()
    };
    assert_eq!(bodies(&run_drc(&mut app, &path)), 0, "1 mm apart passes");
    let answer = turned(&mut app, &path, "U2", "45");
    assert_eq!(answer["rotation"], 45.0, "{answer}");
    assert_eq!(
        bodies(&run_drc(&mut app, &path)),
        1,
        "the turned corner is near"
    );
}
