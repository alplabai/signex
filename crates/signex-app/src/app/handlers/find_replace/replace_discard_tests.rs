//! A take-back of a replace reports what the discard left in the engine's
//! notice queue, at the take-back and not at some later edit.

use std::path::Path;

use signex_types::schematic::{FillType, Point, SchDrawing};

use super::project_replace::REPLACE_RULES;
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::current_placement::placed_twice_on_disk;
use crate::app::state::sheet_group::SheetGroupRun;
use crate::test_scope::OwnLines;

fn rect(id: uuid::Uuid, right: f64) -> SchDrawing {
    SchDrawing::Rect {
        uuid: id,
        start: Point::new(0.0, 0.0),
        end: Point::new(right, 10.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    }
}

/// A run that placed a drawing on `sheet`, with the person typing into it.
fn typing_into_a_placed_drawing(app: &mut Signex, sheet: &Path) -> SheetGroupRun {
    let id = uuid::Uuid::now_v7();
    let place = signex_engine::Command::PlaceSchDrawing {
        drawing: rect(id, 20.0),
    };
    let mut run = SheetGroupRun::new(app.mint_undo_group(), REPLACE_RULES);
    let ran = app.run_group_sheet(&mut run, "Replace", sheet, false, vec![place]);
    assert_eq!(ran, Ok(true));
    let engine = app.document_state.engines.get_mut(sheet).unwrap();
    engine.preview_drawing(rect(id, 30.0)).unwrap();
    run
}

/// The group placed a drawing and the person is typing into it: taking the
/// group back drops the typing, and the notice is drained at the take-back.
#[test]
fn a_take_back_that_drops_a_typed_drawing_edit_reports_it_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root_sheet, _child) = placed_twice_on_disk(&dir);
    let run = typing_into_a_placed_drawing(&mut app, &root_sheet);

    let caught = OwnLines::begin();
    app.put_group_back(run, "Replace");

    let engine = app.document_state.engines.get_mut(&root_sheet).unwrap();
    assert!(engine.document().drawings.is_empty(), "the group is gone");
    assert!(
        engine.take_notices().is_empty(),
        "the take-back already showed the dropped typing"
    );
    assert!(
        caught
            .lines()
            .iter()
            .any(|entry| entry.message.contains("the value you typed was dropped"))
    );
}

/// #2559: the notice a take-back drains is worded in the user's language,
/// not in en-US.
#[test]
fn a_take_back_notice_is_worded_in_the_users_language() {
    use signex_i18n::{I18n, LanguagePref};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root_sheet, _child) = placed_twice_on_disk(&dir);
    let pseudo = I18n::new(&LanguagePref::Locale("en-XA".into()));
    let notice = signex_engine::EngineNotice::TypedDrawingEditDropped;
    let worded = crate::app::engine_notices::notice_line(&pseudo, &notice);
    let english = crate::app::engine_notices::notice_line(&I18n::en_us(), &notice);
    let needle: String = worded.chars().take(30).collect();
    assert!(!english.contains(&needle), "{worded} | {english}");
    app.ui_state.i18n = std::sync::Arc::new(pseudo);
    let run = typing_into_a_placed_drawing(&mut app, &root_sheet);
    let caught = OwnLines::begin();

    app.put_group_back(run, "Replace");

    assert!(
        caught.count(&needle) > 0,
        "the Messages line is in en-XA: {worded}"
    );
}
