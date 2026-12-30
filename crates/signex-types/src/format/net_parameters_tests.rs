//! Net parameters persist per sheet in `[extras.sheet.net_parameters]` and
//! write `snxsch/1.11` only while a net has one (#3482).

use super::tests::empty_sheet;
use super::*;
use crate::format_version::{FormatVersion, MissingToken, NewerMinor};
use crate::schematic::{Bus, NetParameter, Point, SchematicSheet};

fn starts_with_token(text: &str, token: &str) -> bool {
    text.starts_with(&format!("format = \"{token}\""))
}

fn load(text: &str) -> SchematicSheet {
    SnxSchematic::parse(text).unwrap().sheet
}

fn save(sheet: &SchematicSheet) -> String {
    SnxSchematic::new(sheet.clone()).write_string().unwrap()
}

fn row(name: &str, value: &str) -> NetParameter {
    NetParameter {
        name: name.to_string(),
        value: value.to_string(),
    }
}

fn sheet_with_parameters() -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet.net_parameters.insert(
        "+3V3".to_string(),
        vec![row("Voltage", "3.3 V"), row("Max current", "1.5 A")],
    );
    sheet
        .net_parameters
        .insert("CLK \"fast\"".to_string(), vec![row("Impedance", "50")]);
    sheet
}

#[test]
fn net_parameters_round_trip_in_order_under_1_11() {
    let sheet = sheet_with_parameters();
    let text = save(&sheet);
    assert!(
        starts_with_token(&text, SNXSCH_FORMAT_NET_PARAMETERS),
        "{text}"
    );
    assert!(text.contains("net_parameters"), "{text}");
    assert_eq!(load(&text).net_parameters, sheet.net_parameters);
    assert_eq!(save(&load(&text)), text, "a second save is byte-identical");
}

/// A sheet with none writes the token its other content needs and no table,
/// byte for byte; removing the last parameter goes back to that token.
#[test]
fn a_sheet_without_net_parameters_keeps_its_token_and_bytes() {
    let plain = empty_sheet();
    let text = save(&plain);
    assert!(starts_with_token(&text, SNXSCH_FORMAT_V1), "{text}");
    assert!(!text.contains("net_parameters"), "{text}");

    let mut sheet = sheet_with_parameters();
    sheet.net_parameters.clear();
    assert_eq!(save(&sheet), text, "removed: the old bytes");

    // An empty list is no content either.
    let mut sheet = empty_sheet();
    sheet.net_parameters.insert("N".to_string(), Vec::new());
    assert_eq!(save(&sheet), text);
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_V1);
}

/// A build whose policy stops at 1.10 sees 1.11 as a newer minor: it opens
/// the sheet read-only and refuses its saves.
#[test]
fn a_1_10_build_opens_1_11_read_only() {
    let older = FormatVersion {
        current: SNXSCH_FORMAT_DIRECTIVE_DISPLAY,
        readable: &[
            "snxsch/1",
            SNXSCH_FORMAT_V1,
            SNXSCH_FORMAT_NO_ERC_RULES,
            SNXSCH_FORMAT_REFINEMENT,
            SNXSCH_FORMAT_BUS_STYLE,
            SNXSCH_FORMAT_CURVES,
            SNXSCH_FORMAT_PROJECT_BODIES,
            SNXSCH_FORMAT_EXPLICIT_NO_FILL,
            SNXSCH_FORMAT_BLANKET_POURS,
            SNXSCH_FORMAT_PIN_INSIDE_MARKS,
            SNXSCH_FORMAT_DIRECTIVE_DISPLAY,
        ],
        newer_minor: NewerMinor::ReadOnly,
        missing: MissingToken::Refused,
    };
    let token = SNXSCH_FORMAT_NET_PARAMETERS;
    assert_eq!(older.read(Some(token)).unwrap(), token);
    assert!(older.is_newer_minor(token));
    assert!(older.refuse_save(token).is_err());
    assert!(!SNXSCH_VERSION.is_newer_minor(token));
    assert!(SNXSCH_VERSION.read(Some(token)).is_ok());
}

/// The token a file written by this build carries opens for editing here.
#[test]
fn a_1_11_sheet_opens_for_editing() {
    let read = SnxSchematic::parse(&save(&sheet_with_parameters())).unwrap();
    assert!(!read.is_from_newer_minor());
    assert!(!read.sheet.is_read_only());
}

/// Net parameters win over every lower rule, on both token paths.
#[test]
fn net_parameters_take_the_token_over_content_that_needs_a_lower_one() {
    let mut sheet = sheet_with_parameters();
    sheet.buses.push(Bus {
        uuid: Uuid::from_u128(1),
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
        stroke_width: 0.4,
        color: None,
    });
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_NET_PARAMETERS);
    for refs_only in [false, true] {
        assert_eq!(
            sch_token::snxsch_token_for(&sheet, refs_only),
            SNXSCH_FORMAT_NET_PARAMETERS,
            "refs_only {refs_only}"
        );
    }
    sheet.net_parameters.clear();
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_BUS_STYLE);
    assert_eq!(
        sch_token::snxsch_token_for(&sheet, true),
        SNXSCH_FORMAT_PROJECT_BODIES
    );
}

/// The ladder's top rungs: net parameters and a non-Box directive Display
/// together write 1.11 (1.11 is 1.10 plus net parameters), on both token
/// paths; taking the parameters away leaves the Display's 1.10. Both tokens
/// open for editing in this build.
#[test]
fn net_parameters_with_a_directive_display_write_1_11() {
    use crate::schematic::{DirectiveDisplay, NetRules, SchDirective};
    let mut sheet = sheet_with_parameters();
    let mut directive = SchDirective::NetParameters {
        uuid: Uuid::from_u128(8),
        position: Point::new(2.54, 2.54),
        net_class: None,
        diff_pair_class: None,
        rules: NetRules::default(),
        show_on_flag: false,
        display: Default::default(),
        color: None,
        direction: Default::default(),
    };
    directive.set_display(DirectiveDisplay::Tag);
    sheet.directives = vec![directive];
    let text = save(&sheet);
    assert!(
        starts_with_token(&text, SNXSCH_FORMAT_NET_PARAMETERS),
        "{text}"
    );
    for refs_only in [false, true] {
        assert_eq!(
            sch_token::snxsch_token_for(&sheet, refs_only),
            SNXSCH_FORMAT_NET_PARAMETERS,
            "refs_only {refs_only}"
        );
    }
    let again = load(&text);
    assert_eq!(again.net_parameters, sheet.net_parameters);
    assert_eq!(again.directives, sheet.directives);

    sheet.net_parameters.clear();
    assert!(
        starts_with_token(&save(&sheet), SNXSCH_FORMAT_DIRECTIVE_DISPLAY),
        "display only: 1.10"
    );
    for token in [
        SNXSCH_FORMAT_DIRECTIVE_DISPLAY,
        SNXSCH_FORMAT_NET_PARAMETERS,
    ] {
        assert!(!SNXSCH_VERSION.is_newer_minor(token), "{token}");
        assert!(SNXSCH_VERSION.read(Some(token)).is_ok(), "{token}");
    }
}

/// #3529: a file giving one net's parameter twice (a hand edit, a merge)
/// loads with the first row only, and the later one is reported with its
/// value. The repaired sheet saves and loads again unchanged, with nothing
/// to report.
#[test]
fn a_repeated_parameter_name_keeps_the_first_row_and_is_reported() {
    let mut sheet = empty_sheet();
    sheet.net_parameters.insert(
        "CLK".to_string(),
        vec![row("Z0", "50"), row("Rise", "1 ns"), row("Z0", "75")],
    );
    let text = save(&sheet);
    assert_eq!(text.matches("Z0").count(), 2, "{text}");

    let mut loaded = load(&text);
    assert_eq!(
        loaded.net_parameters["CLK"],
        [row("Z0", "50"), row("Rise", "1 ns")]
    );
    let repairs = loaded.take_load_repairs();
    assert_eq!(
        repairs,
        [SheetLoadRepair::NetParameterRepeated {
            net: "CLK".to_string(),
            name: "Z0".to_string(),
            value: "75".to_string(),
        }]
    );
    let said = repairs[0].describe();
    assert!(said.contains("Z0") && said.contains("75"), "{said}");

    let again = save(&loaded);
    assert_eq!(again.matches("Z0").count(), 1, "{again}");
    let reloaded = load(&again);
    assert_eq!(reloaded.net_parameters, loaded.net_parameters);
    assert!(reloaded.unknown.load_repairs.is_empty());
    assert_eq!(save(&reloaded), again, "a second save is byte-identical");
}

/// A row whose name or value no edit accepts is dropped and reported; a net
/// left with no row goes.
#[test]
fn an_invalid_parameter_row_is_dropped_and_reported() {
    let mut sheet = empty_sheet();
    sheet
        .net_parameters
        .insert("CLK".to_string(), vec![row(" Z0", "50"), row("Z0", "75")]);
    sheet
        .net_parameters
        .insert("EN".to_string(), vec![row("Pull", "a\nb")]);
    let mut loaded = load(&save(&sheet));
    assert_eq!(loaded.net_parameters.len(), 1, "EN had no row left");
    assert_eq!(loaded.net_parameters["CLK"], [row("Z0", "75")]);
    let repairs = loaded.take_load_repairs();
    assert_eq!(
        repairs,
        [
            SheetLoadRepair::NetParameterInvalid {
                net: "CLK".to_string(),
                name: " Z0".to_string(),
                value: "50".to_string(),
            },
            SheetLoadRepair::NetParameterInvalid {
                net: "EN".to_string(),
                name: "Pull".to_string(),
                value: "a\nb".to_string(),
            },
        ]
    );
}

/// Other sheet extras do not disturb the table.
#[test]
fn the_table_does_not_disturb_other_sheet_extras() {
    let mut sheet = sheet_with_parameters();
    sheet.title_block.insert("title".into(), "T".into());
    let again = load(&save(&sheet));
    assert_eq!(again.title_block, sheet.title_block);
    assert_eq!(again.net_parameters, sheet.net_parameters);
}
