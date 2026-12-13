//! #2345 in the footprint editor: its camera lives in the canvas widget, so
//! the canvas follows a new size itself at the first event laid out at it
//! (a window resize or a dock drag alike). A view still at its fit is fitted
//! again; any other view keeps its centre and zoom.

use iced::widget::canvas::{self, Program};
use iced::{Color, Event, Point, Rectangle, mouse, window};

use crate::app::FootprintDocument;
use crate::library::editor::footprint::state::CourtyardRect;
use crate::library::messages::{EditorMsg, FootprintEditorMsg, LibraryMessage};
use crate::library::state::EditorAddress;

use super::{FootprintCanvas, FootprintCanvasState, MIN_SCALE};

const SMALL: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 800.0,
    height: 600.0,
};
const LARGE: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 1400.0,
    height: 900.0,
};

/// A `.snxfpt` tab's editor with a courtyard to fit.
fn document() -> FootprintDocument {
    let file = signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("f"));
    let mut doc = FootprintDocument::new(std::path::PathBuf::from("resize.snxfpt"), file);
    doc.draft.content.courtyard_mm = Some(CourtyardRect {
        min_x: -3.0,
        min_y: -2.0,
        max_x: 3.0,
        max_y: 2.0,
    });
    doc
}

fn canvas_for<'a>(doc: &'a FootprintDocument, cache: &'a canvas::Cache) -> FootprintCanvas<'a> {
    FootprintCanvas {
        state: &doc.gui.state,
        content: &doc.draft.content,
        address: EditorAddress::new(
            doc.path.clone(),
            String::new(),
            signex_library::RowId::from_uuid(uuid::Uuid::nil()),
        ),
        bg_color: Color::WHITE,
        grid_color: Color::BLACK,
        cache,
        sketch: None,
        silk_f: &[],
        silk_b: &[],
        generated_silk: &[],
        layer_graphics: &[],
        zoom_step: 1.1,
        trackpad_pan: false,
        wheel_mode: Default::default(),
        mirror_card: None,
        body_3d: None,
        grid_visible: true,
    }
}

/// One redraw of the canvas laid out at `bounds`; what it published.
fn redraw(
    fpc: &FootprintCanvas<'_>,
    cstate: &mut FootprintCanvasState,
    bounds: Rectangle,
) -> Option<LibraryMessage> {
    let event = Event::Window(window::Event::RedrawRequested(std::time::Instant::now()));
    fpc.update(cstate, &event, bounds, mouse::Cursor::Unavailable)
        .and_then(|a| a.into_inner().0)
}

/// A camera that fitted the footprint at its first frame, laid out at `bounds`.
fn fitted_at(fpc: &FootprintCanvas<'_>, bounds: Rectangle) -> FootprintCanvasState {
    let mut cstate = FootprintCanvasState::default();
    redraw(fpc, &mut cstate, bounds);
    assert!(cstate.did_initial_fit);
    cstate
}

fn centre(bounds: Rectangle) -> Point {
    Point::new(bounds.width / 2.0, bounds.height / 2.0)
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3 * a.abs().max(1.0)
}

#[test]
fn growing_the_canvas_refits_a_fitted_footprint() {
    let doc = document();
    let cache = canvas::Cache::new();
    let fpc = canvas_for(&doc, &cache);
    let mut cstate = fitted_at(&fpc, SMALL);

    let published = redraw(&fpc, &mut cstate, LARGE);

    let expected = fitted_at(&fpc, LARGE);
    assert!(
        close(cstate.scale, expected.scale)
            && close(cstate.offset.x, expected.offset.x)
            && close(cstate.offset.y, expected.offset.y),
        "not the fit of the new size: {cstate:?} vs {expected:?}"
    );
    assert!(
        matches!(
            published,
            Some(LibraryMessage::EditorEvent {
                msg: EditorMsg::Footprint(FootprintEditorMsg::ViewScaleChanged { px_per_mm, .. }),
                ..
            }) if px_per_mm == cstate.scale
        ),
        "the refit scale reaches the status bar: {published:?}"
    );
}

#[test]
fn growing_the_canvas_keeps_the_centre_and_zoom_of_a_zoomed_footprint() {
    let doc = document();
    let cache = canvas::Cache::new();
    let fpc = canvas_for(&doc, &cache);
    let mut cstate = fitted_at(&fpc, SMALL);
    cstate.zoom_about(centre(SMALL), 1.5, MIN_SCALE);
    let (world, scale) = (cstate.screen_to_world(centre(SMALL)), cstate.scale);

    redraw(&fpc, &mut cstate, LARGE);

    let after = cstate.screen_to_world(centre(LARGE));
    assert!(
        (after.0 - world.0).abs() < 1e-3 && (after.1 - world.1).abs() < 1e-3,
        "the centre moved: {world:?} -> {after:?}"
    );
    assert_eq!(cstate.scale, scale, "the zoom changed");
}

#[test]
fn a_canvas_of_the_same_size_leaves_the_camera() {
    let doc = document();
    let cache = canvas::Cache::new();
    let fpc = canvas_for(&doc, &cache);
    let mut cstate = fitted_at(&fpc, SMALL);
    cstate.pan_by(iced::Vector::new(5.0, 7.0));
    let (offset, scale) = (cstate.offset, cstate.scale);

    redraw(&fpc, &mut cstate, SMALL);

    assert_eq!((cstate.offset, cstate.scale), (offset, scale));
}

/// The widget state outlives a tab switch; another footprint's fit is not
/// this one's, so its view keeps its centre instead of refitting.
#[test]
fn another_footprints_fit_is_not_refitted() {
    let doc = document();
    let cache = canvas::Cache::new();
    let mut cstate = fitted_at(&canvas_for(&doc, &cache), SMALL);
    let other = FootprintCanvas {
        address: EditorAddress::new(
            std::path::PathBuf::from("other.snxfpt"),
            String::new(),
            signex_library::RowId::from_uuid(uuid::Uuid::nil()),
        ),
        ..canvas_for(&doc, &cache)
    };
    let world = cstate.screen_to_world(centre(SMALL));
    let scale = cstate.scale;

    redraw(&other, &mut cstate, LARGE);

    let after = cstate.screen_to_world(centre(LARGE));
    assert!((after.0 - world.0).abs() < 1e-3 && (after.1 - world.1).abs() < 1e-3);
    assert_eq!(cstate.scale, scale);
}

/// #3244: a resize that keeps a zoomed view's centre publishes the shifted
/// offset on its redraw, so "◂ Back to pad" stays beside its pad with no
/// cursor move.
#[test]
fn a_resize_shift_publishes_the_offset_and_back_to_pad_follows_its_pad() {
    use crate::library::editor::footprint::state::PadLinkFocus;
    use crate::library::editor::footprint::updates::apply_footprint_primitive_edit;
    use crate::library::editor::standalone::pad_link::{link_origin, pad_screen_rect};

    let mut doc = document();
    let mut fp = signex_library::Footprint::empty("f");
    fp.pads.push(signex_library::Pad {
        number: "1".into(),
        position: [0.0, -1.0],
        size: [1.0, 0.5],
        ..signex_library::Pad::default()
    });
    fp.pads.push(signex_library::Pad {
        number: "2".into(),
        position: [0.0, 1.0],
        size: [1.0, 0.5],
        ..signex_library::Pad::default()
    });
    doc.gui
        .state
        .refresh_pads_from_primitive(&mut doc.draft.content, &fp);
    doc.gui.state.mode = crate::library::editor::footprint::state::EditorMode::Sketch;
    let entity = signex_sketch::id::SketchEntityId::new();
    doc.draft.content.pads[0].sketch_entity_id = Some(entity);
    doc.gui.state.selected_sketch = Some(entity);
    doc.gui.state.pad_link = Some(PadLinkFocus {
        pad_idx: 0,
        entity,
        is_instance: false,
    });

    let cache = canvas::Cache::new();
    let mut cstate = {
        let fpc = canvas_for(&doc, &cache);
        let mut cstate = fitted_at(&fpc, SMALL);
        cstate.zoom_about(centre(SMALL), 1.5, MIN_SCALE);
        cstate
    };
    doc.gui.state.view_px_per_mm = cstate.scale;
    doc.gui.state.view_offset_px = [cstate.offset.x, cstate.offset.y];

    let published = {
        let fpc = canvas_for(&doc, &cache);
        redraw(&fpc, &mut cstate, LARGE)
    };
    let Some(LibraryMessage::EditorEvent {
        msg: EditorMsg::Footprint(msg @ FootprintEditorMsg::ViewScaleChanged { offset_px, .. }),
        ..
    }) = published
    else {
        panic!("the shift published no offset: {published:?}");
    };
    assert_eq!(offset_px, [cstate.offset.x, cstate.offset.y]);
    apply_footprint_primitive_edit(&mut doc, msg);
    assert_eq!(
        doc.gui.state.view_offset_px,
        [cstate.offset.x, cstate.offset.y]
    );

    // The pad as the canvas now draws it, and the link beside it.
    let pad = doc.draft.content.pads[0].clone();
    let corners = pad.rotated_corners_mm().map(|c| cstate.world_to_screen(c));
    let drawn_top = corners.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    let rect = pad_screen_rect(&doc.gui.state, &pad);
    assert!((rect.y - drawn_top).abs() < 1e-3, "{rect:?} vs {drawn_top}");
    let link = link_origin(&doc.gui.state, &doc.draft.content, 0).expect("the link is shown");
    assert!(
        link.x > rect.center_x(),
        "{link:?} is not right of {rect:?}"
    );
    assert!(link.y < rect.y, "{link:?} is not above {rect:?}");

    // A second redraw at the same size owes no offset.
    let fpc = canvas_for(&doc, &cache);
    let again = redraw(&fpc, &mut cstate, LARGE);
    assert!(
        !matches!(
            again,
            Some(LibraryMessage::EditorEvent {
                msg: EditorMsg::Footprint(FootprintEditorMsg::ViewScaleChanged { .. }),
                ..
            })
        ),
        "{again:?}"
    );
}
