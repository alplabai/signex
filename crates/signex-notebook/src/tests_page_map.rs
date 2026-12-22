//! The page map (#3101, #3094) and the preview style of references
//! (#3093): headings on their pages, a click to its source line, the
//! reference areas, a block's area, and amber stale references in the
//! preview but not in the PDF.

use crate::{
    CompileOptions, CompiledNotebook, NotebookSources, PACKAGE_IMPORT, PageHit, PagePoint,
    PageRect, Reference, SourceSpot, compile_with_inputs, preview_inputs,
};

const FILE: &str = "design.snxnbk";

/// Two pages: references on the first, plain words on the second.
fn notebook_text() -> String {
    format!(
        "{PACKAGE_IMPORT}\n\
         = Power\n\
         \n\
         The divider #component(\"R7\") feeds #net(\"+3V3\") at #pin(\"U3\", \"3\").\n\
         \n\
         #pagebreak()\n\
         = Sensing\n\
         \n\
         Plain words on the second page.\n"
    )
}

/// The 1-based lines of the text above.
const POWER_LINE: u32 = 2;
const REFERENCES_LINE: u32 = 4;
const SENSING_LINE: u32 = 7;
const WORDS_LINE: u32 = 9;

fn compiled_with(inputs: &[(String, String)]) -> CompiledNotebook {
    let sources = NotebookSources::new(FILE, notebook_text());
    let compilation = compile_with_inputs(&sources, &CompileOptions::default(), inputs);
    assert!(!compilation.has_errors(), "{:?}", compilation.diagnostics);
    compilation.notebook.expect("pages")
}

fn preview(stale: &[&str]) -> CompiledNotebook {
    let stale: Vec<String> = stale.iter().map(ToString::to_string).collect();
    compiled_with(&preview_inputs(&stale))
}

/// The PDF export's inputs for the same stale names: no preview style.
fn print(stale: &[&str]) -> CompiledNotebook {
    compiled_with(&[("signex-stale".to_string(), stale.join("\n"))])
}

fn spot(line: u32) -> SourceSpot {
    SourceSpot {
        file: FILE.to_string(),
        line,
        column: 1,
    }
}

#[test]
fn each_heading_is_found_on_its_page() {
    let notebook = preview(&[]);
    assert_eq!(notebook.page_count(), 2);
    let power = notebook.page_of(&spot(POWER_LINE)).expect("Power prints");
    let sensing = notebook
        .page_of(&spot(SENSING_LINE))
        .expect("Sensing prints");
    assert_eq!((power.page, sensing.page), (0, 1));
    // The import line prints nothing: the first text after it is Power.
    let import = notebook.page_of(&spot(1)).expect("text after the import");
    assert_eq!(import.page, 0);
    assert!(notebook.page_of(&spot(500)).is_none(), "past the last line");
    let chapter = SourceSpot {
        file: "chapters/none.snxnbk".to_string(),
        ..spot(1)
    };
    assert!(notebook.page_of(&chapter).is_none(), "not a notebook file");
}

/// #3469: an `#attachment` line holds no printed text; its page is read
/// from its figure, by the number the outline gives it.
#[test]
fn an_attachment_is_found_on_the_page_its_figure_prints_on() {
    let text = format!(
        "{PACKAGE_IMPORT}\n\
         = Bring-up\n\
         #figure(rect(width: 1cm), caption: [Test set-up])\n\
         #pagebreak()\n\
         #attachment(\"scope/ripple.csv\", caption: \"Ripple capture\")\n"
    );
    let mut sources = NotebookSources::new(FILE, text);
    sources.insert("attachments/scope/ripple.csv", "t,v\n0,1\n1,2\n");
    let compilation = compile_with_inputs(&sources, &CompileOptions::default(), &[]);
    assert!(!compilation.has_errors(), "{:?}", compilation.diagnostics);
    let notebook = compilation.notebook.expect("pages");
    assert_eq!(notebook.page_count(), 2);
    let outline = crate::outline(&sources);
    let attachment = &outline.attachments[0];
    assert_eq!(attachment.number, 2);
    let page = notebook.page_of_figure(attachment.number, &attachment.caption);
    assert_eq!(page, Some(1), "page 2, 0-based");
    assert_eq!(notebook.page_of_figure(1, "Test set-up"), Some(0));
    assert_eq!(notebook.page_of_figure(2, "Other"), None, "caption differs");
    assert_eq!(notebook.page_of_figure(3, ""), None, "no third figure");
    assert_eq!(notebook.page_of_figure(0, ""), None);
}

/// #4016: an uncaptioned image figure the Outline does not count (as a
/// Python cell's plot is) before an uncaptioned attachment: the
/// attachment's row reads its own page, never the plot's.
#[test]
fn an_uncaptioned_attachment_is_not_given_an_uncounted_plots_page() {
    let text = format!(
        "{PACKAGE_IMPORT}\n\
         = Bring-up\n\
         #{{ let plot = figure; plot(kind: image, rect(width: 1cm)) }}\n\
         #pagebreak()\n\
         #attachment(\"scope/ripple.csv\")\n"
    );
    let mut sources = NotebookSources::new(FILE, text);
    sources.insert("attachments/scope/ripple.csv", "t,v\n0,1\n1,2\n");
    let compilation = compile_with_inputs(&sources, &CompileOptions::default(), &[]);
    assert!(!compilation.has_errors(), "{:?}", compilation.diagnostics);
    let notebook = compilation.notebook.expect("pages");
    assert_eq!(notebook.page_count(), 2);
    let outline = crate::outline(&sources);
    assert!(outline.figures.is_empty(), "the plot is not an outline row");
    let attachment = &outline.attachments[0];
    assert_eq!((attachment.number, attachment.caption.as_str()), (1, ""));
    // By figure ordinal the plot's page would be read.
    assert_eq!(notebook.page_of_figure(1, ""), Some(0));
    assert_eq!(
        notebook.page_of_attachment(0, &attachment.file),
        Some(1),
        "page 2, 0-based"
    );
    assert_eq!(notebook.page_of_attachment(0, "scope/other.csv"), None);
    assert_eq!(notebook.page_of_attachment(1, &attachment.file), None);
}

#[test]
fn a_click_inside_a_word_maps_to_its_source_line() {
    let notebook = preview(&[]);
    let words = notebook
        .page_of(&spot(WORDS_LINE))
        .expect("the words print");
    assert_eq!(words.page, 1);
    // The map gives the baseline at the first glyph: click inside it.
    let inside = PagePoint {
        page: 1,
        x: words.x + 1.5,
        y: words.y - 3.0,
    };
    let Some(PageHit::Source(found)) = notebook.hit(inside) else {
        panic!("a click on the words hits their source");
    };
    assert_eq!((found.file.as_str(), found.line), (FILE, WORDS_LINE));
    let margin = PagePoint {
        page: 1,
        x: 2.0,
        y: 2.0,
    };
    assert_eq!(notebook.hit(margin), None, "empty paper");
    let off = PagePoint { page: 9, ..inside };
    assert_eq!(notebook.hit(off), None, "past the last page");
}

#[test]
fn the_preview_style_gives_every_reference_an_area_that_holds_its_glyphs() {
    let notebook = preview(&[]);
    let found = notebook.references_on(0);
    let references: Vec<&Reference> = found.iter().map(|found| &found.reference).collect();
    assert_eq!(
        references,
        [
            &Reference::Component("R7".into()),
            &Reference::Net("+3V3".into()),
            &Reference::Pin {
                component: "U3".into(),
                pin: "3".into()
            },
        ]
    );
    let words = notebook.page_of(&spot(REFERENCES_LINE)).expect("line 4");
    let image = notebook.render_page(0, 2.0).expect("page 1");
    for shown in &found {
        let rect = shown.rect;
        assert!(rect.width > 0.0 && rect.height > 0.0, "{rect:?}");
        assert!(
            (rect.y..=rect.y + rect.height).contains(&words.y),
            "on the line's baseline: {rect:?} {words:?}"
        );
        assert!(ink_in(&image, 2.0, rect, is_dark) > 0, "glyphs in {rect:?}");
        // The kind glyph is the first thing in the area, before the name.
        let glyph = PageRect { width: 4.0, ..rect };
        assert!(
            ink_in(&image, 2.0, glyph, is_ink) > 0,
            "kind glyph {rect:?}"
        );
        let centre = PagePoint {
            page: 0,
            x: rect.x + rect.width / 2.0,
            y: rect.y + rect.height / 2.0,
        };
        assert_eq!(
            notebook.hit(centre),
            Some(PageHit::Reference(shown.clone())),
            "a point on a reference hits it"
        );
    }
    assert!(
        notebook.references_on(1).is_empty(),
        "page 2 has no reference"
    );
    assert!(
        print(&[]).references_on(0).is_empty(),
        "the PDF style draws no reference links"
    );
}

#[test]
fn a_run_of_lines_prints_in_one_area_per_page() {
    let notebook = preview(&[]);
    let words = notebook
        .page_of(&spot(WORDS_LINE))
        .expect("the words print");
    let areas = notebook.bounds_of(FILE, WORDS_LINE, WORDS_LINE);
    assert_eq!(areas.len(), 1, "{areas:?}");
    assert_eq!(areas[0].page, 1);
    let inside = PagePoint {
        page: 1,
        x: words.x + 1.5,
        y: words.y - 3.0,
    };
    assert!(areas[0].contains(inside), "{:?} {inside:?}", areas[0]);
    let both = notebook.bounds_of(FILE, POWER_LINE, WORDS_LINE);
    assert_eq!(
        both.iter().map(|area| area.page).collect::<Vec<_>>(),
        [0, 1]
    );
    assert!(notebook.bounds_of(FILE, 500, 501).is_empty());
}

#[test]
fn a_stale_reference_is_amber_with_a_wavy_underline_in_the_preview_only() {
    let notebook = preview(&["R7"]);
    let found = notebook.references_on(0);
    let area = |reference: Reference| {
        found
            .iter()
            .find(|found| found.reference == reference)
            .map(|found| found.rect)
            .expect("the reference is on page 1")
    };
    let stale = area(Reference::Component("R7".into()));
    let live = area(Reference::Net("+3V3".into()));
    let image = notebook.render_page(0, 2.0).expect("page 1");
    assert!(ink_in(&image, 2.0, stale, is_amber) > 20, "amber name");
    assert_eq!(ink_in(&image, 2.0, live, is_amber), 0, "a live one is not");
    // The wave runs under the name, below the reference's box.
    let under = |rect: PageRect| PageRect {
        y: rect.y + rect.height,
        height: 4.0,
        ..rect
    };
    assert!(ink_in(&image, 2.0, under(stale), is_amber) > 10, "a wave");
    assert_eq!(ink_in(&image, 2.0, under(live), is_amber), 0, "no wave");
    // The PDF style of the same notebook: no amber anywhere, no reference
    // links in the file.
    let printed = print(&["R7"]);
    let page = printed.render_page(0, 2.0).expect("page 1");
    let whole = PageRect {
        page: 0,
        x: 0.0,
        y: 0.0,
        width: 600.0,
        height: 850.0,
    };
    assert_eq!(ink_in(&page, 2.0, whole, is_amber), 0, "plain style");
    let pdf = printed.pdf("test/notebook").expect("a pdf");
    let named = pdf.windows(11).any(|window| window == b"signex-ref:");
    assert!(!named, "no reference links in the PDF");
    assert!(
        printed.text().contains('\u{26A0}'),
        "the PDF keeps the margin mark"
    );
}

/// How many pixels of `image` (drawn at `scale` pixels per point) inside
/// `rect` pass `test`.
fn ink_in(
    image: &crate::PageImage,
    scale: f64,
    rect: PageRect,
    test: fn([u8; 3]) -> bool,
) -> usize {
    let within = |pixel: u32, from: f64, length: f64| {
        let pt = (f64::from(pixel) + 0.5) / scale;
        (from..from + length).contains(&pt)
    };
    let mut count = 0;
    for y in (0..image.height).filter(|&y| within(y, rect.y, rect.height)) {
        for x in (0..image.width).filter(|&x| within(x, rect.x, rect.width)) {
            let at = usize::try_from((y * image.width + x) * 4).unwrap_or(usize::MAX);
            if let Some(pixel) = image.rgba.get(at..at + 3)
                && test([pixel[0], pixel[1], pixel[2]])
            {
                count += 1;
            }
        }
    }
    count
}

fn is_dark([r, g, b]: [u8; 3]) -> bool {
    u16::from(r) + u16::from(g) + u16::from(b) < 300
}

/// Anything not near white.
fn is_ink([r, g, b]: [u8; 3]) -> bool {
    r.min(g).min(b) < 200
}

/// The stale amber, `#a86a00`, and its antialiased edge on white.
fn is_amber([r, g, b]: [u8; 3]) -> bool {
    r > g && g > b && r >= b.saturating_add(60) && g >= b.saturating_add(25)
}
