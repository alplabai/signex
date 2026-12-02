//! The bundled `@preview` packages (#3030): each imports offline in a
//! notebook and in a rich note, any other package is refused with a message
//! that names the bundled set, and every package ships its licence.

use std::path::Path;

use crate::note::{NoteInput, compile_note, note_key};
use crate::packages::{PREVIEW_NAMESPACE, PREVIEW_PACKAGES};
use crate::{CompileOptions, NotebookSources, compile};
use signex_types::schematic::HAlign;

fn note(source: &str) -> NoteInput<'_> {
    NoteInput {
        source,
        width_mm: Some(60.0),
        text_size_mm: 1.27,
        align: HAlign::Left,
    }
}

/// One use of each bundled package, as its documentation shows it.
const USES: [(&str, &str); 3] = [
    ("physica", "$dv(f, x) = curl vb(E)$"),
    (
        "tablem",
        "#tablem[\n| Net | V |\n| --- | --- |\n| VIN | 12 |\n]",
    ),
    (
        "unify",
        "#num(\"1.2e3\") #unit(\"kilo ohm\") #qty(\"3.3\", \"V\")",
    ),
];

fn import_of(name: &str) -> String {
    let package = PREVIEW_PACKAGES
        .iter()
        .find(|package| package.name == name)
        .expect("bundled");
    format!("#import \"{}\": *\n", package.import_spec())
}

#[test]
fn every_bundled_package_imports_in_a_note() {
    assert_eq!(USES.len(), PREVIEW_PACKAGES.len(), "one use per package");
    for (name, body) in USES {
        let source = format!("{}{body}\n", import_of(name));
        let compiled = compile_note(&note(&source));
        assert!(!compiled.has_errors(), "{name}: {:?}", compiled.diagnostics);
        let drawing = compiled.drawing.expect("a drawing");
        assert!(!drawing.shapes.is_empty(), "{name} draws");
    }
}

#[test]
fn every_bundled_package_imports_in_a_notebook() {
    for (name, body) in USES {
        let text = format!("{}= Notes\n{body}\n", import_of(name));
        let sources = NotebookSources::new("design.snxnbk", text);
        let compilation = compile(&sources, &CompileOptions::default());
        assert!(
            !compilation.has_errors(),
            "{name}: {:?}",
            compilation.diagnostics
        );
    }
}

#[test]
fn another_package_is_refused_with_the_bundled_set() {
    let compiled = compile_note(&note("#import \"@preview/cetz:0.3.4\": *\nBody"));
    let error = compiled.first_error().expect("refused");
    for package in &PREVIEW_PACKAGES {
        assert!(
            error.message.contains(&package.import_spec()),
            "{}",
            error.message
        );
    }
    assert!(
        error.message.contains("never downloaded"),
        "{}",
        error.message
    );
    assert!(
        error.message.contains("@signex/notebook"),
        "{}",
        error.message
    );
    assert_eq!(error.line, 1, "{error:?}");
}

#[test]
fn another_version_of_a_bundled_package_names_the_bundled_one() {
    let compiled = compile_note(&note("#import \"@preview/unify:0.7.0\": *\n#num(\"1\")"));
    let error = compiled.first_error().expect("refused");
    assert!(error.message.contains("0.8.1"), "{}", error.message);
    let local = compile_note(&note("#import \"@local/unify:0.8.1\": *\n#num(\"1\")"));
    assert!(local.has_errors(), "only the preview namespace is served");
}

#[test]
fn the_cache_key_names_the_bundled_set() {
    // The key hashes the set; the same input keys the same within a run.
    let a = note_key(&note("x"));
    assert_eq!(a, note_key(&note("x")));
    assert_ne!(a, note_key(&note("y")));
}

/// #3030: every bundled package is MIT and ships its licence: the file in
/// its folder and its name, version and copyright in THIRD_PARTY_NOTICES.md.
#[test]
fn every_bundled_package_ships_its_licence() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let notices = std::fs::read_to_string(root.join("../../THIRD_PARTY_NOTICES.md"))
        .expect("THIRD_PARTY_NOTICES.md");
    for package in &PREVIEW_PACKAGES {
        let (major, minor, patch) = package.version;
        let folder = root
            .join("typst")
            .join(PREVIEW_NAMESPACE)
            .join(format!("{}-{major}.{minor}.{patch}", package.name));
        let manifest = std::fs::read_to_string(folder.join("typst.toml")).expect("typst.toml");
        let manifest: toml::Table = manifest.parse().expect("toml");
        let meta = &manifest["package"];
        assert_eq!(meta["name"].as_str(), Some(package.name));
        assert_eq!(
            meta["version"].as_str(),
            Some(format!("{major}.{minor}.{patch}").as_str())
        );
        assert_eq!(meta["license"].as_str(), Some(package.licence));
        assert_eq!(package.licence, "MIT", "an MIT package only");
        let licence = ["LICENSE", "LICENSE.txt"]
            .iter()
            .map(|file| folder.join(file))
            .find(|path| path.is_file())
            .expect("a licence file");
        let text = std::fs::read_to_string(licence).expect("licence");
        assert!(text.contains("Permission is hereby granted"), "MIT text");
        let copyright = text
            .lines()
            .find(|line| line.contains("Copyright"))
            .expect("a copyright line");
        assert!(
            notices.contains(copyright.trim()),
            "{copyright} in THIRD_PARTY_NOTICES.md"
        );
        assert!(
            notices.contains(&package.import_spec()),
            "{} in THIRD_PARTY_NOTICES.md",
            package.import_spec()
        );
    }
}

/// #3029: the release a sheet records is the Typst this crate links.
#[test]
fn the_recorded_typst_release_is_the_linked_typst() {
    let linked = typst::utils::version();
    let linked = format!("{}.{}.{}", linked.major(), linked.minor(), linked.patch());
    assert_eq!(crate::note::TYPST_VERSION, linked);
}
