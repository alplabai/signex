use super::*;
use crate::Severity;

#[test]
fn builtin_profile_lists_every_rule_and_hashes_stably() {
    let p = builtin_profile();
    assert_eq!(p.name, BUILTIN_PROFILE_NAME);
    assert_eq!(p.erc.severity.len(), RuleKind::ALL.len());
    assert_eq!(p.content_sha256(), builtin_profile().content_sha256());
}

/// The shipped profile's hash is recorded in existing projects, so a DRC
/// section (#2307) must not move it: pinned at the value trunk shipped. The
/// repeat entry rule (#1279) and the two harness rules (#1280), profile 1.2,
/// moved it once, from
/// `89b152e97b10f513191914dc00133755a6fd3a57271b43193ac062f95aebdd76`. The
/// missing library body rule (#2781), profile 1.3, moved it again, from
/// `70e9a6b0e4e58df5604b78547c89a610a1a350392232af9013b2b032af7d0171`. The
/// net class conflict rule (#2656), profile 1.4, moved it again, from
/// `8d8a0a838d8ebcffe929e2c7f88b5f51c80ed5a091c208b05a87ba84bb4d9c7d`. The
/// differential pair partner rule (#2951), profile 1.5, moved it again, from
/// `9cf4b1e7ab547b10273923a79db43363a2beff64841271f8511fb35bf378f3f2`. The
/// missing image file rule (#1116), profile 1.6, moved it again, from
/// `50fb2ad61832bde7de3a7045fb1af85ae6e59483c60fce54ee833a96c09812ab`. The
/// two timing lane rules (#3522), profile 1.7, moved it again, from
/// `ef2afb4f0c977a5c7d2c88e4714fb527b7d2632a4cf1fbeaa1e034549dc61983`. The
/// five layout rules (#3665), profile 1.8, moved it again, from
/// `cb7b06bb452f32152f629872f92d69177f0158b882cb2bb1b30cbef13c8942f8`. The
/// six layout policy rules (#3666), profile 1.9, moved it again, from
/// `39579fe8b2bb6a4e542d15bc31c5a84206d7d7f7350fe8dfa23b54645ff77784`. The
/// local label global net rule (#4051), profile 1.10, moved it again, from
/// `e9181b891410612f5dcf17749e274389fd07f9c9850e91e7a5349e1555953b84`. The
/// no-connect marker on a connected pin rule (#4162), profile 1.11, moved it
/// again, from
/// `39cc7b6e413dab814fa1955005383002a07ab2d021924b51628c227e8762234c`.
#[test]
fn builtin_profile_hash_and_bytes_are_unchanged_by_the_drc_section() {
    let p = builtin_profile();
    assert_eq!(
        p.content_sha256(),
        "f29e9febc27998d33d59df60a6dd578925dbd1db9a69769e26407addfe371866"
    );
    assert!(
        !String::from_utf8(p.to_json_bytes())
            .unwrap()
            .contains("drc")
    );
}

#[test]
fn profile_ref_records_name_source_and_content_hash() {
    let p = builtin_profile();
    let r = profile_ref(&p, SOURCE_BUILTIN);
    assert_eq!(
        (r.name.as_str(), r.source.as_str()),
        ("Signex Default", "builtin")
    );
    assert_eq!(r.sha256, p.content_sha256());
    assert!(!has_drifted(&r, &p));
    let mut changed = p.clone();
    changed
        .erc
        .severity
        .insert("unused_pin".into(), "off".into());
    assert!(has_drifted(&r, &changed));
    let mut no_hash = r.clone();
    no_hash.sha256.clear();
    assert!(!has_drifted(&no_hash, &changed));
}

/// A change to the profile's `drc` section alone is drift (#2307 step 2b),
/// and a project recorded against a profile with `drc` before the section
/// entered the hash (the ERC hash only) reads as drifted once.
#[test]
fn a_drc_only_profile_change_is_drift() {
    let mut p = builtin_profile();
    p.drc.dsl = Some("rule a on clearance then error".into());
    let r = profile_ref(&p, SOURCE_USER);
    assert!(!has_drifted(&r, &p));
    let mut changed = p.clone();
    changed
        .drc
        .severity
        .insert("builtin::unconnected".into(), "error".into());
    assert!(has_drifted(&r, &changed));

    let recorded_before = RuleProfileRef {
        sha256: p.erc.sha256_hex(),
        ..r
    };
    assert!(has_drifted(&recorded_before, &p));
}

#[test]
fn diff_lists_only_differences_and_leaves_foreign_ids_alone() {
    let mut current = builtin_profile().erc;
    current
        .severity
        .insert("future_rule".into(), "error".into());
    current
        .pin_matrix
        .insert("future/axis".into(), "error".into());
    current.severity.insert("unused_pin".into(), "off".into());
    let profile = builtin_profile().erc;
    let diff = diff_against_profile(&current, &profile);
    assert_eq!(diff.len(), 1, "{diff:?}");
    assert_eq!(diff[0].id, "unused_pin");
    assert_eq!(diff[0].from.as_deref(), Some("off"));
    assert_eq!(
        diff[0].to.as_deref(),
        Some(RuleKind::UnusedPin.default_severity().key())
    );
    assert!(
        diff[0]
            .describe()
            .starts_with("severity unused_pin: off -> ")
    );

    let after = adopt_profile(&current, &profile);
    assert_eq!(after.severity["future_rule"], "error");
    assert_eq!(after.pin_matrix["future/axis"], "error");
}

#[test]
fn identical_rules_diff_to_nothing_and_pin_cells_report_factory() {
    let base = builtin_profile().erc;
    assert!(diff_against_profile(&base, &base).is_empty());
    let mut profile = base.clone();
    profile
        .pin_matrix
        .insert("output/output".into(), Severity::Off.key().into());
    let diff = diff_against_profile(&base, &profile);
    assert_eq!(diff.len(), 1);
    assert_eq!(diff[0].from, None);
    assert!(diff[0].describe().contains("factory -> off"));
}
