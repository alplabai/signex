//! A take-back of a replace reports what the discard left in the engine's
//! notice queue, at the take-back and not at some later edit.

use signex_types::schematic::{FillType, Point, SchDrawing};

use super::project_replace::Applied;
use crate::app::handlers::menu::export::tests::current_placement::placed_twice_on_disk;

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

/// The group placed a drawing and the person is typing into it: taking the
/// group back drops the typing, and the notice is drained at the take-back.
#[test]
fn a_take_back_that_drops_a_typed_drawing_edit_reports_it_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root_sheet, _child) = placed_twice_on_disk(&dir);
    let group = app.mint_undo_group();
    let id = uuid::Uuid::now_v7();
    let engine = app.document_state.engines.get_mut(&root_sheet).unwrap();
    engine
        .execute_batch_grouped(
            [signex_engine::Command::PlaceSchDrawing {
                drawing: rect(id, 20.0),
            }],
            Some(group),
        )
        .unwrap();
    engine.preview_drawing(rect(id, 30.0)).unwrap();

    app.roll_back_replace(
        group,
        &[Applied {
            path: root_sheet.clone(),
            tabless: false,
            hits: 1,
            patch: None,
        }],
    );

    let engine = app.document_state.engines.get_mut(&root_sheet).unwrap();
    assert!(engine.document().drawings.is_empty(), "the group is gone");
    assert!(
        engine.take_notices().is_empty(),
        "the take-back already showed the dropped typing"
    );
    assert!(
        crate::diagnostics::recent_entries()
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
    let group = app.mint_undo_group();
    let id = uuid::Uuid::now_v7();
    let engine = app.document_state.engines.get_mut(&root_sheet).unwrap();
    engine
        .execute_batch_grouped(
            [signex_engine::Command::PlaceSchDrawing {
                drawing: rect(id, 20.0),
            }],
            Some(group),
        )
        .unwrap();
    engine.preview_drawing(rect(id, 30.0)).unwrap();
    let before = crate::diagnostics::logged_count(&needle);

    app.roll_back_replace(
        group,
        &[Applied {
            path: root_sheet.clone(),
            tabless: false,
            hits: 1,
            patch: None,
        }],
    );

    assert!(
        crate::diagnostics::logged_count(&needle) > before,
        "the Messages line is in en-XA: {worded}"
    );
}
