//! #3715 (Caner, 2026-12-09): BOM Studio's three settings are saved with
//! the project. A line's own overage is the `overage` of its
//! `bom_alternates` entry, a `refs:` line keeps nothing else; the project's
//! overage and the Build quantity are top-level keys. Each is written only
//! when set or not the default, makes the project `snxprj/1.8`, and
//! round-trips; an unknown key beside them survives.

use super::*;

const LINE: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-000000000001";
const ALT_A: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-00000000000a";
const REFS: &str = "refs:R1,R2";

fn project() -> ProjectData {
    serde_json::from_str(r#"{"name":"P","dir":"","schematic_root":null,"pcb_file":null}"#)
        .expect("a project")
}

fn written(data: &ProjectData) -> serde_json::Value {
    serde_json::from_slice(&encode_project(data).expect("encodes")).expect("json")
}

fn reread(data: &ProjectData) -> ProjectData {
    let bytes = encode_project(data).expect("encodes");
    parse_project_bytes(std::path::Path::new("P.snxprj"), &bytes, |_| false)
        .expect("the project opens")
}

#[test]
fn a_line_overage_round_trips_and_makes_the_project_1_8() {
    let mut data = project();
    data.set_bom_line_overage(LINE, Some(500)).unwrap();
    assert_eq!(data.bom_line_overage(LINE), Some(500));
    let json = written(&data);
    assert_eq!(json["bom_alternates"][0]["line"], LINE);
    assert_eq!(json["bom_alternates"][0]["overage"], 500);
    assert_eq!(json["format"], SNXPRJ_FORMAT_BOM_PICKS);
    let back = reread(&data);
    assert_eq!(back.bom_line_overage(LINE), Some(500));
    assert_eq!(back.bom_alternates, data.bom_alternates);
    // None is an overage of its own, not the project's.
    data.set_bom_line_overage(LINE, Some(0)).unwrap();
    assert_eq!(reread(&data).bom_line_overage(LINE), Some(0));
}

#[test]
fn a_line_without_an_overage_writes_no_overage_key() {
    let mut data = project();
    data.add_bom_alternate(LINE, ALT_A).unwrap();
    data.set_bom_line_overage(LINE, Some(300)).unwrap();
    data.set_bom_line_overage(LINE, None).unwrap();
    let json = written(&data);
    assert!(json["bom_alternates"][0].get("overage").is_none());
    assert_eq!(json["format"], SNXPRJ_FORMAT_V1, "nothing needs 1.8");
    assert_eq!(data.bom_alternates_of(LINE), [ALT_A], "the alternates stay");
    // An entry that held only the overage is dropped with it.
    let mut lone = project();
    lone.set_bom_line_overage(LINE, Some(300)).unwrap();
    lone.set_bom_line_overage(LINE, None).unwrap();
    assert!(lone.bom_alternates.is_empty());
    assert!(lone.bom_line_overages().is_empty());
}

#[test]
fn an_mpn_line_overage_is_keyed_as_its_alternates_are() {
    let mut data = project();
    data.set_bom_line_overage(" mpn: p-1 ", Some(800)).unwrap();
    assert_eq!(data.bom_alternates[0].line, "mpn:P-1");
    assert_eq!(
        data.bom_line_overages(),
        std::collections::BTreeMap::from([("mpn:P-1".to_string(), 800)])
    );
}

#[test]
fn a_refs_line_keeps_only_an_overage_and_round_trips() {
    let mut data = project();
    data.set_bom_line_overage(REFS, Some(1000)).unwrap();
    assert_eq!(data.bom_line_overage(REFS), Some(1000));
    let back = reread(&data);
    assert_eq!(back.bom_line_overage(REFS), Some(1000));
    assert_eq!(written(&data)["bom_alternates"][0]["line"], REFS);
    // A pick rule, a fixed cell or an alternate under a `refs:` key is
    // still refused, with the overage already there.
    let before = data.bom_alternates.clone();
    assert!(matches!(
        data.set_bom_pick(REFS, BomPickRule::CheapestInStock),
        Err(BomAlternateProblem::BadLine(_))
    ));
    assert!(matches!(
        data.add_bom_alternate(REFS, ALT_A),
        Err(BomAlternateProblem::BadLine(_))
    ));
    assert!(matches!(
        data.fix_bom_cell(
            REFS,
            BomFixedCell {
                mpn: "A-1".into(),
                distributor: "Mouser".into(),
                unknown: Default::default(),
            }
        ),
        Err(BomAlternateProblem::BadLine(_))
    ));
    assert_eq!(data.bom_alternates, before);
}

#[test]
fn a_line_overage_key_that_is_none_or_out_of_range_is_refused() {
    let mut data = project();
    for line in ["R1", "refs:", "refs: ", "mpn:", "refs:R1\u{7}"] {
        assert!(
            matches!(
                data.set_bom_line_overage(line, Some(100)),
                Err(BomAlternateProblem::BadLine(_))
            ),
            "{line:?}"
        );
    }
    assert_eq!(
        data.set_bom_line_overage(LINE, Some(MAX_BOM_OVERAGE + 1)),
        Err(BomAlternateProblem::BadOverage(MAX_BOM_OVERAGE + 1))
    );
    assert!(data.bom_alternates.is_empty());
    assert_eq!(bom_overage_line_key(" refs:C1,C2 ").unwrap(), "refs:C1,C2");
    assert_eq!(bom_overage_line_key("mpn:x").unwrap(), "mpn:X");
}

#[test]
fn moving_a_list_takes_the_overage_the_target_lacks() {
    let mut data = project();
    data.set_bom_line_overage("mpn:OLD", Some(700)).unwrap();
    data.move_bom_list("mpn:OLD", "mpn:NEW").unwrap();
    assert_eq!(data.bom_line_overage("mpn:NEW"), Some(700));
    assert_eq!(data.bom_line_overage("mpn:OLD"), None);
    // A target with its own keeps it.
    data.set_bom_line_overage("mpn:A", Some(100)).unwrap();
    data.set_bom_line_overage("mpn:B", Some(900)).unwrap();
    data.move_bom_list("mpn:A", "mpn:B").unwrap();
    assert_eq!(data.bom_line_overage("mpn:B"), Some(900));
}

#[test]
fn the_project_overage_and_build_quantity_round_trip_and_make_the_project_1_8() {
    let mut data = project();
    data.set_bom_overage(350).unwrap();
    data.set_bom_build_quantity(250).unwrap();
    let json = written(&data);
    assert_eq!(json[BOM_OVERAGE_KEY], 350);
    assert_eq!(json[BOM_BUILD_QUANTITY_KEY], 250);
    assert_eq!(json["format"], SNXPRJ_FORMAT_BOM_PICKS);
    let back = reread(&data);
    assert_eq!(back.bom_overage(), 350);
    assert_eq!(back.bom_build_quantity(), 250);
    assert!(back.holds_bom_overage() && back.holds_bom_build_quantity());
    // Each alone is enough for 1.8.
    let mut overage = project();
    overage.set_bom_overage(0).unwrap();
    assert_eq!(snxprj_token(&overage), SNXPRJ_FORMAT_BOM_PICKS);
    let mut boards = project();
    boards.set_bom_build_quantity(2).unwrap();
    assert_eq!(snxprj_token(&boards), SNXPRJ_FORMAT_BOM_PICKS);
}

#[test]
fn the_defaults_are_not_written() {
    let mut data = project();
    assert_eq!(data.bom_overage(), DEFAULT_BOM_OVERAGE);
    assert_eq!(data.bom_build_quantity(), DEFAULT_BOM_BUILD_QUANTITY);
    let untouched = encode_project(&data).unwrap();
    data.set_bom_overage(500).unwrap();
    data.set_bom_build_quantity(10).unwrap();
    data.set_bom_overage(DEFAULT_BOM_OVERAGE).unwrap();
    data.set_bom_build_quantity(DEFAULT_BOM_BUILD_QUANTITY)
        .unwrap();
    assert!(!data.holds_bom_settings());
    assert_eq!(encode_project(&data).unwrap(), untouched, "byte for byte");
    let json = written(&data);
    assert!(json.get(BOM_OVERAGE_KEY).is_none());
    assert!(json.get(BOM_BUILD_QUANTITY_KEY).is_none());
    assert_eq!(json["format"], SNXPRJ_FORMAT_V1);
}

#[test]
fn an_overage_or_quantity_out_of_range_is_refused() {
    let mut data = project();
    assert_eq!(
        data.set_bom_overage(MAX_BOM_OVERAGE + 1),
        Err(BomAlternateProblem::BadOverage(MAX_BOM_OVERAGE + 1))
    );
    assert_eq!(
        data.set_bom_build_quantity(0),
        Err(BomAlternateProblem::BadBuildQuantity)
    );
    assert!(!data.holds_bom_settings());
}

#[test]
fn an_unknown_key_beside_the_settings_survives() {
    let text = format!(
        r#"{{"format":"{SNXPRJ_FORMAT_BOM_PICKS}","name":"P","dir":"","schematic_root":null,
        "pcb_file":null,"bom_overage":450,"bom_build_quantity":12,"bom_currency":"EUR",
        "bom_alternates":[{{"line":"{REFS}","overage":50,"note":"from the buyer"}}]}}"#
    );
    let data = parse_project_bytes(std::path::Path::new("P.snxprj"), text.as_bytes(), |_| false)
        .expect("the project opens");
    assert_eq!(data.bom_overage(), 450);
    assert_eq!(data.bom_build_quantity(), 12);
    assert_eq!(data.bom_line_overage(REFS), Some(50));
    let json = written(&data);
    assert_eq!(json["bom_currency"], "EUR");
    assert_eq!(json["bom_alternates"][0]["note"], "from the buyer");
    assert_eq!(json[BOM_OVERAGE_KEY], 450);
    assert_eq!(json[BOM_BUILD_QUANTITY_KEY], 12);
}

#[test]
fn a_value_this_build_cannot_read_is_kept_and_not_edited_over() {
    let text = r#"{"format":"snxprj/1.8","name":"P","dir":"","schematic_root":null,
        "pcb_file":null,"bom_overage":"much","bom_build_quantity":{"per":"panel"}}"#;
    let mut data =
        parse_project_bytes(std::path::Path::new("P.snxprj"), text.as_bytes(), |_| false)
            .expect("the project opens");
    assert_eq!(data.bom_overage(), DEFAULT_BOM_OVERAGE);
    assert_eq!(data.bom_build_quantity(), DEFAULT_BOM_BUILD_QUANTITY);
    assert!(data.holds_bom_overage() && data.holds_bom_build_quantity());
    assert_eq!(
        data.set_bom_overage(300),
        Err(BomAlternateProblem::UnreadableSetting(BOM_OVERAGE_KEY))
    );
    assert_eq!(
        data.set_bom_build_quantity(3),
        Err(BomAlternateProblem::UnreadableSetting(
            BOM_BUILD_QUANTITY_KEY
        ))
    );
    let json = written(&data);
    assert_eq!(json[BOM_OVERAGE_KEY], "much");
    assert_eq!(
        json[BOM_BUILD_QUANTITY_KEY],
        serde_json::json!({"per": "panel"})
    );
}

#[test]
fn the_raw_settings_restore_what_was_stored() {
    let mut data = project();
    data.set_bom_overage(400).unwrap();
    let before = data.bom_settings_raw();
    data.set_bom_overage(DEFAULT_BOM_OVERAGE).unwrap();
    data.set_bom_build_quantity(5).unwrap();
    assert_ne!(data.bom_settings_raw(), before);
    data.restore_bom_settings_raw(before.clone());
    assert_eq!(data.bom_settings_raw(), before);
    assert_eq!(data.bom_overage(), 400);
    assert_eq!(data.bom_build_quantity(), DEFAULT_BOM_BUILD_QUANTITY);
}

/// An entry holding only an overage holds data but is no approved list;
/// one with alternates or a rule is a list whatever its overage.
#[test]
fn an_overage_alone_is_no_approved_list() {
    let mut data = project();
    data.set_bom_line_overage(LINE, Some(500)).unwrap();
    let entry = &data.bom_alternates[0];
    assert!(entry.holds_data());
    assert!(!entry.holds_list());
    data.add_bom_alternate(LINE, ALT_A).unwrap();
    assert!(data.bom_alternates[0].holds_list());
    let mut ruled = project();
    ruled
        .set_bom_pick(LINE, BomPickRule::CheapestInStock)
        .unwrap();
    assert!(ruled.bom_alternates[0].holds_list());
}

/// A line's `overage` this build cannot read (a fraction from a hand edit or
/// a merge, a value over 100 %) reads as no override and is kept as
/// written; every other line, list and rule stays readable, and an edit of
/// that line's overage replaces it.
#[test]
fn a_line_overage_this_build_cannot_read_is_kept_and_the_rest_stays_readable() {
    for odd in [serde_json::json!(2.5), serde_json::json!(20000)] {
        let text = serde_json::json!({
            "format": SNXPRJ_FORMAT_BOM_PICKS,
            "name": "P", "dir": "", "schematic_root": null, "pcb_file": null,
            "bom_alternates": [
                { "line": LINE, "rows": [ALT_A], "pick": "cheapest_in_stock" },
                { "line": REFS, "overage": odd.clone() },
            ],
        })
        .to_string();
        let data =
            parse_project_bytes(std::path::Path::new("P.snxprj"), text.as_bytes(), |_| false)
                .expect("the project opens");
        assert!(!data.has_unreadable_bom_alternates(), "{odd}");
        assert_eq!(data.bom_alternates_of(LINE), [ALT_A]);
        assert_eq!(data.bom_pick_of(LINE).0, BomPickRule::CheapestInStock);
        assert_eq!(data.bom_line_overage(REFS), None, "{odd} reads as none");
        assert!(data.bom_line_overages().is_empty());
        let bytes = encode_project(&data).unwrap();
        assert_eq!(written(&reread(&data)), written(&data));
        assert_eq!(
            encode_project(&reread(&data)).unwrap(),
            bytes,
            "byte for byte"
        );
        assert_eq!(written(&data)["bom_alternates"][1]["overage"], odd);
        assert_eq!(written(&data)["format"], SNXPRJ_FORMAT_BOM_PICKS);
        let mut edited = data;
        edited.set_bom_line_overage(REFS, Some(300)).unwrap();
        assert_eq!(edited.bom_line_overage(REFS), Some(300));
        assert_eq!(written(&edited)["bom_alternates"][1]["overage"], 300);
    }
}
