//! #3509 (mockup row 228): a row that removes a part from the schematic
//! draws its "Remove from schematic" tick, and only a ticked row can take
//! Update schematic; a row set to Update schematic draws its staged change on
//! a line under it, from the Object column, in the light and dark themes.

use signex_engine::pcb::eco::{
    Direction, EcoChange, EcoGroup, EcoKey, EcoRow, StagedChange, TakeChange, TakeKey, TakeList,
    TakeRow, Unavailable, board_part_unit,
};
use signex_i18n::I18n;
use signex_types::pcb::Footprint;
use signex_types::schematic::InstancePath;
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::link_row_tests::{app_with, laid_out};
use super::staged::staged_text;
use crate::app::compare_board::CompareBoardMsg;
use crate::app::{Message, Signex};
use crate::layout_probe::{LaidOutText, find};

const TP3: Uuid = Uuid::from_u128(0xa4);
const C6: Uuid = Uuid::from_u128(0x301);

fn eco_row(key: EcoKey, group: EcoGroup, change: EcoChange) -> EcoRow {
    EcoRow {
        key,
        group,
        change,
        default_on: true,
        on: true,
        blocked: None,
        needs: Vec::new(),
    }
}

/// TP3 is only on the board.
fn remove_tp3() -> EcoRow {
    eco_row(
        EcoKey::RemoveFootprint(TP3),
        EcoGroup::RemoveFootprints,
        EcoChange::RemoveFootprint {
            footprint: TP3,
            reference: "TP3".into(),
        },
    )
}

/// C6 is only in the schematic.
fn add_c6() -> EcoRow {
    let footprint: Footprint = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0xc6), "reference": "C6", "value": "100nF",
        "position": {"x": 0.0, "y": 0.0}, "layer": "TopCopper"
    }))
    .expect("a footprint");
    eco_row(
        EcoKey::AddFootprint {
            sheet: InstancePath::root(),
            part: C6,
        },
        EcoGroup::AddFootprints,
        EcoChange::AddFootprint {
            footprint: Box::new(footprint),
        },
    )
}

fn takes() -> TakeList {
    let add = TakeRow {
        key: TakeKey::AddPart(TP3),
        change: TakeChange::AddPart {
            footprint: TP3,
            sheet: InstancePath::root(),
            unit: board_part_unit(TP3),
            relink: true,
            reference: "TP3".into(),
            value: "TestPoint".into(),
            binding: "TP_1mm".into(),
            footprint_id: "TP_1mm".into(),
            footprint_name: "TP_1mm".into(),
            pads: vec!["1".into()],
        },
        blocked: None,
    };
    let remove = TakeRow {
        key: TakeKey::RemovePart {
            sheet: InstancePath::root(),
            part: C6,
        },
        change: TakeChange::RemovePart {
            sheet: InstancePath::root(),
            units: vec![C6],
            designator: "C6".into(),
        },
        blocked: None,
    };
    TakeList {
        rows: vec![add, remove],
    }
}

/// The dialog on `rows` with the takes attached, as the dialog has them.
fn app_on(rows: Vec<EcoRow>) -> Signex {
    let mut app = app_with(rows, Vec::new());
    let state = app.ui_state.compare_board.as_mut().unwrap();
    state.report.as_mut().unwrap().attach_takes(takes());
    app
}

fn first_row_id(app: &Signex) -> signex_engine::pcb::eco::CompareRowId {
    let state = app.ui_state.compare_board.as_ref().unwrap();
    state.report.as_ref().unwrap().rows[0].id()
}

fn first_row(app: &Signex) -> signex_engine::pcb::eco::CompareRow {
    let state = app.ui_state.compare_board.as_ref().unwrap();
    state.report.as_ref().unwrap().rows[0].clone()
}

fn staged_line<'a>(laid: &'a [LaidOutText], start: &str) -> &'a LaidOutText {
    laid.iter()
        .find(|t| t.text.starts_with(start))
        .unwrap_or_else(|| panic!("no staged line {start:?}: {laid:#?}"))
}

#[test]
fn a_removal_row_draws_its_opt_in_and_only_a_ticked_row_takes_update_schematic() {
    let mut app = app_on(vec![add_c6()]);
    let laid = laid_out(&app);
    let tick = find(&laid, "Remove from schematic").bounds;
    let caption = find(&laid, "Add to board").bounds;
    assert!(
        (tick.y - caption.y).abs() < 2.0 && tick.x < caption.x,
        "the tick leads the Action caption: {tick:?} {caption:?}"
    );
    assert_eq!(
        first_row(&app).unavailable(Direction::UpdateSchematic),
        Some(Unavailable::RemovalNotOptedIn)
    );
    let id = first_row_id(&app);
    let _ = app.update(Message::from(CompareBoardMsg::RowDirectionPicked {
        row: id.clone(),
        direction: Direction::UpdateSchematic,
    }));
    assert_ne!(first_row(&app).direction, Direction::UpdateSchematic);

    let _ = app.update(Message::from(CompareBoardMsg::RemovalOptInToggled {
        row: id.clone(),
        on: true,
    }));
    assert!(first_row(&app).removal_opted_in);
    let _ = app.update(Message::from(CompareBoardMsg::RowDirectionPicked {
        row: id,
        direction: Direction::UpdateSchematic,
    }));
    assert_eq!(first_row(&app).direction, Direction::UpdateSchematic);
    let laid = laid_out(&app);
    staged_line(&laid, "Staged: C6");
}

#[test]
fn a_staged_change_draws_under_its_row_in_both_themes() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut app = app_on(vec![remove_tp3()]);
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        let laid = laid_out(&app);
        assert!(
            laid.iter().all(|t| !t.text.starts_with("Staged:")),
            "{theme:?}: a skipped row stages nothing"
        );

        let id = first_row_id(&app);
        let _ = app.update(Message::from(CompareBoardMsg::RowDirectionPicked {
            row: id,
            direction: Direction::UpdateSchematic,
        }));
        let laid = laid_out(&app);
        let expected = staged_text(
            I18n::en_us_ref(),
            &StagedChange::AddPart {
                designator: "TP3".into(),
                value: "TestPoint".into(),
                footprint: "TP_1mm".into(),
            },
        )
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "");
        let line = staged_line(&laid, "Staged: TP3");
        assert_eq!(line.text, expected, "{theme:?}");
        let caption = find(&laid, "Add to schematic").bounds;
        let object = find(&laid, "Object").bounds;
        assert!(line.bounds.y > caption.y, "{theme:?}: under the row");
        assert!(
            line.bounds.x >= object.x - 1.0,
            "{theme:?}: from the Object column: {:?} {object:?}",
            line.bounds
        );
        assert!(
            line.bounds.x + line.bounds.width <= 1440.0,
            "{theme:?}: inside the dialog"
        );
    }
}
