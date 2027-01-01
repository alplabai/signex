//! #4480: a schematic PDF with a text in a project font is the same file
//! from the app's Export PDF and from `signex-batch pdf`: both embed the face
//! of the file the project lists, and a file the fonts tab refuses is drawn
//! from by neither. The GUI side is the app with its font read landed: the
//! accepted file's result as `project_fonts::land_font_read` gives it, the
//! refused file through the app's own read of a folder on disk. The CLI
//! side reads the same file through its port. The font is one the
//! repository already holds.

use std::path::{Path, PathBuf};

use signex_batch::{Command, ExitStatus, PdfArgs, run};
use signex_types::format::SnxSchematic;
use signex_types::project::{encode_project, parse_project_bytes};

use super::super::open_with;
use super::super::project_fonts::{
    DEJAVU, font_file, font_list, land_font_read, list_font, note_in_family,
};
use super::cli::MemFiles;
use super::{Fixture, gui};
use crate::app::handlers::menu::export::settle;
use crate::app::project_tab::fonts_read_from;

/// The folder both sides hold the project in: its own, as the registry of
/// project families is process-wide.
const DIR: &str = "/work/pfont";

/// The flat fixture's sheet with a note in the project family.
fn sheet() -> signex_types::schematic::SchematicSheet {
    let (_, bytes) = (Fixture::Flat.files().into_iter())
        .find(|(name, _)| *name == "main.snxsch")
        .expect("the flat fixture has its sheet");
    let text = std::str::from_utf8(bytes).expect("a sheet is UTF-8");
    let mut sheet = SnxSchematic::parse(text).expect("the sheet parses").sheet;
    sheet.text_notes.push(note_in_family());
    sheet
}

/// The flat fixture's project file with DejaVu's family listed for `file`.
fn project_file(file: &str) -> Vec<u8> {
    let files = Fixture::Flat.files();
    let path = Path::new(DIR).join("flat.snxprj");
    let (_, bytes) = files[0];
    let mut data = parse_project_bytes(&path, bytes, |name| files.iter().any(|(f, _)| *f == name))
        .expect("the fixture project parses");
    data.restore_project_fonts_raw(Some(font_list(file)));
    encode_project(&data).expect("the project encodes")
}

/// `signex-batch pdf` over the flat fixture in [`DIR`] with its sheet's
/// note, the project listing DejaVu under `file` and the file there: the
/// PDF and what the run said.
fn cli_pdf(file: &str) -> (Vec<u8>, Vec<String>) {
    let files = MemFiles::of(Fixture::Flat);
    for (name, bytes) in Fixture::Flat.files() {
        files.put(&format!("{DIR}/{name}"), bytes);
    }
    let sheet = SnxSchematic::new(sheet()).write_string().expect("encodes");
    files.put(&format!("{DIR}/main.snxsch"), sheet.as_bytes());
    files.put(&format!("{DIR}/flat.snxprj"), &project_file(file));
    files.put(&format!("{DIR}/{file}"), DEJAVU);
    let command = Command::Pdf(PdfArgs {
        project: PathBuf::from(DIR).join("flat.snxprj"),
        pages: None,
        variant: None,
        out: Some(PathBuf::from("out.pdf")),
    });
    let outcome = run(&command, &files);
    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    let pdf = files.file("/work/out.pdf").expect("the run wrote its file");
    (pdf, outcome.stderr)
}

/// The app's Export PDF of the same project, the note on its sheet and
/// DejaVu's file accepted by the fonts tab and read.
fn gui_pdf() -> Vec<u8> {
    let dir = Path::new(DIR);
    let mut app = gui::open_at(Fixture::Flat, dir);
    open_with(&mut app.document_state, &dir.join("main.snxsch"), sheet());
    let _registered = list_font(&mut app);
    land_font_read(&mut app, dir);
    gui::pdf(&mut app, None)
}

/// [`gui_pdf`] with DejaVu listed under `file` and the app's own font read
/// of it landed: the read runs over a folder on disk holding the file there,
/// as it does off the UI thread, and lands through `update`.
fn gui_pdf_reading(file: &str) -> Vec<u8> {
    let dir = Path::new(DIR);
    let mut app = gui::open_at(Fixture::Flat, dir);
    open_with(&mut app.document_state, &dir.join("main.snxsch"), sheet());
    let project = &mut app.document_state.projects[0];
    project
        .data
        .restore_project_fonts_raw(Some(font_list(file)));
    let fonts = project.data.project_fonts().expect("the list reads");
    let project_id = project.id;
    let disk = tempfile::tempdir().expect("a folder");
    let on_disk = disk.path().join(file);
    std::fs::create_dir_all(on_disk.parent().expect("in a folder")).expect("folders");
    std::fs::write(&on_disk, DEJAVU).expect("the font file");
    let landed = fonts_read_from(project_id, disk.path(), &fonts);
    let task = app.update(landed);
    settle(&mut app, task);
    gui::pdf(&mut app, None)
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

#[test]
fn a_pdf_in_a_project_font_is_the_same_file() {
    let from_gui = gui_pdf();
    let (from_cli, said) = cli_pdf(&font_file());
    assert!(
        latin1(&from_gui).contains("+DejaVuSansMono"),
        "control: the app embeds the project face"
    );
    assert!(
        said.iter().all(|line| !line.contains("project font")),
        "{said:?}"
    );
    assert_eq!(from_gui, from_cli);
}

/// A file not named by its hash, listed on both sides, is refused by the
/// app's own font read, so the app prints the note in the bundled default;
/// the batch prints it so too and says why, in the app's Messages words.
#[test]
fn a_refused_project_font_is_drawn_from_by_neither() {
    let refused = "assets/fonts/dejavu.ttf";
    let from_gui = gui_pdf_reading(refused);
    let (from_cli, said) = cli_pdf(refused);
    assert!(
        !latin1(&from_gui).contains("+DejaVuSansMono"),
        "the app does not draw from the refused file"
    );
    assert!(
        !latin1(&from_cli).contains("+DejaVuSansMono"),
        "not embedded"
    );
    assert_eq!(from_gui, from_cli);
    let refusals: Vec<&String> = (said.iter())
        .filter(|line| line.contains("was not loaded as a project font"))
        .collect();
    assert_eq!(refusals.len(), 1, "said once: {said:?}");
    for part in [refused, "its name is not the SHA-256 of its content"] {
        assert!(refusals[0].contains(part), "{part} in {}", refusals[0]);
    }
}
