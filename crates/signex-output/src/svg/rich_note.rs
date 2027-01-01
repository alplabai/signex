//! A rich text note (#1114, mockup row 203) in the SVG and PDF export: its
//! Typst source compiled as the canvas compiles it and drawn as vector
//! paths, with its Frame section. A note that does not compile prints its
//! source as text, as a plain note would; so does one whose compile was
//! stopped or found no free slot, and the export counts it (#3248). Rules:
//! `docs/architecture/snxsch-note-format.md`, "Drawing".

use signex_notebook::note::{
    NoteCompiler, NoteDrawing, NoteInput, NotePaint, NotePathOp, NoteShapeKind, PlacedNote,
    STICKY_SHADOW_ALPHA, StickyTints,
};
use signex_types::schematic::{NoteFrame, SchematicDefaults, TextNote};

use super::{SvgElement, SvgPathCommand, SvgPoint, SvgStyle};
use crate::pdf::ColourMode;
use crate::pdf::layout::PageTransform;

/// Why a rich note is not drawn as paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotDrawn {
    /// Its source has an error.
    DoesNotCompile,
    /// Its compile was stopped at its limit or not started for want of a
    /// slot: nothing is known about its source.
    Unfinished,
}

/// A compiled rich note as the page prints it.
pub(super) struct RichPrint {
    /// What prints at the back, under the circuit, so the circuit shows
    /// through: a see-through fill's box (#4368, alpha 1 to 254), and the
    /// sticky shadow of a note whose fill is not solid (#4423 review), and
    /// the fill of a see-through sticky note's fold (#4432 review).
    pub(super) back: Vec<SvgElement>,
    /// Its frame, then its shapes, above the circuit.
    pub(super) front: Vec<SvgElement>,
}

/// The rich note compiled with `compiler` and drawn, or why it is not.
pub(super) fn rich_note_print(
    note: &TextNote,
    compiler: &NoteCompiler,
    xform: &PageTransform,
    ink: (f32, f32, f32),
    paper: (f32, f32, f32),
    defaults: &SchematicDefaults,
    mode: ColourMode,
) -> Result<RichPrint, NotDrawn> {
    let compiled = compiler.compile(&NoteInput::of(note));
    if compiled.unfinished.is_some() {
        return Err(NotDrawn::Unfinished);
    }
    let drawing = compiled.drawing.ok_or(NotDrawn::DoesNotCompile)?;
    Ok(drawing_elements(
        note, &drawing, xform, ink, paper, defaults, mode,
    ))
}

/// `note` drawn as `drawing`: its frame, then its shapes, and the back box
/// of a see-through fill.
pub(super) fn drawing_elements(
    note: &TextNote,
    drawing: &NoteDrawing,
    xform: &PageTransform,
    ink: (f32, f32, f32),
    paper: (f32, f32, f32),
    defaults: &SchematicDefaults,
    mode: ColourMode,
) -> RichPrint {
    let placed = PlacedNote::of(note, Some(drawing));
    let point = |p: [f64; 2]| SvgPoint {
        x: xform.x(p[0]),
        y: xform.px_y(p[1]),
    };
    let mut out = Vec::with_capacity(drawing.shapes.len() + 1);
    let mut back = Vec::new();
    // The note's own colours replace the page's; a colour of its own draws
    // what it colours whatever the frame (#4368). A set fill wins over the
    // Filled frame's paper, a fully clear one too.
    let frame_rgb = super::note_style::frame_ink(note, ink);
    let ink = super::note_style::text_ink(note, ink);
    let framed = note.rich.frame != NoteFrame::None;
    let sticky = note.rich.frame == NoteFrame::Sticky;
    let fill = match note.fill {
        Some(_) => super::note_style::own_fill(note, mode, paper),
        None => note.rich.frame.fills().then_some(paper),
    };
    let see_through = super::note_style::is_see_through(note);
    let border = note
        .rich
        .border_mm
        .unwrap_or_else(|| defaults.shape_stroke_mm(0.0));
    let width = (border * xform.mm_to_unit) as f32;
    // A sticky note's tints (#4423), from what its body is filled in.
    let tints = sticky.then(|| {
        let rgb = |c: (f32, f32, f32)| [c.0, c.1, c.2];
        StickyTints::of(rgb(fill.unwrap_or(paper)), rgb(frame_rgb), rgb(paper))
    });
    if framed || note.fill.is_some() || note.border_color.is_some() {
        let outline = if sticky {
            placed.sticky_body().to_vec()
        } else {
            placed.corners().to_vec()
        };
        let commands = closed(&outline, point);
        if let Some(tints) = tints {
            // The shadow is see-through; the page prints it mixed into the
            // paper it falls on.
            let over_paper = |c: [f32; 3]| {
                let (r, g, b) = super::note_style::rgb_over_paper(
                    (c[0], c[1], c[2]),
                    STICKY_SHADOW_ALPHA,
                    paper,
                );
                [r, g, b]
            };
            let shadow = sticky_piece(
                closed(&placed.sticky_shadow(), point),
                over_paper(tints.shadow_fill),
                over_paper(tints.shadow_stroke),
                width,
            );
            // Under a body that is not solid the opaque shadow would hide
            // the circuit, so it goes to the back with the body.
            if note.fill.as_ref().is_some_and(|f| f.a < u8::MAX) {
                back.push(shadow);
            } else {
                out.push(shadow);
            }
        }
        if see_through {
            back.extend(fill.map(|fill_rgb| SvgElement::Path {
                commands: commands.clone(),
                style: SvgStyle {
                    stroke_alpha: 1.0,
                    stroke_rgb: None,
                    fill_rgb: Some(fill_rgb),
                    stroke_width: 0.0,
                },
            }));
        }
        let stroke_rgb = (framed || note.border_color.is_some()).then_some(frame_rgb);
        let fill_rgb = fill.filter(|_| !see_through);
        if stroke_rgb.is_some() || fill_rgb.is_some() {
            out.push(SvgElement::Path {
                commands,
                style: SvgStyle {
                    stroke_alpha: 1.0,
                    stroke_rgb,
                    fill_rgb,
                    stroke_width: width,
                },
            });
        }
    }
    for shape in &drawing.shapes {
        if !shape.bounds().is_some_and(|b| placed.keeps(b)) {
            continue;
        }
        let colour = match shape.paint {
            NotePaint::Ink => ink,
            NotePaint::Rgba([r, g, b, _]) => (
                f32::from(r) / 255.0,
                f32::from(g) / 255.0,
                f32::from(b) / 255.0,
            ),
        };
        let commands = path_commands(&shape.path, |p| point(placed.text_to_sheet(p)));
        let style = match shape.kind {
            NoteShapeKind::Fill { .. } => SvgStyle {
                stroke_alpha: 1.0,
                stroke_rgb: None,
                fill_rgb: Some(colour),
                stroke_width: 0.0,
            },
            NoteShapeKind::Stroke { width_mm } => SvgStyle {
                stroke_alpha: 1.0,
                stroke_rgb: Some(colour),
                fill_rgb: None,
                stroke_width: (width_mm * xform.mm_to_unit) as f32,
            },
        };
        out.push(SvgElement::Path { commands, style });
    }
    if let Some(tints) = tints {
        // The fold goes over the text, as a turned-up corner does.
        let fold = closed(&placed.sticky_fold(), point);
        if see_through || fill.is_none() {
            // The fold takes the body's alpha, as the canvas draws it: a
            // see-through body's fold fill goes to the back with the
            // body's, a clear body's fold has none; its edge stays in
            // front.
            let [r, g, b] = tints.fold_fill;
            back.extend(fill.map(|_| SvgElement::Path {
                commands: fold.clone(),
                style: SvgStyle {
                    stroke_alpha: 1.0,
                    stroke_rgb: None,
                    fill_rgb: Some((r, g, b)),
                    stroke_width: 0.0,
                },
            }));
            let [r, g, b] = tints.fold_stroke;
            out.push(SvgElement::Path {
                commands: fold,
                style: SvgStyle {
                    stroke_alpha: 1.0,
                    stroke_rgb: Some((r, g, b)),
                    fill_rgb: None,
                    stroke_width: width,
                },
            });
        } else {
            out.push(sticky_piece(
                fold,
                tints.fold_fill,
                tints.fold_stroke,
                width,
            ));
        }
    }
    RichPrint { back, front: out }
}

/// The closed outline through `points`, each mapped by `point`.
fn closed(points: &[[f64; 2]], point: impl Fn([f64; 2]) -> SvgPoint) -> Vec<SvgPathCommand> {
    let mut commands = Vec::with_capacity(points.len() + 1);
    for (i, p) in points.iter().enumerate() {
        commands.push(if i == 0 {
            SvgPathCommand::MoveTo(point(*p))
        } else {
            SvgPathCommand::LineTo(point(*p))
        });
    }
    commands.push(SvgPathCommand::Close);
    commands
}

/// One filled and stroked piece of a sticky frame (#4423).
fn sticky_piece(
    commands: Vec<SvgPathCommand>,
    fill: [f32; 3],
    stroke: [f32; 3],
    width: f32,
) -> SvgElement {
    SvgElement::Path {
        commands,
        style: SvgStyle {
            stroke_alpha: 1.0,
            stroke_rgb: Some((stroke[0], stroke[1], stroke[2])),
            fill_rgb: Some((fill[0], fill[1], fill[2])),
            stroke_width: width,
        },
    }
}

/// The commands of a lowered path, each point mapped by `at`; a quadratic
/// becomes the cubic that draws it. A rich note and a timing diagram
/// (`timing.rs`) export through it.
pub(super) fn path_commands(
    path: &[NotePathOp],
    at: impl Fn([f64; 2]) -> SvgPoint,
) -> Vec<SvgPathCommand> {
    let mut commands = Vec::with_capacity(path.len());
    let mut last = [0.0, 0.0];
    for op in path {
        match *op {
            NotePathOp::Move(p) => {
                commands.push(SvgPathCommand::MoveTo(at(p)));
                last = p;
            }
            NotePathOp::Line(p) => {
                commands.push(SvgPathCommand::LineTo(at(p)));
                last = p;
            }
            NotePathOp::Quad(c, p) => {
                let c1 = [
                    last[0] + 2.0 / 3.0 * (c[0] - last[0]),
                    last[1] + 2.0 / 3.0 * (c[1] - last[1]),
                ];
                let c2 = [
                    p[0] + 2.0 / 3.0 * (c[0] - p[0]),
                    p[1] + 2.0 / 3.0 * (c[1] - p[1]),
                ];
                commands.push(SvgPathCommand::CubicTo(at(c1), at(c2), at(p)));
                last = p;
            }
            NotePathOp::Cubic(c1, c2, p) => {
                commands.push(SvgPathCommand::CubicTo(at(c1), at(c2), at(p)));
                last = p;
            }
            NotePathOp::Close => commands.push(SvgPathCommand::Close),
        }
    }
    commands
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Sender, channel};
    use std::time::Duration;

    use super::*;
    use crate::Exporter as _;
    use signex_notebook::note::NoteCompilation;
    use signex_types::schematic::{
        HAlign, NoteSize, Point, RichNoteLayout, TextNoteFormat, VAlign,
    };

    /// The rich note's elements, compiled with `compiler`, or why there are
    /// none: [`rich_note_print`] in page order, the back box first.
    fn rich_note_elements(
        note: &TextNote,
        compiler: &NoteCompiler,
        xform: &PageTransform,
        ink: (f32, f32, f32),
        paper: (f32, f32, f32),
        defaults: &SchematicDefaults,
        mode: ColourMode,
    ) -> Result<Vec<SvgElement>, NotDrawn> {
        let print = rich_note_print(note, compiler, xform, ink, paper, defaults, mode)?;
        Ok(print.back.into_iter().chain(print.front).collect())
    }

    /// The note exported with the shared compiler.
    fn export(note: &TextNote) -> Result<Vec<SvgElement>, NotDrawn> {
        rich_note_elements(
            note,
            &NoteCompiler::shared(),
            &unit(),
            INK,
            PAPER,
            &SchematicDefaults::BUILT_IN,
            ColourMode::Colour,
        )
    }

    fn rich_note(text: &str, frame: NoteFrame) -> TextNote {
        TextNote {
            uuid: uuid::Uuid::from_u128(7),
            text: text.into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            font_size: 1.27,
            font_family: None,
            style: Default::default(),
            justify_h: HAlign::Left,
            justify_v: VAlign::Top,
            locked: false,
            format: TextNoteFormat::Typst,
            rich: RichNoteLayout {
                frame,
                size: NoteSize::FixedWidth,
                width_mm: 40.0,
                ..RichNoteLayout::default()
            },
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

    const INK: (f32, f32, f32) = (0.1, 0.2, 0.3);
    const PAPER: (f32, f32, f32) = (1.0, 1.0, 1.0);

    #[test]
    fn a_rich_note_exports_as_ink_paths_and_no_text() {
        let note = rich_note("$V_\"out\" = 3.3 \"V\"$", NoteFrame::None);
        let elements = export(&note).expect("it compiles");
        assert!(elements.len() > 5);
        for element in &elements {
            let SvgElement::Path { commands, style } = element else {
                panic!("a rich note is paths only: {element:?}");
            };
            assert_eq!(style.fill_rgb, Some(INK));
            let SvgPathCommand::MoveTo(start) = commands[0] else {
                panic!("a path starts with a move");
            };
            assert!(start.x >= 9.5 && start.y >= 9.5, "{start:?}");
        }
    }

    #[test]
    fn a_filled_frame_is_drawn_first_in_the_paper_tone() {
        let note = rich_note("Notes", NoteFrame::Filled);
        let elements = export(&note).expect("it compiles");
        let SvgElement::Path { commands, style } = &elements[0] else {
            panic!("the frame is a path");
        };
        assert_eq!(style.fill_rgb, Some(PAPER));
        assert_eq!(style.stroke_rgb, Some(INK));
        assert_eq!(commands.len(), 5, "four corners and a close");
        let SvgPathCommand::LineTo(right) = commands[1] else {
            panic!("a line to the top-right");
        };
        assert!(
            (right.x - 50.0).abs() < 1e-4,
            "40 mm wide from x 10: {right:?}"
        );
    }

    /// #4423: a sticky note prints its shadow first, then the cut body in the
    /// paper tone, and the fold last, over the text.
    #[test]
    fn a_sticky_frame_prints_shadow_body_and_fold() {
        let note = rich_note("Notes", NoteFrame::Sticky);
        let elements = export(&note).expect("it compiles");
        let path = |e: &SvgElement| match e {
            SvgElement::Path { commands, style } => (commands.len(), *style),
            _ => panic!("the frame is paths"),
        };
        let (shadow_len, shadow) = path(&elements[0]);
        assert_eq!(shadow_len, 6, "five corners and a close");
        assert_ne!(shadow.fill_rgb, Some(PAPER), "the shadow is a tint");
        let (body_len, body) = path(&elements[1]);
        assert_eq!(body_len, 6, "the corner is cut");
        assert_eq!(body.fill_rgb, Some(PAPER));
        assert_eq!(body.stroke_rgb, Some(INK));
        let (fold_len, fold) = path(elements.last().unwrap());
        assert_eq!(fold_len, 4, "three corners and a close");
        assert!(fold.fill_rgb.is_some() && fold.stroke_rgb.is_some());
        assert!(elements.len() > 3, "the text sits between body and fold");
    }

    /// How many pixels of a blue wire show on the page where a rich note
    /// filled in `fill` lies over it.
    fn rev4381_wire_pixels_under_a_note(fill: Option<signex_types::theme::Color>) -> usize {
        wire_pixels_under_a_framed_note(NoteFrame::None, fill)
    }

    /// How many pixels of a blue wire show on the page where a rich note
    /// with `frame`, filled in `fill`, lies over it.
    fn wire_pixels_under_a_framed_note(
        frame: NoteFrame,
        fill: Option<signex_types::theme::Color>,
    ) -> usize {
        use signex_types::theme::Color;

        let mut note = rich_note("Notes\n\nMore\n\nMore", frame);
        note.fill = fill;
        note.text_color = Some(Color::new(0, 0, 0, 255));
        let mut ctx = crate::pdf::tests::sample_ctx(1);
        let snapshot = &mut ctx.sheets[0];
        snapshot.schematic = signex_types::schematic::SchematicSheet {
            paper_size: "A4".to_string(),
            text_notes: vec![note],
            wires: vec![signex_types::schematic::Wire {
                uuid: uuid::Uuid::from_u128(1),
                start: Point::new(30.0, 13.0),
                end: Point::new(45.0, 13.0),
                color: Some(Color::new(0, 0, 255, 255)),
                ..Default::default()
            }],
            ..Default::default()
        };
        let opts = crate::pdf::PdfOptions {
            note_compiler: NoteCompiler::shared(),
            ..Default::default()
        };
        let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
        let scale = 4.0;
        let page =
            super::super::SvgRenderContext::from_sheet(snapshot, &opts, w_mm, h_mm, scale, None);
        let xform = PageTransform::new(snapshot, w_mm, h_mm, &opts, scale);
        let (w, h) = (page.width.ceil() as usize, page.height.ceil() as usize);
        let rgba = page.rasterize_rgba(w as u32, h as u32).expect("a raster");
        let columns = xform.x(31.0) as usize..xform.x(44.0) as usize;
        let rows = xform.px_y(12.0) as usize..xform.px_y(14.0) as usize;
        rows.flat_map(|y| columns.clone().map(move |x| (y * w + x) * 4))
            .filter(|&at| u16::from(rgba[at + 2]) > u16::from(rgba[at]) + 60)
            .count()
    }

    #[test]
    fn rev4381_a_see_through_rich_note_fill_leaves_the_wire_under_it_visible() {
        use signex_types::theme::Color;

        let yellow = |alpha| Some(Color::new(255, 255, 0, alpha));
        let bare = rev4381_wire_pixels_under_a_note(None);
        assert!(bare > 0, "control: the wire shows with no fill");
        let solid = rev4381_wire_pixels_under_a_note(yellow(255));
        assert_eq!(solid, 0, "control: a solid fill covers the wire");
        let clear = rev4381_wire_pixels_under_a_note(yellow(0));
        let see_through = rev4381_wire_pixels_under_a_note(yellow(64));
        assert!(
            clear > 0 && see_through > 0,
            "wire pixels: no fill {bare}, alpha 0 {clear}, alpha 64 {see_through}, solid {solid}"
        );
    }

    /// #4423 review: a sticky note whose fill is not solid prints its
    /// shadow at the back with its body, so the wire under it still shows;
    /// a Filled frame with the same fill is the control.
    #[test]
    fn a_see_through_sticky_note_leaves_the_wire_under_it_visible() {
        use signex_types::theme::Color;

        let yellow = |alpha| Some(Color::new(255, 255, 0, alpha));
        let filled = wire_pixels_under_a_framed_note(NoteFrame::Filled, yellow(64));
        assert!(filled > 0, "control: a Filled frame at alpha 64 shows it");
        let solid = wire_pixels_under_a_framed_note(NoteFrame::Sticky, yellow(255));
        assert_eq!(solid, 0, "control: a solid sticky body covers it");
        let see_through = wire_pixels_under_a_framed_note(NoteFrame::Sticky, yellow(64));
        let clear = wire_pixels_under_a_framed_note(NoteFrame::Sticky, yellow(0));
        assert!(
            see_through > 0 && clear > 0,
            "wire pixels: filled {filled}, sticky alpha 64 {see_through}, alpha 0 {clear}"
        );
    }

    /// #4432 review: the fold takes the body's alpha, as on the canvas. A
    /// see-through sticky note prints the fold's fill at the back with the
    /// body's and only its edge over the text; a clear one prints no fold
    /// fill; a solid one keeps the filled fold in front.
    #[test]
    fn a_see_through_sticky_notes_fold_is_see_through_too() {
        use signex_types::theme::Color;

        let print = |alpha| {
            let mut note = rich_note("Notes", NoteFrame::Sticky);
            note.fill = Some(Color::new(255, 255, 0, alpha));
            rich_note_print(
                &note,
                &NoteCompiler::shared(),
                &unit(),
                INK,
                PAPER,
                &SchematicDefaults::BUILT_IN,
                ColourMode::Colour,
            )
            .expect("it compiles")
        };
        let style = |e: &SvgElement| match e {
            SvgElement::Path { commands, style } => (commands.len(), *style),
            _ => panic!("the frame is paths"),
        };
        // The fold is the only closed triangle: three corners and a close.
        let folds = |elements: &[SvgElement]| -> Vec<SvgStyle> {
            (elements.iter().map(style))
                .filter(|(len, _)| *len == 4)
                .map(|(_, s)| s)
                .collect()
        };

        let see_through = print(64);
        let back = folds(&see_through.back);
        assert_eq!(back.len(), 1, "the fold's fill is at the back");
        assert!(back[0].fill_rgb.is_some() && back[0].stroke_rgb.is_none());
        let (len, front) = style(see_through.front.last().unwrap());
        assert_eq!(len, 4, "the fold's edge is drawn last");
        assert!(front.fill_rgb.is_none() && front.stroke_rgb.is_some());

        let clear = print(0);
        assert!(folds(&clear.back).is_empty(), "no fold fill at the back");
        let (len, front) = style(clear.front.last().unwrap());
        assert_eq!(len, 4);
        assert!(front.fill_rgb.is_none() && front.stroke_rgb.is_some());

        let solid = print(255);
        assert!(folds(&solid.back).is_empty());
        let (len, front) = style(solid.front.last().unwrap());
        assert_eq!(len, 4);
        assert!(front.fill_rgb.is_some() && front.stroke_rgb.is_some());
    }

    #[test]
    fn a_note_that_does_not_compile_has_no_paths() {
        let note = rich_note("#nope(", NoteFrame::Border);
        assert!(matches!(export(&note), Err(NotDrawn::DoesNotCompile)));
    }

    /// Looping notes that took every slot of `compiler`, were stopped and
    /// still run: each ends when its sender is dropped.
    fn hold_every_slot(compiler: &NoteCompiler) -> Vec<Sender<()>> {
        let quick = compiler.with_limit(Duration::from_millis(50));
        (0..compiler.max_running())
            .map(|_| {
                let (release, wait) = channel::<()>();
                let _stopped = quick.compile_with(move || {
                    let _released = wait.recv();
                    NoteCompilation {
                        drawing: None,
                        diagnostics: Vec::new(),
                        unfinished: None,
                    }
                });
                release
            })
            .collect()
    }

    fn wait_until_ended(compiler: &NoteCompiler) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while compiler.running() != 0 && std::time::Instant::now() < deadline {
            std::thread::yield_now();
        }
        assert_eq!(compiler.running(), 0);
    }

    /// #3248 review: a note whose compile found no free slot is not passed
    /// off as a note that does not compile, and the PDF export counts it
    /// for its caller to warn; once the slots free it draws.
    #[test]
    fn an_unfinished_note_compile_is_counted_by_the_pdf_export() {
        let compiler = NoteCompiler::new(Duration::from_secs(60), 1);
        let note = rich_note("Notes", NoteFrame::Border);
        let mut ctx = crate::pdf::tests::sample_ctx(1);
        ctx.sheets[0].schematic.text_notes.push(note.clone());
        let opts = crate::pdf::PdfOptions {
            note_compiler: compiler.clone(),
            ..Default::default()
        };
        let releases = hold_every_slot(&compiler);
        let unfinished = rich_note_elements(
            &note,
            &compiler,
            &unit(),
            INK,
            PAPER,
            &SchematicDefaults::BUILT_IN,
            ColourMode::Colour,
        );
        assert!(matches!(unfinished, Err(NotDrawn::Unfinished)));
        let out = crate::pdf::PdfExporter.export(&ctx, &opts).expect("export");
        assert_eq!(out.unfinished_notes, 1, "the caller is told");
        drop(releases);
        wait_until_ended(&compiler);
        let out = crate::pdf::PdfExporter.export(&ctx, &opts).expect("export");
        assert_eq!(out.unfinished_notes, 0);
    }
}
