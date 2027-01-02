//! #4582: a Change row counts the free text looks its replace drops, as a
//! footprint swap does (`lost_free_text_looks`): a text given a look of its
//! own on the board keeps it only when the new footprint has a text of the
//! same words on the same layer. The Report... text says how many are lost.

use signex_types::pcb::FpGraphic;
use signex_types::pcb_text_face::FreeTextStyle;

use super::fixture::*;
use super::*;

/// A free text `text` on the top silkscreen with look `style`.
fn free_text(text: &str, style: FreeTextStyle) -> FpGraphic {
    let graphic: FpGraphic = serde_json::from_value(serde_json::json!({
        "graphic_type": "text", "layer": "TopSilkscreen", "text": text,
        "font_size": 1.0, "position": {"x": 0.0, "y": 1.0}
    }))
    .expect("a text drawing");
    FpGraphic {
        text_style: style,
        ..graphic
    }
}

/// U1's list when its free text `J5`, mirrored on the board, meets a new
/// footprint whose only free text reads `new_text`.
fn list_for(new_text: &str) -> EcoChangeList {
    let old = resolved("CONN", 0x458, "1.0.0", &["1"]);
    let mut placed = board_fp(0xa1, "U1", "CONN", &[0x201], &old, (20.0, 10.0));
    let own = FreeTextStyle {
        mirrored: Some(true),
        ..FreeTextStyle::default()
    };
    placed.graphics = vec![free_text("J5", own)];
    let mut to = resolved("CONN-2", 0x459, "1.0.0", &["1"]);
    to.footprint.graphics = vec![free_text(new_text, FreeTextStyle::default())];
    let design = Design::new(
        board(vec![placed]),
        vec![part("U1", &[0x201], "CONN", Ok(to))],
        netlist(&[]),
    );
    design.diff()
}

fn lost_looks(list: &EcoChangeList) -> usize {
    match list
        .row(&EcoKey::ChangeFootprint(u(0xa1)))
        .map(|row| &row.change)
    {
        Some(EcoChange::ChangeFootprint { lost_looks, .. }) => *lost_looks,
        other => panic!("U1 has no footprint row: {other:?}"),
    }
}

#[test]
fn a_change_to_a_footprint_whose_text_differs_reports_one_lost_look() {
    let list = list_for("J6");
    assert_eq!(lost_looks(&list), 1);
    let report = report_text(&list);
    assert!(
        report.contains(
            "; 1 free text look is lost: the new footprint has no text of the same \
             words on the same layer"
        ),
        "{report}"
    );
}

#[test]
fn a_change_that_keeps_the_text_loses_no_look() {
    let list = list_for("J5");
    assert_eq!(lost_looks(&list), 0);
    let report = report_text(&list);
    assert!(!report.contains("free text look"), "{report}");
}
