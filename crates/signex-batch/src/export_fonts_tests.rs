//! #4480: a batch schematic export reads the project's fonts as the app's
//! fonts tab does, through the in-memory port: the same verdict per file,
//! the same caps in the same order (`cap_step`), and the app's Messages
//! words for a file it does not load. Two differences are pinned here: a
//! file found too large is charged to the caps, as the port reads past the
//! file cap to find so, and a file through a link out of the folder is not
//! read. The fonts are ones the repository already holds; none is added for
//! the tests.

use std::path::Path;

use serde_json::json;
use signex_output::UndrawnFont;
use signex_types::schematic::{HAlign, Point, SchematicSheet, TextNote, VAlign};

use super::read_export_fonts;
use crate::project::{Project, load_project};
use crate::testing::{MemoryFiles, project_file, sheet_file};

const DEJAVU: &[u8] = include_bytes!("../../signex-notebook/fonts/DejaVuSansMono.ttf");
const FAMILY: &str = "DejaVu Sans Mono";
const ROBOTO: &[u8] = include_bytes!("../../signex-app/assets/fonts/Roboto-Regular.ttf");

/// `bytes` as Add font file names them: by their content hash.
fn hashed(bytes: &[u8]) -> String {
    format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(bytes)
    )
}

/// A project whose font list is `list`, holding each of `files`.
fn project(list: serde_json::Value, files: &[(&str, &[u8])]) -> (MemoryFiles, Project) {
    let mut memory = MemoryFiles::new()
        .with("/work/p/p.snxprj", project_file(&["root.snxsch"], None))
        .with("/work/p/root.snxsch", sheet_file(&Default::default()));
    for (path, bytes) in files {
        memory = memory.with(&format!("/work/p/{path}"), *bytes);
    }
    let mut project = load_project(&memory, Path::new("p/p.snxprj")).expect("loads");
    project.data.restore_project_fonts_raw(Some(list));
    (memory, project)
}

/// `family` listed with the one file `path`.
fn listed(family: &str, path: &str) -> serde_json::Value {
    json!([{
        "family": family,
        "files": [{"path": path, "embedding": "installable"}]
    }])
}

/// A sheet with one note in `family`.
fn sheet_in(family: &str) -> SchematicSheet {
    let note = TextNote {
        uuid: uuid::Uuid::from_u128(0x4480),
        text: "HEH".to_string(),
        position: Point::new(20.0, 20.0),
        rotation: 0.0,
        font_size: 1.27,
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        font_family: Some(family.to_string()),
        style: Default::default(),
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    };
    SchematicSheet {
        text_notes: vec![note],
        ..Default::default()
    }
}

#[test]
fn a_listed_font_named_by_its_hash_is_drawn_and_nothing_is_said() {
    let file = hashed(DEJAVU);
    let (files, project) = project(listed(FAMILY, &file), &[(&file, DEJAVU)]);

    let read = read_export_fonts(&files, &project);

    assert!(read.notes.is_empty(), "{:?}", read.notes);
    let sheet = sheet_in(FAMILY);
    assert!(!read.faces([&sheet]).is_empty(), "the face is drawn");
}

#[test]
fn a_bundled_familys_file_is_refused_in_the_apps_words() {
    let file = hashed(ROBOTO);
    let (files, project) = project(listed("Roboto", &file), &[(&file, ROBOTO)]);

    let read = read_export_fonts(&files, &project);

    let sheet = sheet_in("Roboto");
    assert!(read.faces([&sheet]).is_empty(), "nothing is drawn from it");
    assert_eq!(read.notes.len(), 1, "{:?}", read.notes);
    let line = &read.notes[0];
    assert!(line.starts_with("signex-batch: "), "{line}");
    for part in [
        file.as_str(),
        "was not loaded as a project font",
        "Roboto",
        "is a bundled or installed font",
    ] {
        assert!(line.contains(part), "{part} in {line}");
    }
}

#[test]
fn a_file_not_named_by_its_hash_is_refused() {
    let file = "assets/fonts/dejavu.ttf";
    let (files, project) = project(listed(FAMILY, file), &[(file, DEJAVU)]);

    let read = read_export_fonts(&files, &project);

    assert!(read.faces([&sheet_in(FAMILY)]).is_empty());
    assert_eq!(read.notes.len(), 1, "{:?}", read.notes);
    assert!(
        read.notes[0].contains("its name is not the SHA-256 of its content"),
        "{}",
        read.notes[0]
    );
}

/// A file gone from the folder draws nothing, and the run says it once, as
/// the fonts tab marks it: missing.
#[test]
fn a_missing_file_draws_nothing_and_is_said_once() {
    let file = hashed(DEJAVU);
    let list = json!([
        {"family": FAMILY, "files": [{"path": file, "embedding": "installable"}]},
        {"family": "House Mono", "files": [{"path": file, "embedding": "installable"}]}
    ]);
    let (files, project) = project(list, &[]);

    let read = read_export_fonts(&files, &project);

    assert!(read.faces([&sheet_in(FAMILY)]).is_empty());
    assert_eq!(read.notes.len(), 1, "{:?}", read.notes);
    for part in [file.as_str(), "was not loaded as a project font", "missing"] {
        assert!(read.notes[0].contains(part), "{part} in {}", read.notes[0]);
    }
}

/// A file reached through a link out of the project folder is not read,
/// and the run says so once; the app follows the link.
#[test]
fn a_file_through_a_link_out_of_the_folder_is_not_read_and_is_said() {
    let file = hashed(DEJAVU);
    let (files, project) = project(listed(FAMILY, &file), &[(&file, DEJAVU)]);
    let files = files.escaping("/work/p/assets/fonts");

    let read = read_export_fonts(&files, &project);

    assert!(read.faces([&sheet_in(FAMILY)]).is_empty());
    let fonts_read = (files.asked_to_read().iter())
        .filter(|path| path.to_string_lossy().contains("fonts"))
        .count();
    assert_eq!(fonts_read, 0, "{:?}", files.asked_to_read());
    assert_eq!(read.notes.len(), 1, "{:?}", read.notes);
    for part in [file.as_str(), "a link that leaves the project folder"] {
        assert!(read.notes[0].contains(part), "{part} in {}", read.notes[0]);
    }
}

/// What the project file holds reaches the terminal with its control
/// characters escaped, and a listed path that is no font asset path is cut
/// short: the project cannot drive the terminal or flood it.
#[test]
fn a_line_escapes_control_characters_and_cuts_a_long_odd_path() {
    let escape = char::from_u32(0x1b).expect("ESC");
    let odd = format!("{escape}[2J{}", "x".repeat(500));
    let family = format!("House{escape}[31m Mono");
    let file = hashed(DEJAVU);
    let list = json!([
        {"family": FAMILY, "files": [{"path": odd, "embedding": "installable"}]},
        {"family": FAMILY, "files": [{"path": file, "embedding": "installable"}]},
        {"family": family, "files": [{"path": file, "embedding": "installable"}]}
    ]);
    let (files, project) = project(list, &[(&file, DEJAVU)]);

    let read = read_export_fonts(&files, &project);

    assert_eq!(read.notes.len(), 2, "{:?}", read.notes);
    for line in &read.notes {
        assert!(!line.contains(escape), "{line:?}");
        assert!(line.chars().count() < 400, "{line:?}");
    }
    assert!(read.notes[0].contains("\\u{1b}[2J"), "{:?}", read.notes[0]);
    assert!(
        read.notes[1].contains("House\\u{1b}[31m Mono"),
        "{:?}",
        read.notes[1]
    );
}

/// A family the file does not hold is said, and the file still draws the
/// family it holds.
#[test]
fn a_listed_family_the_file_lacks_is_said_and_the_rest_draws() {
    let file = hashed(DEJAVU);
    let list = json!([
        {"family": FAMILY, "files": [{"path": file, "embedding": "installable"}]},
        {"family": "House Mono", "files": [{"path": file, "embedding": "installable"}]}
    ]);
    let (files, project) = project(list, &[(&file, DEJAVU)]);

    let read = read_export_fonts(&files, &project);

    assert_eq!(read.notes.len(), 1, "{:?}", read.notes);
    for part in ["does not contain the family", "House Mono"] {
        assert!(read.notes[0].contains(part), "{part} in {}", read.notes[0]);
    }
    assert!(!read.faces([&sheet_in(FAMILY)]).is_empty());
}

/// An undrawn family is named as the project spells it.
#[test]
fn an_undrawn_family_is_named_as_the_project_spells_it() {
    let file = hashed(DEJAVU);
    let (files, project) = project(listed(FAMILY, &file), &[(&file, DEJAVU)]);
    let read = read_export_fonts(&files, &project);

    let undrawn = [(pcb_geom::listed_family(FAMILY), UndrawnFont::NotEmbeddable)];
    let warnings = read.warnings(&undrawn);

    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains(FAMILY), "{}", warnings[0]);
    assert!(
        warnings[0].contains("does not allow embedding"),
        "{}",
        warnings[0]
    );
}

/// The port reads a byte past the file cap to find a file too large, so
/// that read counts toward the project's byte cap: two such files reach it,
/// and the file after them is not read.
#[test]
fn a_file_found_too_large_is_charged_so_reading_stops_at_the_cap() {
    let big = vec![0u8; signex_types::project::MAX_PROJECT_FONT_BYTES as usize + 1];
    let small = hashed(DEJAVU);
    let list = json!([
        {"family": "Big One", "files": [{"path": "assets/fonts/one.ttf", "embedding": "installable"}]},
        {"family": "Big Two", "files": [{"path": "assets/fonts/two.ttf", "embedding": "installable"}]},
        {"family": FAMILY, "files": [{"path": small, "embedding": "installable"}]}
    ]);
    let (files, project) = project(
        list,
        &[
            ("assets/fonts/one.ttf", &big),
            ("assets/fonts/two.ttf", &big),
            (&small, DEJAVU),
        ],
    );

    let read = read_export_fonts(&files, &project);

    let fonts_read = (files.asked_to_read().iter())
        .filter(|path| path.to_string_lossy().contains("fonts"))
        .count();
    assert_eq!(fonts_read, 2, "{:?}", files.asked_to_read());
    assert_eq!(read.notes.len(), 2, "{:?}", read.notes);
    assert!(
        read.notes[0].contains("is larger than"),
        "{}",
        read.notes[0]
    );
    assert!(
        read.notes[1].contains("a project loads at most"),
        "{}",
        read.notes[1]
    );
}
