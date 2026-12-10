//! `signex-cli library render <library> [--out <dir>] [--symbol <uuid|name>]...
//! [--footprint <uuid|name>]... [--png]` (#3116): render a library's symbols
//! and footprints to SVG without a window, for comparing a converted library
//! with its source. The drawing is the editors' own: a symbol goes through the
//! schematic scene builder the Symbol Editor and Components preview use, a
//! footprint through the preview model of the Components panel. See
//! `docs/CLI.md`, "Library tools".

use std::io::Write;
use std::path::{Path, PathBuf};

use signex_app::library::primitive_scene::symbol_scene;
use signex_library::adapters::local_git::slugify;
use signex_library::primitive::{FootprintFile, SymbolFile};
use signex_renderer::scene_svg::{SceneSvgOptions, scene_to_svg};
use signex_types::theme::{ThemeId, canvas_colors};

mod raster;

/// The folder renders go to when `--out` is not given.
const DEFAULT_OUT: &str = "library-render";

#[derive(Debug, PartialEq, Eq)]
pub struct LibraryRenderOptions {
    pub library: PathBuf,
    pub out: PathBuf,
    /// Symbol uuids or names to render; with no `--symbol` and no
    /// `--footprint`, every primitive.
    pub symbols: Vec<String>,
    pub footprints: Vec<String>,
    pub png: bool,
}

/// Parse the words after `library render`.
pub fn parse(mut args: impl Iterator<Item = String>) -> Result<LibraryRenderOptions, String> {
    let mut library = None;
    let mut out = None;
    let (mut symbols, mut footprints, mut png) = (Vec::new(), Vec::new(), false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--png" => png = true,
            "--out" => out = Some(PathBuf::from(args.next().ok_or("--out needs a folder")?)),
            "--symbol" => symbols.push(args.next().ok_or("--symbol needs a uuid or name")?),
            "--footprint" => {
                footprints.push(args.next().ok_or("--footprint needs a uuid or name")?)
            }
            flag if flag.starts_with("--") => return Err(format!("unknown option `{flag}`")),
            _ if library.is_none() => library = Some(PathBuf::from(arg)),
            _ => return Err(format!("unexpected argument `{arg}`")),
        }
    }
    Ok(LibraryRenderOptions {
        library: library.ok_or("`library render` needs a library folder or .snxlib")?,
        out: out.unwrap_or_else(|| PathBuf::from(DEFAULT_OUT)),
        symbols,
        footprints,
        png,
    })
}

/// `<kind>-<slug>-<uuid8>`.
fn file_stem(kind: &str, name: &str, uuid: uuid::Uuid) -> String {
    format!(
        "{kind}-{}-{}",
        slugify(name),
        &uuid.simple().to_string()[..8]
    )
}

/// Whether a selector names the primitive; every selector that does is
/// marked in `hit`.
fn wanted(selectors: &[String], hit: &mut [bool], all: bool, name: &str, uuid: uuid::Uuid) -> bool {
    let mut chosen = all;
    for (i, s) in selectors.iter().enumerate() {
        if s.eq_ignore_ascii_case(name) || s.parse::<uuid::Uuid>().is_ok_and(|u| u == uuid) {
            hit[i] = true;
            chosen = true;
        }
    }
    chosen
}

/// The `ext` files in `root/sub`. A folder that is not there holds none; one
/// that is there and cannot be listed is the run's error.
fn files(root: &Path, sub: &str, ext: &str) -> Result<Vec<PathBuf>, String> {
    let dir = root.join(sub);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("listing {}: {e}", dir.display())),
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|e| format!("listing {}: {e}", dir.display()))?
            .path();
        if path.extension().is_some_and(|e| e == ext) {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

/// One output line; a write error is the run's error, as in the other verbs.
fn say(out: &mut (impl Write + ?Sized), line: std::fmt::Arguments<'_>) -> Result<(), String> {
    writeln!(out, "{line}").map_err(|e| format!("writing to standard output: {e}"))
}

/// Render and write the selected primitives. `Ok(false)` when a selector
/// matched nothing or a file did not read.
pub fn run(options: &LibraryRenderOptions, out: &mut impl Write) -> Result<bool, String> {
    let root = if options.library.is_file() {
        options
            .library
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf()
    } else {
        options.library.clone()
    };
    // A wrong path must fail, not render nothing and succeed.
    std::fs::read_dir(&root).map_err(|e| format!("reading {}: {e}", root.display()))?;
    std::fs::create_dir_all(&options.out)
        .map_err(|e| format!("creating {}: {e}", options.out.display()))?;
    let everything = options.symbols.is_empty() && options.footprints.is_empty();
    let colors = canvas_colors(ThemeId::GraphiteLight);
    let paper = rgba(&colors.paper);
    let board = rgba(&signex_app::styles::board_canvas_colors().background);
    let mut ok = true;
    let mut symbol_hit = vec![false; options.symbols.len()];
    let mut footprint_hit = vec![false; options.footprints.len()];
    let emit = |stem: String, svg: Option<String>, out: &mut dyn Write| -> Result<(), String> {
        let Some(svg) = svg else {
            say(out, format_args!("skipped {stem}: draws nothing"))?;
            return Ok(());
        };
        let path = options.out.join(format!("{stem}.svg"));
        std::fs::write(&path, &svg).map_err(|e| format!("writing {}: {e}", path.display()))?;
        say(out, format_args!("{}", path.display()))?;
        if options.png {
            let png = options.out.join(format!("{stem}.png"));
            raster::write_png(&svg, &png)?;
            say(out, format_args!("{}", png.display()))?;
        }
        Ok(())
    };

    for path in files(&root, "symbols", "snxsym")? {
        let bytes = std::fs::read(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;
        let Ok(file) = SymbolFile::from_bytes(&bytes) else {
            say(out, format_args!("unreadable {}", path.display()))?;
            ok = false;
            continue;
        };
        for symbol in &file.symbols {
            if !wanted(
                &options.symbols,
                &mut symbol_hit,
                everything,
                &symbol.name,
                symbol.uuid,
            ) {
                continue;
            }
            let lib = symbol.to_lib_symbol(symbol.uuid.to_string());
            let svg = symbol_scene(&lib, &colors)
                .and_then(|scene| scene_to_svg(&scene, &SceneSvgOptions::new(paper)));
            emit(file_stem("symbol", &symbol.name, symbol.uuid), svg, out)?;
        }
    }
    for path in files(&root, "footprints", "snxfpt")? {
        let bytes = std::fs::read(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;
        let Ok(file) = FootprintFile::from_bytes(&bytes) else {
            say(out, format_args!("unreadable {}", path.display()))?;
            ok = false;
            continue;
        };
        for fp in &file.footprints {
            if !wanted(
                &options.footprints,
                &mut footprint_hit,
                everything,
                &fp.name,
                fp.uuid,
            ) {
                continue;
            }
            let scene = signex_app::library::editor::footprint::PreviewFootprint::build(fp).scene();
            let svg = scene_to_svg(&scene, &SceneSvgOptions::new(board));
            emit(file_stem("footprint", &fp.name, fp.uuid), svg, out)?;
        }
    }
    let missing = options
        .symbols
        .iter()
        .zip(&symbol_hit)
        .chain(options.footprints.iter().zip(&footprint_hit))
        .filter(|(_, hit)| !**hit);
    for (selector, _) in missing {
        say(out, format_args!("no primitive matches `{selector}`"))?;
        ok = false;
    }
    Ok(ok)
}

fn rgba(c: &signex_types::theme::Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a].map(|v| f32::from(v) / 255.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<LibraryRenderOptions, String> {
        parse(args.iter().map(ToString::to_string))
    }

    #[test]
    fn parses_selectors_out_and_png() {
        let o = parsed(&[
            "lib",
            "--out",
            "o",
            "--symbol",
            "R",
            "--symbol",
            "C",
            "--footprint",
            "F",
            "--png",
        ])
        .unwrap();
        assert_eq!(o.library, PathBuf::from("lib"));
        assert_eq!(o.out, PathBuf::from("o"));
        assert_eq!(o.symbols, ["R", "C"]);
        assert_eq!(o.footprints, ["F"]);
        assert!(o.png);
        assert_eq!(parsed(&["lib"]).unwrap().out, PathBuf::from(DEFAULT_OUT));
    }

    #[test]
    fn rejects_what_it_cannot_read() {
        for (args, wanted) in [
            (&[][..], "needs a library"),
            (&["lib", "--symbol"], "--symbol needs"),
            (&["lib", "--x"], "unknown option `--x`"),
            (&["lib", "b"], "unexpected argument `b`"),
        ] {
            assert!(parsed(args).unwrap_err().contains(wanted), "{args:?}");
        }
    }

    fn render_options(library: &Path, out: &Path) -> LibraryRenderOptions {
        LibraryRenderOptions {
            library: library.to_path_buf(),
            out: out.to_path_buf(),
            symbols: Vec::new(),
            footprints: Vec::new(),
            png: false,
        }
    }

    #[test]
    fn a_missing_library_root_is_an_error_not_an_empty_render() {
        let dir = tempfile::tempdir().unwrap();
        let options = render_options(&dir.path().join("nope"), &dir.path().join("out"));
        let error = run(&options, &mut Vec::new()).unwrap_err();
        assert!(error.contains("nope"), "{error}");
    }

    #[test]
    fn a_root_without_the_subfolders_renders_nothing_and_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("lib");
        std::fs::create_dir(&root).unwrap();
        let options = render_options(&root, &dir.path().join("out"));
        assert_eq!(run(&options, &mut Vec::new()), Ok(true));
    }

    #[test]
    fn an_unlistable_subfolder_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("lib");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("symbols"), b"a file, not a folder").unwrap();
        let options = render_options(&root, &dir.path().join("out"));
        let error = run(&options, &mut Vec::new()).unwrap_err();
        assert!(error.contains("symbols"), "{error}");
    }

    #[test]
    fn a_name_is_matched_without_case_and_a_uuid_exactly() {
        let u = uuid::Uuid::from_u128(7);
        let mut hit = [false, false];
        assert!(wanted(
            &["r".into(), u.to_string()],
            &mut hit,
            false,
            "R",
            u
        ));
        assert_eq!(hit, [true, true]);
        assert!(!wanted(&["x".into()], &mut [false], false, "R", u));
        assert_eq!(
            file_stem("symbol", "C Polarized", u),
            "symbol-c-polarized-00000000"
        );
    }
}
