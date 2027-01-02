//! #4244: the command's answer gives a footprint row whose other library
//! version moves pads the count as `pads_move`; a row whose pads stay has
//! no `pads_move` key. #4582: one that drops free text looks gives the
//! count as `text_looks_lost`.

use serde_json::Value;
use signex_engine::pcb::eco::{ChangeReason, EcoChange, EcoChangeList, EcoGroup, EcoKey, EcoRow};
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::Footprint;
use uuid::Uuid;

use super::answer::{AnswerFor, UpdatePcbAnswer};

/// The answer of a list holding one Change row for U1 that moves
/// `moved_pads` pads and drops `lost_looks` free text looks, as JSON.
fn answer_with(moved_pads: usize, lost_looks: usize) -> Value {
    let with: Footprint = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0xfeed), "reference": "", "value": "",
        "footprint_id": "SOIC-8", "position": {"x": 0.0, "y": 0.0},
        "rotation": 0.0, "layer": "TopCopper", "pads": [], "properties": []
    }))
    .expect("a footprint");
    let footprint = Uuid::from_u128(1);
    let list = EcoChangeList {
        revision: 1,
        rows: vec![EcoRow {
            key: EcoKey::ChangeFootprint(footprint),
            group: EcoGroup::ChangeFootprints,
            change: EcoChange::ChangeFootprint {
                footprint,
                reference: "U1".into(),
                from: "SOIC-8".into(),
                to: FootprintSourceRef {
                    library: Uuid::from_u128(2),
                    footprint: Uuid::from_u128(3),
                    version: "0.0.2".into(),
                },
                reason: ChangeReason::OtherVersion,
                with: Box::new(with),
                moved_pads,
                lost_looks,
            },
            default_on: false,
            on: false,
            blocked: None,
            needs: Vec::new(),
        }],
        notes: Vec::new(),
        pad_locks: Vec::new(),
    };
    let answer = UpdatePcbAnswer::of(
        &list,
        AnswerFor {
            dry_run: true,
            project: std::path::Path::new("demo.snxprj"),
            board: std::path::Path::new("demo.snxpcb"),
            board_revision: 1,
            execute_blocked: None,
            net_classes: Vec::new(),
        },
    );
    serde_json::to_value(answer).expect("JSON")
}

#[test]
fn a_row_whose_pads_move_carries_the_count() {
    let answer = answer_with(8, 0);
    let row = &answer["changes"][0];
    assert_eq!(row["kind"], "change_footprint", "{answer}");
    assert_eq!(row["reason"], "other_version", "{answer}");
    assert_eq!(row["pads_move"], 8, "{answer}");
}

#[test]
fn a_row_whose_pads_stay_has_no_pads_move_key() {
    let answer = answer_with(0, 0);
    let row = answer["changes"][0].as_object().expect("a row");
    assert_eq!(row["kind"], "change_footprint", "{answer}");
    assert!(!row.contains_key("pads_move"), "{answer}");
    assert!(!row.contains_key("text_looks_lost"), "{answer}");
}

/// #4582: a footprint row that drops free text looks gives the count as
/// `text_looks_lost`.
#[test]
fn a_row_that_drops_free_text_looks_carries_the_count() {
    let answer = answer_with(0, 1);
    let row = answer["changes"][0].as_object().expect("a row");
    assert_eq!(row["text_looks_lost"], 1, "{answer}");
    assert!(!row.contains_key("pads_move"), "{answer}");
}
