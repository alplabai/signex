//! Timing blocks on the page and around it (#3522, W2): the header names a
//! JSON error's line, a click on a drawing in the preview names its block,
//! the outline numbers a drawing with the figures, a block copies as SVG,
//! and a new block's label never repeats one in the notebook.

use signex_wavedrom::RenderOptions;

use crate::timing::{
    REGISTER_SKELETON, TIMING_SKELETON, TimingSvgError, block_text, page_theme, timing_blocks_in,
    timing_svg,
};
use crate::{
    CompileOptions, CompiledNotebook, FigureKind, Insertion, NotebookSources, PACKAGE_IMPORT,
    PageHit, PagePoint, block_completions, compile, compile_with_inputs, insertion_text,
    outline_of_text, preview_inputs,
};

const FILE: &str = "design.snxnbk";

/// A broken WaveJSON: `nope` is not a value.
const BROKEN: &str = "{ \"signal\": [ nope ] }";

/// The notebook text with the blocks `(label, source)` after a heading.
fn text_with(blocks: &[(&str, &str)]) -> String {
    let mut text = format!("{PACKAGE_IMPORT}\n= Bus\n");
    for (label, source) in blocks {
        text.push_str(&block_text(label, source));
    }
    text
}

fn compiled(text: &str, inputs: &[(String, String)]) -> CompiledNotebook {
    let sources = NotebookSources::new(FILE, text);
    let compilation = compile_with_inputs(&sources, &CompileOptions::default(), inputs);
    assert!(!compilation.has_errors(), "{:?}", compilation.diagnostics);
    compilation.notebook.expect("pages")
}

/// The 1-based line of `text` holding `needle`.
fn line_of(text: &str, needle: &str) -> usize {
    let found = text.lines().position(|line| line.contains(needle));
    found.expect("the line") + 1
}

#[test]
fn the_header_names_the_json_error_line_in_place_of_the_facts() {
    let text = text_with(&[("good", TIMING_SKELETON), ("broken", BROKEN)]);
    let sources = NotebookSources::new(FILE, text.clone());
    let compilation = compile(&sources, &CompileOptions::default());
    assert!(!compilation.has_errors(), "{:?}", compilation.diagnostics);
    let printed = compilation.notebook.expect("pages").text();
    let header = format!("JSON error, line {}", line_of(&text, "nope"));
    assert!(printed.contains(&header), "{printed}");
    let errors = printed.matches("JSON error").count();
    assert_eq!(errors, 1, "the good block keeps its facts");
    assert!(printed.contains("1 lane"), "{printed}");
    assert!(printed.contains("unknown word"), "{printed}");
}

#[test]
fn a_click_on_a_drawing_in_the_preview_names_its_block() {
    let text = text_with(&[("rd", TIMING_SKELETON)]);
    let preview = compiled(&text, &preview_inputs(&[]));
    let areas = preview.timings_on(0);
    assert_eq!(areas.len(), 1, "{areas:?}");
    let (label, rect) = &areas[0];
    assert_eq!(label, "rd");
    let centre = PagePoint {
        page: 0,
        x: rect.x + rect.width / 2.0,
        y: rect.y + rect.height / 2.0,
    };
    assert_eq!(
        preview.hit(centre),
        Some(PageHit::Timing {
            label: "rd".to_string()
        })
    );
    let print = compiled(&text, &[]);
    assert!(print.timings_on(0).is_empty(), "the PDF has no such link");
    assert!(!matches!(print.hit(centre), Some(PageHit::Timing { .. })));
}

#[test]
fn the_outline_numbers_a_drawing_with_the_figures() {
    let text = format!(
        "{PACKAGE_IMPORT}\n= Bus\n\
         #figure(rect(), caption: [Before])\n\
         #wavedrom(label: \"rd\", caption: [Read])[```json {TIMING_SKELETON}```]\n\
         #wavedrom()[```json {{}}```]\n\
         #figure(rect(), caption: [After])\n"
    );
    let outline = outline_of_text(FILE, &text);
    let rows: Vec<(FigureKind, u32, &str, Option<&str>)> = outline
        .figures
        .iter()
        .map(|f| (f.kind, f.number, f.caption.as_str(), f.label.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            (FigureKind::Figure, 1, "Before", None),
            (FigureKind::Timing, 2, "Read", Some("rd")),
            (FigureKind::Figure, 3, "After", None),
        ],
        "an unlabelled block draws nothing, so it is no figure"
    );
    let notebook = compiled(&text, &[]);
    let counted = notebook.bookmarks(1, notebook.page_count()).figures;
    assert_eq!(counted, 3, "Typst counts the same captioned figures");
}

#[test]
fn a_block_copies_as_svg_in_the_print_theme() {
    let text = text_with(&[("rd", TIMING_SKELETON), ("bad", BROKEN)]);
    let svg = timing_svg(&text, "rd").expect("an SVG");
    let options = RenderOptions::default();
    let expected =
        signex_wavedrom::render(TIMING_SKELETON, &page_theme(), &options).expect("it reads");
    assert_eq!(svg, expected.svg);
    assert!(svg.contains("<svg"), "{svg}");
    let background = page_theme().background;
    assert!(background.is_none(), "on a transparent background");
    match timing_svg(&text, "bad") {
        Err(TimingSvgError::Source(error)) => {
            assert_eq!(error.label, "bad");
            assert_eq!(error.line as usize, line_of(&text, "nope"));
        }
        other => panic!("not a source error: {other:?}"),
    }
    assert_eq!(
        timing_svg(&text, "none"),
        Err(TimingSvgError::NoBlock {
            label: "none".to_string()
        })
    );
}

#[test]
fn a_new_label_never_repeats_one_in_the_notebook() {
    let taken = [
        ("timing-5", TIMING_SKELETON),
        ("timing-5-2", TIMING_SKELETON),
    ];
    let outline = outline_of_text(FILE, &text_with(&taken));
    let skeleton = Insertion::Timing { template: None };
    let inserted = insertion_text(&skeleton, &outline, FILE, 5);
    assert_eq!(label_of(&inserted.text), "timing-5-3");
    let fresh = insertion_text(&skeleton, &outline, FILE, 6);
    assert_eq!(label_of(&fresh.text), "timing-6");
    let text = text_with(&[("register-3", REGISTER_SKELETON)]);
    let rows = block_completions("wav", 3, &outline_of_text(FILE, &text));
    let labels: Vec<String> = rows.iter().map(|row| label_of(&row.text)).collect();
    assert_eq!(labels, ["timing-3", "register-3-2"]);
}

/// The label of the one block in `text`.
fn label_of(text: &str) -> String {
    let (blocks, _) = timing_blocks_in(FILE, text);
    blocks
        .first()
        .map(|block| block.label.clone())
        .unwrap_or_default()
}
