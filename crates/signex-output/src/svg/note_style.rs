//! A text note's own colours in the SVG and PDF export (#4368): the page's
//! note text colour unless the note set one, a box fill and a border line.
//! A plain note's box prints behind the circuit, its text and every rich
//! note above it. Where each applies and the stacking rule:
//! `docs/architecture/snxsch-note-format.md`, "Colours and author". The
//! export has no alpha for a fill or a line: a fully clear fill prints
//! none, and a see-through one prints laid over the paper, at the back
//! under the circuit, a rich note's box too (#4381 review).

use signex_types::schematic::{Aabb, SchematicDefaults, TextNote, TextNoteFormat};
use signex_types::theme::Color;

use super::family::project_alias_for_family;
use super::geometry::rect_path;
use super::rich_note::{NotDrawn, RichPrint, rich_note_print};
use super::{SvgElement, SvgStyle, normalize_standard_text};
use crate::pdf::ColourMode;
use crate::pdf::PdfOptions;
use crate::pdf::layout::PageTransform;
use crate::pdf::palette::SchematicPalette;

/// How the page prints one note.
pub(super) enum NotePrint {
    /// A rich note that compiled: the back box of a see-through fill, then
    /// its frame and its paths.
    Rich(RichPrint),
    /// A plain note, or a rich note printed as its source: the font alias,
    /// the text with `${...}` resolved, and whether its rich compile did not
    /// finish (#3248).
    Plain {
        font_alias: &'static str,
        text: String,
        unfinished: bool,
    },
}

/// How the page prints each note of `notes`, in order. Decided before the
/// circuit is drawn, since a plain note's box goes under it.
pub(super) fn plan_notes(
    notes: &[TextNote],
    opts: &PdfOptions,
    xform: &PageTransform,
    palette: &SchematicPalette,
    document_family: Option<&str>,
    special: Option<&crate::SubstitutionContext<'_>>,
) -> Vec<NotePrint> {
    notes
        .iter()
        .map(|note| {
            let mut unfinished = false;
            if note.format == TextNoteFormat::Typst {
                match rich_note_print(
                    note,
                    &opts.note_compiler,
                    xform,
                    palette.note_text,
                    palette.paper,
                    &opts.schematic_defaults,
                    opts.colour_mode,
                ) {
                    Ok(rich) => return NotePrint::Rich(rich),
                    Err(NotDrawn::Unfinished) => unfinished = true,
                    Err(NotDrawn::DoesNotCompile) => {}
                }
            }
            let font_alias = project_alias_for_family(
                &opts.project_faces,
                (note.font_family.as_deref(), document_family),
                "F1",
                note.style.face(),
            );
            let text = normalize_standard_text(&match special {
                Some(special) => crate::resolve_text(&note.text, special),
                None => note.text.clone(),
            });
            NotePrint::Plain {
                font_alias,
                text,
                unfinished,
            }
        })
        .collect()
}

/// The boxes of the notes `plan` prints as plain text and the see-through
/// boxes of its rich notes, in note order: the back layer, pushed before
/// the circuit.
pub(super) fn push_plain_note_boxes(
    elements: &mut Vec<SvgElement>,
    notes: &[TextNote],
    plan: &[NotePrint],
    xform: &PageTransform,
    opts: &PdfOptions,
    palette: &SchematicPalette,
) {
    for (note, print) in notes.iter().zip(plan) {
        let (font_alias, text) = match print {
            NotePrint::Rich(rich) => {
                elements.extend(rich.back.clone());
                continue;
            }
            NotePrint::Plain {
                font_alias, text, ..
            } => (font_alias, text),
        };
        if note.fill.is_none() && note.border_color.is_none() {
            continue;
        }
        let text_box = super::layout_text::note_box(text, font_alias, note, &opts.project_faces);
        elements.extend(plain_note_box(
            note,
            &text_box,
            xform,
            &opts.schematic_defaults,
            palette.note_text,
            own_fill(note, opts.colour_mode, palette.paper),
        ));
    }
}

/// The fill `note`'s box prints in: its own laid over `paper` by its alpha,
/// except in Black & White, where it prints as `paper` so the black text
/// over it stays readable. A fully clear fill prints none.
pub(super) fn own_fill(note: &TextNote, mode: ColourMode, paper: Rgb) -> Option<Rgb> {
    let own = note.fill.as_ref().filter(|fill| fill.a > 0)?;
    Some(if mode == ColourMode::BlackAndWhite {
        paper
    } else {
        over_paper(own, paper)
    })
}

/// Whether `note`'s own fill lets what is under it show: neither clear nor
/// solid. Its box prints at the back, under the circuit (#4368).
pub(super) fn is_see_through(note: &TextNote) -> bool {
    (note.fill.as_ref()).is_some_and(|fill| fill.a > 0 && fill.a < u8::MAX)
}

/// `color` laid over `paper` by its alpha: what a see-through fill looks
/// like on the page where nothing else is under it.
fn over_paper(color: &Color, paper: Rgb) -> Rgb {
    rgb_over_paper(rgb(color), f32::from(color.a) / 255.0, paper)
}

/// `own` at `alpha` (0 to 1) laid over `paper`, as one opaque colour: the
/// page shows no alpha, so a see-through look is printed pre-mixed.
pub(super) fn rgb_over_paper(own: Rgb, alpha: f32, paper: Rgb) -> Rgb {
    let mix = |own: f32, page: f32| own * alpha + page * (1.0 - alpha);
    (
        mix(own.0, paper.0),
        mix(own.1, paper.1),
        mix(own.2, paper.2),
    )
}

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

/// The box behind a plain note's text: filled in `fill` ([`own_fill`]),
/// outlined when the note set a border colour; `None` when neither.
pub(super) fn plain_note_box(
    note: &TextNote,
    text_box: &Aabb,
    xform: &PageTransform,
    defaults: &SchematicDefaults,
    theme_ink: Rgb,
    fill: Option<Rgb>,
) -> Option<SvgElement> {
    if fill.is_none() && note.border_color.is_none() {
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
            fill_rgb: fill,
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

    fn unit() -> PageTransform {
        PageTransform {
            mm_to_unit: 1.0,
            translate_x: 0.0,
            translate_y: 0.0,
        }
    }

    fn rev4381_fill_of(alpha: u8) -> Option<Rgb> {
        let mut own = note();
        own.fill = Some(Color::new(255, 255, 0, alpha));
        own_fill(&own, ColourMode::Colour, PAPER)
    }

    #[test]
    fn rev4381_a_fully_clear_fill_prints_no_box() {
        assert_eq!(rev4381_fill_of(255), Some((1.0, 1.0, 0.0)), "control");
        assert_eq!(rev4381_fill_of(0), None, "alpha 0");
    }

    #[test]
    fn rev4381_a_see_through_fill_does_not_print_as_the_solid_one() {
        assert_eq!(rev4381_fill_of(255), Some((1.0, 1.0, 0.0)), "control");
        assert_ne!(rev4381_fill_of(64), rev4381_fill_of(255), "alpha 64");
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
        let fill = |note: &TextNote| own_fill(note, ColourMode::Colour, PAPER);
        let mut note = note();
        assert!(plain_note_box(&note, &text_box, &unit(), &defaults, THEME, fill(&note)).is_none());

        note.fill = Some(Color::new(0, 255, 0, 255));
        let Some(SvgElement::Path { style, .. }) =
            plain_note_box(&note, &text_box, &unit(), &defaults, THEME, fill(&note))
        else {
            panic!("a fill prints a box");
        };
        assert_eq!(style.fill_rgb, Some((0.0, 1.0, 0.0)));
        assert_eq!(style.stroke_rgb, None);

        note.border_color = Some(Color::new(0, 0, 255, 255));
        let Some(SvgElement::Path { style, .. }) =
            plain_note_box(&note, &text_box, &unit(), &defaults, THEME, fill(&note))
        else {
            panic!("a fill and a border print a box");
        };
        assert_eq!(style.stroke_rgb, Some((0.0, 0.0, 1.0)));
    }

    const PAPER: Rgb = (0.9, 0.9, 0.8);

    /// The wire's own colour, to find it among the page's elements.
    const WIRE: Color = Color::new(1, 2, 3, 255);
    /// A dark fill: Black & White would print it black.
    const DARK: Color = Color::new(0, 0, 0x40, 255);

    /// One page of a sheet with a wire and a plain note filled in `DARK`.
    fn page_with_a_wire_and_a_filled_note(mode: ColourMode) -> super::super::SvgRenderContext {
        let mut own = note();
        own.fill = Some(DARK);
        let snapshot = crate::SheetSnapshot {
            path: std::path::PathBuf::from("test.snxsch"),
            schematic: signex_types::schematic::SchematicSheet {
                paper_size: "A4".to_string(),
                text_notes: vec![own],
                wires: vec![signex_types::schematic::Wire {
                    uuid: uuid::Uuid::from_u128(1),
                    start: Point::new(5.0, 11.0),
                    end: Point::new(30.0, 11.0),
                    color: Some(WIRE),
                    ..Default::default()
                }],
                ..Default::default()
            },
            sheet_name: "Sheet1".to_string(),
            sheet_number: 1,
            sheet_count: 1,
            placement: Default::default(),
        };
        let opts = crate::pdf::PdfOptions {
            colour_mode: mode,
            ..Default::default()
        };
        super::super::SvgRenderContext::from_sheet(&snapshot, &opts, 297.0, 210.0, 1.0, None)
    }

    fn is_dark_box(element: &SvgElement) -> bool {
        matches!(element, SvgElement::Path { style, .. } if style.fill_rgb == Some(rgb(&DARK)))
    }

    fn is_the_wire(element: &SvgElement) -> bool {
        matches!(element, SvgElement::Path { style, .. } if style.stroke_rgb == Some(rgb(&WIRE)))
    }

    fn is_the_note_text(element: &SvgElement) -> bool {
        matches!(element, SvgElement::Text { text, .. } if text == "check")
    }

    /// A plain note's box is at the back, under the circuit, as on the
    /// canvas; its text is above the circuit.
    #[test]
    fn a_plain_notes_box_prints_before_the_wires_and_its_text_after() {
        let page = page_with_a_wire_and_a_filled_note(ColourMode::Colour);
        let position = |wanted: fn(&SvgElement) -> bool| {
            let found: Vec<usize> = (0..page.elements.len())
                .filter(|&i| wanted(&page.elements[i]))
                .collect();
            assert_eq!(found.len(), 1, "exactly one such element");
            found[0]
        };
        let fill_box = position(is_dark_box);
        let wire = position(is_the_wire);
        let text = position(is_the_note_text);
        assert!(fill_box < wire, "box {fill_box} before wire {wire}");
        assert!(wire < text, "wire {wire} before text {text}");
    }

    /// Black & White prints a note's own fill as paper, never black, so its
    /// black text stays readable; Colour keeps the fill.
    #[test]
    fn black_and_white_prints_a_notes_own_fill_as_paper() {
        let page = page_with_a_wire_and_a_filled_note(ColourMode::BlackAndWhite);
        let paper = crate::pdf::PdfOptions::default().palette.paper;
        assert_eq!(page.paper, paper);
        let dark_boxes = page.elements.iter().filter(|e| is_dark_box(e)).count();
        assert_eq!(dark_boxes, 0, "no box keeps the dark fill");
        let mut own = note();
        own.fill = Some(DARK);
        let fill = own_fill(&own, ColourMode::BlackAndWhite, paper).expect("a fill");
        assert_eq!(fill, paper);
        assert_eq!(
            super::super::map_colour_mode(fill, ColourMode::BlackAndWhite, paper),
            (1.0, 1.0, 1.0),
            "the box prints white"
        );
        assert_eq!(
            super::super::map_colour_mode(rgb(&DARK), ColourMode::BlackAndWhite, paper),
            (0.0, 0.0, 0.0),
            "the fill itself would print black"
        );
        assert_eq!(own_fill(&own, ColourMode::Colour, paper), Some(rgb(&DARK)));
        assert_eq!(own_fill(&note(), ColourMode::BlackAndWhite, paper), None);
    }
}
