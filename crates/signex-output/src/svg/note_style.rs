//! A text note's own colours in the SVG and PDF export (#4368): the page's
//! note text colour unless the note set one, a box fill and a border line.
//! Where each applies: `docs/architecture/snxsch-note-format.md`, "Colours
//! and author". The export has no alpha for a fill or a line, so the colour's
//! alpha is not printed.

use signex_types::schematic::{Aabb, SchematicDefaults, TextNote};
use signex_types::theme::Color;

use super::geometry::rect_path;
use super::{SvgElement, SvgStyle};
use crate::pdf::layout::PageTransform;

/// How far a plain note's box reaches past its text, in mm.
const BOX_PAD_MM: f64 = 0.5;

pub(super) type Rgb = (f32, f32, f32);

pub(super) fn rgb(color: &Color) -> Rgb {
    (
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
    )
}

/// The colour of `note`'s text: its own, else the page's `theme`.
pub(super) fn text_ink(note: &TextNote, theme: Rgb) -> Rgb {
    note.text_color.as_ref().map_or(theme, rgb)
}

/// The colour of `note`'s frame line: its own, else the page's `theme`.
pub(super) fn frame_ink(note: &TextNote, theme: Rgb) -> Rgb {
    note.border_color.as_ref().map_or(theme, rgb)
}

/// The box behind a plain note's text: filled when the note set a fill,
/// outlined when it set a border colour; `None` when it set neither.
pub(super) fn plain_note_box(
    note: &TextNote,
    text_box: &Aabb,
    xform: &PageTransform,
    defaults: &SchematicDefaults,
    theme_ink: Rgb,
) -> Option<SvgElement> {
    if note.fill.is_none() && note.border_color.is_none() {
        return None;
    }
    let stroke_rgb = note
        .border_color
        .is_some()
        .then(|| frame_ink(note, theme_ink));
    let stroke_width = if stroke_rgb.is_some() {
        (defaults.shape_stroke_mm(0.0) * xform.mm_to_unit) as f32
    } else {
        0.0
    };
    let x = xform.x(text_box.min_x - BOX_PAD_MM);
    let y = xform.px_y(text_box.min_y - BOX_PAD_MM);
    let w = ((text_box.max_x - text_box.min_x + 2.0 * BOX_PAD_MM) * xform.mm_to_unit) as f32;
    let h = ((text_box.max_y - text_box.min_y + 2.0 * BOX_PAD_MM) * xform.mm_to_unit) as f32;
    Some(rect_path(
        x,
        y,
        w,
        h,
        SvgStyle {
            stroke_alpha: 1.0,
            stroke_rgb,
            fill_rgb: note.fill.as_ref().map(rgb),
            stroke_width,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::schematic::{HAlign, Point, RichNoteLayout, TextNoteFormat, VAlign};

    const THEME: Rgb = (0.1, 0.2, 0.3);

    fn note() -> TextNote {
        TextNote {
            uuid: uuid::Uuid::from_u128(4368),
            text: "check".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            font_size: 1.27,
            font_family: None,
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

    fn unit() -> PageTransform {
        PageTransform {
            mm_to_unit: 1.0,
            translate_x: 0.0,
            translate_y: 0.0,
        }
    }

    #[test]
    fn the_notes_own_colours_replace_the_pages() {
        let mut note = note();
        assert_eq!(text_ink(&note, THEME), THEME);
        assert_eq!(frame_ink(&note, THEME), THEME);
        note.text_color = Some(Color::new(255, 0, 0, 255));
        note.border_color = Some(Color::new(0, 0, 255, 255));
        assert_eq!(text_ink(&note, THEME), (1.0, 0.0, 0.0));
        assert_eq!(frame_ink(&note, THEME), (0.0, 0.0, 1.0));
    }

    /// The page prints the note's text in its own colour, over a box in its
    /// own fill.
    #[test]
    fn the_page_prints_a_notes_own_text_colour_and_fill_box() {
        let mut own = note();
        own.text_color = Some(Color::new(255, 0, 0, 255));
        own.fill = Some(Color::new(0, 255, 0, 255));
        let snapshot = crate::SheetSnapshot {
            path: std::path::PathBuf::from("test.snxsch"),
            schematic: signex_types::schematic::SchematicSheet {
                paper_size: "A4".to_string(),
                text_notes: vec![own],
                ..Default::default()
            },
            sheet_name: "Sheet1".to_string(),
            sheet_number: 1,
            sheet_count: 1,
            placement: Default::default(),
        };
        let opts = crate::pdf::PdfOptions::default();
        let page =
            super::super::SvgRenderContext::from_sheet(&snapshot, &opts, 297.0, 210.0, 1.0, None);
        let texts: Vec<_> = page
            .elements
            .iter()
            .filter_map(|element| match element {
                SvgElement::Text { text, fill_rgb, .. } if text == "check" => Some(*fill_rgb),
                _ => None,
            })
            .collect();
        assert_eq!(texts, [(1.0, 0.0, 0.0)]);
        let boxes = page
            .elements
            .iter()
            .filter(|element| {
                matches!(element, SvgElement::Path { style, .. } if style.fill_rgb == Some((0.0, 1.0, 0.0)))
            })
            .count();
        assert_eq!(boxes, 1, "the fill is one box behind the text");
    }

    #[test]
    fn a_plain_note_prints_a_box_only_for_a_fill_or_a_border_colour() {
        let defaults = SchematicDefaults::BUILT_IN;
        let text_box = Aabb::new(10.0, 10.0, 20.0, 12.0);
        let mut note = note();
        assert!(plain_note_box(&note, &text_box, &unit(), &defaults, THEME).is_none());

        note.fill = Some(Color::new(0, 255, 0, 255));
        let Some(SvgElement::Path { style, .. }) =
            plain_note_box(&note, &text_box, &unit(), &defaults, THEME)
        else {
            panic!("a fill prints a box");
        };
        assert_eq!(style.fill_rgb, Some((0.0, 1.0, 0.0)));
        assert_eq!(style.stroke_rgb, None);

        note.border_color = Some(Color::new(0, 0, 255, 255));
        let Some(SvgElement::Path { style, .. }) =
            plain_note_box(&note, &text_box, &unit(), &defaults, THEME)
        else {
            panic!("a fill and a border print a box");
        };
        assert_eq!(style.stroke_rgb, Some((0.0, 0.0, 1.0)));
    }
}
