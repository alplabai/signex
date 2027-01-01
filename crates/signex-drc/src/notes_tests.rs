//! #3675: every note a run says is a catalog message whose en-US text is
//! the English the run wrote before the catalog, byte for byte.

use std::collections::BTreeMap;

use serde_json::Map;
use signex_i18n::{I18n, LanguagePref, RenderTranslatable, Translatable};

use super::findings::check_report;
use super::notes;
use super::tests::board;
use super::{DrcReport, DrcRules};

fn en_us(note: Translatable) -> String {
    assert!(note.id().is_some(), "not a catalog message: {note:?}");
    note.render_en_us()
}

#[test]
fn an_unrecognised_severity_entry_names_the_entry() {
    assert_eq!(
        en_us(notes::unrecognised_entry("severity builtin::nope = error")),
        "DRC rules: ignoring unrecognised entry (severity builtin::nope = error)"
    );
}

#[test]
fn a_rule_text_with_a_syntax_error_is_said() {
    assert_eq!(
        en_us(notes::rule_text_not_applied()),
        "DRC rules: the rule text was not applied (syntax error)"
    );
}

#[test]
fn the_written_rules_not_applied_are_counted_without_grouping() {
    assert_eq!(
        en_us(notes::rules_not_applied(2)),
        "DRC rules: 2 written rule(s) not applied"
    );
    assert_eq!(
        en_us(notes::rules_not_applied(1200)),
        "DRC rules: 1200 written rule(s) not applied"
    );
}

#[test]
fn the_default_clearance_names_its_value() {
    assert_eq!(
        en_us(notes::default_clearance(0.2, false)),
        "DRC: No clearance rule set on this board; checked with 0.2 mm. Set it in Board Setup."
    );
    assert_eq!(
        en_us(notes::default_clearance(0.2, true)),
        "DRC: No clearance rule set on this board; 0.2 mm applies where no written rule does. Set it in Board Setup."
    );
}

#[test]
fn a_keepout_not_checked_names_the_keepout_and_why() {
    assert_eq!(
        en_us(notes::keepout_not_checked("k-1", "outline is not closed")),
        "DRC: keepout k-1 could not be checked: outline is not closed"
    );
}

#[test]
fn an_item_not_checked_names_the_item_and_why() {
    assert_eq!(
        en_us(notes::item_not_checked("track t-1", "start is not finite")),
        "DRC: track t-1 could not be checked: start is not finite"
    );
}

/// #2912: a footprint's copper drawing left out of the check, each fault
/// in the words the run wrote before the catalog; a geometry error is its
/// own text.
#[test]
fn a_copper_drawing_not_checked_names_the_drawing_and_why() {
    use pcb_geom::{DrawnCopperFault, GeomError};
    let said = |fault| {
        en_us(notes::drawing_not_checked(
            12,
            "AE1",
            "f-1/graphic/12",
            fault,
        ))
    };
    assert_eq!(
        said(DrawnCopperFault::UnknownKind),
        "DRC: copper drawing 12 of footprint AE1 (f-1/graphic/12) was left out of the check: \
         its kind is not one this build draws"
    );
    assert_eq!(
        said(DrawnCopperFault::MissingPoints),
        "DRC: copper drawing 12 of footprint AE1 (f-1/graphic/12) was left out of the check: \
         it lacks the points its shape needs"
    );
    let error = GeomError::Unrepresentable("graphic.radius");
    assert_eq!(
        said(DrawnCopperFault::Geometry(error)),
        format!(
            "DRC: copper drawing 12 of footprint AE1 (f-1/graphic/12) was left out of the check: \
             {error}"
        )
    );
    assert_eq!(
        en_us(notes::drawing_not_checked(
            1200,
            "U1",
            "x",
            DrawnCopperFault::MissingPoints
        )),
        "DRC: copper drawing 1200 of footprint U1 (x) was left out of the check: \
         it lacks the points its shape needs",
        "the place is digits, not a grouped number"
    );
}

/// A library the run does not read for the parts' 3D models (a headless
/// run that refuses a declared library's path).
#[test]
fn a_skipped_library_names_the_library_and_why() {
    assert_eq!(
        en_us(notes::library_skipped(
            "libs/parts.snxlib",
            "the path climbs out of the project folder"
        )),
        "DRC: library libs/parts.snxlib skipped, so its parts' 3D models are not read: \
         the path climbs out of the project folder"
    );
}

/// #4244: a footprint that still has a stock land drawn mirrored before
/// 0.0.2, and how to replace it.
#[test]
fn an_old_mirrored_stock_land_names_the_footprint_and_the_land() {
    assert_eq!(
        en_us(notes::stale_stock_land("U3", "SOIC-8")),
        "DRC: footprint U3 has the mirrored stock land SOIC-8, footprint version 0.0.1: \
         the part's pins land on the wrong pads. \
         For a part from the Stock library, tick its row in Update PCB and execute. \
         A part without a library reference: replace its footprint by hand. \
         A copy in your own library is still mirrored: redraw it there, \
         then replace the footprint. \
         A routed board needs rerouting after the replacement, then a new DRC run."
    );
}

/// The notes a run says besides its findings, in `check_report`'s order:
/// what the rules said, then each keepout and item the run could not check.
#[test]
fn a_run_says_its_rule_notes_then_what_it_could_not_check() {
    let mut rules = DrcRules::new(200_000);
    rules.from_default = true;
    rules.texts_not_applied = 1;
    let mut bad = super::tests::track(1, (0.0, 0.0), (1.0, 0.0), 1, "TopCopper");
    bad.start = signex_types::pcb::Point::new(f64::NAN, 0.0);
    let b = board(vec![], vec![bad], vec![]);
    let report = crate::run(&b, &rules);
    let said: Vec<String> = super::findings::run_notes(&report)
        .iter()
        .map(RenderTranslatable::render_en_us)
        .collect();
    assert_eq!(said.len(), 3, "{said:?}");
    assert_eq!(
        said[0],
        "DRC rules: the rule text was not applied (syntax error)"
    );
    assert_eq!(
        said[1],
        "DRC: No clearance rule set on this board; checked with 0.2 mm. Set it in Board Setup."
    );
    assert!(said[2].starts_with("DRC: track "), "{said:?}");
    let checked = check_report(
        &report,
        &b,
        &BTreeMap::new(),
        "b",
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    );
    assert_eq!(checked.warnings, said);
}

#[test]
fn a_rule_scope_that_covers_no_net_names_the_rule_and_the_scope() {
    let cases = [
        (
            notes::no_class("hv", "Hv"),
            "DRC rule 'hv': there is no net class 'Hv'; the rule checks nothing",
        ),
        (
            notes::class_without_nets("hv", "HV"),
            "DRC rule 'hv': net class 'HV' has no net on this board; the rule checks nothing",
        ),
        (
            notes::no_such_net("vbus", "VBUS"),
            "DRC rule 'vbus': no net of this board is 'VBUS'; the rule checks nothing",
        ),
        (
            notes::no_matching_net("usb", "USB_*"),
            "DRC rule 'usb': no net of this board matches 'USB_*'; the rule checks nothing",
        ),
        (
            notes::class_pair_without_nets("x", "HV", "LV"),
            "DRC rule 'x': net class 'HV' or 'LV' has no net on this board; the rule checks nothing",
        ),
    ];
    for (note, english) in cases {
        assert_eq!(en_us(note), english);
    }
}

#[test]
fn a_lowering_names_the_rule_the_class_and_both_values() {
    assert_eq!(
        en_us(notes::lowers_class("inner", "HV", "0.5", "0.15")),
        "DRC rule 'inner' lowers net class 'HV' clearance 0.5 \u{2192} 0.15 mm"
    );
    assert_eq!(
        en_us(notes::lowers_setup("r", "HV", "0.6", "0.55")),
        "DRC rule 'r' lowers the board setup clearance for net class 'HV' 0.6 \u{2192} 0.55 mm"
    );
}

#[test]
fn a_rule_below_the_fab_floor_names_both_rules_and_values() {
    assert_eq!(
        en_us(notes::below_fab_floor(
            "tight",
            "min_clearance",
            0.1,
            "fab_clearance",
            0.15
        )),
        "DRC rule 'tight' asks min_clearance 0.1 mm, past the fab floor 'fab_clearance' of 0.15 mm"
    );
}

#[test]
fn a_value_is_an_argument_not_part_of_the_message() {
    let note = notes::no_class("a 'b'", "{ $c }");
    assert_eq!(
        note.render_en_us(),
        "DRC rule 'a 'b'': there is no net class '{ $c }'; the rule checks nothing"
    );
    assert_eq!(note.id(), notes::no_class("x", "y").id());
}

/// `check_report` renders the run's notes with the renderer its caller
/// passes (the app's en-US for an agent answer, `signex-batch`'s own).
#[test]
fn a_check_report_renders_its_notes_with_the_renderer_it_is_given() {
    let mut rules = DrcRules::new(200_000);
    rules.from_default = true;
    let report = DrcReport {
        rules,
        violations: Vec::new(),
        skipped: Vec::new(),
        skipped_keepouts: Vec::new(),
        skipped_drawings: Vec::new(),
        edge_unchecked: None,
        failed_fills: Vec::new(),
        unbuildable_pads: Vec::new(),
        unbuildable_openings: Vec::new(),
        unmeasured_lengths: Vec::new(),
        pending_strings: 0,
        mask_strings: Vec::new(),
        stale_stock_lands: Vec::new(),
        source_fills: Vec::new(),
        unknown_layers: Vec::new(),
    };
    let b = board(vec![], vec![], vec![]);
    let names = BTreeMap::new();
    let check = |i18n: &I18n| check_report(&report, &b, &names, "b", Vec::new(), Map::new(), i18n);
    let en = I18n::en_us();
    let english = check(en.as_ref());
    assert_eq!(
        english.warnings,
        ["DRC: No clearance rule set on this board; checked with 0.2 mm. Set it in Board Setup."]
    );
    let pseudo = check(&I18n::new(&LanguagePref::Locale("en-XA".into())));
    assert_eq!(pseudo.warnings.len(), 1, "{:?}", pseudo.warnings);
    assert_ne!(pseudo.warnings, english.warnings);
}

/// Text that is not a catalog message is kept as it was written.
#[test]
fn foreign_text_is_kept_verbatim() {
    let note = Translatable::legacy_english(
        "DRC: the 3D model of u1.step could not be read (not found); its stored height is used",
    );
    assert_eq!(note.id(), None);
    assert_eq!(
        note.render_en_us(),
        "DRC: the 3D model of u1.step could not be read (not found); its stored height is used"
    );
}
