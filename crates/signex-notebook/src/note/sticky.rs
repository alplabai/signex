//! The sticky frame of a rich note (#4423): the box with its lower-right
//! corner cut at 45 degrees, the cut corner turned up as a fold, and a soft
//! shadow down and to the right. One geometry and one set of tints for the
//! canvas, the SVG and the PDF. Rules: `docs/architecture/snxsch-note-format.md`,
//! "Sticky frame".

use super::PlacedNote;

/// How far the cut corner reaches along each edge, in mm.
pub const STICKY_CORNER_MM: f64 = 2.54;

/// How far the shadow sits right of and below the body, in mm.
pub const STICKY_SHADOW_MM: f64 = 0.508;

/// The shadow's opacity, of 1.
pub const STICKY_SHADOW_ALPHA: f32 = 125.0 / 255.0;

impl PlacedNote {
    /// The cut, never more than the box's shorter edge.
    fn sticky_cut(&self) -> f64 {
        let (w, h) = self.box_mm;
        STICKY_CORNER_MM.min(w).min(h).max(0.0)
    }

    /// The body: the box with its lower-right corner cut, clockwise on screen
    /// from the top-left.
    #[must_use]
    pub fn sticky_body(&self) -> [[f64; 2]; 5] {
        let (w, h) = self.box_mm;
        let c = self.sticky_cut();
        [
            self.to_sheet([0.0, 0.0]),
            self.to_sheet([w, 0.0]),
            self.to_sheet([w, h - c]),
            self.to_sheet([w - c, h]),
            self.to_sheet([0.0, h]),
        ]
    }

    /// The fold: the cut corner turned up over the body, drawn after the
    /// text.
    #[must_use]
    pub fn sticky_fold(&self) -> [[f64; 2]; 3] {
        let (w, h) = self.box_mm;
        let c = self.sticky_cut();
        [
            self.to_sheet([w - c, h - c]),
            self.to_sheet([w - c, h]),
            self.to_sheet([w, h - c]),
        ]
    }

    /// The shadow: the body moved right and down on the sheet, drawn first.
    #[must_use]
    pub fn sticky_shadow(&self) -> [[f64; 2]; 5] {
        self.sticky_body()
            .map(|[x, y]| [x + STICKY_SHADOW_MM, y + STICKY_SHADOW_MM])
    }
}

/// The tints of a sticky frame, each an RGB in 0 to 1, from the note's body
/// fill, its frame line and the paper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StickyTints {
    pub fold_fill: [f32; 3],
    pub fold_stroke: [f32; 3],
    pub shadow_fill: [f32; 3],
    pub shadow_stroke: [f32; 3],
}

impl StickyTints {
    /// The tints for a body filled with `fill` and framed in `border` on
    /// `paper`: each a darker shade of the note's own colour, mostly faded
    /// into the paper.
    #[must_use]
    pub fn of(fill: [f32; 3], border: [f32; 3], paper: [f32; 3]) -> Self {
        let black = [0.0; 3];
        let edge = fade(75, shade(border, black, 0.2), paper);
        Self {
            fold_fill: fade(75, shade(fill, black, 0.8), paper),
            fold_stroke: edge,
            shadow_fill: fade(85, shade(fill, black, 0.2), paper),
            shadow_stroke: edge,
        }
    }
}

fn byte(channel: f32) -> i32 {
    (channel.clamp(0.0, 1.0) * 255.0).round() as i32
}

fn unit(byte: i32) -> f32 {
    byte.clamp(0, 255) as f32 / 255.0
}

/// Per channel, the lower of `a` and `b` plus `s` of the step between them.
fn shade(a: [f32; 3], b: [f32; 3], s: f32) -> [f32; 3] {
    std::array::from_fn(|i| {
        let (a, b) = (byte(a[i]), byte(b[i]));
        unit(a.min(b) + ((b - a).abs() as f32 * s).round() as i32)
    })
}

/// Per channel, `color` moved `percent` of the way to `paper`.
fn fade(percent: i32, color: [f32; 3], paper: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| {
        let (c, bg) = (byte(color[i]), byte(paper[i]));
        unit(c + (bg - c) * percent / 100)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::schematic::{
        HAlign, NoteFrame, NoteSize, Point, RichNoteLayout, TextNote, TextNoteFormat, VAlign,
    };

    fn note(width_mm: f64, height_mm: f64) -> TextNote {
        TextNote {
            uuid: uuid::Uuid::nil(),
            text: String::new(),
            position: Point::new(10.0, 20.0),
            rotation: 0.0,
            font_size: 1.27,
            font_family: None,
            style: Default::default(),
            justify_h: HAlign::Left,
            justify_v: VAlign::Top,
            locked: false,
            format: TextNoteFormat::Typst,
            rich: RichNoteLayout {
                frame: NoteFrame::Sticky,
                size: NoteSize::FixedBox,
                width_mm,
                height_mm,
                padding_mm: 0.0,
                ..RichNoteLayout::default()
            },
            fill: None,
            border_color: None,
            text_color: None,
            author: None,
        }
    }

    fn near(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
    }

    #[test]
    fn the_body_cuts_the_lower_right_corner_and_the_fold_fills_the_cut() {
        let placed = PlacedNote::of(&note(20.0, 10.0), None);
        let body = placed.sticky_body();
        let want = [
            [10.0, 20.0],
            [30.0, 20.0],
            [30.0, 30.0 - STICKY_CORNER_MM],
            [30.0 - STICKY_CORNER_MM, 30.0],
            [10.0, 30.0],
        ];
        for (got, want) in body.iter().zip(want) {
            assert!(near(*got, want), "{body:?}");
        }
        let fold = placed.sticky_fold();
        assert!(near(
            fold[0],
            [30.0 - STICKY_CORNER_MM, 30.0 - STICKY_CORNER_MM]
        ));
        assert!(near(fold[1], want[3]) && near(fold[2], want[2]), "{fold:?}");
        let shadow = placed.sticky_shadow();
        assert!(near(
            shadow[0],
            [10.0 + STICKY_SHADOW_MM, 20.0 + STICKY_SHADOW_MM]
        ));
    }

    /// A fixed box is never under `MIN_NOTE_EDGE_MM`, the corner's own size,
    /// so the small box is set here; an auto-sized box of short text is one.
    #[test]
    fn a_box_smaller_than_the_corner_cuts_no_more_than_its_short_edge() {
        let mut placed = PlacedNote::of(&note(20.0, 10.0), None);
        placed.box_mm = (1.0, 2.0);
        let body = placed.sticky_body();
        assert!(
            near(body[2], [11.0, 21.0]) && near(body[3], [10.0, 22.0]),
            "{body:?}"
        );
    }

    #[test]
    fn the_tints_shade_the_note_colours_into_the_paper() {
        let white = [1.0; 3];
        let tints = StickyTints::of(white, [0.0; 3], white);
        let bytes = |c: [f32; 3]| c.map(byte);
        assert_eq!(bytes(tints.fold_fill), [242; 3]);
        assert_eq!(bytes(tints.fold_stroke), [191; 3]);
        assert_eq!(bytes(tints.shadow_fill), [224; 3]);
        assert_eq!(tints.shadow_stroke, tints.fold_stroke);
    }
}
