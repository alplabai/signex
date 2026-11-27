//! #2532 — the Tab form's Position X / Y (a wire's Start and End) are
//! editable: a typed point is where OK places the next object, Y read from
//! the sheet's page origin; untyped fields follow the cursor; the typed
//! point is not carried over to the object after it.

use signex_app::app::{EditMsg, Message, Signex, Tool};
use signex_app::canvas::CanvasEvent;
use signex_app::dock::DockMessage;
use signex_app::panels::{PanelMsg, PositionField, PrePlacementPositionMsg};
use signex_app::toolbar::ToolMessage;
use signex_types::schematic::Point;

use crate::library_place_symbol::{app_with_empty_sheet, doc};

fn panel(app: &mut Signex, msg: PanelMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

fn tab_in(app: &mut Signex, tool: Tool) {
    let _ = app.update(Message::Tool(ToolMessage::SelectTool(tool)));
    let _ = app.update(Message::Tool(ToolMessage::PrePlacementTab));
}

fn type_field(app: &mut Signex, field: PositionField, text: &str) {
    panel(
        app,
        PanelMsg::PrePlacementPosition(PrePlacementPositionMsg::FieldTyped(field, text.to_owned())),
    );
}

/// The stored Y a Y typed as `shown` stands for on the active sheet.
fn stored_y(app: &Signex, shown: f64) -> f64 {
    app.document_view.panel_ctx.shown_y(shown)
}

fn typed(app: &Signex, field: PositionField) -> Option<f64> {
    app.document_view.panel_ctx.typed_coordinate(field)
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

#[test]
fn a_typed_position_and_ok_place_a_net_label_there() {
    let mut app = app_with_empty_sheet();
    tab_in(&mut app, Tool::Label);
    type_field(&mut app, PositionField::X, "101.6");
    type_field(&mut app, PositionField::Y, "76.2");
    panel(&mut app, PanelMsg::ConfirmPrePlacement);

    let labels = &doc(&app).labels;
    assert_eq!(labels.len(), 1, "OK places the label, no click needed");
    let want = Point::new(101.6, stored_y(&app, 76.2));
    assert!(
        near(labels[0].position, want),
        "{:?} != {want:?}",
        labels[0].position
    );
    assert!(!app.interaction_state.active_canvas().placement_paused);
}

#[test]
fn a_typed_position_and_ok_place_a_junction_there() {
    let mut app = app_with_empty_sheet();
    tab_in(&mut app, Tool::Junction);
    type_field(&mut app, PositionField::X, "114.3");
    type_field(&mut app, PositionField::Y, "76.2");
    panel(&mut app, PanelMsg::ConfirmPrePlacement);

    let junctions = &doc(&app).junctions;
    assert_eq!(junctions.len(), 1);
    let want = Point::new(114.3, stored_y(&app, 76.2));
    assert!(
        near(junctions[0].position, want),
        "{:?} != {want:?}",
        junctions[0].position
    );
}

#[test]
fn typed_wire_start_and_end_and_ok_place_one_wire_in_one_undo_step() {
    let mut app = app_with_empty_sheet();
    tab_in(&mut app, Tool::Wire);
    type_field(&mut app, PositionField::X, "88.9");
    type_field(&mut app, PositionField::Y, "63.5");
    type_field(&mut app, PositionField::EndX, "114.3");
    type_field(&mut app, PositionField::EndY, "63.5");
    panel(&mut app, PanelMsg::ConfirmPrePlacement);

    let wires = doc(&app).wires.clone();
    assert_eq!(wires.len(), 1, "one straight wire from Start to End");
    let y = stored_y(&app, 63.5);
    assert!(
        near(wires[0].start, Point::new(88.9, y)),
        "{:?}",
        wires[0].start
    );
    assert!(
        near(wires[0].end, Point::new(114.3, y)),
        "{:?}",
        wires[0].end
    );

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(
        doc(&app).wires.is_empty(),
        "one undo step takes the wire away"
    );
}

#[test]
fn a_cursor_move_updates_the_untyped_fields_only() {
    let mut app = app_with_empty_sheet();
    tab_in(&mut app, Tool::Label);
    type_field(&mut app, PositionField::X, "50");
    let _ = app.update(Message::CanvasEvent(CanvasEvent::CursorAt {
        x: 25.4,
        y: 38.1,
        zoom_pct: 100.0,
    }));
    let pp = app
        .document_view
        .panel_ctx
        .pre_placement
        .as_ref()
        .expect("form open");
    assert!((pp.cursor_x_mm - 25.4).abs() < 1e-3, "{}", pp.cursor_x_mm);
    assert!((pp.cursor_y_mm - 38.1).abs() < 1e-3, "{}", pp.cursor_y_mm);
    assert_eq!(typed(&app, PositionField::X), Some(50.0), "typed X stays");
    assert_eq!(typed(&app, PositionField::Y), None, "Y follows the cursor");
}

#[test]
fn the_typed_position_is_cleared_after_placement() {
    let mut app = app_with_empty_sheet();
    tab_in(&mut app, Tool::Label);
    type_field(&mut app, PositionField::X, "101.6");
    type_field(&mut app, PositionField::Y, "76.2");
    panel(&mut app, PanelMsg::ConfirmPrePlacement);
    assert_eq!(typed(&app, PositionField::X), None);
    assert_eq!(typed(&app, PositionField::Y), None);

    // OK again with nothing typed places nothing more.
    panel(&mut app, PanelMsg::ConfirmPrePlacement);
    assert_eq!(doc(&app).labels.len(), 1);
}

#[test]
fn ok_with_nothing_typed_only_resumes_placing() {
    let mut app = app_with_empty_sheet();
    tab_in(&mut app, Tool::Junction);
    assert!(app.interaction_state.active_canvas().placement_paused);
    panel(&mut app, PanelMsg::ConfirmPrePlacement);
    assert!(!app.interaction_state.active_canvas().placement_paused);
    assert!(doc(&app).junctions.is_empty());
}

/// Location reads the panel's unit, as the placed rows do: 1000 mil typed
/// is 25.4 mm stored, and OK places there.
#[test]
fn a_typed_position_is_read_in_the_panels_unit() {
    use signex_types::coord::Unit;
    let mut app = app_with_empty_sheet();
    app.ui_state.unit = Unit::Mil;
    app.document_view.panel_ctx.unit = Unit::Mil;
    tab_in(&mut app, Tool::Junction);
    type_field(&mut app, PositionField::X, "1000");
    let x = typed(&app, PositionField::X).expect("typed");
    assert!((x - 25.4).abs() < 1e-9, "{x}");
    type_field(&mut app, PositionField::Y, "3000");
    panel(&mut app, PanelMsg::ConfirmPrePlacement);
    let junctions = &doc(&app).junctions;
    assert_eq!(junctions.len(), 1);
    let want = Point::new(25.4, stored_y(&app, 76.2));
    assert!(
        near(junctions[0].position, want),
        "{:?}",
        junctions[0].position
    );
}

/// "12a" in a field refuses OK with the field marked: nothing is placed at
/// a coordinate the field does not show.
#[test]
fn ok_with_a_field_that_does_not_read_places_nothing() {
    let mut app = app_with_empty_sheet();
    tab_in(&mut app, Tool::Junction);
    type_field(&mut app, PositionField::X, "50");
    type_field(&mut app, PositionField::X, "12a");
    panel(&mut app, PanelMsg::ConfirmPrePlacement);
    assert!(doc(&app).junctions.is_empty(), "nothing placed at 50");
    let pp = app
        .document_view
        .panel_ctx
        .pre_placement
        .as_ref()
        .expect("form");
    assert!(pp.position.is_invalid(PositionField::X));
    assert!(app.interaction_state.active_canvas().placement_paused);
    type_field(&mut app, PositionField::X, "12");
    panel(&mut app, PanelMsg::ConfirmPrePlacement);
    assert_eq!(doc(&app).junctions.len(), 1, "a field that reads places");
}

/// How many Messages lines read `needle`, the logger installed first.
fn said(needle: &str) -> usize {
    let _ = signex_app::diagnostics::init_logging();
    signex_app::diagnostics::recent_entries()
        .iter()
        .filter(|entry| entry.message.contains(needle))
        .count()
}

/// A typed wire whose Start and End are the same point (under 1 µm apart,
/// `signex_net::pt_key`) is not placed. #2640: OK says so in Messages and
/// keeps the pause and the typed fields, as a field that does not read does.
#[test]
fn a_typed_wire_with_meeting_ends_is_not_placed() {
    const SAID: &str = "Start and End are the same point";
    let mut app = app_with_empty_sheet();
    tab_in(&mut app, Tool::Wire);
    type_field(&mut app, PositionField::X, "88.9");
    type_field(&mut app, PositionField::Y, "63.5");
    type_field(&mut app, PositionField::EndX, "88.9000001");
    type_field(&mut app, PositionField::EndY, "63.5");
    let before = said(SAID);
    panel(&mut app, PanelMsg::ConfirmPrePlacement);
    assert!(doc(&app).wires.is_empty(), "{:?}", doc(&app).wires);
    assert!(said(SAID) > before, "the refusal reaches Messages");
    assert!(
        app.interaction_state.active_canvas().placement_paused,
        "the pause stays, so Esc still goes back to placing"
    );
    assert_eq!(typed(&app, PositionField::EndX), Some(88.9000001));
    let pp = app.document_view.panel_ctx.pre_placement.as_ref();
    let draft = pp.and_then(|pp| pp.position.draft(PositionField::EndX));
    assert_eq!(draft, Some("88.9000001"), "the typed fields stay");
}

/// #2640: a typed field keeps its text and is read in the unit of the
/// moment: X = 200 typed in mm, then the unit switched to mil, places at
/// 200 mil (5.08 mm), and the field still reads 200.
#[test]
fn a_typed_position_follows_a_unit_switch() {
    use signex_types::coord::Unit;
    let mut app = app_with_empty_sheet();
    panel(&mut app, PanelMsg::SetUnit(Unit::Mm));
    tab_in(&mut app, Tool::Junction);
    type_field(&mut app, PositionField::X, "200");
    type_field(&mut app, PositionField::Y, "76.2");
    panel(&mut app, PanelMsg::SetUnit(Unit::Mil));
    let pp = app.document_view.panel_ctx.pre_placement.as_ref();
    let draft = pp.and_then(|pp| pp.position.draft(PositionField::X));
    assert_eq!(draft, Some("200"), "the field still reads as typed");
    panel(&mut app, PanelMsg::ConfirmPrePlacement);
    let junctions = &doc(&app).junctions;
    assert_eq!(junctions.len(), 1);
    let want = Point::new(5.08, stored_y(&app, 76.2 * 0.0254));
    assert!(
        near(junctions[0].position, want),
        "{:?} != {want:?}",
        junctions[0].position
    );
}

/// #2640: a typed Y is read from the page origin of the moment: 50 typed,
/// then the origin flipped, places 50 from the new origin.
#[test]
fn a_typed_y_follows_a_page_origin_flip() {
    use signex_types::coord::Unit;
    use signex_types::schematic::PageOrigin;
    let mut app = app_with_empty_sheet();
    panel(&mut app, PanelMsg::SetUnit(Unit::Mm));
    tab_in(&mut app, Tool::Junction);
    let origin = app.document_view.panel_ctx.page_origin;
    let flipped = match origin {
        PageOrigin::UpperLeft => PageOrigin::LowerLeft,
        PageOrigin::LowerLeft => PageOrigin::UpperLeft,
    };
    type_field(&mut app, PositionField::X, "101.6");
    type_field(&mut app, PositionField::Y, "50");
    let before = typed(&app, PositionField::Y).expect("reads");
    panel(&mut app, PanelMsg::SetPageOrigin(flipped));
    assert_eq!(app.document_view.panel_ctx.page_origin, flipped);
    let after = typed(&app, PositionField::Y).expect("reads");
    assert!((after - before).abs() > 1.0, "{before} -> {after}");
    panel(&mut app, PanelMsg::ConfirmPrePlacement);
    let junctions = &doc(&app).junctions;
    assert_eq!(junctions.len(), 1);
    let want = Point::new(101.6, stored_y(&app, 50.0));
    assert!(
        near(junctions[0].position, want),
        "{:?} != {want:?}",
        junctions[0].position
    );
}

/// #2640: X = 1e13 is refused at OK, with a Messages line: the sheet could
/// not hold it, so nothing is placed, the form keeps it and the sheet stays
/// saveable.
#[test]
fn a_coordinate_past_the_files_range_is_refused_at_ok() {
    use signex_types::coord::Unit;
    const SAID: &str = "too far out for the sheet to be saved";
    let mut app = app_with_empty_sheet();
    panel(&mut app, PanelMsg::SetUnit(Unit::Mm));
    tab_in(&mut app, Tool::Junction);
    type_field(&mut app, PositionField::X, "1e13");
    type_field(&mut app, PositionField::Y, "76.2");
    let before = said(SAID);
    panel(&mut app, PanelMsg::ConfirmPrePlacement);
    assert!(doc(&app).junctions.is_empty(), "nothing placed");
    assert!(said(SAID) > before, "the refusal reaches Messages");
    assert!(app.interaction_state.active_canvas().placement_paused);
    assert_eq!(typed(&app, PositionField::X), Some(1e13), "the field stays");
    let engine = app.document_state.active_engine().expect("engine");
    assert!(engine.serialize().is_ok(), "the sheet is still saveable");
}
