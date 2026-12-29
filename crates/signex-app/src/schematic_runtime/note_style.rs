//! A text note's own colours on the canvas (#4368): the theme's text colour
//! unless the note set one, a box fill, and a border line. Where each applies:
//! `docs/architecture/snxsch-note-format.md`, "Colours and author".

use super::rich_note::NoteInks;
use super::*;
use signex_gfx::primitive::ordered::OrderedItem;
use signex_gfx::primitive::polygon::GpuPolygon;
use signex_types::schematic::SchematicDefaults;

/// How far a plain note's box reaches past its text, in mm.
const BOX_PAD_MM: f64 = 0.5;

/// The colour `note`'s text is drawn in, dimmed under `focus_set` as the rest
/// of the sheet is.
pub(super) fn text_color(
    note: &TextNote,
    colors: &CanvasColors,
    focus_set: Option<&FocusSet>,
) -> Color {
    let own = note
        .text_color
        .as_ref()
        .map_or_else(|| to_iced(&colors.value), to_iced);
    focus_color(own, focus_set, note.uuid)
}

/// The inks `note` is drawn in, dimmed under `focus_set` as the rest of the
/// sheet is.
pub(super) fn note_inks(
    note: &TextNote,
    colors: &CanvasColors,
    focus_set: Option<&FocusSet>,
) -> NoteInks {
    let dim = |color: Color| to_rgba(focus_color(color, focus_set, note.uuid));
    let theme = to_iced(&colors.value);
    NoteInks {
        ink: to_rgba(text_color(note, colors, focus_set)),
        frame: dim(note.border_color.as_ref().map_or(theme, to_iced)),
        paper: to_rgba(to_iced(&colors.paper)),
        mark: to_rgba(to_iced(&colors.erc_error)),
        fill: note.fill.as_ref().map(|color| dim(to_iced(color))),
    }
}

/// The box behind a plain note's text: filled when the note set a fill,
/// outlined when it set a border colour; `None` when it set neither.
pub(super) fn plain_note_box(
    note: &TextNote,
    text_box: &Aabb,
    inks: &NoteInks,
    defaults: &SchematicDefaults,
) -> Option<OrderedItem> {
    if inks.fill.is_none() && note.border_color.is_none() {
        return None;
    }
    let x0 = (text_box.min_x - BOX_PAD_MM) as f32;
    let y0 = (text_box.min_y - BOX_PAD_MM) as f32;
    let x1 = (text_box.max_x + BOX_PAD_MM) as f32;
    let y1 = (text_box.max_y + BOX_PAD_MM) as f32;
    Some(OrderedItem::Polygon(GpuPolygon {
        vertices: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
        holes: Vec::new(),
        fill_color: inks.fill.unwrap_or([0.0; 4]),
        stroke_color: note.border_color.is_some().then_some(inks.frame),
        stroke_width: defaults.shape_stroke_mm(0.0) as f32,
    }))
}

/// The text a plain note draws: `text` with its `${...}` resolved, or as an
/// `=` expression evaluated (`SpecialStrings::resolve_text`). A text with
/// neither is drawn as stored, so it is borrowed and not resolved: the scene
/// build and the hit boxes box every note, off-screen ones too.
pub(super) fn drawn_note_text<'a>(
    special: Option<&crate::canvas::SpecialStrings>,
    text: &'a str,
) -> std::borrow::Cow<'a, str> {
    let resolves = text.contains("${") || text.trim_start().starts_with('=');
    match special {
        Some(special) if resolves => std::borrow::Cow::Owned(special.resolve_text(text)),
        _ => std::borrow::Cow::Borrowed(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::schematic::{RichNoteLayout, TextNoteFormat};
    use signex_types::theme::{ThemeId, canvas_colors};

    fn note() -> TextNote {
        TextNote {
            uuid: uuid::Uuid::from_u128(4368),
            text: "check".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            font_size: 1.27,
            font_family: None,
            style: Default::default(),
            justify_h: HAlign::Left,
            justify_v: VAlign::Bottom,
            locked: false,
            format: TextNoteFormat::Plain,
            rich: RichNoteLayout::default(),
            fill: None,
            border_color: None,
            text_color: None,
            author: None,
        }
    }

    fn colors() -> CanvasColors {
        canvas_colors(ThemeId::GraphiteLight)
    }

    fn drawn(note: TextNote) -> RendererSnapshot {
        let mut sheet = SchematicSheet::default();
        sheet.text_notes.push(note);
        let transform = ScreenTransform {
            offset_x: 0.0,
            offset_y: 0.0,
            scale: 4.0,
            device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
        };
        build_renderer_snapshot(
            &sheet,
            &transform,
            &colors(),
            Rectangle::new(iced::Point::ORIGIN, iced::Size::new(2000.0, 2000.0)),
            None,
            SceneOverrides::default(),
        )
    }

    #[test]
    fn a_note_without_own_colours_draws_in_the_theme() {
        let snapshot = drawn(note());
        let theme = to_rgba(to_iced(&colors().value));
        assert_eq!(snapshot.parameter_texts[0].color, theme);
        assert!(snapshot.drawings.is_empty(), "no fill, no box");
    }

    #[test]
    fn the_notes_own_text_colour_and_fill_are_what_the_scene_gets() {
        let mut note = note();
        note.text_color = Some(ThemeColor::new(255, 0, 0, 255));
        note.fill = Some(ThemeColor::new(0, 255, 0, 255));
        note.border_color = Some(ThemeColor::new(0, 0, 255, 255));
        let snapshot = drawn(note);
        assert_eq!(snapshot.parameter_texts[0].color, [1.0, 0.0, 0.0, 1.0]);
        let [OrderedItem::Polygon(boxed)] = snapshot.drawings.as_slice() else {
            panic!("a fill and a border draw one box");
        };
        assert_eq!(boxed.fill_color, [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(boxed.stroke_color, Some([0.0, 0.0, 1.0, 1.0]));
    }

    #[test]
    fn a_fill_alone_has_no_outline_and_a_border_alone_no_fill() {
        let defaults = SchematicDefaults::BUILT_IN;
        let text_box = Aabb::new(0.0, 0.0, 5.0, 2.0);
        let mut filled = note();
        filled.fill = Some(ThemeColor::new(0, 255, 0, 255));
        let inks = note_inks(&filled, &colors(), None);
        let Some(OrderedItem::Polygon(boxed)) =
            plain_note_box(&filled, &text_box, &inks, &defaults)
        else {
            panic!("a fill draws a box");
        };
        assert_eq!(boxed.stroke_color, None);
        assert_eq!(boxed.vertices[0], [-0.5, -0.5]);
        assert_eq!(boxed.vertices[2], [5.5, 2.5]);

        let mut bordered = note();
        bordered.border_color = Some(ThemeColor::new(0, 0, 255, 255));
        let inks = note_inks(&bordered, &colors(), None);
        let Some(OrderedItem::Polygon(boxed)) =
            plain_note_box(&bordered, &text_box, &inks, &defaults)
        else {
            panic!("a border colour draws a box");
        };
        assert_eq!(boxed.fill_color, [0.0; 4]);
        assert_eq!(boxed.stroke_color, Some([0.0, 0.0, 1.0, 1.0]));
    }
}
