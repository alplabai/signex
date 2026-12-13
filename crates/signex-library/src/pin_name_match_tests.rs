use super::*;

/// The USB-C receptacle of mockup row 227: pins numbered 1-8, pads numbered
/// by name, two pads numbered GND, and pin 8 overridden by hand to SBU2.
const USB_C_PINS: [(&str, &str); 8] = [
    ("1", "VBUS"),
    ("2", "CC1"),
    ("3", "CC2"),
    ("4", "GND"),
    ("5", "SHIELD"),
    ("6", "GND"),
    ("7", "SBU1_A"),
    ("8", "SB2"),
];
const USB_C_PADS: [&str; 9] = ["VBUS", "CC1", "CC2", "GND", "GND", "SH", "SBU1", "SBU2", ""];

fn usb_c(replace_overrides: bool) -> NameMatch {
    let overrides = [PinPadOverride::new("8", "SBU2")];
    match_pins_by_name(&USB_C_PINS, &USB_C_PADS, &overrides, replace_overrides)
}

fn pins(numbers: &[&str]) -> Vec<String> {
    numbers.iter().map(|n| n.to_string()).collect()
}

#[test]
fn exact_names_match_ignoring_case_and_spaces() {
    let outcome = match_pins_by_name(
        &[("1", "vbus"), ("2", " CC 1 "), ("3", "NC")],
        &["VBUS", "CC1", "3"],
        &[],
        false,
    );
    assert_eq!(
        outcome.exact,
        [
            PinPadOverride::new("1", "VBUS"),
            PinPadOverride::new("2", "CC1"),
        ]
    );
    assert!(outcome.suggestions.is_empty() && outcome.ambiguous.is_empty());
    assert!(outcome.left.is_empty(), "pin 3 lands on pad 3 by number");
}

#[test]
fn the_mockup_receptacle_fills_three_suggests_two_and_names_the_gnd_pair() {
    let outcome = usb_c(false);
    assert_eq!(
        outcome.exact,
        [
            PinPadOverride::new("1", "VBUS"),
            PinPadOverride::new("2", "CC1"),
            PinPadOverride::new("3", "CC2"),
        ]
    );
    assert_eq!(outcome.kept, [PinPadOverride::new("8", "SBU2")]);
    assert_eq!(
        outcome.ambiguous,
        [AmbiguousName {
            name: "GND".into(),
            pins: pins(&["4", "6"]),
            pads: pins(&["GND"]),
            why: Ambiguity::SharedPinName,
        }]
    );
    let offered: Vec<(&str, &str, NearMatch)> = outcome
        .suggestions
        .iter()
        .map(|s| (s.pin.as_str(), s.pad.as_str(), s.why))
        .collect();
    assert_eq!(
        offered,
        [
            ("5", "SH", NearMatch::Abbreviation),
            ("7", "SBU1", NearMatch::Prefix),
        ]
    );
    assert_eq!(outcome.left, pins(&["4", "5", "6", "7"]));
}

#[test]
fn a_typed_override_is_replaced_only_when_asked_and_only_by_an_exact_name() {
    let overrides = [PinPadOverride::new("1", "B"), PinPadOverride::new("2", "A")];
    let pins_ = [("1", "A"), ("2", "Z")];
    let kept = match_pins_by_name(&pins_, &["A", "B"], &overrides, false);
    assert!(kept.exact.is_empty());
    assert_eq!(kept.kept, overrides);

    // Pin 2's name "Z" has no exact pad, so its override 2->A stays even
    // when replacing; applying pin 1's match onto A would put two pins on
    // pad A, so it is reported as taken instead.
    let replaced = match_pins_by_name(&pins_, &["A", "B"], &overrides, true);
    assert!(replaced.exact.is_empty());
    assert_eq!(
        replaced.ambiguous,
        [AmbiguousName {
            name: "A".into(),
            pins: pins(&["1", "2"]),
            pads: pins(&["A"]),
            why: Ambiguity::PadTaken,
        }]
    );
    assert_eq!(
        replaced.kept,
        [PinPadOverride::new("2", "A")],
        "pin 2's name has no exact pad, so its override stays"
    );
}

#[test]
fn a_lone_typed_override_is_replaced_by_its_exact_name_only_when_asked() {
    let overrides = [PinPadOverride::new("1", "B")];
    let kept = match_pins_by_name(&[("1", "A")], &["A", "B"], &overrides, false);
    assert!(kept.exact.is_empty());
    assert_eq!(kept.kept, overrides);

    let replaced = match_pins_by_name(&[("1", "A")], &["A", "B"], &overrides, true);
    assert_eq!(replaced.exact, [PinPadOverride::new("1", "A")]);
    assert!(replaced.kept.is_empty() && replaced.ambiguous.is_empty());
}

#[test]
fn a_second_run_finds_every_match_in_place_and_changes_nothing() {
    let first = usb_c(false);
    let mut overrides = vec![PinPadOverride::new("8", "SBU2")];
    overrides.extend(first.exact.iter().cloned());
    let again = match_pins_by_name(&USB_C_PINS, &USB_C_PADS, &overrides, false);
    assert!(again.changes_nothing());
    assert_eq!(again.in_place, pins(&["1", "2", "3"]));
    assert_eq!(again.kept, [PinPadOverride::new("8", "SBU2")]);
}

#[test]
fn duplicate_pin_names_are_reported_not_guessed() {
    let outcome = match_pins_by_name(&[("1", "GND"), ("2", "gnd")], &["GND", "1"], &[], false);
    assert!(outcome.exact.is_empty());
    assert_eq!(outcome.ambiguous.len(), 1);
    assert_eq!(outcome.ambiguous[0].why, Ambiguity::SharedPinName);
    assert_eq!(outcome.ambiguous[0].pins, pins(&["1", "2"]));
}

#[test]
fn pads_differing_only_in_case_are_ambiguous() {
    let outcome = match_pins_by_name(&[("1", "EP")], &["EP", "ep"], &[], false);
    assert!(outcome.exact.is_empty());
    assert_eq!(
        outcome.ambiguous,
        [AmbiguousName {
            name: "EP".into(),
            pins: pins(&["1"]),
            pads: pins(&["EP", "ep"]),
            why: Ambiguity::SeveralPads,
        }]
    );
    assert_eq!(outcome.left, pins(&["1"]));
}

#[test]
fn several_equally_near_pads_are_ambiguous() {
    let outcome = match_pins_by_name(&[("1", "GND")], &["GND_1", "GND_2"], &[], false);
    assert!(outcome.suggestions.is_empty());
    assert_eq!(outcome.ambiguous[0].why, Ambiguity::SeveralNearPads);
    assert_eq!(outcome.ambiguous[0].pads, pins(&["GND_1", "GND_2"]));
}

#[test]
fn one_pad_near_two_pins_is_ambiguous() {
    let outcome = match_pins_by_name(&[("1", "SBU1_A"), ("2", "SBU1_B")], &["SBU1"], &[], false);
    assert!(outcome.suggestions.is_empty());
    assert_eq!(
        outcome.ambiguous,
        [AmbiguousName {
            name: "SBU1".into(),
            pins: pins(&["1", "2"]),
            pads: pins(&["SBU1"]),
            why: Ambiguity::SharedNearPad,
        }]
    );
}

#[test]
fn each_near_rule_is_named_and_the_strongest_wins() {
    let near = |pin: &str, pad: &str| near_rule(&name_key(pin).unwrap(), &name_key(pad).unwrap());
    assert_eq!(near("V_BUS", "VBUS"), Some(NearMatch::Punctuation));
    assert_eq!(near("PA01", "PA1"), Some(NearMatch::LeadingZero));
    assert_eq!(near("007", "7"), Some(NearMatch::LeadingZero));
    assert_eq!(near("SBU1_A", "SBU1"), Some(NearMatch::Prefix));
    assert_eq!(near("SHIELD", "SH"), Some(NearMatch::Abbreviation));
    assert_eq!(near("GROUND", "GND"), Some(NearMatch::Abbreviation));
    // Numbers must agree, and a near rule never counts an exact name.
    assert_eq!(near("CC1", "CC12"), None);
    assert_eq!(near("100", "10"), None);
    assert_eq!(near("VBUS", "vbus"), None);
    // A pin that is near two pads by different rules takes the stronger.
    let outcome = match_pins_by_name(&[("1", "V_BUS")], &["VBUS", "V_BUS_X"], &[], false);
    assert_eq!(outcome.suggestions.len(), 1);
    assert_eq!(outcome.suggestions[0].pad, "VBUS");
}

#[test]
fn no_name_matching_changes_nothing() {
    // Mockup row 227, third state: an op-amp whose pads are numbered 1-8.
    let pins_: Vec<(&str, &str)> = vec![
        ("1", "OUTA"),
        ("2", "-INA"),
        ("3", "+INA"),
        ("4", "V-"),
        ("5", "+INB"),
        ("6", "-INB"),
        ("7", "OUTB"),
        ("8", "V+"),
    ];
    let pads = ["1", "2", "3", "4", "5", "6", "7", "8"];
    let outcome = match_pins_by_name(&pins_, &pads, &[], false);
    assert_eq!(outcome, NameMatch::default());
}

#[test]
fn an_exact_match_onto_a_pad_another_pin_stays_on_is_reported_not_applied() {
    // Pin 2 stays on pad 2 by its number, so pin 1 (named 2) must not join it.
    let outcome = match_pins_by_name(&[("1", "2"), ("2", "X")], &["1", "2"], &[], false);
    assert!(outcome.exact.is_empty());
    assert_eq!(
        outcome.ambiguous,
        [AmbiguousName {
            name: "2".into(),
            pins: pins(&["1", "2"]),
            pads: pins(&["2"]),
            why: Ambiguity::PadTaken,
        }]
    );
    assert!(outcome.left.is_empty(), "both pins stay on their own pads");
}

#[test]
fn an_exact_match_onto_a_pad_a_typed_override_holds_is_reported() {
    let overrides = [PinPadOverride::new("3", "A")];
    let outcome = match_pins_by_name(&[("1", "A"), ("3", "Z")], &["A", "1"], &overrides, false);
    assert!(outcome.exact.is_empty());
    assert_eq!(outcome.ambiguous[0].why, Ambiguity::PadTaken);
    assert_eq!(outcome.ambiguous[0].pins, pins(&["1", "3"]));
    assert_eq!(outcome.kept, overrides);
}

#[test]
fn an_exact_match_is_applied_when_the_pin_on_its_pad_moves_away_too() {
    let outcome = match_pins_by_name(&[("1", "2"), ("2", "X")], &["1", "2", "X"], &[], false);
    assert_eq!(
        outcome.exact,
        [PinPadOverride::new("1", "2"), PinPadOverride::new("2", "X")]
    );
    assert!(outcome.ambiguous.is_empty() && outcome.left.is_empty());

    // Two pins named after each other's pads swap.
    let swap = match_pins_by_name(&[("1", "2"), ("2", "1")], &["1", "2"], &[], false);
    assert_eq!(
        swap.exact,
        [PinPadOverride::new("1", "2"), PinPadOverride::new("2", "1")]
    );
    assert!(swap.ambiguous.is_empty());
}

#[test]
fn a_refused_match_keeps_its_pin_in_place_and_refuses_the_match_onto_that_pin() {
    // Pin 3 holds pad 3, so pin 2 (named 3) stays on pad 2, so pin 1
    // (named 2) cannot have pad 2 either.
    let outcome = match_pins_by_name(
        &[("1", "2"), ("2", "3"), ("3", "Z")],
        &["1", "2", "3"],
        &[],
        false,
    );
    assert!(outcome.exact.is_empty());
    let taken: Vec<(&str, &[String])> = outcome
        .ambiguous
        .iter()
        .map(|a| (a.pads[0].as_str(), a.pins.as_slice()))
        .collect();
    assert_eq!(
        taken,
        [("2", &pins(&["1", "2"])[..]), ("3", &pins(&["2", "3"])[..])]
    );
}

/// Each pin's pad once `outcome`'s exact matches are applied over `overrides`.
fn placed(
    pins_: &[(&str, &str)],
    overrides: &[PinPadOverride],
    outcome: &NameMatch,
) -> Vec<String> {
    pins_
        .iter()
        .map(|(number, _)| {
            let applied = outcome
                .exact
                .iter()
                .find(|o| o.symbol_pin_number == *number);
            match applied {
                Some(o) => o.footprint_pad_number.clone(),
                None => PinPadOverride::pad_for_pin(overrides, number).0.to_string(),
            }
        })
        .collect()
}

#[test]
fn no_run_leaves_two_pins_on_one_pad() {
    // Every naming of three pins from a small pool, against every subset of
    // a small pad set, with and without a typed override.
    const NAMES: [&str; 7] = ["1", "2", "3", "A", "a", "B", ""];
    const PADS: [&str; 5] = ["1", "2", "3", "A", "B"];
    let override_sets = [vec![], vec![PinPadOverride::new("3", "A")]];
    let mut runs = 0;
    for code in 0..NAMES.len().pow(3) {
        let names = [NAMES[code % 7], NAMES[code / 7 % 7], NAMES[code / 49 % 7]];
        let pins_ = [("1", names[0]), ("2", names[1]), ("3", names[2])];
        for mask in 0..1u32 << PADS.len() {
            let pads: Vec<&str> = (0..PADS.len())
                .filter(|&i| mask & (1 << i) != 0)
                .map(|i| PADS[i])
                .collect();
            for overrides in &override_sets {
                for replace in [false, true] {
                    let outcome = match_pins_by_name(&pins_, &pads, overrides, replace);
                    let on = placed(&pins_, overrides, &outcome);
                    for pad in &pads {
                        let count = on.iter().filter(|p| p == pad).count();
                        assert!(
                            count <= 1,
                            "{count} pins on pad {pad}: {pins_:?} {pads:?} {overrides:?} \
                             replace={replace} -> {outcome:?}"
                        );
                    }
                    runs += 1;
                }
            }
        }
    }
    assert_eq!(runs, 343 * 32 * 4);
}

#[test]
fn a_pin_without_a_name_is_left_alone() {
    let outcome = match_pins_by_name(&[("1", "~"), ("2", "")], &["~", "A"], &[], false);
    assert!(outcome.exact.is_empty() && outcome.suggestions.is_empty());
    assert_eq!(outcome.left, pins(&["1", "2"]));
}

/// #3550: pins 1 GND and 2 SH, pads 1 and SHIELD. The run suggests 2 →
/// SHIELD; once pin 1 is typed onto SHIELD, taking that suggestion is
/// refused and reported, never handed out.
#[test]
fn a_suggestion_whose_pad_was_taken_since_the_run_is_not_handed_out() {
    let numbers = ["1", "2"];
    let mut run = match_pins_by_name(&[("1", "GND"), ("2", "SH")], &["1", "SHIELD"], &[], false);
    assert_eq!(run.suggestions.len(), 1, "{run:?}");
    let typed = [PinPadOverride::new("1", "SHIELD")];
    assert_eq!(run.take_suggestion("2", &numbers, &typed), None);
    assert!(run.suggestions.is_empty(), "the suggestion is spent");
    assert_eq!(
        run.ambiguous.last(),
        Some(&AmbiguousName {
            name: "SH".into(),
            pins: pins(&["2", "1"]),
            pads: vec!["SHIELD".into()],
            why: Ambiguity::SuggestionTaken,
        })
    );
}

/// #3550: a pin whose typed override was removed is back on the pad of its
/// own number, so a suggestion of that pad for another pin is refused.
#[test]
fn a_pin_back_on_its_own_number_takes_that_pad() {
    let mut run = NameMatch {
        suggestions: vec![PinPadSuggestion {
            pin: "2".into(),
            name: "P1".into(),
            pad: "1".into(),
            why: NearMatch::LeadingZero,
        }],
        ..NameMatch::default()
    };
    assert_eq!(run.take_suggestion("2", &["1", "2"], &[]), None);
    assert_eq!(run.ambiguous[0].why, Ambiguity::SuggestionTaken);
}

#[test]
fn a_suggestion_whose_pad_is_still_free_is_handed_out() {
    let mut run = match_pins_by_name(&[("1", "GND"), ("2", "SH")], &["1", "SHIELD"], &[], false);
    let taken = run.take_suggestion("2", &["1", "2"], &[]);
    assert_eq!(taken.map(|s| s.pad), Some("SHIELD".to_string()));
    assert!(run.suggestions.is_empty() && run.ambiguous.is_empty());
    assert_eq!(run.take_suggestion("2", &["1", "2"], &[]), None, "once");
}

/// Each pin and pad name is turned into a key once per run, not once per
/// pin it is compared with (#3757).
#[test]
fn each_name_is_keyed_once_per_run() {
    let mut owned_pins: Vec<(String, String)> = Vec::new();
    let mut owned_pads: Vec<String> = Vec::new();
    for i in 0..60 {
        let (pin_name, pad) = if i % 2 == 0 {
            (format!("SIG{i}"), format!("SIG{i}"))
        } else {
            (format!("VBUS{i}"), format!("V_BUS{i}"))
        };
        owned_pins.push(((i + 1).to_string(), pin_name));
        owned_pads.push(pad);
    }
    owned_pins.push(("61".into(), "GND".into()));
    owned_pins.push(("62".into(), "GND".into()));
    owned_pads.push("GND".into());
    let pins: Vec<(&str, &str)> = owned_pins
        .iter()
        .map(|(number, name)| (number.as_str(), name.as_str()))
        .collect();
    let pads: Vec<&str> = owned_pads.iter().map(String::as_str).collect();

    let before = name_key_calls();
    let outcome = match_pins_by_name(&pins, &pads, &[], false);
    let calls = name_key_calls() - before;

    assert_eq!(outcome.exact.len(), 30);
    assert_eq!(outcome.suggestions.len(), 30);
    assert_eq!(outcome.ambiguous.len(), 1);
    assert_eq!(outcome.ambiguous[0].why, Ambiguity::SharedPinName);
    assert!(
        calls <= pins.len() + pads.len(),
        "{calls} keys for {} pins and {} pads",
        pins.len(),
        pads.len()
    );
}
