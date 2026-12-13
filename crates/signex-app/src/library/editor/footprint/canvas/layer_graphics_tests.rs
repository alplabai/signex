//! #3133: on the editor canvas a click takes the graphic on another board
//! layer under the cursor and a box the ones it covers; a hidden layer's
//! graphics and a kind the Selection Filter turns off are never taken.

use iced::Color;
use iced::widget::canvas;
use signex_library::primitive::footprint::{FpGraphic, FpGraphicKind, FpLayerGraphic, LayerId};

use crate::library::editor::footprint::state::{
    FootprintContent, FootprintEditorState, FpSelectionMode,
};
use crate::library::messages::{EditorMsg, FootprintEditorMsg, LibraryMessage};
use crate::library::state::EditorAddress;

use super::{FootprintCanvas, FootprintCanvasState};

fn line(layer: &str, from: [f64; 2], to: [f64; 2]) -> FpLayerGraphic {
    FpLayerGraphic {
        layer: LayerId::new(layer),
        graphic: FpGraphic::drawn(FpGraphicKind::Line { from, to }, 0.1, false),
    }
}

fn graphics() -> Vec<FpLayerGraphic> {
    vec![
        line("Mechanical1", [-1.0, 0.0], [1.0, 0.0]),
        line("TopAssembly", [-1.0, 2.0], [1.0, 2.0]),
        line("Mechanical1", [5.0, 5.0], [9.0, 5.0]),
    ]
}

fn canvas_of<'a>(
    state: &'a FootprintEditorState,
    content: &'a FootprintContent,
    graphics: &'a [FpLayerGraphic],
    cache: &'a canvas::Cache,
) -> FootprintCanvas<'a> {
    FootprintCanvas {
        state,
        content,
        address: EditorAddress::new(
            std::path::PathBuf::from("lib.snxlib"),
            "footprints".to_string(),
            signex_library::RowId::new(),
        ),
        bg_color: Color::WHITE,
        grid_color: Color::BLACK,
        cache,
        sketch: None,
        silk_f: &[],
        silk_b: &[],
        generated_silk: &[],
        layer_graphics: graphics,
        zoom_step: 1.1,
        trackpad_pan: false,
        wheel_mode: Default::default(),
        mirror_card: None,
        body_3d: None,
        grid_visible: true,
    }
}

/// The entries a click selects; `None` when it takes nothing.
fn clicked(fpc: &FootprintCanvas<'_>, world: (f64, f64)) -> Option<Vec<usize>> {
    let cstate = FootprintCanvasState::with_view(20.0, iced::Point::ORIGIN);
    let action = fpc.try_layer_graphic_select(&cstate, world)?;
    match action.into_inner().0 {
        Some(LibraryMessage::EditorEvent {
            msg: EditorMsg::Footprint(FootprintEditorMsg::SelectLayerGraphics(picked)),
            ..
        }) => Some(picked),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn a_click_takes_the_graphic_under_it_unless_hidden_or_filtered() {
    let graphics = graphics();
    let cache = canvas::Cache::new();
    let mut state = FootprintEditorState::empty();
    let content = crate::library::editor::footprint::state::FootprintContent::empty();
    let pick = |state: &FootprintEditorState, at| {
        clicked(&canvas_of(state, &content, &graphics, &cache), at)
    };
    assert_eq!(pick(&state, (0.0, 2.0)), Some(vec![1]));
    assert_eq!(pick(&state, (0.0, 1.0)), None, "nothing under the cursor");

    state.hidden_layer_ids = vec!["TopAssembly".into()];
    assert_eq!(
        pick(&state, (0.0, 2.0)),
        None,
        "a hidden layer is not taken"
    );
    state.hidden_layer_ids.clear();
    state.selection_filter.tracks = false;
    assert_eq!(pick(&state, (0.0, 2.0)), None, "Tracks is off");
}

#[test]
fn a_box_takes_the_graphics_it_covers_by_mode() {
    let graphics = graphics();
    let cache = canvas::Cache::new();
    let mut state = FootprintEditorState::empty();
    let content = crate::library::editor::footprint::state::FootprintContent::empty();
    let in_box = |state: &FootprintEditorState, mode| {
        canvas_of(state, &content, &graphics, &cache)
            .layer_graphics_in_box(mode, (-2.0, -1.0, 6.0, 6.0))
    };
    assert_eq!(in_box(&state, FpSelectionMode::Inside), [0, 1]);
    assert_eq!(in_box(&state, FpSelectionMode::Touching), [0, 1, 2]);
    assert!(in_box(&state, FpSelectionMode::Outside).is_empty());
    state.hidden_layer_ids = vec!["Mechanical1".into()];
    assert_eq!(in_box(&state, FpSelectionMode::Touching), [1]);
}
