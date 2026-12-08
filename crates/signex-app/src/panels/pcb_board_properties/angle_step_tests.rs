//! #3672: Grid Manager's Angle step row, after Fast Grids, with the hint
//! under it only while a step is on.

use signex_types::coord::Unit;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_options::AngleStep;

use crate::app::Signex;
use crate::layout_probe::lay_out_texts;
use crate::panels::PanelContext;
use crate::panels::pcb_board_properties::PcbBoardSummary;

const WINDOW: iced::Size = iced::Size::new(320.0, 4000.0);
const HINT: &str = "Footprint rotation lands on multiples of this angle.";

fn context(step: AngleStep) -> PanelContext {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": uuid::Uuid::from_u128(1),
        "outline": [
            {"x": 0.0, "y": 0.0}, {"x": 50.0, "y": 0.0},
            {"x": 50.0, "y": 40.0}, {"x": 0.0, "y": 40.0}
        ]
    }))
    .unwrap();
    board.options.angle_step = step;
    let (app, _boot) = Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.has_pcb = true;
    ctx.unit = Unit::Mm;
    ctx.pcb_board = Some(Box::new(PcbBoardSummary::of(&board, "board".into(), 0)));
    ctx
}

fn texts(ctx: &PanelContext) -> Vec<String> {
    lay_out_texts(crate::panels::properties::view_properties(ctx), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn the_angle_step_row_follows_fast_grids_and_comes_before_add_grid() {
    let texts = texts(&context(AngleStep::Off));
    let at = |wanted: &str| texts.iter().position(|t| t == wanted);
    let fast = at("Fast Grids").expect("Fast Grids in the Grid Manager");
    let step = at("Angle step").unwrap_or_else(|| panic!("Angle step in {texts:?}"));
    let add = at("+ Add Grid").unwrap_or_else(|| panic!("+ Add Grid in {texts:?}"));
    assert!(fast < step && step < add, "{texts:?}");
}

#[test]
fn the_hint_shows_only_while_a_step_is_on() {
    let off = texts(&context(AngleStep::Off));
    assert!(!off.iter().any(|t| t == HINT), "{off:?}");
    let on = texts(&context(AngleStep::Deg15));
    assert!(on.iter().any(|t| t == HINT), "{on:?}");
}
