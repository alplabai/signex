//! Timing blocks (#3522): finding them, drawing them for the page with a
//! cache, their errors in file positions, the page theme, inserting and
//! completing them, and their drawing in the compiled PDF.

use signex_types::theme::{ThemeId, theme_tokens};
use signex_wavedrom::Color;

use crate::timing::{
    PageTimings, REGISTER_SKELETON, TIMING_SKELETON, TimingCache, TimingKind, TimingProblemKind,
    block_text, draw_timings, greyed_theme, has_timing_block, page_theme, timing_blocks,
    timing_blocks_in,
};
use crate::{
    BlockCompletionKind, CompileOptions, Insertion, NotebookSources, PACKAGE_IMPORT,
    block_completions, compile, insertion_text, outline_of_text,
};

const FILE: &str = "design.snxnbk";

const TWO_BLOCKS: &str = "= Bus\n\
#wavedrom(label: \"rd\", caption: [Read])[\n\
```json\n\
{ \"signal\": [ { \"name\": \"clk\", \"wave\": \"p...\" } ] }\n\
```\n\
]\n\
#python(label: \"calc\")[\n\
```python\n\
x = 1\n\
```\n\
]\n\
#wavedrom(label: \"ctrl\")[```json { \"reg\": [ { \"bits\": 8, \"name\": \"ctrl\" } ] }```]\n";

/// A broken WaveJSON: `nope` is not a value.
const BROKEN: &str = "{ \"signal\": [ nope ] }";

fn block(label: &str, source: &str) -> String {
    format!("= T\n{}", block_text(label, source))
}

fn one(text: &str) -> crate::timing::TimingBlock {
    let (blocks, problems) = timing_blocks_in(FILE, text);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(blocks.len(), 1, "{blocks:?}");
    blocks.into_iter().next().expect("a block")
}

#[test]
fn timing_blocks_are_found_like_cells() {
    let (blocks, problems) = timing_blocks_in(FILE, TWO_BLOCKS);
    assert!(problems.is_empty(), "the caption is taken: {problems:?}");
    let found: Vec<(&str, u32, u32)> = blocks
        .iter()
        .map(|b| (b.label.as_str(), b.line, b.source_line))
        .collect();
    assert_eq!(found, [("rd", 2, 4), ("ctrl", 12, 12)]);
    assert!(blocks[0].source.starts_with("{ \"signal\""));
    assert!(blocks[1].source.ends_with("] }"), "{:?}", blocks[1].source);
    let (cells, _) = crate::cell::cells_in(FILE, TWO_BLOCKS);
    let labels: Vec<&str> = cells.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["calc"], "a timing block is not a cell");
}

#[test]
fn a_block_without_a_label_is_a_problem() {
    let text = "#wavedrom()[```json {}```]\n#wavedrom(label: 3)[```json {}```]\n\
        #wavedrom(label: \"a\", lanes: 2)[```json {}```]\n#wavedrom(label: \"b\")[```yaml x```]\n";
    let (blocks, problems) = timing_blocks_in(FILE, text);
    let kinds: Vec<(u32, TimingProblemKind)> =
        problems.into_iter().map(|p| (p.line, p.kind)).collect();
    assert_eq!(
        kinds,
        [
            (1, TimingProblemKind::NoLabel),
            (2, TimingProblemKind::LabelNotText),
            (
                3,
                TimingProblemKind::UnknownArgument {
                    argument: "lanes".into()
                }
            ),
            (
                4,
                TimingProblemKind::NotJson {
                    language: "yaml".into()
                }
            ),
        ]
    );
    assert_eq!(blocks.len(), 1, "an unknown argument is only ignored");
}

#[test]
fn duplicate_labels_are_a_problem() {
    let mut sources = NotebookSources::new(FILE, block("bus", TIMING_SKELETON));
    let added = sources.insert("chapters/a.snxnbk", block("bus", REGISTER_SKELETON));
    assert!(added);
    let (blocks, problems) = timing_blocks(&sources);
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].file, "chapters/a.snxnbk", "first by path");
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].file, FILE);
    assert_eq!(
        problems[0].kind,
        TimingProblemKind::DuplicateLabel {
            label: "bus".into()
        }
    );
}

#[test]
fn only_a_call_is_a_timing_block() {
    assert!(has_timing_block(&block("t", TIMING_SKELETON)));
    assert!(has_timing_block("#wavedrom()[]\n"), "even unlabelled");
    assert!(!has_timing_block("The wavedrom format.\n"));
    let in_raw = "```typ\n#wavedrom(label: \"x\")[]\n```\n";
    assert!(!has_timing_block(in_raw));
    let in_comment = "// #wavedrom(label: \"x\")[]\n";
    assert!(!has_timing_block(in_comment));
}

#[test]
fn an_unchanged_source_is_not_rendered_again() {
    let mut cache = TimingCache::default();
    let first = one(&block("t", TIMING_SKELETON));
    let drawn = cache.draw(std::slice::from_ref(&first), false);
    assert_eq!(cache.renders(), 1);
    let again = cache.draw(std::slice::from_ref(&first), false);
    assert_eq!(cache.renders(), 1, "same source, same drawing");
    assert_eq!(again.page, drawn.page);
    let moved = one(&format!("\n\n{}", block("t", TIMING_SKELETON)));
    cache.draw(std::slice::from_ref(&moved), false);
    assert_eq!(cache.renders(), 1, "a moved block is not drawn again");
    let changed = one(&block("t", REGISTER_SKELETON));
    let drawing = cache.draw(std::slice::from_ref(&changed), false);
    assert_eq!(cache.renders(), 2);
    assert_eq!(drawing.page.blocks["t"].kind, TimingKind::Register);
}

#[test]
fn an_error_keeps_the_last_good_drawing_greyed() {
    let mut cache = TimingCache::default();
    let good = cache.draw(&[one(&block("t", TIMING_SKELETON))], false);
    let good_svg = good.page.blocks["t"].svg.clone().expect("a drawing");
    assert!(!good.page.blocks["t"].greyed);
    let broken = cache.draw(&[one(&block("t", BROKEN))], false);
    let page = &broken.page.blocks["t"];
    let svg = page.svg.clone().expect("the last good drawing");
    assert!(page.greyed);
    assert_ne!(svg, good_svg, "drawn in the greyed theme");
    assert!(svg.contains("#8c8c8c"), "{svg}");
    assert_eq!(broken.errors.len(), 1);
    let error = page.error.as_deref().unwrap_or_default();
    assert!(error.starts_with("line 4, "), "{error}");
    assert!(broken.warnings.is_empty(), "older warnings are dropped");
    let fresh = draw_timings(&[one(&block("t", BROKEN))], false);
    let page = &fresh.page.blocks["t"];
    assert!(page.svg.is_none() && !page.greyed, "no good drawing yet");
}

#[test]
fn error_line_and_column_are_file_positions() {
    let text = "= Ünïcode\n#wavedrom(label: \"t\")[\n```json\n{ \"signal\": [\n  { \"name\": \"äö→\", \"wave\": nope } ] }\n```\n]\n";
    let drawing = draw_timings(&[one(text)], false);
    let error = drawing.errors.first().expect("an error");
    let line = text.lines().nth(4).expect("line 5");
    let column = line[..line.find("nope").expect("nope")].chars().count() + 1;
    assert_eq!((error.line, error.column), (5, column as u32));
    let byte_column = line.find("nope").expect("nope") + 1;
    assert_ne!(column, byte_column, "characters, not bytes");
    let inline = "= T\n#wavedrom(label: \"i\")[```json {\"signal\": é nope}```]\n";
    let drawing = draw_timings(&[one(inline)], false);
    let error = drawing.errors.first().expect("an error");
    let line = inline.lines().nth(1).expect("line 2");
    let column = line[..line.find('é').expect("é")].chars().count() + 1;
    assert_eq!((error.line, error.column), (2, column as u32));
}

/// The WCAG relative luminance of an sRGB colour.
fn luminance([r, g, b]: [u8; 3]) -> f64 {
    let channel = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn is_grey(c: Color) -> bool {
    let (low, high) = (c.r.min(c.g).min(c.b), c.r.max(c.g).max(c.b));
    high - low <= crate::preview::GREY_SPREAD
}

fn every_colour(theme: &signex_wavedrom::Theme) -> Vec<Color> {
    let mut colours = vec![
        theme.surface,
        theme.foreground,
        theme.hatch,
        theme.muted,
        theme.grid,
        theme.accent,
        theme.node_label,
        theme.label_background,
        theme.highlight,
        theme.info,
        theme.success,
        theme.warning,
        theme.error,
        theme.threshold_high,
        theme.threshold_low,
        theme.clock_arrow,
        theme.reg_untyped_fill,
    ];
    colours.extend(theme.data_fills);
    colours.extend(theme.reg_fills);
    colours.extend(theme.bar_colours);
    colours
}

fn paper(id: ThemeId) -> [u8; 3] {
    let paper = theme_tokens(id).paper;
    [paper.r, paper.g, paper.b]
}

#[test]
fn the_page_theme_recolours() {
    let theme = page_theme();
    assert_eq!(theme.background, None, "transparent");
    let fills = theme.data_fills.iter().chain(&theme.reg_fills);
    assert!(fills.copied().chain([theme.reg_untyped_fill]).all(is_grey));
    let papers = [
        [255, 255, 255],
        paper(ThemeId::GraphiteLight),
        paper(ThemeId::GraphiteDark),
    ];
    for colour in every_colour(&theme).into_iter().filter(|c| !is_grey(*c)) {
        for page in papers {
            let ratio = contrast([colour.r, colour.g, colour.b], page);
            assert!(ratio >= 3.0, "{colour:?} on {page:?}: {ratio:.2}");
        }
    }
    assert!(every_colour(&greyed_theme()).into_iter().all(is_grey));
}

/// Caner #4 (W2): threshold-low labels its level in small text, which
/// needs 4.5:1 on the white page and the light preview page. A colour
/// keeps its pixels in the dark preview, where 4.5:1 on both a light and
/// a dark paper is out of reach (the best is 4.2:1), so the dark page
/// keeps the 3:1 every colour holds.
#[test]
fn threshold_low_text_reads_on_the_light_pages() {
    let low = page_theme().threshold_low;
    let low = [low.r, low.g, low.b];
    for page in [[255, 255, 255], paper(ThemeId::GraphiteLight)] {
        let ratio = contrast(low, page);
        assert!(ratio >= 4.5, "{low:?} on {page:?}: {ratio:.2}");
    }
    let dark = contrast(low, paper(ThemeId::GraphiteDark));
    assert!(dark >= 3.0, "{low:?} on the dark page: {dark:.2}");
}

#[test]
fn a_timing_insert_holds_a_template_or_the_skeleton() {
    assert_eq!(
        Insertion::parse("timing"),
        Some(Insertion::Timing { template: None })
    );
    assert_eq!(Insertion::timing_template("no_such_template"), None);
    let outline = outline_of_text(FILE, "= T\n");
    for template in signex_wavedrom::templates() {
        let insertion = Insertion::timing_template(template.id).expect("a template");
        let text = insertion_text(&insertion, &outline, FILE, 5).text;
        let found = one(&text);
        assert_eq!(found.label, "timing-5");
        assert_eq!(found.source, template.source.trim_end(), "{}", template.id);
    }
    let skeleton = insertion_text(&Insertion::Timing { template: None }, &outline, FILE, 2);
    assert_eq!(one(&skeleton.text).source, TIMING_SKELETON);
}

#[test]
fn a_fence_is_longer_than_any_backtick_run_in_the_source() {
    let source = "{ \"signal\": [ { \"name\": \"````\", \"wave\": \"01\" } ] }";
    let text = block_text("t", source);
    assert!(text.contains("\n`````json\n"), "{text}");
    assert_eq!(one(&text).source, source);
}

#[test]
fn wav_completes_to_a_timing_and_a_register_block() {
    let outline = outline_of_text(FILE, "= T\n");
    for prefix in ["", "w", "wx", "pyt", "wavedromx"] {
        let rows = block_completions(prefix, 3, &outline);
        assert!(rows.is_empty(), "{prefix:?}");
    }
    for prefix in ["wa", "wav", "wavedrom"] {
        let rows = block_completions(prefix, 3, &outline);
        let kinds: Vec<BlockCompletionKind> = rows.iter().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            [BlockCompletionKind::Timing, BlockCompletionKind::Register]
        );
        let blocks: Vec<_> = rows.iter().map(|row| one(&row.text)).collect();
        assert_eq!(blocks[0].label, "timing-3");
        assert_eq!(blocks[1].label, "register-3");
        let drawing = draw_timings(&blocks, false);
        assert!(drawing.errors.is_empty(), "{:?}", drawing.errors);
        let page = &drawing.page.blocks;
        assert_eq!(page["register-3"].kind, TimingKind::Register);
        assert_eq!(page["timing-3"].kind, TimingKind::Timing);
    }
}

#[test]
fn the_page_prints_a_block_that_is_not_drawn_and_an_error() {
    let text = format!(
        "{PACKAGE_IMPORT}\n= T\n#wavedrom()[```json {{}}```]\n{}{}",
        block_text("given", TIMING_SKELETON),
        block_text("broken", BROKEN),
    );
    let sources = NotebookSources::new(FILE, text);
    let none_given = CompileOptions {
        timings: Some(PageTimings::default()),
        ..CompileOptions::default()
    };
    let compilation = compile(&sources, &none_given);
    assert!(!compilation.has_errors(), "{:?}", compilation.diagnostics);
    let printed = compilation.notebook.expect("pages").text();
    let unlabelled = "Not drawn: give the block a label.";
    assert!(printed.contains(unlabelled), "{printed}");
    assert!(printed.contains("Not drawn yet."), "{printed}");
    // A block that does not read does not fail the page.
    let compilation = compile(&sources, &CompileOptions::default());
    assert!(!compilation.has_errors(), "{:?}", compilation.diagnostics);
    let printed = compilation.notebook.expect("pages").text();
    assert!(printed.contains("TIMING"), "{printed}");
    assert!(printed.contains("unknown word"), "{printed}");
}

#[test]
fn every_template_compiles_to_a_vector_pdf() {
    let mut text = format!("{PACKAGE_IMPORT}\n= Timing\n");
    for (index, template) in signex_wavedrom::templates().iter().enumerate() {
        text.push_str(&block_text(&format!("t{index}"), template.source));
    }
    text.push_str(&block_text("reg", REGISTER_SKELETON));
    let sources = NotebookSources::new(FILE, text);
    let drawing = draw_timings(&timing_blocks(&sources).0, false);
    assert!(drawing.errors.is_empty(), "{:?}", drawing.errors);
    let compilation = compile(&sources, &CompileOptions::default());
    assert!(
        compilation.diagnostics.is_empty(),
        "{:?}",
        compilation.diagnostics
    );
    let notebook = compilation.notebook.expect("pages");
    assert!(notebook.text().contains("REGISTER"));
    let pdf = notebook.pdf("timing-templates").expect("a PDF");
    let raster = b"/Subtype /Image";
    assert!(
        !pdf.windows(raster.len()).any(|w| w == raster),
        "the drawings are vectors, not images"
    );
}
