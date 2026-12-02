//! #3205: the footprint editor's drawing tools draw on the layer a Layers
//! panel row chose: Top Silkscreen by default, the fixed silkscreen and
//! assembly rows into their own lists, every other layer into
//! `layer_graphics`; copper is refused.

use std::path::PathBuf;

use signex_library::FootprintFile;
use signex_library::primitive::footprint::{Footprint, FpGraphicKind};
use signex_types::pcb_layer::{CopperLayer, MechanicalLayer, PcbLayer};

use super::apply_footprint_primitive_edit;
use crate::app::FootprintDocument;
use crate::library::editor::footprint::layers::{FpLayer, draw_layer_name, panel_layer_rows};
use crate::library::editor::footprint::state::draw_layer::DEFAULT_DRAW_LAYER;
use crate::library::messages::FootprintEditorMsg as M;

const FILE_1_7: &str = "format = \"snxfpt/1.7\"\n";

fn editor() -> FootprintDocument {
    let mut editor = FootprintDocument::new(
        PathBuf::from("draw.snxfpt"),
        FootprintFile::from_footprint(Footprint::empty("DRAW")),
    );
    editor.set_dirty(false);
    editor
}

fn mechanical(index: u8) -> PcbLayer {
    PcbLayer::Mechanical(MechanicalLayer::new(index).unwrap())
}

fn pick(editor: &mut FootprintDocument, layer: PcbLayer) {
    apply_footprint_primitive_edit(editor, M::DrawLayerPicked(layer));
}

fn drop_text(editor: &mut FootprintDocument) {
    apply_footprint_primitive_edit(
        editor,
        M::AddText {
            x_mm: 1.0,
            y_mm: 2.0,
        },
    );
}

fn click(editor: &mut FootprintDocument, make: fn(f64, f64) -> M, at: &[(f64, f64)]) {
    for &(x, y) in at {
        apply_footprint_primitive_edit(editor, make(x, y));
    }
}

fn track(x_mm: f64, y_mm: f64) -> M {
    M::TrackClick { x_mm, y_mm }
}

fn arc(x_mm: f64, y_mm: f64) -> M {
    M::ArcClick { x_mm, y_mm }
}

fn vertex(x_mm: f64, y_mm: f64) -> M {
    M::PolygonClick { x_mm, y_mm }
}

/// Everything drawn, whatever list it is in.
fn drawn(editor: &FootprintDocument) -> usize {
    let fp = editor.primitive();
    fp.silk_f.len() + fp.silk_b.len() + fp.fab_f.len() + fp.fab_b.len() + fp.layer_graphics.len()
}

fn file_text(editor: &FootprintDocument) -> String {
    editor.draft.file.to_toml_string().expect("serialise")
}

#[test]
fn the_default_draws_on_top_silkscreen_as_before() {
    let mut editor = editor();
    assert_eq!(editor.gui.state.draw_layer, DEFAULT_DRAW_LAYER);

    drop_text(&mut editor);
    click(&mut editor, track, &[(0.0, 0.0), (3.0, 0.0)]);

    let fp = editor.primitive();
    assert_eq!(fp.silk_f.len(), 2);
    assert_eq!(drawn(&editor), 2, "nothing went to another list");
    assert!(
        !file_text(&editor).starts_with(FILE_1_7),
        "silkscreen keeps the lower token"
    );
}

#[test]
fn a_mechanical_row_then_drawing_lands_in_layer_graphics_with_the_token_upgraded() {
    let mut editor = editor();
    assert!(!file_text(&editor).starts_with(FILE_1_7));

    pick(&mut editor, mechanical(2));
    drop_text(&mut editor);

    let fp = editor.primitive();
    assert!(fp.silk_f.is_empty());
    assert_eq!(fp.layer_graphics.len(), 1);
    assert_eq!(fp.layer_graphics[0].layer.as_str(), "Mechanical2");
    assert_eq!(fp.layer_graphics[0].board_layer(), Some(mechanical(2)));
    assert!(editor.is_dirty());
    assert!(file_text(&editor).starts_with(FILE_1_7));
}

#[test]
fn every_tool_draws_on_the_chosen_layer() {
    let mut editor = editor();
    pick(&mut editor, mechanical(1));

    click(&mut editor, track, &[(0.0, 0.0), (3.0, 0.0)]);
    click(&mut editor, arc, &[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)]);
    click(&mut editor, vertex, &[(0.0, 0.0), (2.0, 0.0), (2.0, 2.0)]);
    apply_footprint_primitive_edit(&mut editor, M::PolygonCommit);
    drop_text(&mut editor);
    apply_footprint_primitive_edit(
        &mut editor,
        M::AddTextFrame {
            x_mm: 0.0,
            y_mm: 0.0,
            w_mm: 4.0,
            h_mm: 2.0,
        },
    );

    let fp = editor.primitive();
    let kinds: Vec<&str> = fp
        .layer_graphics
        .iter()
        .map(|g| match g.graphic.kind {
            FpGraphicKind::Line { .. } => "line",
            FpGraphicKind::Arc { .. } => "arc",
            FpGraphicKind::Polygon { .. } => "polygon",
            FpGraphicKind::Text { frame: None, .. } => "text",
            FpGraphicKind::Text { .. } => "framed text",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["line", "arc", "polygon", "text", "framed text"]);
    assert!(
        fp.layer_graphics
            .iter()
            .all(|g| g.layer.as_str() == "Mechanical1")
    );
    assert_eq!(drawn(&editor), 5, "none went to a silkscreen or fab list");
}

#[test]
fn the_fixed_silkscreen_and_assembly_rows_draw_into_their_own_lists() {
    let mut editor = editor();

    pick(&mut editor, FpLayer::FFab.board_layer());
    drop_text(&mut editor);
    pick(&mut editor, FpLayer::BFab.board_layer());
    drop_text(&mut editor);
    pick(&mut editor, FpLayer::BSilks.board_layer());
    drop_text(&mut editor);
    pick(&mut editor, FpLayer::FSilks.board_layer());
    drop_text(&mut editor);

    let fp = editor.primitive();
    assert_eq!(
        (
            fp.fab_f.len(),
            fp.fab_b.len(),
            fp.silk_b.len(),
            fp.silk_f.len()
        ),
        (1, 1, 1, 1)
    );
    assert!(fp.layer_graphics.is_empty());
    assert!(!file_text(&editor).starts_with(FILE_1_7));
}

#[test]
fn copper_is_refused_writes_nothing_and_logs_why() {
    let mut editor = editor();
    let copper = PcbLayer::Copper(CopperLayer::Top);
    pick(&mut editor, copper);
    let said = crate::diagnostics::said_on_this_thread();

    drop_text(&mut editor);
    click(&mut editor, track, &[(0.0, 0.0), (3.0, 0.0)]);
    click(&mut editor, arc, &[(0.0, 0.0)]);
    click(&mut editor, vertex, &[(0.0, 0.0)]);
    apply_footprint_primitive_edit(
        &mut editor,
        M::AddTextFrame {
            x_mm: 0.0,
            y_mm: 0.0,
            w_mm: 4.0,
            h_mm: 2.0,
        },
    );

    assert_eq!(drawn(&editor), 0);
    assert_eq!(
        crate::diagnostics::said_on_this_thread() - said,
        6,
        "a line for each refused click"
    );
    assert!(!editor.is_dirty());
    assert_eq!(editor.draft.history.undo_len(), 0, "a refusal is no step");
    assert_eq!(editor.gui.state.track_first, None);
    assert!(editor.gui.state.place_polygon_vertices.is_empty());
    let line = super::draw_layer::copper_refused_line(&signex_i18n::I18n::en_us(), copper);
    assert!(line.contains("Top Layer"), "{line}");
    assert!(line.contains("copper"), "{line}");
    assert!(!line.contains('\u{2068}'), "{line}");
}

#[test]
fn undo_removes_the_drawn_item_in_one_step() {
    let mut editor = editor();
    pick(&mut editor, mechanical(3));
    assert_eq!(editor.draft.history.undo_len(), 0, "picking is no edit");

    drop_text(&mut editor);
    assert_eq!(editor.draft.history.undo_len(), 1);
    assert!(editor.undo());
    assert_eq!(drawn(&editor), 0);

    click(&mut editor, track, &[(0.0, 0.0), (3.0, 0.0)]);
    assert_eq!(drawn(&editor), 1);
    assert!(editor.undo());
    assert_eq!(drawn(&editor), 0, "the line goes with one undo");
}

#[test]
fn a_new_draw_layer_ends_a_gesture_under_way() {
    let mut editor = editor();
    click(&mut editor, track, &[(0.0, 0.0)]);
    click(&mut editor, vertex, &[(0.0, 0.0)]);
    assert!(editor.gui.state.track_first.is_some());

    pick(&mut editor, mechanical(1));

    assert_eq!(editor.gui.state.track_first, None);
    assert!(editor.gui.state.place_polygon_vertices.is_empty());
    click(&mut editor, track, &[(5.0, 5.0)]);
    assert_eq!(drawn(&editor), 0, "the old first click is not carried over");
}

#[test]
fn saving_and_reopening_keeps_each_graphic_on_its_layer() {
    let mut editor = editor();
    drop_text(&mut editor);
    pick(&mut editor, FpLayer::BFab.board_layer());
    drop_text(&mut editor);
    pick(&mut editor, mechanical(2));
    click(&mut editor, track, &[(0.0, 0.0), (3.0, 0.0)]);
    pick(
        &mut editor,
        PcbLayer::Technical(signex_types::pcb_layer::TechnicalLayer::Notes),
    );
    drop_text(&mut editor);

    let text = file_text(&editor);
    assert!(text.starts_with(FILE_1_7), "{text}");
    let file = FootprintFile::from_toml_str(&text).expect("reads back");
    let reopened = FootprintDocument::new(PathBuf::from("draw.snxfpt"), file);

    let (before, after) = (editor.primitive(), reopened.primitive());
    assert_eq!(after.silk_f, before.silk_f);
    assert_eq!(after.fab_b, before.fab_b);
    assert_eq!(after.layer_graphics, before.layer_graphics);
    let layers: Vec<&str> = after
        .layer_graphics
        .iter()
        .map(|g| g.layer.as_str())
        .collect();
    assert_eq!(layers, ["Mechanical2", "Notes"]);
    assert_eq!(drawn(&reopened), 4);
}

#[test]
fn the_indicator_and_the_panel_follow_the_chosen_layer() {
    use signex_types::theme::{ThemeId, theme_tokens};
    use signex_widgets::active_bar::ActiveBarItem;

    let i18n = signex_i18n::I18n::en_us();
    let tid = ThemeId::GraphiteDark;
    let tokens = theme_tokens(tid);
    let mut editor = editor();
    let slot = |editor: &FootprintDocument| {
        let items = crate::library::editor::footprint::unified_active_bar::bar_items(
            editor, tid, &tokens, &i18n,
        );
        match items.into_iter().last() {
            Some(ActiveBarItem::Custom { width, .. }) => Some(width),
            _ => None,
        }
    };
    assert_eq!(
        slot(&editor),
        Some(crate::library::editor::footprint::pads_active_bar::DRAW_LAYER_W),
        "the bar ends with the draw layer indicator"
    );
    assert_eq!(
        draw_layer_name(&i18n, editor.gui.state.draw_layer).into_string(),
        "Top Silkscreen"
    );

    pick(&mut editor, mechanical(7));
    let name = draw_layer_name(&i18n, editor.gui.state.draw_layer).into_string();
    assert_eq!(name.replace(['\u{2068}', '\u{2069}'], ""), "Mechanical 7");
    assert!(slot(&editor).is_some());
    let rows = panel_layer_rows(editor.primitive(), &[], editor.gui.state.draw_layer);
    assert!(
        rows.iter().any(|r| r.id == "Mechanical7"),
        "an unused draw layer still has its row"
    );
    assert!(
        rows.iter().any(|r| r.id == "Mechanical1"),
        "the starter rows"
    );

    pick(&mut editor, PcbLayer::Copper(CopperLayer::Top));
    let rows = panel_layer_rows(editor.primitive(), &[], editor.gui.state.draw_layer);
    assert!(rows.iter().all(|r| r.layer.is_some_and(|l| !l.is_copper())));
}
