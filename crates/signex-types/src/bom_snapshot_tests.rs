use super::*;

const GOLDEN: &str = include_str!("../tests/fixtures/bom_snapshot/golden.snxbom");

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn layout() -> SnapshotLayout {
    SnapshotLayout {
        columns: strings(&["index", "designators", "mpn"]),
        visible: strings(&["index", "mpn"]),
        sort_column: "designators".into(),
        sort_descending: false,
        filter: SnapshotFilter::All,
        text: String::new(),
        mode: SnapshotMode::Chosen,
    }
}

fn capacitors() -> SnapshotLine {
    SnapshotLine {
        id: "100n|C_0603".into(),
        value: "100n".into(),
        footprint: "C_0603".into(),
        designators: strings(&["C1", "C2"]),
        per_board: 2,
        overage_basis_points: Some(500),
        approved: vec![
            ApprovedMpn {
                mpn: "GRM188R71H104KA93D".into(),
                preferred: true,
            },
            ApprovedMpn {
                mpn: "CL10B104KB8NNNC".into(),
                preferred: false,
            },
        ],
        pick: SnapshotPickRule::PreferredFirst,
        offer: Some(SnapshotOffer {
            distributor: "Mouser".into(),
            supplier_pn: Some("81-GRM188R71H104KA3D".into()),
            unit_price_micros: 1200,
            break_qty: 100,
            stock: Some(50_000),
            age: Some("2 h".into()),
            unknown: UnknownJson::default(),
        }),
        issues: vec![],
        unknown: UnknownJson::default(),
    }
}

fn resistor() -> SnapshotLine {
    SnapshotLine {
        id: "10k|R_0603".into(),
        value: "10k".into(),
        footprint: "R_0603".into(),
        designators: strings(&["R1"]),
        per_board: 1,
        overage_basis_points: None,
        approved: vec![ApprovedMpn {
            mpn: "RC0603FR-0710KL".into(),
            preferred: false,
        }],
        pick: SnapshotPickRule::Fixed {
            mpn: "RC0603FR-0710KL".into(),
            distributor: "Digi-Key".into(),
        },
        offer: None,
        issues: vec![SnapshotIssue::NoPrice],
        unknown: UnknownJson::default(),
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        project: SnapshotProject {
            name: "Power Board".into(),
            path: "power.snxprj".into(),
        },
        variant: Some("Industrial".into()),
        build_qty: 100,
        overage_basis_points: 200,
        currency: Some("EUR".into()),
        taken_at: "2026-12-06T09:30:00Z".into(),
        price_cache_at: Some("2026-12-06T08:15:00Z".into()),
        layout: layout(),
        lines: vec![capacitors(), resistor()],
        unknown: UnknownJson::default(),
    }
}

#[test]
fn encode_matches_the_golden_text_byte_for_byte() {
    assert_eq!(encode(&snapshot()), GOLDEN);
}

#[test]
fn a_full_snapshot_round_trips() {
    let text = encode(&snapshot());
    let read = decode(&text).unwrap();
    assert_eq!(read, snapshot());
    assert_eq!(encode(&read), text);
}

#[test]
fn the_golden_text_reads_back_as_the_snapshot() {
    assert_eq!(decode(GOLDEN).unwrap(), snapshot());
}

#[test]
fn a_compare_mode_snapshot_with_the_other_rules_round_trips() {
    let mut s = snapshot();
    s.layout.mode = SnapshotMode::Compare;
    s.layout.filter = SnapshotFilter::Issues;
    s.layout.sort_descending = true;
    s.layout.text = "0603".into();
    s.variant = None;
    s.currency = None;
    s.price_cache_at = None;
    s.lines[0].pick = SnapshotPickRule::CheapestInStock;
    s.lines[0].issues = vec![SnapshotIssue::NoMpn, SnapshotIssue::ShortStock];
    let text = encode(&s);
    assert_eq!(decode(&text).unwrap(), s);
}

#[test]
fn an_empty_project_round_trips() {
    let mut s = snapshot();
    s.lines.clear();
    s.layout.columns.clear();
    s.layout.visible.clear();
    let text = encode(&s);
    assert!(text.contains("\"lines\": []"), "{text}");
    assert_eq!(decode(&text).unwrap(), s);
}

#[test]
fn unknown_keys_are_kept_at_every_level() {
    let text = GOLDEN
        .replacen(
            "  \"lines\": [",
            "  \"future\": {\"a\": null},\n  \"lines\": [",
            1,
        )
        .replacen(
            "      \"issues\": []",
            "      \"issues\": [],\n      \"note\": \"kept\"",
            1,
        )
        .replacen(
            "        \"age\": \"2 h\"",
            "        \"age\": \"2 h\",\n        \"lead_days\": 3",
            1,
        );
    let read = decode(&text).unwrap();
    assert!(read.unknown.get("future").is_some());
    assert!(read.lines[0].unknown.get("note").is_some());
    let offer = read.lines[0].offer.as_ref().unwrap();
    assert!(offer.unknown.get("lead_days").is_some());
    let again = decode(&encode(&read)).unwrap();
    assert_eq!(again, read);
    let written = encode(&read);
    for key in ["\"future\"", "\"note\": \"kept\"", "\"lead_days\": 3"] {
        assert!(written.contains(key), "{key} lost: {written}");
    }
}

#[test]
fn a_newer_token_is_refused() {
    let newer = GOLDEN.replace("snxbom/1", "snxbom/2");
    let err = decode(&newer).unwrap_err();
    assert!(
        matches!(&err, SnapshotError::Version(FormatVersionError::Newer { found, .. })
            if found == "snxbom/2"),
        "{err:?}"
    );
    let minor = GOLDEN.replace("snxbom/1", "snxbom/1.1");
    assert!(matches!(
        decode(&minor),
        Err(SnapshotError::Version(FormatVersionError::Newer { .. }))
    ));
}

#[test]
fn a_newer_token_is_refused_for_its_token_not_for_a_key() {
    let text = "{\"format\": \"snxbom/2\", \"project\": 7}";
    assert!(matches!(
        decode(text),
        Err(SnapshotError::Version(FormatVersionError::Newer { .. }))
    ));
}

#[test]
fn no_token_is_refused() {
    let text = GOLDEN.replace("  \"format\": \"snxbom/1\",\n", "");
    assert!(matches!(
        decode(&text),
        Err(SnapshotError::Version(FormatVersionError::Missing { .. }))
    ));
}

#[test]
fn a_missing_required_field_is_named() {
    let text = GOLDEN.replace("  \"build_qty\": 100,\n", "");
    assert_eq!(
        decode(&text).unwrap_err(),
        SnapshotError::MissingField {
            field: "build_qty".into()
        }
    );
    let text = GOLDEN.replacen("      \"per_board\": 2,\n", "", 1);
    assert_eq!(
        decode(&text).unwrap_err(),
        SnapshotError::MissingField {
            field: "per_board".into()
        }
    );
}

#[test]
fn text_that_is_not_json_is_a_parse_error() {
    assert!(matches!(decode("format = 1"), Err(SnapshotError::Parse(_))));
}

#[test]
fn a_wrong_type_or_unknown_word_is_invalid() {
    let text = GOLDEN.replace("\"mode\": \"chosen\"", "\"mode\": \"sideways\"");
    assert!(matches!(decode(&text), Err(SnapshotError::Invalid(_))));
}

#[test]
fn a_zero_build_or_a_repeated_line_or_two_preferred_mpns_are_invalid() {
    let zero = GOLDEN.replace("\"build_qty\": 100", "\"build_qty\": 0");
    assert!(matches!(decode(&zero), Err(SnapshotError::Invalid(_))));

    let mut twice = snapshot();
    twice.lines[1].id = twice.lines[0].id.clone();
    assert!(matches!(
        decode(&encode(&twice)),
        Err(SnapshotError::Invalid(_))
    ));

    let mut two = snapshot();
    two.lines[0].approved[1].preferred = true;
    assert!(matches!(
        decode(&encode(&two)),
        Err(SnapshotError::Invalid(_))
    ));
}
