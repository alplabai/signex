//! The Component Preview has no footprint sketch to mirror (mockup row 191):
//! it holds no footprint editor and builds no footprint canvas, and
//! `route_inline_edit` drops every `EditorMsg::Footprint`. So Mirror cannot
//! be armed there, and no click can reach Mirror unseen by the card. In a
//! footprint editor the card shows as soon as Mirror is armed.

use std::path::PathBuf;

use signex_library::{Footprint, FootprintFile, RowId};
use signex_sketch::SketchData;
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

use super::{MirrorCard, MirrorCardMsg, MirrorField, MirrorObject, shown};
use crate::app::{FootprintDocument, Message, Signex};
use crate::library::component_preview::test_row;
use crate::library::component_preview::updates::apply_inline_edit;
use crate::library::editor::footprint::state::EditorMode;
use crate::library::editor::footprint::state::SketchTool;
use crate::library::messages::{EditorMsg, FootprintEditorMsg, LibraryMessage};
use crate::library::state::{ComponentPreviewState, EditorAddress};

fn mirror_messages() -> [FootprintEditorMsg; 3] {
    [
        FootprintEditorMsg::SketchSetTool(SketchTool::Mirror),
        FootprintEditorMsg::SketchToolClick {
            x_mm: 1.0,
            y_mm: 1.0,
            snap_id: None,
        },
        FootprintEditorMsg::SketchMirrorCard(MirrorCardMsg::Confirmed),
    ]
}

/// A footprint editor in sketch mode over a centerline at x = 0 and a Line
/// from (2, 0) to (4, 1), with both selected; the ids of the centerline and
/// the Line.
fn sketch_editor() -> (FootprintDocument, SketchEntityId, SketchEntityId) {
    let plane = PlaneId::new();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };
    let mut add = |kind| {
        let id = SketchEntityId::new();
        sketch.entities.push(Entity::new(id, plane, kind));
        id
    };
    let c0 = add(EntityKind::Point { x: 0.0, y: -5.0 });
    let c1 = add(EntityKind::Point { x: 0.0, y: 5.0 });
    let centerline = add(EntityKind::Line { start: c0, end: c1 });
    let a = add(EntityKind::Point { x: 2.0, y: 0.0 });
    let b = add(EntityKind::Point { x: 4.0, y: 1.0 });
    let line = add(EntityKind::Line { start: a, end: b });
    for e in &mut sketch.entities {
        e.centerline = e.id == centerline;
    }
    let mut fp = Footprint::empty("t");
    fp.sketch = Some(sketch);
    let mut editor = FootprintDocument::new(
        PathBuf::from("/tmp/mirror-card/t.snxfpt"),
        FootprintFile::from_footprint(fp),
    );
    editor.gui.state.mode = EditorMode::Sketch;
    editor.gui.state.selected_sketch = Some(line);
    editor.gui.state.selected_sketch_secondary = Some(centerline);
    (editor, centerline, line)
}

/// Mockup row 191: arming Mirror shows the card at once, before any
/// message, with the selection as its objects, the selected centerline as
/// its mirror line and Keep linked on; any other tool shows no card.
#[test]
fn arming_mirror_shows_the_card_with_the_selection_and_the_centerline() {
    let (mut editor, centerline, line) = sketch_editor();
    editor.gui.state.active_tool = SketchTool::Select;
    assert_eq!(shown(&editor, None), None, "no card while Select is armed");

    editor.gui.state.active_tool = SketchTool::Mirror;
    let card = shown(&editor, None).expect("the card shows while Mirror is armed");
    assert_eq!(card.objects, vec![MirrorObject::Entity(line)]);
    assert_eq!(card.line, Some(centerline));
    assert!(card.keep_linked);
    assert_eq!(card.field, MirrorField::Objects);
    let sketch = editor.primitive().sketch.as_ref().expect("sketch");
    assert!(card.request(sketch).is_some(), "OK is ready");
}

/// A linear pattern of `source` added to the sketch of `editor`.
fn add_row(editor: &mut FootprintDocument, source: SketchEntityId) -> ArrayId {
    let id = ArrayId::new();
    let sketch = editor.primitive_mut().sketch.as_mut().expect("sketch");
    sketch.arrays.push(Array {
        id,
        kind: ArrayKind::Linear {
            source,
            count_expr: "2".into(),
            dx_expr: "0mm".into(),
            dy_expr: "2mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });
    id
}

/// #2859 (decision 16): a glyph click selects the pattern and its source;
/// the card arming next takes the pattern in place of the source, since
/// the pattern's mirror already holds the source's image.
#[test]
fn the_card_takes_a_selected_pattern_in_place_of_its_source() {
    let (mut editor, centerline, line) = sketch_editor();
    let row = add_row(&mut editor, line);
    editor.gui.state.sketch_overlay.selected_pattern = Some(row);
    editor.gui.state.active_tool = SketchTool::Mirror;

    let card = MirrorCard::opened(&editor);

    assert_eq!(card.objects, vec![MirrorObject::Pattern(row)]);
    assert_eq!(card.line, Some(centerline));
}

/// #2859: with a pattern among the objects, picking its source leaves the
/// objects alone; a pattern picked after its source replaces it.
#[test]
fn the_card_leaves_out_the_source_of_a_pattern_it_holds() {
    let (mut editor, _, line) = sketch_editor();
    let row = add_row(&mut editor, line);
    editor.gui.state.selected_sketch = None;
    editor.gui.state.selected_sketch_secondary = None;
    let sketch = editor.primitive().sketch.clone().expect("sketch");

    let mut card = MirrorCard::opened(&editor);
    card.pick(&sketch, line);
    assert_eq!(card.objects, vec![MirrorObject::Entity(line)]);
    card.add_pattern(&sketch, row);
    assert_eq!(card.objects, vec![MirrorObject::Pattern(row)]);

    card.field = MirrorField::Objects;
    card.pick(&sketch, line);
    assert_eq!(card.objects, vec![MirrorObject::Pattern(row)]);
}

#[test]
fn the_component_preview_reducer_drops_footprint_messages() {
    let mut preview = ComponentPreviewState::from_row(test_row());

    for msg in mirror_messages() {
        apply_inline_edit(&mut preview.editor_mut(), EditorMsg::Footprint(msg));
    }

    assert!(!preview.draft.dirty, "nothing was edited");
    assert!(!preview.editor().can_undo_step(), "no undo step");
}

#[test]
fn mirror_sent_to_a_component_preview_arms_no_card_and_opens_no_editor() {
    let (mut app, _task) = Signex::new();
    let row = test_row();
    let library_path = PathBuf::from("/tmp/mirror-preview/Lib.snxlib");
    let address = EditorAddress::new(
        library_path.clone(),
        "R".into(),
        RowId::from_uuid(row.row_id),
    );
    let preview = ComponentPreviewState::from_row(row);
    app.open_row_editor(address.clone(), preview);

    for msg in mirror_messages() {
        drop(app.update(Message::Library(LibraryMessage::EditorEvent {
            library_path: address.library_path.clone(),
            table: address.table.clone(),
            row_id: address.row_id,
            msg: EditorMsg::Footprint(msg),
        })));
    }

    assert!(app.library.mirror_cards.is_empty());
    assert!(app.document_state.footprint_editors.is_empty());
    assert!(!app.document_state.row_drafts[&address].dirty);
}

/// Mockup row 191: the card is compact, not across the canvas, and each
/// pick button sits beside its label, in both Graphite themes.
#[test]
fn the_card_is_compact_with_each_pick_button_beside_its_label() {
    let (mut editor, _, _) = sketch_editor();
    editor.gui.state.active_tool = SketchTool::Mirror;
    let i18n = signex_i18n::I18n::en_us();
    let canvas = iced::Size::new(900.0, 500.0);
    for id in [
        signex_types::theme::ThemeId::GraphiteLight,
        signex_types::theme::ThemeId::GraphiteDark,
    ] {
        let tokens = signex_types::theme::theme_tokens(id);
        let texts: Vec<_> =
            crate::layout_probe::lay_out_texts(super::overlay(&editor, None, &tokens, &i18n), canvas)
                .into_iter()
                .map(|t| crate::layout_probe::LaidOutText {
                    text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
                    bounds: t.bounds,
                })
                .collect();
        let find = |label: &str| crate::layout_probe::find(&texts, label).bounds;
        let title = find("Mirror");
        let caption = find("Copies follow their source. A centerline is taken as the line first.");
        let objects = find("Objects");
        let value = find("1 object");
        assert!(
            caption.width < 0.5 * canvas.width,
            "{id:?}: the card is compact: {caption:?}"
        );
        assert!(
            title.x > 0.3 * canvas.width && title.x < 0.7 * canvas.width,
            "{id:?}: at the canvas's top centre: {title:?}"
        );
        assert!(
            value.x - (objects.x + objects.width) < 8.0 * super::TS.body,
            "{id:?}: the pick button is near its label: {objects:?} {value:?}"
        );
    }
}
