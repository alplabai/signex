//! #3681: every compile message of the rule language is a catalog message
//! whose en-US text is the English the compiler wrote before, byte for
//! byte, with its values as arguments. A layer's line keeps its words too.

use signex_i18n::{RenderTranslatable, Translatable, ids};
use signex_types::project::DrcRuleSet;

use super::messages::{self, RuleLayer};
use super::{Diagnostic, Level, compile, compile_layers};

fn en_us(message: Translatable) -> String {
    assert!(message.id().is_some(), "not a catalog message: {message:?}");
    message.render_en_us()
}

fn layer(text: &str) -> DrcRuleSet {
    DrcRuleSet {
        dsl: Some(text.into()),
        ..DrcRuleSet::default()
    }
}

#[test]
fn the_rule_messages_keep_their_english() {
    let cases = [
        (
            messages::name_taken(),
            "a rule of this name is already defined",
        ),
        (
            messages::between_clearance_only(),
            "'between' is for a clearance rule only",
        ),
        (
            messages::one_other_class(),
            "a rule takes one other_class condition",
        ),
        (messages::one_layer(), "a rule takes one layer condition"),
        (messages::no_region(), "a region scope is not supported yet"),
        (
            messages::one_net_scope(),
            "a rule takes one net, class or net pattern condition",
        ),
        (
            messages::other_class_clearance_only(),
            "'other_class' is for a clearance rule only",
        ),
        (
            messages::other_class_needs_class(),
            "'other_class' needs a 'class' condition",
        ),
        (
            messages::max_track_zero(),
            "a maximum of 0 reports every track in this rule's scope",
        ),
        (
            messages::max_hole_zero(),
            "a maximum of 0 reports every hole in this rule's scope",
        ),
        (
            messages::zero_checks_nothing(),
            "a limit of 0 checks nothing for this rule's scope",
        ),
    ];
    for (message, english) in cases {
        assert_eq!(en_us(message), english);
    }
}

#[test]
fn the_messages_with_values_name_them() {
    let cases = [
        (
            messages::object_not_checked("hole"),
            "clearance to 'hole' is not checked yet; the rule is not applied",
        ),
        (
            messages::unknown_object("wire"),
            "unknown object 'wire' (track, pad, via, hole or edge)",
        ),
        (
            messages::side_only("component"),
            "a component rule takes only a 'layer' condition (TopCopper or BottomCopper)",
        ),
        (
            messages::board_wide("edge"),
            "a edge rule is board-wide and takes no 'when' condition",
        ),
        (
            messages::is_not_matches("class"),
            "'class' takes '==', not 'matches'",
        ),
        (
            messages::unknown_condition("zone"),
            "unknown condition 'zone' (net, class, other_class or layer)",
        ),
        (
            messages::not_copper("Silk"),
            "'Silk' is not a copper layer (inner, outer, or a name such as TopCopper)",
        ),
        (
            messages::minimum_only("width"),
            "'width' takes only '>=' (a minimum)",
        ),
        (
            messages::maximum_only("height"),
            "'height' takes only '<=' (a maximum)",
        ),
        (
            messages::limited_twice("width"),
            "'width' is limited twice the same way",
        ),
        (
            messages::min_above_max("width >= 0.3mm", "width <= 0.2mm"),
            "width >= 0.3mm is above width <= 0.2mm",
        ),
        (
            messages::clearance_over_max(200.0),
            "a clearance of 200 mm is over 100 mm; check the unit",
        ),
        (
            messages::clearance_over_warn(20.5),
            "a clearance of 20.5 mm is over 10 mm; check the unit",
        ),
        (
            messages::needs_unit("0.2"),
            "'0.2' needs a unit (mm, mil, um or nm)",
        ),
        (
            messages::unknown_unit("in"),
            "unknown unit 'in' (mm, mil, um or nm)",
        ),
        (
            messages::not_a_length("rule limit: not finite"),
            "not a usable length: rule limit: not finite",
        ),
    ];
    for (message, english) in cases {
        assert_eq!(en_us(message), english);
    }
}

#[test]
fn a_word_list_reads_a_b_or_c() {
    assert_eq!(
        en_us(messages::unknown_target(
            "wire",
            &["clearance", "track", "via"]
        )),
        "unknown target 'wire' (clearance, track or via)"
    );
    assert_eq!(
        en_us(messages::unknown_field("drill", &["width"])),
        "unknown field 'drill' for this target (width)"
    );
    assert_eq!(
        en_us(messages::unknown_field(
            "x",
            &["diameter", "drill", "pad_gap"]
        )),
        "unknown field 'x' for this target (diameter, drill or pad_gap)"
    );
}

#[test]
fn a_value_is_an_argument_not_part_of_the_message() {
    let one = messages::unknown_unit("in");
    let other = messages::unknown_unit("ft");
    assert_eq!(one.id(), Some(ids::DRC_DSL_UNKNOWN_UNIT));
    assert_eq!(one.id(), other.id());
    assert_ne!(one, other);
}

#[test]
fn a_diagnostic_says_where_and_for_which_rule() {
    let src = "rule a on via require drill >= 2in then error";
    let got = compile(src);
    let d = &got.diagnostics[0];
    assert_eq!(d.message.id(), Some(ids::DRC_DSL_UNKNOWN_UNIT));
    assert_eq!(
        en_us(d.render(src)),
        "line 1, column 33: rule 'a': unknown unit 'in' (mm, mil, um or nm)"
    );
    let unnamed = Diagnostic {
        level: Level::Error,
        rule: None,
        span: 0..1,
        message: messages::no_region(),
    };
    assert_eq!(
        en_us(unnamed.render("x")),
        "line 1, column 1: a region scope is not supported yet"
    );
}

#[test]
fn a_syntax_error_keeps_the_parser_text_inside_a_catalog_line() {
    let src = "rule bad on via require drill 0.2mm then error";
    let got = compile(src);
    let d = &got.diagnostics[0];
    // The parser's own words are not ours: kept as it writes them.
    assert_eq!(d.message.id(), None, "{d:?}");
    assert!(d.render(src).id().is_some());
    assert!(en_us(d.render(src)).starts_with("line 1, column 31: "));
}

#[test]
fn every_compiled_rule_message_is_a_catalog_message() {
    let got = compile(
        "rule a on wire require clearance >= 1mm then error\n\
         rule b on track when zone == \"x\" require width >= 1mm then error\n\
         rule c on track require width >= 0.2 then error\n\
         rule d on clearance require clearance >= 200mm then error\n\
         rule e on via require drill >= 1mm then error\n\
         rule e on via require drill >= 1mm then error",
    );
    assert_eq!(got.diagnostics.len(), 5, "{got:?}");
    for d in &got.diagnostics {
        assert!(d.message.id().is_some(), "{d:?}");
    }
}

#[test]
fn a_layer_line_names_the_layer_and_what_was_dropped() {
    let skipped = compile_layers(
        Some(&layer("rule a on via require drill >= 2in then error")),
        None,
    );
    assert_eq!(skipped.messages[0].id(), Some(ids::DRC_DSL_RULE_SKIPPED));
    assert_eq!(
        en_us(skipped.messages[0].clone()),
        "DRC DSL (profile): line 1, column 33: rule 'a': unknown unit 'in' (mm, mil, um or nm); the rule is skipped"
    );
    let unparsed = compile_layers(None, Some(&layer("rule b on")));
    assert_eq!(
        unparsed.messages[0].id(),
        Some(ids::DRC_DSL_TEXT_NOT_APPLIED)
    );
    let line = en_us(unparsed.messages[0].clone());
    assert!(
        line.starts_with("DRC DSL (project): line 1, column ")
            && line.ends_with("; no rule of this text is applied"),
        "{line}"
    );
    let warned = compile_layers(
        None,
        Some(&layer("rule z on track require width >= 0mm then error")),
    );
    assert_eq!(warned.messages[0].id(), Some(ids::DRC_DSL_WARNING));
    assert_eq!(
        en_us(warned.messages[0].clone()),
        "DRC DSL (project): line 1, column 34: rule 'z': a limit of 0 checks nothing for this rule's scope"
    );
}

#[test]
fn a_layer_line_is_built_from_the_diagnostic() {
    let src = "rule a on via require drill >= 2in then error";
    let d = &compile(src).diagnostics[0];
    assert_eq!(
        en_us(messages::layer_line(RuleLayer::Project, d, src)),
        "DRC DSL (project): line 1, column 33: rule 'a': unknown unit 'in' (mm, mil, um or nm); the rule is skipped"
    );
}

/// `layer` with a rule set `HV` whose limits are `limits`, applied to the
/// class `HV`.
fn with_set(mut layer: DrcRuleSet, limits: &[(&str, &str)]) -> DrcRuleSet {
    let set = signex_types::project::NamedRuleSet {
        limits: (limits.iter())
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        uses: vec![signex_types::project::RuleSetUse {
            scope: "class == \"HV\"".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    layer.sets.insert("HV".into(), set);
    layer
}

/// #4303: a rule set limit no limit field knows (a hand-edited file, or one
/// from a newer version) is one line naming the set and the key; a known
/// key says nothing.
#[test]
fn an_unknown_limit_in_a_rule_set_is_one_line_naming_the_set_and_the_key() {
    let text = "rule a on via require drill >= 0.2mm then error";
    let limits = [("min_clearance", "0.8mm"), ("creepage_min", "2.0mm")];
    let got = compile_layers(None, Some(&with_set(layer(text), &limits)));
    assert_eq!(got.messages.len(), 1, "{:?}", got.messages);
    assert_eq!(
        got.messages[0].id(),
        Some(ids::DRC_DSL_SET_LIMIT_NOT_CHECKED)
    );
    assert_eq!(
        en_us(got.messages[0].clone()),
        "DRC DSL (project): rule set 'HV' has the limit 'creepage_min', which this version does not know; it is not checked"
    );
    // Said also for a layer with no rule text.
    let no_text = with_set(DrcRuleSet::default(), &limits);
    assert_eq!(compile_layers(Some(&no_text), None).messages.len(), 1);
    // A set of known keys, and no set, say nothing.
    let known = with_set(layer(text), &limits[..1]);
    assert!(compile_layers(None, Some(&known)).messages.is_empty());
    assert!(compile_layers(None, Some(&layer(text))).messages.is_empty());
    // A set applied nowhere asks nothing of the board.
    let mut unused = with_set(layer(text), &limits);
    unused.sets.get_mut("HV").expect("the set").uses.clear();
    assert!(compile_layers(None, Some(&unused)).messages.is_empty());
}

/// #4305: a known limit of a board-wide kind (silkscreen) in a rule set is
/// one line naming the set and the key, as a set writes scoped rules only;
/// the scoped limits beside it say nothing.
#[test]
fn a_board_wide_limit_in_a_rule_set_is_one_line_naming_the_set_and_the_key() {
    let text = "rule a on via require drill >= 0.2mm then error";
    let limits = [
        ("min_clearance", "0.8mm"),
        ("min_width", "0.2mm"),
        ("min_silk_pad", "0.1mm"),
    ];
    let got = compile_layers(None, Some(&with_set(layer(text), &limits)));
    assert_eq!(got.messages.len(), 1, "{:?}", got.messages);
    assert_eq!(
        got.messages[0].id(),
        Some(ids::DRC_DSL_SET_LIMIT_BOARD_WIDE)
    );
    assert_eq!(
        en_us(got.messages[0].clone()),
        "DRC DSL (project): rule set 'HV' has the limit 'min_silk_pad', which only applies board-wide, not in a rule set; it is not checked"
    );
    // Scoped limits alone say nothing.
    let scoped = with_set(layer(text), &limits[..2]);
    assert!(compile_layers(None, Some(&scoped)).messages.is_empty());
    // A set applied nowhere asks nothing of the board.
    let mut unused = with_set(layer(text), &limits);
    unused.sets.get_mut("HV").expect("the set").uses.clear();
    assert!(compile_layers(None, Some(&unused)).messages.is_empty());
}

/// `layer` with a rule set `HV` whose limits are `limits`, used on the
/// scopes `scopes`.
fn with_set_on(layer: DrcRuleSet, limits: &[(&str, &str)], scopes: &[&str]) -> DrcRuleSet {
    let mut out = with_set(layer, limits);
    let set = out.sets.get_mut("HV").expect("the set");
    set.uses = (scopes.iter())
        .map(|scope| signex_types::project::RuleSetUse {
            scope: scope.to_string(),
            ..Default::default()
        })
        .collect();
    out
}

/// #4310: a set used between two classes applies its clearance only; each
/// other scoped limit is one line per pair use naming the set, the limit
/// and the classes. A use on one class says nothing.
#[test]
fn a_pair_use_names_each_limit_but_the_clearance() {
    let text = "rule a on via require drill >= 0.2mm then error";
    let limits = [("min_clearance", "0.8mm"), ("min_width", "0.2mm")];
    let pair = "class == \"HV\" and other_class == \"LV\"";
    let got = compile_layers(None, Some(&with_set_on(layer(text), &limits, &[pair])));
    assert_eq!(got.messages.len(), 1, "{:?}", got.messages);
    assert_eq!(
        got.messages[0].id(),
        Some(ids::DRC_DSL_SET_LIMIT_NOT_BETWEEN)
    );
    assert_eq!(
        en_us(got.messages[0].clone()),
        "DRC DSL (project): rule set 'HV' has the limit 'min_width', used between the classes 'HV' and 'LV'; only the clearance applies between two classes, so it is not checked there"
    );
    // Two pair uses, two lines; a class use beside them adds none.
    let other = "class == \"HV\" and other_class == \"GND\"";
    let two = with_set_on(layer(text), &limits, &[pair, other, "class == \"HV\""]);
    let two = compile_layers(None, Some(&two)).messages;
    assert_eq!(two.len(), 2);
    assert!(en_us(two[1].clone()).contains("'HV' and 'GND'"), "{two:?}");
    // A clearance alone between two classes says nothing.
    let clearance = with_set_on(layer(text), &limits[..1], &[pair]);
    assert!(compile_layers(None, Some(&clearance)).messages.is_empty());
}

/// #4310: on a pair use, an unknown key keeps its #4303 note and a
/// board-wide key its #4305 note, with no pair note for either; the pair
/// notes come after them.
#[test]
fn a_pair_use_adds_no_pair_note_to_an_unknown_or_board_wide_key() {
    let text = "rule a on via require drill >= 0.2mm then error";
    let limits = [
        ("creepage_min", "2.0mm"),
        ("min_silk_pad", "0.1mm"),
        ("min_width", "0.2mm"),
    ];
    let pair = "class == \"HV\" and other_class == \"LV\"";
    let got = compile_layers(None, Some(&with_set_on(layer(text), &limits, &[pair])));
    let got: Vec<_> = got.messages.iter().map(|m| m.id()).collect();
    assert_eq!(
        got,
        [
            Some(ids::DRC_DSL_SET_LIMIT_NOT_CHECKED),
            Some(ids::DRC_DSL_SET_LIMIT_BOARD_WIDE),
            Some(ids::DRC_DSL_SET_LIMIT_NOT_BETWEEN),
        ]
    );
}
