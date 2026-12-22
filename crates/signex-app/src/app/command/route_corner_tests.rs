//! #4105: the corner modes `route_options` lists are the values the route
//! commands take for `corner`, under the same names.

use serde_json::Value;
use signex_i18n::RenderTranslatable;
use signex_types::corner::CornerMode;

use super::corner_rule;
use super::drc_answer_tests::{answered, board, open};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;

#[test]
fn every_corner_mode_route_options_lists_is_a_corner_a_route_takes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board(Vec::new()));
    let document = format!("document={}", path.display());
    let options = answered(&mut app, "route_options", std::slice::from_ref(&document));
    let listed: Vec<String> = (options["corner_modes"].as_array())
        .unwrap_or_else(|| panic!("corner_modes is a list: {options}"))
        .iter()
        .map(|mode| mode.as_str().expect("a mode name").to_string())
        .collect();
    assert_eq!(listed.len(), CornerMode::ALL.len(), "{options}");
    for name in &listed {
        let rule = corner_rule(name).unwrap_or_else(|_| panic!("corner={name} is refused"));
        assert_eq!(Some(rule.mode), CornerMode::from_token(name), "{name}");
        let operands = [
            document.clone(),
            "start=P1.1".to_string(),
            "end=P2.1".to_string(),
            format!("corner={name}"),
            "dry_run=true".to_string(),
        ];
        let answer = answered(&mut app, "place_board_track", &operands);
        assert!(
            answer["tracks"].as_array().is_some_and(|t| !t.is_empty()),
            "corner={name}: {answer}"
        );
    }
}

#[test]
fn any_angle_routes_one_straight_leg_as_free_does() {
    for name in ["any_angle", "free"] {
        let rule = corner_rule(name).unwrap_or_else(|_| panic!("corner={name} is refused"));
        assert_eq!(rule.mode, CornerMode::FreeAngle, "{name}");
    }
    assert!(corner_rule("diagonal").is_err());
}

/// `command` run headless with `operands`: its answer, or why it was refused.
fn outcome(app: &mut Signex, command: &str, operands: &[String]) -> Result<Value, String> {
    let command = AppCommandId::new(command).unwrap();
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    match app.run_headless_command_in_test(&command, args).0 {
        CommandOutcome::Answered(answer) => Ok(answer),
        CommandOutcome::Disabled { reason } => Err(reason.render_en_us()),
        other => panic!("neither answered nor refused: {other:?}"),
    }
}

/// #4161: `route_options` and `place_board_track` take one set of corner
/// names, and each refusal of a name names every mode.
#[test]
fn route_options_and_place_board_track_take_one_set_of_corner_names() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board(Vec::new()));
    let document = format!("document={}", path.display());
    let others = ["free", "FREE", "Any_Angle", "direct", "diagonal", "45"];
    for name in CornerMode::TOKENS.into_iter().chain(others) {
        let set = [document.clone(), format!("corner_mode={name}")];
        let options = outcome(&mut app, "route_options", &set);
        let track = [
            document.clone(),
            "start=P1.1".to_string(),
            "end=P2.1".to_string(),
            format!("corner={name}"),
            "dry_run=true".to_string(),
        ];
        let placed = outcome(&mut app, "place_board_track", &track);
        let taken = CornerMode::from_command_name(name).is_some();
        assert_eq!(options.is_ok(), taken, "route_options {name}: {options:?}");
        assert_eq!(placed.is_ok(), taken, "corner={name}: {placed:?}");
        if let Ok(options) = &options {
            let mode = CornerMode::from_command_name(name).map(CornerMode::token);
            assert_eq!(options["corner_mode"].as_str(), mode, "{name}");
        }
        for reason in [options.err(), placed.err()].into_iter().flatten() {
            for token in CornerMode::TOKENS {
                assert!(reason.contains(token), "{name}: {reason}");
            }
        }
    }
}

#[test]
fn an_unknown_corner_is_refused_naming_the_route_options_modes() {
    let reason = match corner_rule("sideways") {
        Err(reason) => reason.render_en_us(),
        Ok(rule) => panic!("sideways is taken as {rule:?}"),
    };
    for mode in CornerMode::ALL {
        assert!(reason.contains(mode.token()), "{reason}");
    }
}
