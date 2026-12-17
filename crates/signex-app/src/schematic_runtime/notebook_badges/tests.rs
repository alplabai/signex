//! Notebook flags on the sheet: one flag per kind on each part and net
//! label (Caner, 2026-12-02), their colours, hit test and scenes.

use super::*;
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::theme_ext::{success_color, text_secondary, warning_color};

fn part(id: u128, reference: &str, x: f64) -> Symbol {
    Symbol {
        uuid: uuid::Uuid::from_u128(id),
        lib_id: "Device:R".into(),
        reference: reference.into(),
        position: Point::new(x, 0.0),
        ..Symbol::default()
    }
}

fn sheet() -> SchematicRenderSnapshot {
    let mut port = part(3, "#PWR1", 40.0);
    port.is_power = true;
    SchematicSheet {
        symbols: vec![part(1, "U3", 0.0), part(2, "R1", 20.0), port],
        labels: vec![Label::new("VBUS", Point::new(60.0, 10.0), LabelType::Net)],
        ..SchematicSheet::default()
    }
}

fn mark(kind: AnnotationKind, tone: BadgeTone, count: u32) -> BadgeMark {
    BadgeMark { kind, tone, count }
}

/// U3: three open issues and a decision; VBUS: a passing measurement.
fn badges() -> NotebookBadges {
    let mut badges = NotebookBadges::default();
    badges.parts.insert(
        "U3".into(),
        vec![
            mark(AnnotationKind::Issue, BadgeTone::OpenIssue, 3),
            mark(AnnotationKind::Decision, BadgeTone::Notes, 1),
        ],
    );
    badges.nets.insert(
        "VBUS".into(),
        vec![mark(AnnotationKind::Measurement, BadgeTone::Pass, 1)],
    );
    badges
}

fn ink() -> NotebookBadgeInk {
    NotebookBadgeInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight))
}

#[test]
fn a_named_part_carries_one_flag_per_kind_in_a_row_from_its_top_right_corner() {
    let snapshot = sheet();
    let scale = 4.0;
    let placed = placed_badges(&snapshot, &badges(), &Designators::new(), scale);
    let u3: Vec<&PlacedBadge> = (placed.iter())
        .filter(|b| b.target == BadgeTarget::Part("U3".into()))
        .collect();
    assert_eq!(
        u3.iter().map(|b| b.mark).collect::<Vec<_>>(),
        [
            mark(AnnotationKind::Issue, BadgeTone::OpenIssue, 3),
            mark(AnnotationKind::Decision, BadgeTone::Notes, 1),
        ],
        "a flag per kind, in kind order"
    );
    let bbox = symbol_bounds(&snapshot, &snapshot.symbols[0]);
    assert_eq!(u3[0].foot, [bbox.max_x as f32, bbox.min_y as f32]);
    let m = metrics(scale);
    let gap = m.step_mm - m.pennant_width_mm;
    let next = u3[0].foot[0] + badge_metrics(scale, 3).pennant_width_mm + gap;
    assert_eq!(
        u3[1].foot,
        [next, u3[0].foot[1]],
        "side by side, one gap apart"
    );
    assert!(gap > m.stroke_mm, "the flags do not touch");
    assert!(
        u3.iter().all(|b| b.corner == u3[0].corner),
        "one row, one corner"
    );
    let inputs = badge_inputs(&placed, &ink());
    assert_eq!(inputs.len(), 3, "U3's two flags and the VBUS label's one");
    assert_eq!(inputs[0].color, to_rgba(ink().kind(AnnotationKind::Issue)));
    assert_eq!(
        inputs[1].color,
        to_rgba(ink().kind(AnnotationKind::Decision))
    );
    assert_eq!(inputs[0].text_color, to_rgba(ink().count));
}

#[test]
fn a_net_label_carries_its_net_flags() {
    let placed = placed_badges(&sheet(), &badges(), &Designators::new(), 4.0);
    let net = placed
        .iter()
        .find(|b| b.target == BadgeTarget::Net("VBUS".into()))
        .expect("the label has a flag");
    assert_eq!(net.mark.kind, AnnotationKind::Measurement);
    assert_eq!(net.mark.tone, BadgeTone::Pass);
    assert!(net.foot[0] >= 60.0, "at the label's right edge");
}

/// #3682: labels `" VBUS"` and `VBUS` join one net, so both carry VBUS's
/// flags and the status bar counts the net once.
#[test]
fn a_padded_label_carries_its_nets_flags_and_the_net_counts_once() {
    let mut snapshot = sheet();
    snapshot
        .labels
        .push(Label::new(" VBUS", Point::new(60.0, 30.0), LabelType::Net));
    let placed = placed_badges(&snapshot, &badges(), &Designators::new(), 4.0);
    let vbus = (placed.iter())
        .filter(|b| b.target == BadgeTarget::Net("VBUS".into()))
        .count();
    assert_eq!(vbus, 2, "a flag on each label");
    let counted = badged_on_sheet(&snapshot, &badges(), &Designators::new());
    assert_eq!(counted, (1, 1), "U3 and the VBUS net");
}

/// Caner (2026-12-02): each flag takes its own kind's colour, or the
/// status colour its own blocks give; no ranking across kinds.
#[test]
fn a_flag_takes_its_kind_colour_or_its_own_status_colour() {
    use AnnotationKind as K;
    use BadgeTone as T;
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(theme);
        let ink = NotebookBadgeInk::from_tokens(&tokens);
        let colour = |kind, tone| ink.of(&mark(kind, tone, 1));
        assert_eq!(
            colour(K::Issue, T::OpenIssue),
            error_color(&tokens),
            "{theme:?}"
        );
        assert_eq!(colour(K::Warning, T::OpenIssue), warning_color(&tokens));
        assert_eq!(colour(K::Bug, T::OpenIssue), ink.kind(K::Bug));
        assert_eq!(colour(K::Hazard, T::Hazard), ink.kind(K::Hazard));
        assert_eq!(colour(K::Measurement, T::Pass), success_color(&tokens));
        assert_eq!(colour(K::Measurement, T::Failing), error_color(&tokens));
        assert_eq!(colour(K::Note, T::Notes), text_secondary(&tokens));
        assert_eq!(colour(K::Decision, T::Notes), ink.kind(K::Decision));
        assert_eq!(colour(K::Calculation, T::Notes), ink.kind(K::Calculation));
        for closed in [K::Issue, K::Bug, K::Hazard, K::Warning, K::Measurement] {
            assert_eq!(
                colour(closed, T::Notes),
                ink.notes,
                "{theme:?} {closed:?}: nothing open or checked"
            );
        }
        assert_ne!(ink.kind(K::Bug), ink.kind(K::Issue));
        assert_ne!(ink.kind(K::Hazard), ink.failing);
        let mitigated = mark(K::Hazard, T::Notes, 1);
        assert_eq!(
            ink.ink_on(&mitigated),
            ink.count,
            "only an open hazard is dark"
        );
    }
}

#[test]
fn a_part_is_matched_by_the_designator_the_canvas_draws() {
    let mut badges = NotebookBadges::default();
    badges.parts.insert(
        "U7".into(),
        vec![mark(AnnotationKind::Note, BadgeTone::Notes, 1)],
    );
    // This placement draws U3 as U7.
    let mut shown = Designators::new();
    shown.insert(uuid::Uuid::from_u128(1), "U7".into());
    let placed = placed_badges(&sheet(), &badges, &shown, 4.0);
    assert_eq!(placed.len(), 1);
    assert_eq!(placed[0].target, BadgeTarget::Part("U7".into()));
}

#[test]
fn no_badges_without_a_named_part_or_while_switched_off() {
    let off = NotebookBadgeView {
        badges: None,
        ink: ink(),
    };
    assert!(!off.has_badges());
    let mut elsewhere = NotebookBadges::default();
    for part in ["Q9", "#PWR1"] {
        elsewhere.parts.insert(
            part.into(),
            vec![mark(AnnotationKind::Note, BadgeTone::Notes, 1)],
        );
    }
    assert!(
        placed_badges(&sheet(), &elsewhere, &Designators::new(), 4.0).is_empty(),
        "a part on another sheet and a power port carry no flag"
    );
}

#[test]
fn the_flag_under_the_pointer_is_found_on_its_pole_or_pennant() {
    let placed = placed_badges(&sheet(), &badges(), &Designators::new(), 4.0);
    let scale = 4.0;
    let m = metrics(scale);
    let pennant_mid = |foot: [f32; 2]| {
        [
            foot[0] + m.pennant_width_mm * 0.5,
            foot[1] - m.pole_mm + 0.1,
        ]
    };
    let found = |at| badge_at(&placed, at, scale).map(|b| (b.target.clone(), b.mark.kind));
    let u3 = BadgeTarget::Part("U3".into());
    assert_eq!(
        found(pennant_mid(placed[0].foot)),
        Some((u3.clone(), AnnotationKind::Issue))
    );
    assert_eq!(
        found(pennant_mid(placed[1].foot)),
        Some((u3, AnnotationKind::Decision)),
        "the second flag of the row is its own"
    );
    let below = [placed[0].foot[0], placed[0].foot[1] + 1.0];
    assert!(badge_at(&placed, below, scale).is_none());
}

#[test]
fn marks_come_from_the_notebook_badges() {
    let (blocks, _) = signex_notebook::scan(
        "#annotation(kind: \"issue\", status: \"open\")[#component(\"U3\") on #net(\"VBUS\")]\n\
         #annotation(kind: \"decision\")[Use the LDO for #component(\"U3\")]\n\
         #annotation(kind: \"issue\", status: \"resolved\")[#component(\"U3\") again]\n",
    );
    let found = signex_notebook::badges([("design.snxnbk", blocks.as_slice())]);
    let marks = NotebookBadges::from_badges(&found);
    assert_eq!(
        marks.parts.get("U3").map(Vec::as_slice),
        Some(
            &[
                mark(AnnotationKind::Issue, BadgeTone::OpenIssue, 2),
                mark(AnnotationKind::Decision, BadgeTone::Notes, 1),
            ][..]
        )
    );
    assert_eq!(
        marks.nets.get("VBUS").map(Vec::as_slice),
        Some(&[mark(AnnotationKind::Issue, BadgeTone::OpenIssue, 1)][..])
    );
    assert!(NotebookBadges::default().is_empty());
}

/// #3088: the counts are a scene of their own, drawn after the pennants,
/// so no pennant covers its number; a flag of one block has none.
#[test]
fn the_counts_are_drawn_after_the_pennants() {
    let placed = placed_badges(&sheet(), &badges(), &Designators::new(), 4.0);
    let theme = ResolvedTheme::builtin_default();
    let [pennants, counts] = badge_scenes(&placed, &ink(), &theme, 4.0);
    assert_eq!(
        pennants.overlay_polygons.len(),
        3,
        "U3's two flags and VBUS"
    );
    assert_eq!(pennants.overlay_lines.len(), 3);
    assert!(pennants.texts.is_empty(), "no number under a pennant");
    let numbers: Vec<&str> = counts.texts.iter().map(|t| t.content.as_str()).collect();
    assert_eq!(
        numbers,
        ["3"],
        "only the Issue flag has more than one block"
    );
    assert!(counts.overlay_polygons.is_empty() && counts.overlay_lines.is_empty());
    assert!(counts.texts.iter().all(|t| t.color == to_rgba(ink().count)));
}

#[test]
fn a_flag_keeps_its_screen_size_at_any_zoom() {
    let (near, far) = (metrics(8.0), metrics(2.0));
    assert!((near.pole_mm * 8.0 - POLE_PX).abs() < 1e-3);
    assert!((far.pole_mm * 2.0 - POLE_PX).abs() < 1e-3);
    assert!((near.text_mm * 8.0 - TEXT_PX).abs() < 1e-3);
}
