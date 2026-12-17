//! `timing_lane_unmatched` and `timing_lane_binding_stale` (#3522, mockup
//! #85): Info findings per lane, named by the diagram's display name, at the
//! lane's band.

use std::sync::Arc;

use signex_types::schematic::{
    LabelType, LaneBinding, Point, SchDrawing, SchTimingDiagram, SchematicSheet, SelectedItem,
    SelectedKind,
};
use uuid::Uuid;

use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;
use crate::engine::run_all_with_config;
use crate::pin_matrix::ErcConfig;
use crate::{RuleKind, Severity};

const SPI: &str = r#"{ signal: [
  { name: "SCK", wave: "p..." },
  { name: "WP_N", wave: "1..." },
  { name: "DQ2", wave: "x=x." }
], head: { text: "spi-read" } }"#;

const NO_HEAD: &str = r#"{ signal: [{ name: "WP_N", wave: "1..." }] }"#;

fn sheet_with(source: &str, name: &str, size_mm: [f64; 2]) -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    sheet.labels.push(signex_types::schematic::Label::new(
        "SCK",
        Point::new(0.0, 0.0),
        LabelType::Net,
    ));
    let mut diagram = SchTimingDiagram::new(
        Uuid::from_u128(9),
        Point::new(100.0, 50.0),
        source.to_string(),
        size_mm,
    );
    diagram.name = name.to_string();
    sheet.drawings.push(SchDrawing::TimingDiagram(diagram));
    sheet
}

/// A net label `name` on `sheet`, so a binding to `name` is in scope.
fn net_label(sheet: &mut SchematicSheet, name: &str) {
    sheet.labels.push(signex_types::schematic::Label::new(
        name,
        Point::new(0.0, 0.0),
        LabelType::Net,
    ));
}

fn bind(sheet: &mut SchematicSheet, binding: LaneBinding) {
    if let Some(SchDrawing::TimingDiagram(d)) = sheet.drawings.last_mut() {
        d.bindings.push(binding);
    }
}

fn found(sheet: &SchematicSheet, config: &ErcConfig, kind: RuleKind) -> Vec<Diagnostic> {
    run_all_with_config(&ErcContext::from_snapshot(sheet), config)
        .into_iter()
        .filter(|d| d.rule_kind == kind)
        .collect()
}

fn messages(found: &[Diagnostic]) -> Vec<&str> {
    found.iter().map(|d| d.message.as_str()).collect()
}

#[test]
fn a_lane_with_no_net_is_one_info_named_by_the_head_text() {
    let sheet = sheet_with(SPI, "", [0.0, 0.0]);
    let hits = found(&sheet, &ErcConfig::default(), RuleKind::TimingLaneUnmatched);
    assert_eq!(
        messages(&hits),
        [
            "Lane WP_N of spi-read matches no net",
            "Lane DQ2 of spi-read matches no net"
        ]
    );
    assert!(hits.iter().all(|d| d.severity == Severity::Info));
    assert_eq!(
        hits[0].primary,
        Some(SelectedItem::new(Uuid::from_u128(9), SelectedKind::Drawing))
    );
}

#[test]
fn the_name_wins_over_the_head_and_the_number_is_the_last_fallback() {
    let named = sheet_with(SPI, "flash timing", [0.0, 0.0]);
    let hits = found(&named, &ErcConfig::default(), RuleKind::TimingLaneUnmatched);
    assert_eq!(hits[0].message, "Lane WP_N of flash timing matches no net");
    let bare = sheet_with(NO_HEAD, "", [0.0, 0.0]);
    let hits = found(&bare, &ErcConfig::default(), RuleKind::TimingLaneUnmatched);
    assert_eq!(
        messages(&hits),
        ["Lane WP_N of Timing diagram 1 matches no net"]
    );
}

#[test]
fn a_project_net_matches_and_two_ignoring_case_do_not() {
    let sheet = sheet_with(NO_HEAD, "", [0.0, 0.0]);
    let one = ErcConfig::default().with_project_net_names(Arc::new(vec!["WP_N".into()]));
    assert!(found(&sheet, &one, RuleKind::TimingLaneUnmatched).is_empty());
    let two =
        ErcConfig::default().with_project_net_names(Arc::new(vec!["Wp_n".into(), "wp_N".into()]));
    assert_eq!(found(&sheet, &two, RuleKind::TimingLaneUnmatched).len(), 1);
}

#[test]
fn a_stale_binding_is_its_own_info_and_not_unmatched() {
    let mut sheet = sheet_with(SPI, "", [0.0, 0.0]);
    net_label(&mut sheet, "D2");
    bind(
        &mut sheet,
        LaneBinding {
            lane: 2,
            lane_name: "DATA2".into(),
            net: "D2".into(),
            unknown: Default::default(),
        },
    );
    let config = ErcConfig::default();
    let stale = found(&sheet, &config, RuleKind::TimingLaneBindingStale);
    assert_eq!(
        messages(&stale),
        ["Lane DQ2 of spi-read was bound as DATA2"]
    );
    assert_eq!(stale[0].severity, Severity::Info);
    let unmatched = found(&sheet, &config, RuleKind::TimingLaneUnmatched);
    assert_eq!(
        messages(&unmatched),
        ["Lane WP_N of spi-read matches no net"]
    );
}

#[test]
fn a_current_binding_raises_nothing() {
    let mut sheet = sheet_with(NO_HEAD, "", [0.0, 0.0]);
    net_label(&mut sheet, "WP");
    bind(
        &mut sheet,
        LaneBinding {
            lane: 0,
            lane_name: "WP_N".into(),
            net: "WP".into(),
            unknown: Default::default(),
        },
    );
    let config = ErcConfig::default();
    assert!(found(&sheet, &config, RuleKind::TimingLaneUnmatched).is_empty());
    assert!(found(&sheet, &config, RuleKind::TimingLaneBindingStale).is_empty());
}

#[test]
fn a_binding_to_a_net_the_design_lacks_is_unmatched_and_names_the_net() {
    // Bound to NOPE, never a net; and to D2, a project net, which links.
    let mut sheet = sheet_with(SPI, "", [0.0, 0.0]);
    for (lane, name, net) in [(1, "WP_N", "NOPE"), (2, "DQ2", "D2")] {
        let binding = LaneBinding {
            lane,
            lane_name: name.into(),
            net: net.into(),
            unknown: Default::default(),
        };
        bind(&mut sheet, binding);
    }
    let config = ErcConfig::default().with_project_net_names(Arc::new(vec!["D2".into()]));
    let hits = found(&sheet, &config, RuleKind::TimingLaneUnmatched);
    assert_eq!(
        messages(&hits),
        ["Lane WP_N of spi-read is bound to NOPE, which is not a net of this design"]
    );
    assert_eq!(hits[0].severity, Severity::Info);
    assert!(found(&sheet, &config, RuleKind::TimingLaneBindingStale).is_empty());

    // The same binding once D2 is gone from the project: named, not silent.
    let hits = found(&sheet, &ErcConfig::default(), RuleKind::TimingLaneUnmatched);
    assert_eq!(
        messages(&hits),
        [
            "Lane WP_N of spi-read is bound to NOPE, which is not a net of this design",
            "Lane DQ2 of spi-read is bound to D2, which is not a net of this design"
        ]
    );
}

#[test]
fn each_finding_sits_at_its_lanes_band_inside_the_box() {
    let sheet = sheet_with(SPI, "", [60.0, 30.0]);
    let hits = found(&sheet, &ErcConfig::default(), RuleKind::TimingLaneUnmatched);
    let (wp, dq) = (hits[0].location, hits[1].location);
    assert!(wp.y < dq.y, "lanes top to bottom: {wp:?} {dq:?}");
    // Inside the box: 60 mm wide from x = 100, below its top at y = 50.
    for at in [wp, dq] {
        assert!(at.x > 100.0 && at.x < 160.0 && at.y > 50.0, "{at:?}");
    }
}

#[test]
fn a_sheet_without_a_diagram_reads_no_lane_names() {
    let sheet = SchematicSheet::default();
    let ctx = ErcContext::from_snapshot(&sheet);
    assert!(ctx.timing.diagrams.is_empty() && ctx.timing.sheet_nets.is_empty());
}
