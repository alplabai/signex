//! #2938: a BOM line's alternates are kept in order, refused edits change
//! nothing, and the list round-trips in the project file, skipped when empty.

use super::*;

const LINE: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-000000000001";
const ALT_A: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-00000000000a";
const ALT_B: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-00000000000b";

fn project() -> ProjectData {
    serde_json::from_str(r#"{"name":"P","dir":"","schematic_root":null,"pcb_file":null}"#)
        .expect("a project")
}

#[test]
fn alternates_are_added_in_order_moved_and_removed() {
    let mut data = project();
    data.add_bom_alternate(LINE, ALT_A).unwrap();
    data.add_bom_alternate(LINE, ALT_B).unwrap();
    assert_eq!(data.bom_alternates_of(LINE), [ALT_A, ALT_B]);
    data.move_bom_alternate(LINE, ALT_B, 1).unwrap();
    assert_eq!(data.bom_alternates_of(LINE), [ALT_B, ALT_A]);
    data.remove_bom_alternate(LINE, ALT_B).unwrap();
    assert_eq!(data.bom_alternates_of(LINE), [ALT_A]);
    data.remove_bom_alternate(LINE, ALT_A).unwrap();
    assert!(data.bom_alternates.is_empty(), "an emptied line is dropped");
}

#[test]
fn an_mpn_line_is_keyed_upper_cased() {
    let mut data = project();
    data.add_bom_alternate(" mpn: rc0603fr-0710kl ", ALT_A)
        .unwrap();
    assert_eq!(data.bom_alternates[0].line, "mpn:RC0603FR-0710KL");
    assert_eq!(data.bom_alternates_of("mpn:RC0603FR-0710KL"), [ALT_A]);
}

#[test]
fn a_refused_edit_changes_nothing_and_says_why() {
    let mut data = project();
    data.add_bom_alternate(LINE, ALT_A).unwrap();
    let before = data.bom_alternates.clone();
    let cases = [
        data.clone().add_bom_alternate(LINE, ALT_A),
        data.clone().add_bom_alternate(LINE, LINE),
        data.clone().add_bom_alternate("R1", ALT_B),
        data.clone().add_bom_alternate(LINE, "not-a-row"),
        data.clone().remove_bom_alternate(LINE, ALT_B),
        data.clone().move_bom_alternate(LINE, ALT_A, 2),
        data.clone().move_bom_alternate(LINE, ALT_A, 0),
    ];
    assert!(matches!(
        cases[0],
        Err(BomAlternateProblem::AlreadyListed { .. })
    ));
    assert!(matches!(cases[1], Err(BomAlternateProblem::OwnPart { .. })));
    assert!(matches!(cases[2], Err(BomAlternateProblem::BadLine(_))));
    assert!(matches!(cases[3], Err(BomAlternateProblem::BadRow(_))));
    assert!(matches!(
        cases[4],
        Err(BomAlternateProblem::NotListed { .. })
    ));
    assert!(matches!(
        cases[5],
        Err(BomAlternateProblem::NoPosition { count: 1, .. })
    ));
    assert!(matches!(
        cases[6],
        Err(BomAlternateProblem::NoPosition { .. })
    ));
    assert_eq!(data.bom_alternates, before);
}

#[test]
fn alternates_round_trip_in_the_project_file_and_are_skipped_when_empty() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("P.snxprj");
    let mut data = project();
    write_project(&path, &data).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(raw.get("bom_alternates").is_none(), "skipped when empty");

    data.add_bom_alternate(LINE, ALT_A).unwrap();
    data.add_bom_alternate(LINE, ALT_B).unwrap();
    write_project(&path, &data).unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        raw["bom_alternates"],
        serde_json::json!([{"line": LINE, "rows": [ALT_A, ALT_B]}])
    );
    assert_eq!(raw["format"], SNXPRJ_FORMAT_V1, "no format token change");
    let back = parse_project(&path).unwrap();
    assert_eq!(back.bom_alternates, data.bom_alternates);
}

fn cell(mpn: &str, distributor: &str) -> BomFixedCell {
    BomFixedCell {
        mpn: mpn.into(),
        distributor: distributor.into(),
        unknown: Default::default(),
    }
}

fn saved(path: &std::path::Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// #2793: a pick rule and a fixed cell round-trip, the project is then
/// `snxprj/1.8`, and each rule survives a reopen.
#[test]
fn a_pick_rule_and_a_fixed_cell_round_trip_in_the_project_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("P.snxprj");
    let mut data = project();
    data.add_bom_alternate(LINE, ALT_A).unwrap();
    for rule in [
        BomPickRule::CheapestInStock,
        BomPickRule::PreferredFirst,
        BomPickRule::Fixed,
    ] {
        if rule == BomPickRule::Fixed {
            data.fix_bom_cell(LINE, cell("GRM21BR71E106KA73L", "Mouser"))
                .unwrap();
        } else {
            data.set_bom_pick(LINE, rule).unwrap();
        }
        write_project(&path, &data).unwrap();
        let back = parse_project(&path).unwrap();
        assert_eq!(back.bom_alternates, data.bom_alternates, "{rule:?}");
        assert_eq!(back.bom_pick_of(LINE).0, rule);
    }
    let line = &saved(&path)["bom_alternates"][0];
    assert_eq!(line["pick"], "fixed");
    assert_eq!(
        line["fixed"],
        serde_json::json!({"mpn": "GRM21BR71E106KA73L", "distributor": "Mouser"})
    );
    assert_eq!(saved(&path)["format"], SNXPRJ_FORMAT_BOM_PICKS);
    assert_eq!(SNXPRJ_FORMAT_BOM_PICKS, "snxprj/1.8");
    // The cell is kept while another rule is on, for a return to Fixed.
    data.set_bom_pick(LINE, BomPickRule::CheapestInStock)
        .unwrap();
    assert_eq!(
        data.bom_pick_of(LINE).1,
        Some(&cell("GRM21BR71E106KA73L", "Mouser"))
    );
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_BOM_PICKS);
    // A Fixed rule with no cell is refused, and nothing changes.
    let mut bare = project();
    assert!(matches!(
        bare.set_bom_pick(LINE, BomPickRule::Fixed),
        Err(BomAlternateProblem::NoFixedCell(_))
    ));
    assert!(bare.bom_alternates.is_empty());
    assert!(matches!(
        bare.fix_bom_cell(LINE, cell(" ", "Mouser")),
        Err(BomAlternateProblem::BadCell)
    ));
    assert!(bare.bom_alternates.is_empty());
}

/// #2793: a project with no pick keeps its token and its bytes, and a rule
/// put back to the default writes the same bytes as before it was set.
#[test]
fn a_project_without_a_pick_saves_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("P.snxprj");
    let mut first = project();
    first.add_bom_alternate(LINE, ALT_A).unwrap();
    write_project(&path, &first).unwrap();
    // A saved project is one that was opened: `parse_project` fills `dir`
    // from the path and every save writes it, so the baseline is the bytes
    // of write, reopen, write.
    let mut data = parse_project(&path).unwrap();
    write_project(&path, &data).unwrap();
    let before = std::fs::read(&path).unwrap();
    let text = String::from_utf8(before.clone()).unwrap();
    assert!(
        !text.contains("\"pick\"") && !text.contains("\"fixed\""),
        "{text}"
    );
    assert_eq!(saved(&path)["format"], SNXPRJ_FORMAT_V1);
    write_project(&path, &parse_project(&path).unwrap()).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before, "a reopen and save");

    data.set_bom_pick(LINE, BomPickRule::CheapestInStock)
        .unwrap();
    assert!(data.holds_bom_picks());
    data.set_bom_pick(LINE, BomPickRule::PreferredFirst)
        .unwrap();
    assert!(!data.holds_bom_picks());
    write_project(&path, &data).unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "a rule set and unset"
    );

    // A pick-only line is dropped again when the default comes back.
    let mut other = project();
    other
        .set_bom_pick(LINE, BomPickRule::CheapestInStock)
        .unwrap();
    assert_eq!(other.bom_alternates.len(), 1);
    other
        .set_bom_pick(LINE, BomPickRule::PreferredFirst)
        .unwrap();
    assert!(other.bom_alternates.is_empty());
}

/// #2793: a `.snxprj` as the build before the picks saved it (a line with
/// rows, no pick, fixed cell or variants) reopens and saves the same bytes,
/// but for `dir`: the previous build wrote the folder (the fixture's
/// placeholder, the temp folder here), a save now writes `""` (#4049).
#[test]
fn a_project_saved_by_the_previous_build_reopens_and_saves_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("P.snxprj");
    let escaped = serde_json::to_string(&dir.path().display().to_string()).unwrap();
    let raw = include_str!("../../tests/fixtures/project/previous_build_bom_alternates.snxprj");
    let fixture = raw.replace("\"@DIR@\"", &escaped);
    std::fs::write(&path, &fixture).unwrap();
    write_project(&path, &parse_project(&path).unwrap()).unwrap();
    let expected = raw.replace("\"@DIR@\"", "\"\"");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
}

/// #2793: a build before the pick (which declares only `line` and `rows`)
/// keeps `pick` and `fixed` in the line's unknown-key bag and writes them
/// back.
#[test]
fn an_older_build_keeps_pick_and_fixed_as_unknown_keys() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct OlderLine {
        line: String,
        #[serde(default)]
        rows: Vec<String>,
        #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
        unknown: UnknownJson,
    }
    let mut data = project();
    data.add_bom_alternate(LINE, ALT_A).unwrap();
    data.fix_bom_cell(LINE, cell("RC0402FR-0710KL", "LCSC"))
        .unwrap();
    let written = serde_json::to_value(&data.bom_alternates).unwrap();
    let older: Vec<OlderLine> = serde_json::from_value(written.clone()).unwrap();
    assert_eq!(
        older[0].unknown.get("pick"),
        Some(&serde_json::json!("fixed"))
    );
    assert_eq!(
        older[0].unknown.get("fixed"),
        Some(&serde_json::json!({"mpn": "RC0402FR-0710KL", "distributor": "LCSC"}))
    );
    assert_eq!(
        serde_json::to_value(&older).unwrap(),
        written,
        "written back whole"
    );
}

/// #2793: a Fixed cell stays saved with its line whatever happens to the
/// alternates; taking the last alternate off does not drop it.
#[test]
fn a_fixed_cell_is_never_dropped_with_the_last_alternate() {
    let mut data = project();
    data.add_bom_alternate(LINE, ALT_A).unwrap();
    data.fix_bom_cell(LINE, cell("OLD-MPN", "Gone Distributor"))
        .unwrap();
    data.remove_bom_alternate(LINE, ALT_A).unwrap();
    assert_eq!(data.bom_alternates.len(), 1, "the pick keeps the line");
    assert_eq!(data.bom_pick_of(LINE).0, BomPickRule::Fixed);
    assert_eq!(
        data.bom_pick_of(LINE).1,
        Some(&cell("OLD-MPN", "Gone Distributor"))
    );
    assert!(data.bom_alternates_of(LINE).is_empty());
}

/// #2793, item 8: a pick in a variant writes only that variant's override,
/// which starts as a copy of the line's own; the base is untouched.
#[test]
fn picking_in_a_variant_writes_only_that_variants_override() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("P.snxprj");
    let mut data = project();
    data.variant_definitions.push("Lite".into());
    data.add_bom_alternate(LINE, ALT_A).unwrap();
    data.fix_bom_cell_in(Some("Lite"), LINE, cell("A-1", "LCSC"))
        .unwrap();
    let base = &data.bom_alternates[0];
    assert!(base.pick.is_default() && base.fixed.is_none(), "{base:?}");
    assert_eq!(base.rows, [ALT_A]);
    let lite = &base.variants["Lite"];
    assert_eq!(lite.rows, [ALT_A], "a copy of the line's rows");
    assert_eq!(lite.pick, BomPickRule::Fixed);
    assert_eq!(data.bom_pick_in(Some("Lite"), LINE).0, BomPickRule::Fixed);
    assert_eq!(
        data.bom_pick_in(Some("Other"), LINE).0,
        BomPickRule::default()
    );
    assert_eq!(data.bom_pick_of(LINE).0, BomPickRule::default());
    // Base is no variant: it writes the line's own.
    data.set_bom_pick_in(Some("Base"), LINE, BomPickRule::CheapestInStock)
        .unwrap();
    assert_eq!(data.bom_pick_of(LINE).0, BomPickRule::CheapestInStock);
    // The rows of a variant move and shrink on their own.
    data.add_bom_alternate_in(Some("Lite"), LINE, ALT_B)
        .unwrap();
    assert_eq!(data.bom_alternates_in(Some("Lite"), LINE), [ALT_A, ALT_B]);
    assert_eq!(data.bom_alternates_of(LINE), [ALT_A]);
    data.move_bom_alternate_in(Some("Lite"), LINE, ALT_B, 1)
        .unwrap();
    assert_eq!(data.bom_alternates_in(Some("Lite"), LINE), [ALT_B, ALT_A]);
    data.remove_bom_alternate_in(Some("Lite"), LINE, ALT_A)
        .unwrap();
    assert_eq!(data.bom_alternates_in(Some("Lite"), LINE), [ALT_B]);
    assert_eq!(data.bom_alternates_of(LINE), [ALT_A]);
    // A refused edit creates no override.
    let mut fresh = project();
    assert!(matches!(
        fresh.set_bom_pick_in(Some("Lite"), LINE, BomPickRule::Fixed),
        Err(BomAlternateProblem::NoFixedCell(_))
    ));
    assert!(matches!(
        fresh.fix_bom_cell_in(Some("\u{7}"), LINE, cell("A", "B")),
        Err(BomAlternateProblem::BadVariant(_))
    ));
    assert!(fresh.bom_alternates.is_empty());

    write_project(&path, &data).unwrap();
    assert_eq!(saved(&path)["format"], SNXPRJ_FORMAT_BOM_PICKS);
    let back = parse_project(&path).unwrap();
    assert_eq!(back.bom_alternates, data.bom_alternates, "a reopen");
    // An override alone holds the token and the line.
    let mut only = project();
    only.fix_bom_cell_in(Some("Lite"), LINE, cell("A-1", "LCSC"))
        .unwrap();
    assert!(only.holds_bom_picks());
    assert_eq!(snxprj_token(&only), SNXPRJ_FORMAT_BOM_PICKS);
}

/// #2793: the rule a variant already has, with no override, changes nothing.
#[test]
fn the_rule_a_variant_already_has_writes_no_override() {
    let mut data = project();
    data.set_bom_pick_in(Some("Lite"), LINE, BomPickRule::PreferredFirst)
        .unwrap();
    assert!(data.bom_alternates.is_empty(), "no empty entry");
    assert!(!data.holds_bom_picks());
    // A line on another rule: the default is a change for the variant.
    data.set_bom_pick(LINE, BomPickRule::CheapestInStock)
        .unwrap();
    data.set_bom_pick_in(Some("Lite"), LINE, BomPickRule::CheapestInStock)
        .unwrap();
    assert!(data.bom_alternates[0].variants.is_empty());
    data.set_bom_pick_in(Some("Lite"), LINE, BomPickRule::PreferredFirst)
        .unwrap();
    assert_eq!(
        data.bom_pick_in(Some("Lite"), LINE).0,
        BomPickRule::PreferredFirst
    );
    assert_eq!(data.bom_pick_of(LINE).0, BomPickRule::CheapestInStock);
}

/// #2793: an override is found by its exact name, so the stale list agrees
/// with the lookup.
#[test]
fn a_variant_name_in_another_case_is_stale() {
    let mut data = project();
    data.variant_definitions.push("lite".into());
    data.fix_bom_cell_in(Some("Lite"), LINE, cell("A-1", "LCSC"))
        .unwrap();
    assert_eq!(
        data.stale_bom_variants(),
        vec![(LINE.to_string(), "Lite".to_string())]
    );
    assert_eq!(
        data.bom_pick_in(Some("lite"), LINE).0,
        BomPickRule::default()
    );
}

/// #3756: a moved variant override never lists the new key as its own
/// alternate, whether `to` had no entry or had one without that override.
#[test]
fn moving_a_list_drops_the_new_key_from_moved_overrides() {
    let (from, to) = (LINE, ALT_B);
    for target_has_entry in [false, true] {
        let mut data = project();
        if target_has_entry {
            data.add_bom_alternate(to, ALT_A).unwrap();
        }
        data.add_bom_alternate_in(Some("Lite"), from, ALT_B)
            .unwrap();
        data.add_bom_alternate_in(Some("Lite"), from, ALT_A)
            .unwrap();
        data.move_bom_list(from, to).unwrap();
        assert_eq!(data.bom_alternates.len(), 1);
        let kept = &data.bom_alternates[0];
        assert_eq!(kept.line, to);
        assert_eq!(
            kept.variants["Lite"].rows,
            [ALT_A],
            "target_has_entry {target_has_entry}"
        );
    }
}

/// #2793: a Fixed list moved onto a line with the default rule brings its
/// cell; two overrides of one variant merge their rows.
#[test]
fn moving_a_list_takes_the_fixed_cell_with_the_pick_and_merges_overrides() {
    let to = "mpn:B-1";
    let from = "mpn:A-1";
    let mut data = project();
    data.add_bom_alternate(to, ALT_A).unwrap();
    data.fix_bom_cell_in(None, to, cell("OLD", "LCSC")).unwrap();
    data.set_bom_pick(to, BomPickRule::PreferredFirst).unwrap();
    data.fix_bom_cell(from, cell("A-1", "Mouser")).unwrap();
    let alt_c = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-00000000000c";
    data.add_bom_alternate_in(Some("Lite"), to, alt_c).unwrap();
    data.add_bom_alternate_in(Some("Lite"), from, ALT_B)
        .unwrap();
    data.move_bom_list(from, to).unwrap();
    assert_eq!(data.bom_alternates.len(), 1);
    let kept = &data.bom_alternates[0];
    assert_eq!(kept.pick, BomPickRule::Fixed);
    assert_eq!(kept.fixed, Some(cell("A-1", "Mouser")), "from's cell");
    assert_eq!(kept.variants["Lite"].rows, [ALT_A, alt_c, ALT_B], "merged");
}

/// #2793: a rule `to` has keeps its own cell.
#[test]
fn moving_a_list_keeps_the_rule_and_cell_the_target_has() {
    let (from, to) = ("mpn:A-1", "mpn:B-1");
    let mut data = project();
    data.fix_bom_cell(to, cell("OWN", "LCSC")).unwrap();
    data.fix_bom_cell(from, cell("A-1", "Mouser")).unwrap();
    data.move_bom_list(from, to).unwrap();
    assert_eq!(data.bom_alternates[0].fixed, Some(cell("OWN", "LCSC")));
}

/// #2793: a project with no override writes no `variants` key.
#[test]
fn a_line_without_an_override_writes_no_variants_key() {
    let mut data = project();
    data.add_bom_alternate(LINE, ALT_A).unwrap();
    data.set_bom_pick(LINE, BomPickRule::CheapestInStock)
        .unwrap();
    let written = serde_json::to_value(&data.bom_alternates).unwrap();
    assert!(written[0].get("variants").is_none(), "{written}");
}

/// #2793: a build before the override keeps `variants` as an unknown key.
#[test]
fn an_older_build_keeps_a_variant_override_as_an_unknown_key() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct OlderLine {
        line: String,
        #[serde(default)]
        rows: Vec<String>,
        #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
        unknown: UnknownJson,
    }
    let mut data = project();
    data.fix_bom_cell_in(Some("Lite"), LINE, cell("A-1", "LCSC"))
        .unwrap();
    let written = serde_json::to_value(&data.bom_alternates).unwrap();
    let older: Vec<OlderLine> = serde_json::from_value(written.clone()).unwrap();
    assert!(older[0].unknown.get("variants").is_some());
    assert_eq!(serde_json::to_value(&older).unwrap(), written);
}

/// #2793: an override of a variant the project no longer has stays saved,
/// is listed as stale for the warning, and survives a save.
#[test]
fn an_override_of_a_removed_variant_is_kept_and_listed_as_stale() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("P.snxprj");
    let mut data = project();
    data.variant_definitions.push("Lite".into());
    data.fix_bom_cell_in(Some("Lite"), LINE, cell("A-1", "LCSC"))
        .unwrap();
    assert!(data.stale_bom_variants().is_empty());
    data.variant_definitions.clear();
    assert_eq!(
        data.stale_bom_variants(),
        vec![(LINE.to_string(), "Lite".to_string())]
    );
    write_project(&path, &data).unwrap();
    let back = parse_project(&path).unwrap();
    assert_eq!(back.bom_alternates, data.bom_alternates);
    assert_eq!(back.stale_bom_variants().len(), 1);
}

/// A key a newer build wrote on a line is kept through a load and a save.
#[test]
fn an_unknown_key_on_a_line_survives_a_round_trip() {
    let text = format!(
        r#"{{"format":"{SNXPRJ_FORMAT_V1}","name":"P","dir":"","schematic_root":null,"pcb_file":null,
        "bom_alternates":[{{"line":"{LINE}","rows":["{ALT_A}"],"note":"from the buyer"}}]}}"#
    );
    let path = std::path::Path::new("P.snxprj");
    let data = parse_project_bytes(path, text.as_bytes(), |_| false).expect("the project opens");
    assert_eq!(data.bom_alternates_of(LINE), [ALT_A]);
    let written: serde_json::Value =
        serde_json::from_slice(&encode_project(&data).unwrap()).unwrap();
    assert_eq!(written["bom_alternates"][0]["note"], "from the buyer");
    assert_eq!(written["bom_alternates"][0]["rows"][0], ALT_A);
}

/// A `bom_alternates` value this build cannot read does not refuse the
/// project: it is kept as written for the next save, and edits of the
/// alternates are refused rather than write a second one over it.
#[test]
fn a_malformed_alternates_value_still_opens_the_project_and_is_kept() {
    let text = format!(
        r#"{{"format":"{SNXPRJ_FORMAT_V1}","name":"P","dir":"","schematic_root":null,"pcb_file":null,
        "bom_alternates":{{"not":"a list"}}}}"#
    );
    let path = std::path::Path::new("P.snxprj");
    let mut data =
        parse_project_bytes(path, text.as_bytes(), |_| false).expect("the project opens");
    assert!(data.bom_alternates.is_empty());
    assert!(data.has_unreadable_bom_alternates());
    assert_eq!(
        data.add_bom_alternate(LINE, ALT_A),
        Err(BomAlternateProblem::Unreadable)
    );
    let written: serde_json::Value =
        serde_json::from_slice(&encode_project(&data).unwrap()).unwrap();
    assert_eq!(
        written["bom_alternates"],
        serde_json::json!({"not": "a list"}),
        "kept as written"
    );
}

fn bom_project_bytes(lines: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "format": SNXPRJ_FORMAT_BOM_PICKS,
        "name": "P",
        "dir": "",
        "schematic_root": null,
        "pcb_file": null,
        "bom_alternates": lines,
    }))
    .unwrap()
}

fn parsed(bytes: &[u8]) -> ProjectData {
    parse_project_bytes(std::path::Path::new("P.snxprj"), bytes, |_| false)
        .expect("the project opens")
}

/// #3622: a key a newer build wrote on a variant override or on a fixed
/// cell, in the line or in an override, is kept through a load and a save.
#[test]
fn unknown_keys_on_an_override_and_a_fixed_cell_survive_a_round_trip() {
    let first = parsed(&bom_project_bytes(serde_json::json!([{
        "line": LINE,
        "rows": [ALT_A],
        "pick": "fixed",
        "fixed": {"mpn": "A-1", "distributor": "LCSC", "buyer_note": "checked"},
        "variants": {"Lite": {
            "rows": [ALT_B],
            "pick": "fixed",
            "approved_by": "ops",
            "fixed": {"mpn": "B-1", "distributor": "Mouser", "lead_days": 12},
        }},
    }])));
    let line = &first.bom_alternates[0];
    let own = line.fixed.as_ref().unwrap();
    assert_eq!(
        own.unknown.get("buyer_note"),
        Some(&serde_json::json!("checked"))
    );
    let lite = &line.variants["Lite"];
    assert_eq!(
        lite.unknown.get("approved_by"),
        Some(&serde_json::json!("ops"))
    );
    let lite_cell = lite.fixed.as_ref().unwrap();
    assert_eq!(
        lite_cell.unknown.get("lead_days"),
        Some(&serde_json::json!(12))
    );

    let saved = encode_project(&first).unwrap();
    let written: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    let line = &written["bom_alternates"][0];
    assert_eq!(line["fixed"]["buyer_note"], "checked");
    assert_eq!(line["variants"]["Lite"]["approved_by"], "ops");
    assert_eq!(line["variants"]["Lite"]["fixed"]["lead_days"], 12);
    assert_eq!(
        encode_project(&parsed(&saved)).unwrap(),
        saved,
        "a reopen and save writes the same bytes"
    );
}

/// #3622: with no unknown key on an override or a cell, they write the keys
/// they wrote before and no more, and a reopen saves the same bytes.
#[test]
fn an_override_and_a_fixed_cell_without_unknown_keys_save_as_before() {
    let mut data = project();
    data.add_bom_alternate(LINE, ALT_A).unwrap();
    data.fix_bom_cell(LINE, cell("A-1", "LCSC")).unwrap();
    data.fix_bom_cell_in(Some("Lite"), LINE, cell("B-1", "Mouser"))
        .unwrap();
    let saved = encode_project(&data).unwrap();
    let written: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    let line = &written["bom_alternates"][0];
    assert_eq!(
        line["fixed"],
        serde_json::json!({"mpn": "A-1", "distributor": "LCSC"})
    );
    assert_eq!(
        line["variants"]["Lite"],
        serde_json::json!({
            "rows": [ALT_A],
            "pick": "fixed",
            "fixed": {"mpn": "B-1", "distributor": "Mouser"},
        })
    );
    assert_eq!(encode_project(&parsed(&saved)).unwrap(), saved);
}

/// #3622: two overrides of one variant, and the cells they hold, that meet
/// in a move keep the unknown keys of both; where both name a key, the
/// target's value stays.
#[test]
fn moving_a_list_keeps_the_unknown_keys_of_both_overrides_and_cells() {
    let (from, to) = ("mpn:A-1", "mpn:B-1");
    let mut data = parsed(&bom_project_bytes(serde_json::json!([
        {
            "line": to,
            "pick": "cheapest_in_stock",
            "fixed": {"mpn": "OWN", "distributor": "LCSC", "own_key": 1, "both": "to"},
            "variants": {"Lite": {
                "rows": [ALT_A],
                "to_key": true,
                "both": "to",
                "fixed": {"mpn": "OWN-L", "distributor": "LCSC", "own_cell_key": 1},
            }},
        },
        {
            "line": from,
            "fixed": {"mpn": "A-1", "distributor": "Mouser", "moved_key": 2, "both": "from"},
            "variants": {"Lite": {
                "rows": [ALT_B],
                "pick": "fixed",
                "from_key": true,
                "both": "from",
                "fixed": {"mpn": "A-L", "distributor": "Mouser", "moved_cell_key": 2},
            }},
        },
    ])));
    data.move_bom_list(from, to).unwrap();
    assert_eq!(data.bom_alternates.len(), 1);
    let kept = &data.bom_alternates[0];

    let cell = kept.fixed.as_ref().unwrap();
    assert_eq!(cell.mpn, "OWN", "the target's cell stays");
    assert_eq!(cell.unknown.get("own_key"), Some(&serde_json::json!(1)));
    assert_eq!(cell.unknown.get("moved_key"), Some(&serde_json::json!(2)));
    assert_eq!(cell.unknown.get("both"), Some(&serde_json::json!("to")));

    let lite = &kept.variants["Lite"];
    assert_eq!(lite.unknown.get("to_key"), Some(&serde_json::json!(true)));
    assert_eq!(lite.unknown.get("from_key"), Some(&serde_json::json!(true)));
    assert_eq!(lite.unknown.get("both"), Some(&serde_json::json!("to")));
    // The override had the default rule, so it takes the moved Fixed cell
    // and keeps the keys of the cell it replaces.
    assert_eq!(lite.pick, BomPickRule::Fixed);
    let lite_cell = lite.fixed.as_ref().unwrap();
    assert_eq!(lite_cell.mpn, "A-L");
    assert_eq!(
        lite_cell.unknown.get("moved_cell_key"),
        Some(&serde_json::json!(2))
    );
    assert_eq!(
        lite_cell.unknown.get("own_cell_key"),
        Some(&serde_json::json!(1))
    );
}
