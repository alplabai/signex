//! #4105: the corner modes `route_options` lists are the values the route
//! commands take for `corner`, under the same names.

use signex_i18n::RenderTranslatable;
use signex_types::corner::CornerMode;

use super::drc_answer_tests::{answered, board, open};
use crate::app::state::commands::board_route::operands::corner_rule;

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
