use std::collections::HashMap;

use signex_erc::project_rules::{ResolvedRules, profile::builtin_profile, resolve};
use signex_erc::{RuleGroup, RuleKind, Severity};
use signex_i18n::ids;

use super::*;

fn shipped() -> ResolvedRules {
    resolve(&builtin_profile().erc)
}

fn listed(sections: &[RuleSection]) -> Vec<RuleKind> {
    sections
        .iter()
        .flat_map(|s| s.rows.iter().map(|r| r.rule))
        .collect()
}

#[test]
fn the_unfiltered_list_holds_every_rule_under_its_group() {
    let sections = rule_sections(
        &HashMap::new(),
        &shipped(),
        false,
        "",
        signex_i18n::I18n::en_us_ref(),
    );
    let groups: Vec<RuleGroup> = sections.iter().map(|s| s.group).collect();
    assert_eq!(groups, RuleGroup::ALL);
    assert_eq!(listed(&sections).len(), RuleKind::ALL.len());
    for section in &sections {
        for row in &section.rows {
            assert_eq!(row.rule.group(), section.group);
            assert_eq!(row.severity, row.rule.default_severity());
            assert!(!row.changed, "{:?}", row.rule);
        }
    }
}

#[test]
fn changed_only_keeps_only_the_rules_that_differ_from_the_shipped_profile() {
    let overrides = HashMap::from([
        (RuleKind::UnusedPin, Severity::Off),
        (RuleKind::PartWithoutMpn, Severity::Warning),
        // Set to what it ships at: not a change.
        (
            RuleKind::DanglingWire,
            RuleKind::DanglingWire.default_severity(),
        ),
        // An on/off-only rule switched "on" at another level is still on.
        (RuleKind::PinTypeConflict, Severity::Warning),
    ]);
    let sections = rule_sections(
        &overrides,
        &shipped(),
        true,
        "",
        signex_i18n::I18n::en_us_ref(),
    );
    assert_eq!(
        listed(&sections),
        [RuleKind::UnusedPin, RuleKind::PartWithoutMpn]
    );
    assert!(sections.iter().flat_map(|s| &s.rows).all(|r| r.changed));
    let groups: Vec<RuleGroup> = sections.iter().map(|s| s.group).collect();
    assert_eq!(
        groups,
        [RuleGroup::Pins, RuleGroup::Parts],
        "empty groups drop"
    );
    assert_eq!(changed_rule_count(&overrides, &shipped()), 2);
}

#[test]
fn changed_only_with_nothing_changed_lists_nothing() {
    assert!(
        rule_sections(
            &HashMap::new(),
            &shipped(),
            true,
            "",
            signex_i18n::I18n::en_us_ref()
        )
        .is_empty()
    );
}

#[test]
fn the_filter_matches_rule_names_ignoring_case() {
    let sections = rule_sections(
        &HashMap::new(),
        &shipped(),
        false,
        "  BUS LABEL ",
        signex_i18n::I18n::en_us_ref(),
    );
    assert_eq!(listed(&sections), [RuleKind::BusLabelOnWire]);
    let sections = rule_sections(
        &HashMap::new(),
        &shipped(),
        false,
        "sheet pin",
        signex_i18n::I18n::en_us_ref(),
    );
    assert_eq!(
        listed(&sections),
        [
            RuleKind::BadHierSheetPin,
            RuleKind::SheetPinUnconnected,
            RuleKind::SheetPinDirectionConflict
        ]
    );
    assert!(
        rule_sections(
            &HashMap::new(),
            &shipped(),
            false,
            "no such rule",
            signex_i18n::I18n::en_us_ref()
        )
        .is_empty()
    );
}

#[test]
fn the_filter_and_changed_only_combine() {
    let overrides = HashMap::from([
        (RuleKind::UnusedPin, Severity::Off),
        (RuleKind::OrphanLabel, Severity::Error),
    ]);
    let sections = rule_sections(
        &overrides,
        &shipped(),
        true,
        "label",
        signex_i18n::I18n::en_us_ref(),
    );
    assert_eq!(listed(&sections), [RuleKind::OrphanLabel]);
}

#[test]
fn only_the_lower_triangle_of_the_matrix_is_drawn() {
    let cells = lower_triangle(&HashMap::new(), &shipped());
    assert_eq!(cells.len(), signex_erc::PinAxis::ALL.len());
    for (row, line) in cells.iter().enumerate() {
        assert_eq!(line.len(), row + 1, "row {row}");
        for (col, cell) in line.iter().enumerate() {
            assert_eq!((cell.row, cell.col), (row as u8, col as u8));
            assert!(cell.col <= cell.row);
            assert_eq!(
                cell.severity,
                signex_erc::pin_matrix::baseline_cell(cell.row, cell.col)
            );
            assert!(!cell.changed);
        }
    }
    assert_eq!(cells.iter().flatten().count(), 21);
}

#[test]
fn a_changed_matrix_cell_is_marked_and_upper_cells_are_not_drawn() {
    // PowerOut x PowerOut ships as Error; NC x Input ships as Off.
    let overrides = HashMap::from([
        ((4, 4), Severity::Warning),
        ((5, 0), Severity::Warning),
        ((0, 5), Severity::Warning),
    ]);
    let cells = lower_triangle(&overrides, &shipped());
    let changed: Vec<(u8, u8)> = cells
        .iter()
        .flatten()
        .filter(|c| c.changed)
        .map(|c| (c.row, c.col))
        .collect();
    assert_eq!(changed, [(4, 4), (5, 0)]);
    assert_eq!(cells[4][4].severity, Severity::Warning);
}

#[test]
fn a_rule_control_offers_four_levels_and_an_on_off_rule_two() {
    let segments = severity_segments(RuleKind::UnusedPin, Severity::Warning);
    let values: Vec<Severity> = segments.iter().map(|s| s.value).collect();
    assert_eq!(
        values,
        [
            Severity::Error,
            Severity::Warning,
            Severity::Info,
            Severity::Off
        ]
    );
    let selected: Vec<bool> = segments.iter().map(|s| s.selected).collect();
    assert_eq!(selected, [false, true, false, false]);

    let on_off = severity_segments(RuleKind::PinTypeConflict, Severity::Error);
    assert_eq!(on_off.len(), 2);
    assert_eq!(on_off[0].label, ids::DIALOG_RULES_ON);
    assert_eq!(
        on_off[0].value,
        RuleKind::PinTypeConflict.default_severity()
    );
    assert!(on_off[0].selected && !on_off[1].selected);
    let off = severity_segments(RuleKind::PinTypeConflict, Severity::Off);
    assert!(!off[0].selected && off[1].selected);
}

/// Mockup row 148: the rule the matrix sets shows only On / Off plus a link
/// to the matrix; no other rule has the link.
#[test]
fn only_the_rule_the_matrix_sets_shows_on_off_and_the_matrix_link() {
    for rule in RuleKind::ALL {
        let labels: Vec<_> = severity_segments(rule, rule.default_severity())
            .iter()
            .map(|s| s.label)
            .collect();
        if rule.is_on_off_only() {
            assert_eq!(labels, [ids::DIALOG_RULES_ON, ids::DIALOG_RULES_OFF]);
            assert_eq!(
                matrix_link(rule),
                Some(ids::PREFERENCES_RULES_MATRIX_LINK),
                "{rule:?}"
            );
        } else {
            assert_eq!(labels.len(), 4, "{rule:?}");
            assert_eq!(matrix_link(rule), None, "{rule:?}");
        }
    }
    assert!(RuleKind::PinTypeConflict.is_on_off_only());
}

/// The link names the matrix, in plain catalog text.
#[test]
fn the_matrix_link_says_the_matrix_sets_the_severity() {
    let words =
        signex_i18n::I18n::en_us_ref().message_plain(ids::PREFERENCES_RULES_MATRIX_LINK, &[]);
    assert_eq!(words, "Severity set in the matrix");
}

#[test]
fn every_group_has_a_catalog_heading() {
    let headings: std::collections::HashSet<_> =
        RuleGroup::ALL.into_iter().map(group_heading).collect();
    assert_eq!(headings.len(), RuleGroup::ALL.len());
}

/// The shipped rules are resolved once and are the built-in profile's.
#[test]
fn the_shipped_rules_are_the_builtin_profile_resolved_once() {
    assert_eq!(*shipped_rules(), shipped());
    assert!(
        std::ptr::eq(shipped_rules(), shipped_rules()),
        "every frame reads the same value"
    );
}

const THEMES: [signex_types::theme::ThemeId; 2] = [
    signex_types::theme::ThemeId::GraphiteLight,
    signex_types::theme::ThemeId::GraphiteDark,
];

/// Mockup row 148: Rule Profiles lists Off first, then E, W, I; the ERC
/// dialog keeps E, W, I, Off. An on/off rule reads Off, On in Rule Profiles.
#[test]
fn rule_profiles_start_the_control_with_off() {
    use super::severity_control::{SeverityLook, ordered_segments};
    let labels = |look, rule, current| -> Vec<_> {
        ordered_segments(rule, current, look)
            .iter()
            .map(|s| s.label)
            .collect()
    };
    let (e, w, i, off) = (
        ids::DIALOG_RULES_ERROR_SHORT,
        ids::DIALOG_RULES_WARNING_SHORT,
        ids::DIALOG_RULES_INFO_SHORT,
        ids::DIALOG_RULES_OFF,
    );
    let rule = RuleKind::UnusedPin;
    assert_eq!(
        labels(SeverityLook::ToneText, rule, Severity::Warning),
        [off, e, w, i]
    );
    assert_eq!(
        labels(SeverityLook::Solid, rule, Severity::Warning),
        [e, w, i, off]
    );
    assert_eq!(
        labels(
            SeverityLook::ToneText,
            RuleKind::PinTypeConflict,
            Severity::Error
        ),
        [off, ids::DIALOG_RULES_ON]
    );
}

/// ERC dialog (mockup `.sevseg`): the picked segment is a solid tone fill
/// with paper text. Rule Profiles: a raised chip with the tone as its text.
#[test]
fn the_picked_segment_is_solid_in_the_dialog_and_tone_text_in_profiles() {
    use super::severity_control::{SeverityLook, segment_colors};
    use crate::styles::{ti, tokens::resolve};
    for id in THEMES {
        let t = signex_types::theme::theme_tokens(id);
        let r = resolve(&t);
        let pick = |look, value| segment_colors(&t, &r, look, (value, false), true);
        let (fill, ink, _) = pick(SeverityLook::Solid, Severity::Error);
        assert_eq!((fill, ink), (ti(t.error), ti(t.paper)), "{id:?}");
        let (fill, ink, _) = pick(SeverityLook::Solid, Severity::Warning);
        assert_eq!((fill, ink), (ti(t.warning), ti(t.paper)), "{id:?}");
        let (fill, ink, raised) = pick(SeverityLook::Solid, Severity::Off);
        assert_eq!((fill, ink, raised), (r.raised, ti(t.text), true), "{id:?}");
        let (fill, ink, raised) = pick(SeverityLook::ToneText, Severity::Info);
        assert_eq!((fill, ink, raised), (r.raised, r.info, true), "{id:?}");
        let (fill, ink, _) = pick(SeverityLook::ToneText, Severity::Error);
        assert_eq!((fill, ink), (r.raised, ti(t.error)), "{id:?}");
        // "On" is a word: plain ink on the chip.
        let (_, ink, _) = segment_colors(
            &t,
            &r,
            SeverityLook::ToneText,
            (Severity::Error, true),
            true,
        );
        assert_eq!(ink, ti(t.text), "{id:?}");
        let (fill, ink, _) = segment_colors(
            &t,
            &r,
            SeverityLook::ToneText,
            (Severity::Error, false),
            false,
        );
        assert_eq!((fill, ink), (iced::Color::TRANSPARENT, r.ink3), "{id:?}");
    }
}

/// Laid out, Rule Profiles reads Off, E, W, I left to right and the ERC
/// dialog E, W, I, Off, in both Graphite themes.
#[test]
fn the_control_is_laid_out_in_each_surfaces_order() {
    use crate::layout_probe::lay_out_texts;
    fn open_rule(_: RuleKind) {}
    for id in THEMES {
        let t = signex_types::theme::theme_tokens(id);
        let i18n = signex_i18n::I18n::en_us();
        let none = HashMap::new();
        let none_cells = HashMap::new();
        for in_profiles in [true, false] {
            let editor = RuleEditor {
                i18n: &i18n,
                tokens: &t,
                severity: &none,
                pin_matrix: &none_cells,
                shipped: shipped_rules(),
                editable: true,
                changed_only: false,
                filter: "",
                on_severity: |_, _| (),
                on_pin_cell: |_, _| (),
                on_changed_only: |_| (),
                on_filter: |_| (),
                on_open_rule: in_profiles.then_some(open_rule as fn(RuleKind)),
                on_open_matrix: None,
            };
            let line = one_rule_line(&editor, RuleKind::UnusedPin);
            let texts = lay_out_texts(line, iced::Size::new(600.0, 100.0));
            let x = |s: &str| {
                texts
                    .iter()
                    .find(|t| t.text == s)
                    .unwrap_or_else(|| panic!("no {s:?}: {texts:#?}"))
                    .bounds
                    .x
            };
            if in_profiles {
                assert!(
                    x("Off") < x("E") && x("E") < x("W") && x("W") < x("I"),
                    "{id:?}"
                );
            } else {
                assert!(
                    x("E") < x("W") && x("W") < x("I") && x("I") < x("Off"),
                    "{id:?}"
                );
            }
        }
    }
}

/// A hand-edited file may override a pair only on its upper cell: the
/// drawn lower cell shows that override, as the check reads it.
#[test]
fn a_pair_overridden_only_on_its_upper_cell_is_drawn_with_that_override() {
    let hand = signex_erc::pin_matrix::baseline_cell(4, 1).cycled();
    let overrides = HashMap::from([((1, 4), hand)]);
    let cells = lower_triangle(&overrides, &shipped());
    let cell = cells[4][1];
    assert_eq!((cell.row, cell.col), (4, 1));
    assert_eq!(cell.severity, hand);
    assert!(cell.changed, "it differs from the shipped matrix");
}
