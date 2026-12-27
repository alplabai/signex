//! A directive flag's own look (#4358): a Net Parameters directive's or a
//! Differential Pair's `color` and a Net Parameters flag's `direction` ride
//! in its `[[extras.sheet.directives]]` table only when set, and write
//! `snxsch/1.15`; a sheet without them saves as it did before.

use super::tests::empty_sheet;
use super::*;
use crate::schematic::{FlagDirection, NetRules, Point, SchDirective, SchematicSheet};
use crate::theme::Color;

fn load(text: &str) -> SchematicSheet {
    SnxSchematic::parse(text).unwrap().sheet
}

fn save(sheet: &SchematicSheet) -> String {
    SnxSchematic::new(sheet.clone()).write_string().unwrap()
}

fn starts_with_token(text: &str, token: &str) -> bool {
    text.starts_with(&format!("format = \"{token}\""))
}

fn net_parameters(color: Option<Color>, direction: FlagDirection) -> SchDirective {
    SchDirective::NetParameters {
        uuid: Uuid::from_u128(1),
        position: Point::new(50.8, 25.4),
        net_class: Some("POWER".to_string()),
        diff_pair_class: None,
        rules: NetRules::default(),
        show_on_flag: false,
        display: Default::default(),
        color,
        direction,
    }
}

fn diff_pair(color: Option<Color>) -> SchDirective {
    SchDirective::DiffPair {
        uuid: Uuid::from_u128(2),
        position: Point::new(30.48, 50.8),
        class: Some("USB".to_string()),
        display: Default::default(),
        color,
    }
}

fn sheet_of(directives: Vec<SchDirective>) -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet.directives = directives;
    sheet
}

const TEAL: Color = Color::new(0x16, 0xA0, 0x85, 0xFF);

/// The theme colour and an up flag write no key and keep the old token, so a
/// sheet saved with Default keeps its bytes.
#[test]
fn a_flag_with_the_default_look_writes_no_key_and_the_old_token() {
    let sheet = sheet_of(vec![
        net_parameters(None, FlagDirection::Up),
        diff_pair(None),
    ]);
    let text = save(&sheet);
    for key in ["color", "direction"] {
        assert!(!text.contains(key), "`{key}` written in {text}");
    }
    assert!(
        !starts_with_token(&text, SNXSCH_FORMAT_DIRECTIVE_LOOK),
        "{text}"
    );
    assert_eq!(save(&load(&text)), text);
}

/// Each look round-trips, a second save is identical, and each alone needs
/// `snxsch/1.15`.
#[test]
fn each_look_round_trips_and_writes_1_15() {
    for directives in [
        vec![net_parameters(Some(TEAL), FlagDirection::Up)],
        vec![net_parameters(None, FlagDirection::Down)],
        vec![diff_pair(Some(TEAL))],
    ] {
        let sheet = sheet_of(directives);
        let text = save(&sheet);
        assert!(
            starts_with_token(&text, SNXSCH_FORMAT_DIRECTIVE_LOOK),
            "{text}"
        );
        let again = load(&text);
        assert_eq!(again.directives, sheet.directives);
        assert_eq!(save(&again), text);
    }
    let text = save(&sheet_of(vec![net_parameters(None, FlagDirection::Left)]));
    assert!(text.contains("direction = \"left\""), "{text}");
}

/// The token follows the content: taking the look off writes the lower token
/// again.
#[test]
fn the_token_follows_the_flag_look() {
    let mut sheet = sheet_of(vec![net_parameters(Some(TEAL), FlagDirection::Right)]);
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_DIRECTIVE_LOOK);
    sheet.directives[0].set_color(None);
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_DIRECTIVE_LOOK);
    sheet.directives[0].set_flag_direction(FlagDirection::Up);
    assert_ne!(snxsch_token(&sheet), SNXSCH_FORMAT_DIRECTIVE_LOOK);
}

/// A build that reads up to 1.14 opens a 1.15 sheet read-only; this build
/// reads it and edits it.
#[test]
fn a_flag_look_sheet_is_this_builds_own_minor() {
    assert!(
        SNXSCH_VERSION
            .readable
            .contains(&SNXSCH_FORMAT_DIRECTIVE_LOOK)
    );
    assert!(!SNXSCH_VERSION.is_newer_minor(SNXSCH_FORMAT_DIRECTIVE_LOOK));
    let text = save(&sheet_of(vec![diff_pair(Some(TEAL))]));
    let file = SnxSchematic::parse(&text).unwrap();
    assert!(!file.is_from_newer_minor());
    assert!(!file.sheet.is_read_only());
}
