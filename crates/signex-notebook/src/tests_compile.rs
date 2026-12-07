//! The compile pipeline over Typst: pages, chapter includes, diagnostics in
//! the file's own lines, the preview image and a reproducible PDF.

use std::path::Path;

use crate::{
    CompileOptions, CompiledNotebook, DiagnosticSeverity, IsoDate, NotebookSources, PACKAGE_IMPORT,
    compile,
};

/// The corpus notebook with a chapter, loaded the way the app loads it.
fn corpus_notebook() -> NotebookSources {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../signex-types/tests/corpus/notebook/with-chapters");
    let (sources, problems) =
        NotebookSources::load("design.snxnbk", |path| std::fs::read(root.join(path)));
    assert!(problems.is_empty(), "{problems:?}");
    sources
}

fn compiled(sources: &NotebookSources) -> CompiledNotebook {
    let compilation = compile(sources, &CompileOptions::default());
    assert!(
        compilation.diagnostics.is_empty(),
        "{:?}",
        compilation.diagnostics
    );
    compilation.notebook.expect("pages")
}

fn one_file(text: &str) -> NotebookSources {
    NotebookSources::new("design.snxnbk", text)
}

#[test]
fn the_corpus_notebook_compiles_with_its_chapter() {
    let sources = corpus_notebook();
    assert_eq!(
        sources.paths().collect::<Vec<_>>(),
        ["chapters/power.snxnbk", "design.snxnbk"]
    );
    let notebook = compiled(&sources);
    let pages = notebook.pages();
    assert!(!pages.is_empty());
    assert_eq!(pages.len(), notebook.page_count());
    assert_eq!(pages[0].number, 1);
    // A4 portrait from the report layout: 595.28 x 841.89 pt.
    assert!((pages[0].width_pt - 595.28).abs() < 0.1, "{:?}", pages[0]);
    assert!((pages[0].height_pt - 841.89).abs() < 0.1, "{:?}", pages[0]);
}

#[test]
fn two_exports_of_the_same_notebook_are_the_same_file() {
    let sources = corpus_notebook();
    let ident = "buck-3v3/notebook/design.snxnbk";
    let first = compiled(&sources).pdf(ident).expect("a pdf");
    let second = compiled(&corpus_notebook()).pdf(ident).expect("a pdf");
    assert!(first.starts_with(b"%PDF-"), "a PDF");
    assert_eq!(first, second, "byte for byte");
}

#[test]
fn the_pdf_carries_no_creation_time() {
    let pdf = compiled(&corpus_notebook()).pdf("id").expect("a pdf");
    let text = String::from_utf8_lossy(&pdf);
    assert!(!text.contains("/CreationDate"), "no creation time");
    assert!(!text.contains("/ModDate"), "no modification time");
}

#[test]
fn the_pdf_identifier_follows_the_ident() {
    let notebook = compiled(&corpus_notebook());
    let a = notebook.pdf("project-a/design.snxnbk").expect("a pdf");
    let b = notebook.pdf("project-b/design.snxnbk").expect("a pdf");
    assert_ne!(a, b, "the document id comes from the ident");
}

#[test]
fn a_page_is_drawn_for_the_preview() {
    let notebook = compiled(&one_file(&format!(
        "{PACKAGE_IMPORT}\n#set page(width: 100pt, height: 50pt)\nHello\n"
    )));
    let image = notebook.render_page(0, 2.0).expect("an image");
    assert_eq!((image.width, image.height), (200, 100));
    assert_eq!(image.rgba.len(), 200 * 100 * 4);
    assert_eq!(&image.rgba[..4], &[255, 255, 255, 255], "white paper");
    assert!(notebook.render_page(1, 2.0).is_none(), "past the last page");
    assert!(notebook.render_page(0, 0.0).is_none());
    assert!(notebook.render_page(0, f64::NAN).is_none());
}

#[test]
fn an_error_is_placed_on_its_line_in_the_file() {
    let text = "+++\nformat = \"snxnbk/1\"\n+++\n= Title\n#undefined-function()\n";
    let compilation = compile(&one_file(text), &CompileOptions::default());
    assert!(compilation.has_errors());
    assert!(compilation.notebook.is_none());
    let error = &compilation.diagnostics[0];
    assert_eq!(error.severity, DiagnosticSeverity::Error);
    assert_eq!(
        (error.file.as_str(), error.line, error.column),
        ("design.snxnbk", 5, 2)
    );
    assert!(error.message.contains("unknown variable"), "{error:?}");
}

#[test]
fn an_error_in_a_chapter_names_the_chapter() {
    let mut sources = one_file("= Notebook\n#include \"chapters/broken.snxnbk\"\n");
    sources.insert(
        "chapters/broken.snxnbk",
        "+++\n+++\nFine.\n\nStill fine #nope\n",
    );
    let compilation = compile(&sources, &CompileOptions::default());
    let error = &compilation.diagnostics[0];
    assert_eq!(
        (error.file.as_str(), error.line),
        ("chapters/broken.snxnbk", 5)
    );
}

#[test]
fn a_missing_chapter_is_an_error_where_it_is_included() {
    let sources = one_file("= Notebook\n\n#include \"chapters/missing.snxnbk\"\n");
    let compilation = compile(&sources, &CompileOptions::default());
    assert!(compilation.has_errors());
    let error = &compilation.diagnostics[0];
    assert_eq!((error.file.as_str(), error.line), ("design.snxnbk", 3));
}

#[test]
fn only_the_bundled_package_is_served() {
    let sources = one_file("#import \"@preview/anything:1.0.0\": *\nBody\n");
    let compilation = compile(&sources, &CompileOptions::default());
    assert!(compilation.has_errors(), "no download, no other package");
    let sources = one_file("#import \"@signex/notebook:9.9.9\": *\nBody\n");
    assert!(compile(&sources, &CompileOptions::default()).has_errors());
}

#[test]
fn today_is_only_what_the_caller_passes() {
    let sources = one_file("#datetime.today().display()\n");
    assert!(
        compile(&sources, &CompileOptions::default()).has_errors(),
        "no clock by default"
    );
    let options = CompileOptions {
        today: IsoDate::parse("2026-11-25"),
        ..CompileOptions::default()
    };
    let compilation = compile(&sources, &options);
    assert!(!compilation.has_errors(), "{:?}", compilation.diagnostics);
}

#[test]
fn every_block_function_and_reference_prints() {
    let text = format!(
        "{PACKAGE_IMPORT}\n\
         #note(id: \"NOTE-012\", title: [Copper], target: net(\"SW\"))[Keep it small.]\n\
         #calculation(id: \"CALC-2.1\", title: [Output], status: \"current\")[$ V = 3.3 $]\n\
         #measurement(id: \"MEAS-010\", target: net(\"VIN\"), value: 310, unit: \"mV\", limit: (max: 250))\n\
         #issue(id: \"ISS-004\", title: [Above +2 %], status: \"open\", owner: \"j.berg\")[Text.]\n\
         #decision(id: \"DEC-002\", status: \"accepted\", chosen: [A], target: (component(\"L1\"), pin(\"U3\", \"3\")))[Why.]\n\
         #annotation(kind: \"issue\", status: \"open\", date: \"2026-11-17\")[Old form.]\n\
         #component(\"R7\") #pin(\"U3\", \"12\") #pin(\"U3.3\") #net(\"+3V3\")\n"
    );
    let notebook = compiled(&one_file(&text));
    assert_eq!(notebook.page_count(), 1);
}

/// A notebook whose loop runs `outer` thousand empty iterations.
fn nested_loop(outer: u64) -> NotebookSources {
    one_file(&format!(
        "#for i in range({outer}) {{ for j in range(1000) {{}} }}\n"
    ))
}

/// A notebook whose loop runs for about 3 s on this machine and build, then
/// ends: past the 1 s test limit, so its compile is stopped, and short, so
/// its thread ends soon after instead of spinning for the rest of the test
/// run. The outer count is calibrated once by timing shorter loops.
fn briefly_looping() -> NotebookSources {
    use std::time::{Duration, Instant};
    static OUTER: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let outer = *OUTER.get_or_init(|| {
        let mut outer = 4u64;
        loop {
            let started = Instant::now();
            let compilation = crate::compile::compile_within(
                &nested_loop(outer),
                &CompileOptions::default(),
                &[],
                Duration::from_secs(60),
            );
            let took = started.elapsed();
            assert!(!compilation.has_errors(), "{:?}", compilation.diagnostics);
            if took >= Duration::from_millis(300) {
                let scaled = u128::from(outer) * 3000 / took.as_millis().max(1);
                return u64::try_from(scaled).unwrap_or(u64::MAX);
            }
            outer *= 4;
        }
    });
    nested_loop(outer)
}

/// #3080: `compile_with_inputs` (the preview's, the export's and the
/// command line's compile) runs bounded: a looping notebook through it is
/// stopped at the limit and reported, not compiled to its end on the
/// caller's thread. The test shortens the limit on its own thread.
#[test]
fn compile_with_inputs_stops_a_looping_notebook_at_its_limit() {
    use std::time::Duration;
    let looping = briefly_looping();
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        crate::compile::TEST_TIME_LIMIT.with(|limit| limit.set(Some(Duration::from_secs(1))));
        let compilation = crate::compile_with_inputs(&looping, &CompileOptions::default(), &[]);
        let _gone = answer.send(compilation);
    });
    let compilation = answered
        .recv_timeout(Duration::from_secs(10))
        .expect("answered at the limit, not after the loop");
    assert!(compilation.notebook.is_none());
    let said = &compilation.diagnostics[0].message;
    assert!(said.contains("did not finish compiling"), "{said}");
}

/// #3080: a compile stopped at its limit hands back its thread, still
/// running; a compile that finished hands back none.
#[test]
fn a_stopped_compile_hands_back_its_running_thread() {
    use std::time::Duration;
    let looping = briefly_looping();
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        crate::compile::TEST_TIME_LIMIT.with(|limit| limit.set(Some(Duration::from_secs(1))));
        let watched = crate::compile_with_inputs_watched(&looping, &CompileOptions::default(), &[]);
        let _gone = answer.send(watched);
    });
    let (compilation, overdue) = answered
        .recv_timeout(Duration::from_secs(10))
        .expect("answered at the limit");
    assert!(compilation.has_errors());
    let overdue = overdue.expect("the stopped compile's thread");
    assert!(overdue.is_running());
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while overdue.is_running() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        !overdue.is_running(),
        "the loop ends and its thread with it"
    );
    let (done, none) =
        crate::compile_with_inputs_watched(&one_file("= A\n"), &CompileOptions::default(), &[]);
    assert!(!done.has_errors(), "{:?}", done.diagnostics);
    assert!(none.is_none());
}

/// #3080: with no test limit set, `compile_with_inputs` runs with
/// [`crate::compile::COMPILE_TIME_LIMIT`].
#[test]
fn compile_with_inputs_runs_with_the_compile_time_limit() {
    assert_eq!(
        crate::compile::compile_time_limit(),
        crate::compile::COMPILE_TIME_LIMIT
    );
}

#[test]
fn a_diagnostic_is_a_json_object() {
    let compilation = compile(&one_file("#nope\n"), &CompileOptions::default());
    let json = serde_json::to_value(&compilation.diagnostics[0]).expect("json");
    assert_eq!(json["severity"], "error");
    assert_eq!(json["file"], "design.snxnbk");
    assert_eq!(json["line"], 1);
}

/// #3023, #3081: every embedded font file ships with its own licence: a
/// file in `fonts/`, which the release packages copy, named in
/// THIRD_PARTY_NOTICES.md, and checked per file against the font's family.
#[test]
fn every_embedded_font_file_ships_its_licence() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let notices = std::fs::read_to_string(root.join("../../THIRD_PARTY_NOTICES.md"))
        .expect("THIRD_PARTY_NOTICES.md");
    for font in &crate::fonts::BUNDLED_FONTS {
        let families: Vec<String> = typst::text::FontInfo::iter(font.data)
            .map(|info| info.family)
            .collect();
        assert!(!families.is_empty(), "{} parses", font.file);
        for family in &families {
            let licence = if family.starts_with("Libertinus Serif") {
                "OFL-LibertinusSerif.md"
            } else if family == "New Computer Modern Math" {
                "GUST-NewComputerModern.md"
            } else if family.starts_with("DejaVu Sans Mono") {
                "BitstreamVera-DejaVuSansMono.md"
            } else {
                panic!("{} ({family}) has no known licence", font.file);
            };
            assert_eq!(font.licence, licence, "{}", font.file);
        }
        assert!(
            root.join("fonts").join(font.licence).is_file(),
            "{}",
            font.licence
        );
        assert!(
            notices.contains(font.licence),
            "{} in THIRD_PARTY_NOTICES.md",
            font.licence
        );
    }
}

/// #3081: no GPL font is embedded. NewCM10-Regular (GPL-3.0-or-later with
/// font exceptions) and the rest of its text family are left out, no licence
/// shipped is a GPL text, and typst-assets' `fonts` feature, which would
/// embed it, stays off.
#[test]
fn no_embedded_font_is_gpl() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(
        typst_assets::fonts().next().is_none(),
        "typst-assets' fonts feature is off"
    );
    for font in &crate::fonts::BUNDLED_FONTS {
        assert!(!font.file.starts_with("NewCM10"), "{}", font.file);
        for info in typst::text::FontInfo::iter(font.data) {
            assert_ne!(info.family, "New Computer Modern", "{}", font.file);
        }
        let licence =
            std::fs::read_to_string(root.join("fonts").join(font.licence)).expect("licence text");
        assert!(
            !licence.contains("GNU GENERAL PUBLIC LICENSE")
                && !licence.contains("GNU General Public License"),
            "{} is not a GPL text",
            font.licence
        );
    }
}

/// #3081: typst-render draws PDF images with `typst_assets::pdf`'s Foxit
/// fonts, which no feature gates, so they are in every binary; their BSD
/// notice ships from `fonts/` and is named in THIRD_PARTY_NOTICES.md.
#[test]
fn the_linked_pdf_standard_fonts_ship_their_licence() {
    assert!(
        !typst_assets::pdf::SANS.is_empty(),
        "typst_assets::pdf is linked"
    );
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let licence = std::fs::read_to_string(root.join("fonts/BSD-Foxit-PDFium.md"))
        .expect("fonts/BSD-Foxit-PDFium.md");
    assert!(licence.contains("Copyright 2014 PDFium Authors. All rights reserved."));
    assert!(licence.contains("Redistributions in binary form must reproduce the above"));
    let notices = std::fs::read_to_string(root.join("../../THIRD_PARTY_NOTICES.md"))
        .expect("THIRD_PARTY_NOTICES.md");
    assert!(notices.contains("BSD-Foxit-PDFium.md"));
}

/// #3081: the page, math and monospace fonts are still embedded, so math
/// compiles without the GPL text family.
#[test]
fn math_compiles_with_the_bundled_fonts() {
    compiled(&one_file("$ x^2 + y^2 = r^2 $\n"));
    let mut families = std::collections::BTreeSet::new();
    for font in &crate::fonts::BUNDLED_FONTS {
        for info in typst::text::FontInfo::iter(font.data) {
            families.insert(info.family);
        }
    }
    for family in [
        "Libertinus Serif",
        "New Computer Modern Math",
        "DejaVu Sans Mono",
    ] {
        assert!(families.contains(family), "{family}");
    }
}
