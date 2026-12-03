use crate::designator::{DesignatorStandard, NumberingScheme};
use crate::project::{ProjectData, parse_project, write_project};

fn project_file(dir: &std::path::Path, extra: &str) -> std::path::PathBuf {
    let path = dir.join("p.snxprj");
    let body = format!(r#"{{"name":"p","dir":"","schematic_root":null,"pcb_file":null{extra}}}"#);
    std::fs::write(&path, body).unwrap();
    path
}

fn resave(path: &std::path::Path) -> (ProjectData, Vec<u8>) {
    let data = parse_project(path).unwrap();
    write_project(path, &data).unwrap();
    (data, std::fs::read(path).unwrap())
}

#[test]
fn a_missing_key_is_none_and_a_resave_is_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path(), "");
    let (data, first) = resave(&path);
    assert_eq!(data.designator_standard(), None);
    assert!(data.annotation.is_none());
    assert!(!String::from_utf8_lossy(&first).contains("annotation"));
    let (_, second) = resave(&path);
    assert_eq!(first, second);
}

#[test]
fn a_known_standard_loads_and_round_trips_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(
        dir.path(),
        r#","annotation":{"designator_standard":"din40719_2"}"#,
    );
    let (data, first) = resave(&path);
    assert_eq!(
        data.designator_standard(),
        Some(DesignatorStandard::Din40719_2)
    );
    let (_, second) = resave(&path);
    assert_eq!(first, second);
    assert!(String::from_utf8_lossy(&first).contains("\"din40719_2\""));
}

#[test]
fn an_unknown_standard_loads_is_not_applied_and_is_kept_verbatim() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(
        dir.path(),
        r#","annotation":{"designator_standard":"iso9999","future":[1,2]}"#,
    );
    let (data, first) = resave(&path);
    assert_eq!(data.designator_standard(), None);
    assert!(data.has_unreadable_annotation());
    let json: serde_json::Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(json["annotation"]["designator_standard"], "iso9999");
    assert_eq!(json["annotation"]["future"][1], 2);
    let (_, second) = resave(&path);
    assert_eq!(first, second);
}

#[test]
fn an_explicit_choice_replaces_an_unreadable_section() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(
        dir.path(),
        r#","annotation":{"designator_standard":"iso9999"}"#,
    );
    let mut data = parse_project(&path).unwrap();
    data.set_designator_standard(Some(DesignatorStandard::Ieee315));
    write_project(&path, &data).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(json["annotation"]["designator_standard"], "ieee315");
    assert!(!parse_project(&path).unwrap().has_unreadable_annotation());
}

#[test]
fn clearing_the_choice_removes_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path(), "");
    let before = resave(&path).1;
    let mut data = parse_project(&path).unwrap();
    data.set_designator_standard(Some(DesignatorStandard::Iec81346_2));
    assert_eq!(
        data.designator_standard(),
        Some(DesignatorStandard::Iec81346_2)
    );
    data.set_designator_standard(None);
    assert!(data.annotation.is_none());
    write_project(&path, &data).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn an_empty_or_null_section_loads_as_none_and_resave_omits_it() {
    for extra in [
        r#","annotation":{}"#,
        r#","annotation":{"designator_standard":null}"#,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = project_file(dir.path(), extra);
        let (data, bytes) = resave(&path);
        assert!(data.annotation.is_none(), "{extra}");
        assert!(!data.has_unreadable_annotation(), "{extra}");
        assert!(
            !String::from_utf8_lossy(&bytes).contains("annotation"),
            "{extra}"
        );
    }
}

/// #1292: a page scheme loads, round-trips byte for byte and keeps the
/// project at `snxprj/1`.
#[test]
fn a_numbering_scheme_loads_and_round_trips_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path(), r#","annotation":{"numbering":"page_hundreds"}"#);
    let (data, first) = resave(&path);
    assert_eq!(data.annotate_numbering(), NumberingScheme::PageHundreds);
    let (_, second) = resave(&path);
    assert_eq!(first, second);
    let json: serde_json::Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(json["annotation"]["numbering"], "page_hundreds");
    assert_eq!(json["format"], crate::project::SNXPRJ_FORMAT_V1);
}

/// Continuous is the default: choosing it stores no key, so a project that
/// never had a scheme saves as it was.
#[test]
fn choosing_continuous_stores_no_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path(), "");
    let before = resave(&path).1;
    let mut data = parse_project(&path).unwrap();
    assert_eq!(data.annotate_numbering(), NumberingScheme::Continuous);
    data.set_annotate_numbering(NumberingScheme::PageThousands);
    assert_eq!(data.annotate_numbering(), NumberingScheme::PageThousands);
    data.set_annotate_numbering(NumberingScheme::Continuous);
    assert!(data.annotation.is_none());
    write_project(&path, &data).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

/// A scheme a newer build added is not applied and is kept verbatim, as an
/// unknown standard is.
#[test]
fn an_unknown_scheme_is_not_applied_and_is_kept_verbatim() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(
        dir.path(),
        r#","annotation":{"numbering":"per_sheet_start"}"#,
    );
    let (data, first) = resave(&path);
    assert_eq!(data.annotate_numbering(), NumberingScheme::Continuous);
    assert!(data.has_unreadable_annotation());
    let json: serde_json::Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(json["annotation"]["numbering"], "per_sheet_start");
}

/// #3458: the sheet prefix scheme and its prefixes load, round-trip byte for
/// byte and write `snxprj/1.6` (Caner, 2026-12-02).
#[test]
fn sheet_prefixes_load_and_round_trip_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(
        dir.path(),
        r#","annotation":{"numbering":"sheet_prefix","sheet_prefixes":{"power.snxsch":"PWR","sub/mcu.snxsch":"MCU"}}"#,
    );
    let (data, first) = resave(&path);
    assert_eq!(data.annotate_numbering(), NumberingScheme::SheetPrefix);
    assert_eq!(data.sheet_prefix("power.snxsch").as_deref(), Some("PWR"));
    assert_eq!(data.sheet_prefix("sub/mcu.snxsch").as_deref(), Some("MCU"));
    assert_eq!(data.sheet_prefix("top.snxsch"), None);
    let (_, second) = resave(&path);
    assert_eq!(first, second);
    let json: serde_json::Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(json["annotation"]["numbering"], "sheet_prefix");
    assert_eq!(json["annotation"]["sheet_prefixes"]["power.snxsch"], "PWR");
    assert_eq!(json["format"], crate::project::SNXPRJ_FORMAT_SHEET_PREFIXES);
}

/// Caner (2026-12-02): `snxprj/1.6` is written for the scheme alone, for a
/// prefix stored under another scheme, and the lower token comes back once
/// both are gone; a project with neither stays `snxprj/1` byte for byte.
#[test]
fn the_sheet_prefix_token_follows_the_scheme_and_the_stored_prefixes() {
    use crate::project::{SNXPRJ_FORMAT_SHEET_PREFIXES, SNXPRJ_FORMAT_V1, snxprj_token};
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path(), "");
    let before = resave(&path).1;
    let mut data = parse_project(&path).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_V1);

    data.set_annotate_numbering(NumberingScheme::SheetPrefix);
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_SHEET_PREFIXES);
    write_project(&path, &data).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(json["format"], SNXPRJ_FORMAT_SHEET_PREFIXES);

    data.set_sheet_prefix("power.snxsch", "PWR").unwrap();
    data.set_annotate_numbering(NumberingScheme::PageHundreds);
    assert_eq!(
        snxprj_token(&data),
        SNXPRJ_FORMAT_SHEET_PREFIXES,
        "a stored prefix"
    );

    data.set_sheet_prefix("power.snxsch", "").unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_V1);
    data.set_annotate_numbering(NumberingScheme::Continuous);
    write_project(&path, &data).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before, "byte-identical");
}

/// A build that reads up to `snxprj/1.5` opens a 1.6 project read-only and
/// refuses its saves, as this build treats any newer minor; this build
/// reads it in full.
#[test]
fn a_build_before_1_6_opens_sheet_prefixes_read_only() {
    use crate::format_version::{FormatVersion, MissingToken, NewerMinor};
    use crate::project::{
        SNXPRJ_FORMAT_LIB_SYMBOLS, SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL,
        SNXPRJ_FORMAT_PIN_INSIDE_MARKS, SNXPRJ_FORMAT_SHEET_PREFIXES, SNXPRJ_FORMAT_V1,
        SNXPRJ_FORMAT_V1_1, SNXPRJ_FORMAT_V1_2, SNXPRJ_VERSION, snxprj_opens_read_only,
    };
    let up_to_1_5 = FormatVersion {
        current: SNXPRJ_FORMAT_PIN_INSIDE_MARKS,
        readable: &[
            SNXPRJ_FORMAT_V1,
            SNXPRJ_FORMAT_V1_1,
            SNXPRJ_FORMAT_V1_2,
            SNXPRJ_FORMAT_LIB_SYMBOLS,
            SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL,
            SNXPRJ_FORMAT_PIN_INSIDE_MARKS,
        ],
        newer_minor: NewerMinor::ReadOnly,
        missing: MissingToken::ReadAs(SNXPRJ_FORMAT_V1),
    };
    assert_eq!(SNXPRJ_FORMAT_SHEET_PREFIXES, "snxprj/1.6");
    assert!(up_to_1_5.is_newer_minor(SNXPRJ_FORMAT_SHEET_PREFIXES));
    assert!(up_to_1_5.refuse_save(SNXPRJ_FORMAT_SHEET_PREFIXES).is_err());
    assert!(!SNXPRJ_VERSION.is_newer_minor(SNXPRJ_FORMAT_SHEET_PREFIXES));
    assert!(
        SNXPRJ_VERSION
            .refuse_save(SNXPRJ_FORMAT_SHEET_PREFIXES)
            .is_ok()
    );
    assert!(!snxprj_opens_read_only(SNXPRJ_FORMAT_SHEET_PREFIXES));
}

/// A typed prefix is stored checked and upper-cased; an empty one removes
/// it, and clearing every setting saves the file as it was.
#[test]
fn a_sheet_prefix_is_set_checked_and_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path(), "");
    let before = resave(&path).1;
    let mut data = parse_project(&path).unwrap();
    data.set_annotate_numbering(NumberingScheme::SheetPrefix);
    data.set_sheet_prefix("power.snxsch", " pwr_ ").unwrap();
    assert_eq!(data.sheet_prefix("power.snxsch").as_deref(), Some("PWR"));
    let refused = data.set_sheet_prefix("power.snxsch", "P W");
    assert!(refused.is_err());
    assert_eq!(data.sheet_prefix("power.snxsch").as_deref(), Some("PWR"));
    data.set_sheet_prefix("power.snxsch", "").unwrap();
    assert_eq!(data.sheet_prefix("power.snxsch"), None);
    data.set_annotate_numbering(NumberingScheme::Continuous);
    assert!(data.annotation.is_none());
    write_project(&path, &data).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

/// Another scheme keeps the prefixes stored, so picking the sheet prefix
/// scheme again finds them.
#[test]
fn sheet_prefixes_are_kept_under_another_scheme() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path(), "");
    let mut data = parse_project(&path).unwrap();
    data.set_annotate_numbering(NumberingScheme::SheetPrefix);
    data.set_sheet_prefix("power.snxsch", "PWR").unwrap();
    data.set_annotate_numbering(NumberingScheme::PageHundreds);
    write_project(&path, &data).unwrap();
    let (data, _) = resave(&path);
    assert_eq!(data.annotate_numbering(), NumberingScheme::PageHundreds);
    assert_eq!(data.sheet_prefix("power.snxsch").as_deref(), Some("PWR"));
}

/// A stored prefix this build cannot use (a hand edit) is kept verbatim and
/// not applied.
#[test]
fn an_unusable_stored_prefix_is_kept_and_not_applied() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(
        dir.path(),
        r#","annotation":{"numbering":"sheet_prefix","sheet_prefixes":{"power.snxsch":"p w"}}"#,
    );
    let (data, first) = resave(&path);
    assert_eq!(data.sheet_prefix("power.snxsch"), None);
    assert!(!data.has_unreadable_annotation());
    let json: serde_json::Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(json["annotation"]["sheet_prefixes"]["power.snxsch"], "p w");
}

/// Prefixes of another shape make the section unreadable: kept verbatim,
/// not applied, as an unknown scheme is.
#[test]
fn sheet_prefixes_of_another_shape_keep_the_section_verbatim() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(
        dir.path(),
        r#","annotation":{"numbering":"sheet_prefix","sheet_prefixes":["PWR"]}"#,
    );
    let (data, first) = resave(&path);
    assert!(data.has_unreadable_annotation());
    assert_eq!(data.annotate_numbering(), NumberingScheme::Continuous);
    let json: serde_json::Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(json["annotation"]["sheet_prefixes"][0], "PWR");
}
