//! The role sub-forms (mockup row 126): which form a selection gets, and the rules
//! the forms follow (SMD pads show one side, BGA-only rows grey, the
//! pocket and mask switches send the inverse of the stored flag).

use std::path::PathBuf;

use signex_bake::array::ArrayPreview;
use signex_library::{Footprint, FootprintFile};
use signex_sketch::array::{Array, ArrayId, ArrayKind, GridDepopulation, NumberingScheme};
use signex_sketch::attr::{
    BoardCutoutAttr, DrillSpec, KeepoutAttr, KeepoutKinds, PadAttr, PadSide,
};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::SketchData;
use signex_types::pcb_layer::{BoardSide, CopperLayer, InnerCopper, PcbLayer};
use signex_types::theme::{ThemeId, theme_tokens};

use super::{cutout, keepout, pattern, sketch_pad, view_role_subform};
use crate::app::{FootprintDocument, Message, Signex, TabInfo, TabKind};
use crate::library::editor::footprint::EditorMode;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::panels::{
    ArrayKindSummary, CollapsedSections, FootprintEditorPanelContext, PanelMsg, PanelPalette,
};

const PATH: &str = "role-subforms.snxfpt";

/// A sketch with one plane and the entities `build` adds.
fn sketch(build: impl FnOnce(PlaneId, &mut SketchData)) -> SketchData {
    let plane = PlaneId::new();
    let mut sketch = SketchData::default();
    sketch.planes.push(Plane {
        id: plane,
        kind: PlaneKind::BoardTop,
    });
    build(plane, &mut sketch);
    sketch
}

/// Two points and the line between them; returns the line.
fn line(plane: PlaneId, sketch: &mut SketchData) -> SketchEntityId {
    let a = SketchEntityId::new();
    let b = SketchEntityId::new();
    sketch
        .entities
        .push(Entity::new(a, plane, EntityKind::Point { x: 0.0, y: 0.0 }));
    sketch
        .entities
        .push(Entity::new(b, plane, EntityKind::Point { x: 2.0, y: 0.0 }));
    let id = SketchEntityId::new();
    sketch.entities.push(Entity::new(
        id,
        plane,
        EntityKind::Line { start: a, end: b },
    ));
    id
}

/// A point carrying a pad; `drill` makes it a through-hole pad.
fn pad_point(plane: PlaneId, sketch: &mut SketchData, drill: Option<DrillSpec>) -> SketchEntityId {
    let id = SketchEntityId::new();
    let mut point = Entity::new(id, plane, EntityKind::Point { x: 0.0, y: 0.0 });
    point.pad = Some(PadAttr {
        number: "3".into(),
        drill,
        ..PadAttr::default()
    });
    sketch.entities.push(point);
    id
}

/// The panel context of an editor on `sketch` with `selected` selected.
fn ctx_with(sketch: SketchData, selected: SketchEntityId) -> FootprintEditorPanelContext {
    ctx_in_mode(sketch, selected, EditorMode::Normal)
}

/// [`ctx_with`] with the editor in `mode`: the selected entity's summary
/// (its kind) is only built in Sketch mode.
fn ctx_in_mode(
    sketch: SketchData,
    selected: SketchEntityId,
    mode: EditorMode,
) -> FootprintEditorPanelContext {
    let path = PathBuf::from(PATH);
    let mut footprint = Footprint::empty("roles");
    footprint.sketch = Some(sketch);
    let mut editor = FootprintDocument::new(path.clone(), FootprintFile::from_footprint(footprint));
    editor.gui.state.mode = mode;
    let (mut app, _task) = Signex::new();
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: "roles".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path.clone()),
    });
    app.document_state.active_tab = 0;
    let _ = app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path,
        msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SketchSelect {
            id: Some(selected),
            shift: false,
        }),
    }));
    app.document_view
        .panel_ctx
        .footprint_editor
        .as_deref()
        .cloned()
        .expect("the footprint editor panel context is built")
}

fn has_form(ctx: &FootprintEditorPanelContext, id: SketchEntityId) -> bool {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let palette = PanelPalette::from_tokens(&tokens);
    let collapsed = CollapsedSections::default();
    let i18n = signex_i18n::I18n::en_us();
    view_role_subform(ctx, id, palette, &tokens, &collapsed, &i18n).is_some()
}

#[test]
fn a_plain_line_has_no_role_subform() {
    let mut id = None;
    let sketch = sketch(|plane, s| id = Some(line(plane, s)));
    let id = id.unwrap();
    let ctx = ctx_with(sketch, id);
    assert!(ctx.selected_keepout.is_none() && ctx.selected_sketch_pad.is_none());
    assert!(!has_form(&ctx, id));
}

#[test]
fn a_keepout_line_gets_the_keepout_form_with_its_layer() {
    let mut id = None;
    let sketch = sketch(|plane, s| {
        let line = line(plane, s);
        s.entities
            .iter_mut()
            .find(|e| e.id == line)
            .unwrap()
            .keepout = Some(KeepoutAttr {
            layer: PcbLayer::Copper(CopperLayer::Bottom),
            kinds: KeepoutKinds::NO_ROUTING,
        });
        id = Some(line);
    });
    let id = id.unwrap();
    let ctx = ctx_with(sketch, id);
    let keepout = ctx.selected_keepout.as_ref().expect("a keepout summary");
    assert_eq!(keepout.layer, PcbLayer::Copper(CopperLayer::Bottom));
    assert!(has_form(&ctx, id));
}

#[test]
fn the_layer_dropdown_offers_top_and_bottom_and_keeps_another_stored_layer() {
    let top = PcbLayer::Copper(CopperLayer::Top);
    let bottom = PcbLayer::Copper(CopperLayer::Bottom);
    assert_eq!(keepout::layer_options(top), vec![top, bottom]);
    let inner = PcbLayer::Copper(CopperLayer::Inner(InnerCopper::new(2).unwrap()));
    assert_eq!(keepout::layer_options(inner), vec![top, bottom, inner]);
}

#[test]
fn the_pocket_switch_sends_the_inverse_of_through() {
    let id = SketchEntityId::new();
    let PanelMsg::FpEditorSetCutoutThrough { value, .. } = cutout::pocket_toggled(id, true) else {
        panic!("the pocket switch edits the through flag");
    };
    assert!(!value, "a pocket is not through the board");
    let PanelMsg::FpEditorSetCutoutThrough { value, .. } = cutout::pocket_toggled(id, false) else {
        panic!("the pocket switch edits the through flag");
    };
    assert!(value, "no pocket means through the board");
}

/// The panel context of a cutout line, a pocket when `through` is false.
fn cutout_ctx(through: bool) -> (FootprintEditorPanelContext, SketchEntityId) {
    let mut id = None;
    let sketch = sketch(|plane, s| {
        let line = line(plane, s);
        s.entities
            .iter_mut()
            .find(|e| e.id == line)
            .unwrap()
            .board_cutout = Some(BoardCutoutAttr {
            through,
            ..BoardCutoutAttr::default()
        });
        id = Some(line);
    });
    let id = id.unwrap();
    (ctx_with(sketch, id), id)
}

/// #2595 — the Depth and Cut from fields sit under the pocket header,
/// greyed (inert) while the cutout goes through the board.
#[test]
fn the_depth_field_is_greyed_while_the_pocket_is_off() {
    let (ctx, _) = cutout_ctx(true);
    let texts = form_texts(&ctx).0;
    assert!(
        texts.iter().any(|t| t == "Limit depth (pocket)"),
        "{texts:#?}"
    );
    assert!(!texts.iter().any(|t| t == "Depth"), "{texts:#?}");
    assert!(!texts.iter().any(|t| t == "Cut from"), "{texts:#?}");

    let (ctx, _) = cutout_ctx(false);
    let texts = form_texts(&ctx).0;
    for label in ["Depth", "Cut from", "Top", "Bottom"] {
        assert!(texts.iter().any(|t| t == label), "{label}: {texts:#?}");
    }
}

/// #2595 — a refused depth shows its text and the reason under the field.
#[test]
fn an_out_of_range_depth_is_a_field_error() {
    use crate::library::editor::footprint::cutout_depth::depth_buffer_key;
    let (mut ctx, id) = cutout_ctx(false);
    let reason = "Must be greater than 0";
    assert!(!form_texts(&ctx).0.iter().any(|t| t == reason));
    ctx.numeric_buffers
        .insert(depth_buffer_key(id), "-1".into());
    assert!(form_texts(&ctx).0.iter().any(|t| t == reason));

    // On a board, a depth at its thickness says why.
    let summary = ctx.selected_cutout.as_mut().expect("a cutout");
    summary.board_thickness_mm = Some(1.6);
    ctx.numeric_buffers
        .insert(depth_buffer_key(id), "1.6".into());
    let texts = form_texts(&ctx).0;
    assert!(
        texts
            .iter()
            .any(|t| t == "Must be less than the board thickness"),
        "{texts:#?}"
    );
}

/// #3320 — on a board whose thickness is not above zero, a depth is
/// refused with its own reason.
#[test]
fn a_depth_on_a_board_with_no_thickness_says_why() {
    use crate::library::editor::footprint::cutout_depth::depth_buffer_key;
    let (mut ctx, id) = cutout_ctx(false);
    let summary = ctx.selected_cutout.as_mut().expect("a cutout");
    summary.board_thickness_mm = Some(0.0);
    ctx.numeric_buffers
        .insert(depth_buffer_key(id), "0.6".into());
    let texts = form_texts(&ctx).0;
    assert!(
        texts
            .iter()
            .any(|t| t == "The board has no thickness: set it before a pocket depth"),
        "{texts:#?}"
    );
}

/// #2595 — what the Depth field and the Cut from cells send.
#[test]
fn the_depth_field_sends_the_typed_depth() {
    let (ctx, id) = cutout_ctx(false);
    let cutout = ctx.selected_cutout.as_ref().expect("a cutout");
    let shown = cutout::depth_shown(&ctx, cutout, id);
    assert_eq!(shown.text, "", "no depth yet");
    assert!(shown.refusal.is_none());
    let PanelMsg::FpEditorSetCutoutDepth { value, .. } = cutout::depth_edited(id, "0.6mm".into())
    else {
        panic!("the Depth field edits the cutout depth");
    };
    assert_eq!(value, "0.6mm");
}

#[test]
fn a_cutout_line_gets_the_cutout_form() {
    let mut id = None;
    let sketch = sketch(|plane, s| {
        let line = line(plane, s);
        s.entities
            .iter_mut()
            .find(|e| e.id == line)
            .unwrap()
            .board_cutout = Some(BoardCutoutAttr {
            edge_radius_expr: None,
            through: true,
            ..BoardCutoutAttr::default()
        });
        id = Some(line);
    });
    let id = id.unwrap();
    let ctx = ctx_with(sketch, id);
    assert!(ctx.selected_cutout.as_ref().is_some_and(|c| c.through));
    assert!(has_form(&ctx, id));
}

#[test]
fn the_mask_switch_is_ticked_while_the_mask_opens() {
    let id = SketchEntityId::new();
    let PanelMsg::FpEditorToggleSketchPadMaskTentedTop { value, .. } =
        sketch_pad::mask_toggled(id, BoardSide::Top, false)
    else {
        panic!("the top mask switch edits the top tented flag");
    };
    assert!(value, "unticking the mask tents the pad");
    let PanelMsg::FpEditorToggleSketchPadMaskTentedBottom { value, .. } =
        sketch_pad::mask_toggled(id, BoardSide::Bottom, true)
    else {
        panic!("the bottom mask switch edits the bottom tented flag");
    };
    assert!(!value, "ticking the mask opens it");
}

#[test]
fn an_smd_sketch_pad_hides_the_bottom_side_and_the_hole() {
    let mut id = None;
    let sketch = sketch(|plane, s| id = Some(pad_point(plane, s, None)));
    let id = id.unwrap();
    let ctx = ctx_with(sketch, id);
    let pad = ctx.selected_sketch_pad.as_ref().expect("a sketch pad");
    assert_eq!(pad.number, "3");
    assert_eq!(sketch_pad::shown_sides(pad), &[BoardSide::Top]);
    assert!(has_form(&ctx, id));
}

#[test]
fn a_bottom_smd_sketch_pad_shows_only_its_bottom_paste_and_mask() {
    let mut id = None;
    let sketch = sketch(|plane, s| {
        let pad = pad_point(plane, s, None);
        let entity = s.entities.iter_mut().find(|e| e.id == pad).unwrap();
        entity.pad.as_mut().unwrap().side = PadSide::Bottom;
        id = Some(pad);
    });
    let id = id.unwrap();
    let ctx = ctx_with(sketch, id);
    let pad = ctx.selected_sketch_pad.as_ref().expect("a sketch pad");
    assert_eq!(pad.side, PadSide::Bottom);
    assert_eq!(
        sketch_pad::shown_sides(pad),
        &[BoardSide::Bottom],
        "the bake gives a bottom SMD pad the bottom paste and mask only"
    );
    assert!(has_form(&ctx, id));
}

#[test]
fn a_drilled_sketch_pad_shows_the_bottom_side_and_the_hole() {
    let mut id = None;
    let sketch = sketch(|plane, s| {
        let drill = DrillSpec {
            diameter_expr: "1mm".into(),
            slot_length_expr: None,
            plated: true,
        };
        id = Some(pad_point(plane, s, Some(drill)));
    });
    let ctx = ctx_with(sketch, id.unwrap());
    let pad = ctx.selected_sketch_pad.as_ref().expect("a sketch pad");
    assert_eq!(
        sketch_pad::shown_sides(pad),
        &[BoardSide::Top, BoardSide::Bottom]
    );
}

/// A 2 × 2 grid pattern on a pad point, numbered by `numbering`.
fn grid_ctx(numbering: NumberingScheme) -> FootprintEditorPanelContext {
    grid_ctx_with(numbering, "2", None)
}

/// A grid pattern of `nx_expr` × 2 on a pad point.
fn grid_ctx_with(
    numbering: NumberingScheme,
    nx_expr: &str,
    depopulation: Option<GridDepopulation>,
) -> FootprintEditorPanelContext {
    let mut id = None;
    let sketch = sketch(|plane, s| {
        let source = pad_point(plane, s, None);
        s.arrays.push(Array {
            id: ArrayId::new(),
            kind: ArrayKind::Grid {
                source,
                nx_expr: nx_expr.into(),
                ny_expr: "2".into(),
                dx_expr: "1.27mm".into(),
                dy_expr: "2mm".into(),
                depopulation,
            },
            numbering,
            suppressed_pads: Default::default(),
        });
        id = Some(source);
    });
    ctx_with(sketch, id.unwrap())
}

#[test]
fn bga_rows_grey_unless_the_bga_scheme_is_active() {
    let ctx = grid_ctx(NumberingScheme::default());
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    assert!(!pattern::bga_rows_enabled(pattern));
    let ctx = grid_ctx(NumberingScheme::BgaRowCol {
        skip_letters: true,
        start_row: 'A',
        start_col: 1,
    });
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    assert!(pattern::bga_rows_enabled(pattern));
}

/// Mockup row 126: a grid numbered 1, 2, 3 carries its sweep, and the
/// sweep reaches the numbers the drawing shows; BGA numbering has none.
#[test]
fn a_grid_shows_its_sweep_in_the_numbers() {
    use signex_sketch::array::GridSweep;
    let ctx = grid_ctx(NumberingScheme::LinearIncrement {
        start_expr: "1".into(),
        step_expr: "1".into(),
        sweep: GridSweep::DownThenUp,
    });
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    assert_eq!(pattern.sweep, Some(GridSweep::DownThenUp));
    let ArrayPreview::Instances(all) = &pattern.preview else {
        panic!("a literal grid resolves");
    };
    let labels: Vec<&str> = all.iter().map(|c| c.number.as_str()).collect();
    assert_eq!(labels, vec!["1", "4", "2", "3"], "cells walk row by row");
    let ctx = grid_ctx(NumberingScheme::BgaRowCol {
        skip_letters: true,
        start_row: 'A',
        start_col: 1,
    });
    assert_eq!(ctx.selected_array.as_ref().unwrap().sweep, None);
}

/// #2596: the kind segment lights the pattern's kind and every kind picks
/// a switch (the lit one cancels a centre pick still waiting).
#[test]
fn the_kind_segment_shows_the_kind_and_offers_every_kind() {
    use signex_bake::array::PatternKind;
    let ctx = grid_ctx(NumberingScheme::default());
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    let i18n = signex_i18n::I18n::en_us();
    let segments = pattern::kind_segments(pattern, &i18n);
    let active: Vec<bool> = segments.iter().map(|s| s.active).collect();
    assert_eq!(active, vec![false, true, false]);
    let picked: Vec<PatternKind> = segments
        .iter()
        .map(|s| match &s.msg {
            Some(PanelMsg::FpEditorPatternKindPicked(array_id, kind)) => {
                assert_eq!(*array_id, pattern.array_id);
                *kind
            }
            other => panic!("a kind pick, not {other:?}"),
        })
        .collect();
    assert_eq!(picked, PatternKind::ALL.to_vec());
}

#[test]
fn a_grid_pattern_numbers_its_instances_like_the_bake() {
    let ctx = grid_ctx(NumberingScheme::default());
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    let ArrayPreview::Instances(all) = &pattern.preview else {
        panic!("a literal grid resolves");
    };
    let labels: Vec<&str> = all.iter().map(|c| c.number.as_str()).collect();
    assert_eq!(labels, vec!["1", "2", "3", "4"]);
    let last = all.last().unwrap();
    assert!((last.offset_mm[0] - 1.27).abs() < 1e-9);
    assert!((last.offset_mm[1] - 2.0).abs() < 1e-9);
    assert!(ctx.selected_array.as_ref().unwrap().source_number == "3");
}

#[test]
fn a_bga_grid_names_rows_by_letter() {
    let ctx = grid_ctx(NumberingScheme::BgaRowCol {
        skip_letters: true,
        start_row: 'H',
        start_col: 1,
    });
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    let ArrayPreview::Instances(all) = &pattern.preview else {
        panic!("a literal grid resolves");
    };
    let labels: Vec<&str> = all.iter().map(|c| c.number.as_str()).collect();
    assert_eq!(labels, vec!["H1", "H2", "J1", "J2"], "I is skipped");
}

#[test]
fn a_masked_or_unticked_instance_is_skipped() {
    let ctx = grid_ctx_with(
        NumberingScheme::default(),
        "2",
        Some(GridDepopulation {
            mask_expr: "i != 0 || j != 0".into(),
            suppressed_instances: vec![(1, 1)],
        }),
    );
    let shown = &ctx.selected_array.as_ref().expect("a pattern").preview;
    let ArrayPreview::Instances(all) = shown else {
        panic!("a literal grid resolves");
    };
    let skipped: Vec<bool> = all.iter().map(|c| c.is_skipped).collect();
    assert_eq!(skipped, vec![true, false, false, true]);
    assert_eq!(shown.kept(), Some(2));
}

/// Mockup row 126: the Numbering Mask shows the skipped pads' numbers, keeps
/// typed text that skips the same pads, and refuses a number the pattern
/// does not have.
#[test]
fn the_number_mask_shows_the_skipped_pads_and_refuses_unknown_numbers() {
    use signex_bake::array::NumberMaskRefusal;
    let ctx = grid_ctx_with(
        NumberingScheme::default(),
        "2",
        Some(GridDepopulation {
            mask_expr: String::new(),
            suppressed_instances: vec![(1, 1)],
        }),
    );
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    assert_eq!(
        pattern::shown_number_mask(pattern, None),
        ("4".into(), None)
    );
    let typed = |text: &str| pattern::shown_number_mask(pattern, Some(&text.to_owned()));
    assert_eq!(typed("4,"), ("4,".into(), None), "typing keeps its text");
    assert_eq!(
        typed("2"),
        ("4".into(), None),
        "text an undo left gives way"
    );
    assert_eq!(
        typed("4,9"),
        (
            "4,9".into(),
            Some(NumberMaskRefusal::NotInPattern("9".into()))
        )
    );
    assert_eq!(
        typed("4,1"),
        ("4,1".into(), Some(NumberMaskRefusal::IsSource("1".into()))),
        "the source pad is not skipped"
    );
}

#[test]
fn a_refused_number_mask_says_why_under_the_field() {
    let mut source = None;
    let sketch = sketch(|plane, s| {
        let id = pad_point(plane, s, None);
        s.arrays.push(Array {
            id: ArrayId::new(),
            kind: ArrayKind::Grid {
                source: id,
                nx_expr: "2".into(),
                ny_expr: "2".into(),
                dx_expr: "1.27mm".into(),
                dy_expr: "2mm".into(),
                depopulation: None,
            },
            numbering: NumberingScheme::default(),
            suppressed_pads: Default::default(),
        });
        source = Some(id);
    });
    let source = source.unwrap();
    let mut ctx = ctx_with(sketch, source);
    let array_id = ctx.selected_array.as_ref().expect("a pattern").array_id;
    ctx.numeric_buffers.insert(
        crate::panels::number_mask_buffer_key(array_id),
        "A1,B4".into(),
    );
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let palette = PanelPalette::from_tokens(&tokens);
    let collapsed = CollapsedSections::default();
    let i18n = signex_i18n::I18n::en_us();
    let form = view_role_subform(&ctx, source, palette, &tokens, &collapsed, &i18n)
        .expect("a pattern form");
    let texts: Vec<String> =
        crate::layout_probe::lay_out_texts(form, iced::Size::new(260.0, 4000.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect();
    assert!(
        texts.iter().any(|t| t == "No pad A1 in this pattern"),
        "{texts:#?}"
    );
    // A grid's place names its row: "c2" is refused for that, not as an
    // unknown pad (review of #3316).
    ctx.numeric_buffers
        .insert(crate::panels::number_mask_buffer_key(array_id), "c2".into());
    let texts = pattern_form_texts(&ctx, source);
    assert!(
        texts.iter().any(|t| t.starts_with("c2 names no row")),
        "{texts:#?}"
    );
}

/// A line of 12 pads numbered 1 to 12 whose 6th and 7th instances are
/// suppressed, under `mode` (#3280); returns the context and the source.
pub(super) fn line_ctx(
    mode: signex_sketch::array::SuppressedPads,
) -> (FootprintEditorPanelContext, SketchEntityId) {
    let mut source = None;
    let sketch = sketch(|plane, s| {
        let id = pad_point(plane, s, None);
        s.arrays.push(Array {
            id: ArrayId::new(),
            kind: ArrayKind::Linear {
                source: id,
                count_expr: "12".into(),
                dx_expr: "1mm".into(),
                dy_expr: "0mm".into(),
                depopulation: Some(GridDepopulation {
                    mask_expr: String::new(),
                    suppressed_instances: vec![(5, 0), (6, 0)],
                }),
            },
            numbering: NumberingScheme::default(),
            suppressed_pads: mode,
        });
        source = Some(id);
    });
    let source = source.unwrap();
    (ctx_with(sketch, source), source)
}

/// #3280: under Skip the drawn number is the slot number, so the mask
/// shows and reads numbers, as before.
#[test]
fn under_skip_the_number_mask_shows_and_reads_slot_numbers() {
    use signex_sketch::array::SuppressedPads;
    let (ctx, _) = line_ctx(SuppressedPads::Skip);
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    assert_eq!(
        pattern::shown_number_mask(pattern, None),
        ("6, 7".into(), None)
    );
    let typed = |text: &str| pattern::shown_number_mask(pattern, Some(&text.to_owned()));
    assert_eq!(typed("6, 7"), ("6, 7".into(), None), "the text holds");
}

/// #3280: under Close up the suppressed pads have no drawn number, so the
/// mask shows them by place; the places typed back hold, a number is the
/// drawn one (1 to 10 here), and a place outside the line or at the source
/// is refused.
#[test]
fn under_close_up_the_number_mask_shows_suppressed_pads_by_place() {
    use signex_bake::array::NumberMaskRefusal;
    use signex_sketch::array::SuppressedPads;
    let (ctx, _) = line_ctx(SuppressedPads::CloseUp);
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    assert_eq!(
        pattern::shown_number_mask(pattern, None),
        ("c6, c7".into(), None)
    );
    let typed = |text: &str| pattern::shown_number_mask(pattern, Some(&text.to_owned()));
    assert_eq!(typed("C6 c7"), ("C6 c7".into(), None), "the places hold");
    assert_eq!(
        typed("c6, c7, 8"),
        ("c6, c7".into(), None),
        "8 is another pad, not yet suppressed"
    );
    assert_eq!(
        typed("c6, c7, 11"),
        (
            "c6, c7, 11".into(),
            Some(NumberMaskRefusal::NotInPattern("11".into()))
        )
    );
    assert_eq!(
        typed("c13"),
        (
            "c13".into(),
            Some(NumberMaskRefusal::PlaceNotInPattern("c13".into()))
        )
    );
    assert_eq!(
        typed("c1"),
        (
            "c1".into(),
            Some(NumberMaskRefusal::PlaceIsSource("c1".into()))
        )
    );
}

/// #3280: the line under the Numbering Mask says what a number and a place
/// mean, and a refused place says why.
#[test]
fn the_number_mask_explains_numbers_and_places_under_the_field() {
    use signex_sketch::array::SuppressedPads;
    let (mut ctx, source) = line_ctx(SuppressedPads::CloseUp);
    let array_id = ctx.selected_array.as_ref().expect("a pattern").array_id;
    ctx.numeric_buffers.insert(
        crate::panels::number_mask_buffer_key(array_id),
        "c13".into(),
    );
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let palette = PanelPalette::from_tokens(&tokens);
    let collapsed = CollapsedSections::default();
    let i18n = signex_i18n::I18n::en_us();
    let form = view_role_subform(&ctx, source, palette, &tokens, &collapsed, &i18n)
        .expect("a pattern form");
    let texts: Vec<String> =
        crate::layout_probe::lay_out_texts(form, iced::Size::new(260.0, 4000.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect();
    let joined = texts.join(" ");
    assert!(joined.contains("c8 on a line or a ring"), "{texts:#?}");
    assert!(
        joined.contains("r2c3 on a grid or a pattern of a pattern"),
        "{texts:#?}"
    );
    assert!(
        texts.iter().any(|t| t == "No pad at c13 in this pattern"),
        "{texts:#?}"
    );
}

/// The texts the pattern form of `ctx` lays out, isolation marks dropped.
pub(super) fn pattern_form_texts(
    ctx: &FootprintEditorPanelContext,
    source: SketchEntityId,
) -> Vec<String> {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let palette = PanelPalette::from_tokens(&tokens);
    let collapsed = CollapsedSections::default();
    let i18n = signex_i18n::I18n::en_us();
    let form = view_role_subform(ctx, source, palette, &tokens, &collapsed, &i18n)
        .expect("a pattern form");
    crate::layout_probe::lay_out_texts(form, iced::Size::new(260.0, 4000.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

/// #3280: under Close up a Suppressed chip names its pad by the place the
/// Numbering Mask writes, so the two agree; under Skip it keeps "No. N".
#[test]
fn the_suppressed_chips_show_places_under_close_up_and_numbers_under_skip() {
    use signex_sketch::array::SuppressedPads;
    let (ctx, source) = line_ctx(SuppressedPads::CloseUp);
    let texts = pattern_form_texts(&ctx, source);
    for chip in ["c6 ✕", "c7 ✕"] {
        assert!(texts.iter().any(|t| t == chip), "{chip} in {texts:#?}");
    }
    assert!(!texts.iter().any(|t| t.starts_with("No. ")), "{texts:#?}");
    let (ctx, source) = line_ctx(SuppressedPads::Skip);
    let texts = pattern_form_texts(&ctx, source);
    for chip in ["No. 6 ✕", "No. 7 ✕"] {
        assert!(texts.iter().any(|t| t == chip), "{chip} in {texts:#?}");
    }
}

/// [`line_ctx`]'s line under Close up, made to repeat a two-pad pattern of
/// the same pad: a pattern of a pattern.
fn pattern_of_a_line_ctx() -> (FootprintEditorPanelContext, SketchEntityId) {
    use signex_sketch::array::SuppressedPads;
    let mut source = None;
    let sketch = sketch(|plane, s| {
        let id = pad_point(plane, s, None);
        let outer = ArrayId::new();
        s.arrays.push(Array {
            id: outer,
            kind: ArrayKind::Linear {
                source: id,
                count_expr: "12".into(),
                dx_expr: "1mm".into(),
                dy_expr: "0mm".into(),
                depopulation: Some(GridDepopulation {
                    mask_expr: String::new(),
                    suppressed_instances: vec![(5, 0), (6, 0)],
                }),
            },
            numbering: NumberingScheme::default(),
            suppressed_pads: SuppressedPads::CloseUp,
        });
        let inner = ArrayId::new();
        s.arrays.push(Array {
            id: inner,
            kind: ArrayKind::Linear {
                source: id,
                count_expr: "2".into(),
                dx_expr: "0mm".into(),
                dy_expr: "1mm".into(),
                depopulation: None,
            },
            numbering: NumberingScheme::default(),
            suppressed_pads: SuppressedPads::Skip,
        });
        s.set_pattern_source(outer, inner).expect("no loop");
        source = Some(id);
    });
    let source = source.unwrap();
    (ctx_with(sketch, source), source)
}

/// Review of #3316: the bake draws a pattern of a pattern with the gaps
/// whatever it stores, so its form follows Skip: the mask and the chips
/// show numbers, Close up is not offered and a note says why.
#[test]
fn a_pattern_of_a_pattern_is_shown_with_the_gaps_under_a_stored_close_up() {
    use signex_sketch::array::SuppressedPads;
    let (ctx, source) = pattern_of_a_line_ctx();
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    assert!(pattern.is_pattern_of_pattern);
    assert_eq!(pattern.suppressed_pads, SuppressedPads::Skip);
    assert_eq!(
        pattern::shown_number_mask(pattern, None),
        ("6, 7".into(), None)
    );
    let texts = pattern_form_texts(&ctx, source);
    for chip in ["No. 6 ✕", "No. 7 ✕"] {
        assert!(texts.iter().any(|t| t == chip), "{chip} in {texts:#?}");
    }
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("A pattern of a pattern keeps the gaps")),
        "{texts:#?}"
    );
    assert!(
        !texts.iter().any(|t| t == "Skip (gap)"),
        "no previews: {texts:#?}"
    );
}

#[test]
fn a_count_that_does_not_evaluate_draws_the_source_only() {
    let ctx = grid_ctx_with(NumberingScheme::default(), "missing_parameter", None);
    let shown = &ctx.selected_array.as_ref().expect("a pattern").preview;
    assert_eq!(shown, &ArrayPreview::Unresolved);
    assert_eq!(shown.kept(), None);
}

/// A drilled sketch pad's copper offset or hole tolerance that was refused
/// shows the reason under its row, as the pad form does.
#[test]
fn a_refused_sketch_pad_offset_shows_its_reason() {
    use crate::library::editor::footprint::{pad_field, sketch_pad_field_buffer_key};
    let mut id = None;
    let sketch = sketch(|plane, s| {
        let drill = DrillSpec {
            diameter_expr: "1mm".into(),
            slot_length_expr: None,
            plated: true,
        };
        id = Some(pad_point(plane, s, Some(drill)));
    });
    let id = id.unwrap();
    let mut ctx = ctx_with(sketch, id);
    let reasons = |ctx: &FootprintEditorPanelContext| {
        let tokens = theme_tokens(ThemeId::GraphiteLight);
        let palette = PanelPalette::from_tokens(&tokens);
        let collapsed = CollapsedSections::default();
        let i18n = signex_i18n::I18n::en_us();
        let form = view_role_subform(ctx, id, palette, &tokens, &collapsed, &i18n)
            .expect("a sketch pad form");
        crate::layout_probe::lay_out_texts(form, iced::Size::new(260.0, 4000.0))
            .into_iter()
            .filter(|t| t.text.replace(['\u{2068}', '\u{2069}'], "") == "Enter a number")
            .count()
    };
    assert_eq!(reasons(&ctx), 0);

    let key = sketch_pad_field_buffer_key(id, pad_field::COPPER_OFFSET_X);
    ctx.numeric_buffers.insert(key, "-".into());
    let key = sketch_pad_field_buffer_key(id, pad_field::HOLE_TOLERANCE_MINUS);
    ctx.numeric_buffers.insert(key, "0,0".into());
    assert_eq!(reasons(&ctx), 2, "each refused field says why");
}

/// A 2 × 2 hole pattern spaced by `dx` and `dy` on a 60 × 40 board sketch's
/// size parameters.
fn spaced_grid_ctx(dx: &str, dy: &str) -> FootprintEditorPanelContext {
    let mut id = None;
    let sketch = sketch(|plane, s| {
        s.parameters.insert("board_w", "60mm");
        s.parameters.insert("board_h", "40mm");
        s.parameters.insert("hole_inset", "3.5mm");
        let source = pad_point(plane, s, None);
        s.arrays.push(Array {
            id: ArrayId::new(),
            kind: ArrayKind::Grid {
                source,
                nx_expr: "2".into(),
                ny_expr: "2".into(),
                dx_expr: dx.into(),
                dy_expr: dy.into(),
                depopulation: None,
            },
            numbering: NumberingScheme::default(),
            suppressed_pads: Default::default(),
        });
        id = Some(source);
    });
    ctx_with(sketch, id.unwrap())
}

fn spacing_note(ctx: &FootprintEditorPanelContext) -> Option<String> {
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    let ArrayKindSummary::Grid {
        dx_expr, dy_expr, ..
    } = &pattern.kind
    else {
        panic!("a grid: {:?}", pattern.kind);
    };
    let i18n = signex_i18n::I18n::en_us();
    pattern::spacing_note(pattern, [dx_expr.as_str(), dy_expr.as_str()], &i18n)
        .map(|note| note.into_string().replace(['\u{2068}', '\u{2069}'], ""))
}

/// Mockup row 179e: spacing written as expressions of the size parameters
/// stays an expression and shows the spacing the bake walks under it; a
/// plain spacing needs no line.
#[test]
fn a_spacing_bound_to_parameters_shows_the_values_it_resolves_to() {
    let bound = spaced_grid_ctx("board_w - 2*hole_inset", "board_h - 2*hole_inset");
    let pattern = bound.selected_array.as_ref().expect("a pattern");
    let ArrayKindSummary::Grid { dx_expr, .. } = &pattern.kind else {
        panic!("a grid");
    };
    assert_eq!(dx_expr, "board_w - 2*hole_inset", "the expression is kept");
    assert_eq!(
        spacing_note(&bound).as_deref(),
        Some("Spacing 53.00 × 33.00 mm")
    );
    assert_eq!(spacing_note(&spaced_grid_ctx("5mm", "5mm")), None);
}

/// A board sketch's 2 x 2 pattern of a mounting hole circle, spaced by `dx`
/// and `dy` on the 60 x 40 size parameters, with the circle selected.
fn board_hole_grid_ctx(dx: &str, dy: &str) -> FootprintEditorPanelContext {
    use signex_sketch::attr::MountingHoleAttr;
    let mut id = None;
    let sketch = sketch(|plane, s| {
        s.parameters.insert("board_w", "60mm");
        s.parameters.insert("board_h", "40mm");
        s.parameters.insert("hole_inset", "3.5mm");
        let center = SketchEntityId::new();
        s.entities.push(Entity::new(
            center,
            plane,
            EntityKind::Point { x: 3.5, y: 3.5 },
        ));
        let circle = SketchEntityId::new();
        let mut hole = Entity::new(
            circle,
            plane,
            EntityKind::Circle {
                center,
                radius: 1.6,
            },
        );
        hole.mounting_hole = Some(MountingHoleAttr::default());
        s.entities.push(hole);
        s.arrays.push(Array {
            id: ArrayId::new(),
            kind: ArrayKind::Grid {
                source: circle,
                nx_expr: "2".into(),
                ny_expr: "2".into(),
                dx_expr: dx.into(),
                dy_expr: dy.into(),
                depopulation: None,
            },
            numbering: NumberingScheme::default(),
            suppressed_pads: Default::default(),
        });
        id = Some(circle);
    });
    let id = id.unwrap();
    // The board's role forms show in Sketch mode only (roles.rs).
    let mut ctx = ctx_in_mode(sketch, id, EditorMode::Sketch);
    ctx.sketch_host = signex_types::sketch::SketchHost::Board;
    ctx.selected_sketch_role = signex_types::sketch::SketchRole::MountingHole;
    ctx
}

/// The texts and the input values of the selected entity's sub-forms;
/// inert (greyed) fields are not among the texts.
fn form_texts(ctx: &FootprintEditorPanelContext) -> (Vec<String>, Vec<String>) {
    let id = ctx.selected_sketch_entity_id.expect("a selection");
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let palette = PanelPalette::from_tokens(&tokens);
    let collapsed = CollapsedSections::default();
    let i18n = signex_i18n::I18n::en_us();
    let clean = |t: crate::layout_probe::LaidOutText| t.text.replace(['\u{2068}', '\u{2069}'], "");
    let size = iced::Size::new(320.0, 4000.0);
    let form =
        || view_role_subform(ctx, id, palette, &tokens, &collapsed, &i18n).expect("a pattern form");
    let texts = crate::layout_probe::lay_out_texts(form(), size)
        .into_iter()
        .map(clean)
        .collect();
    let inputs = crate::layout_probe::lay_out_inputs(form(), size)
        .into_iter()
        .map(clean)
        .collect();
    (texts, inputs)
}

/// Mockup row 179e, #2894: a hole pattern on a board opens a Rectangular
/// pattern form with Source, Count, Spacing X and Y written as expressions of
/// the size parameters with their values, and "Bakes into 4 holes". A hole
/// has no pad number, so there is no Numbering section.
#[test]
fn a_board_hole_pattern_shows_the_rectangular_pattern_form() {
    let ctx = board_hole_grid_ctx("board_w - 2*hole_inset", "board_h - 2*hole_inset");
    let (texts, inputs) = form_texts(&ctx);
    for shown in [
        "Rectangular pattern",
        "4 instances",
        "Bakes into 4 holes",
        "Source",
        "Circle · Mounting hole",
        "Count",
        "Spacing X",
        "53.00 mm",
        "Spacing Y",
        "33.00 mm",
        "Delete pattern",
    ] {
        assert!(texts.iter().any(|t| t == shown), "{shown:?}: {texts:#?}");
    }
    for footprint_only in ["Pattern", "Numbering", "Scheme", "nx / ny", "dX / dY"] {
        assert!(
            !texts.iter().any(|t| t.eq_ignore_ascii_case(footprint_only)),
            "{footprint_only:?}: {texts:#?}"
        );
    }
    for value in ["2", "board_w - 2*hole_inset", "board_h - 2*hole_inset"] {
        assert!(inputs.iter().any(|t| t == value), "{value:?}: {inputs:#?}");
    }
}

/// A plain spacing has nothing to resolve, so no value sits beside it; the
/// footprint host keeps its own pattern form.
#[test]
fn a_plain_board_spacing_shows_no_value_and_a_footprint_keeps_its_form() {
    let ctx = board_hole_grid_ctx("5mm", "5mm");
    let (texts, _) = form_texts(&ctx);
    assert!(texts.iter().any(|t| t == "Spacing X"), "{texts:#?}");
    assert!(!texts.iter().any(|t| t == "5.00 mm"), "{texts:#?}");

    let mut footprint = ctx;
    footprint.sketch_host = signex_types::sketch::SketchHost::Footprint;
    let (texts, _) = form_texts(&footprint);
    assert!(texts.iter().any(|t| t == "Pattern"), "{texts:#?}");
    assert!(
        !texts.iter().any(|t| t == "Rectangular pattern"),
        "{texts:#?}"
    );
}

/// What the board form says a bake writes, by the source's target.
#[test]
fn the_board_pattern_names_what_the_bake_writes() {
    use signex_types::sketch::SketchRole;
    let i18n = signex_i18n::I18n::en_us();
    let ctx = board_hole_grid_ctx("5mm", "5mm");
    let preview = &ctx.selected_array.as_ref().expect("a pattern").preview;
    let said = |role| {
        super::board_pattern::bakes_into(role, preview, &i18n)
            .map(|line| line.into_string().replace(['\u{2068}', '\u{2069}'], ""))
    };
    assert_eq!(
        said(SketchRole::Keepout).as_deref(),
        Some("Bakes into 4 keepouts")
    );
    assert_eq!(
        said(SketchRole::BoardOutline).as_deref(),
        Some("Bake refuses a pattern of the board outline or a component anchor")
    );
    assert_eq!(
        said(SketchRole::Unassigned),
        None,
        "a profile point repeats its profile"
    );
    let unresolved = super::board_pattern::bakes_into(
        SketchRole::MountingHole,
        &ArrayPreview::Unresolved,
        &i18n,
    )
    .map(|line| line.into_string());
    assert_eq!(
        unresolved.as_deref(),
        Some("Bakes once its count and spacing resolve")
    );
}
