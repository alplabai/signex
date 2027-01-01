//! #4410: a schematic PDF export draws a text in a project family from the
//! file the project's fonts tab accepted for it, and names a family it
//! could not draw as the project spells it. Driven through
//! `Signex::update`, from opening the dialog to the written file. The font
//! is one the repository already holds; no font is added for the tests.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use signex_output::UndrawnFont;
use signex_types::schematic::{HAlign, Point, TextNote, VAlign};

use super::net_text_hierarchy::placed_app;
use super::open_with;
use crate::app::handlers::menu::export::{settle, undrawn_fonts_warnings};
use crate::app::{ExportMsg, Message, PrintPreviewMsg, Signex};
use crate::fonts::project_fonts::{self, ProjectFamilies};

const DIR: &str = "/w/export_project_font";
pub(super) const DEJAVU: &[u8] =
    include_bytes!("../../../../../../../signex-notebook/fonts/DejaVuSansMono.ttf");
const FAMILY: &str = "DejaVu Sans Mono";

/// DejaVu's file as Add font file names it.
pub(super) fn font_file() -> String {
    format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(DEJAVU)
    )
}

/// The top sheet of the project in `dir`. Each test takes its own folder:
/// the registry of project families is process-wide, and a test's
/// [`Registered`] forgets its folder when it ends.
fn top_at(dir: &str) -> PathBuf {
    PathBuf::from(dir).join("top.snxsch")
}

/// The project with a note in DejaVu Sans Mono on its top sheet, the
/// family listed with DejaVu's file, the fonts tab having accepted it and
/// the project's font read having kept its faces and their export checks.
fn project() -> (Signex, Registered) {
    project_at(DIR)
}

/// [`project`] in `dir`.
fn project_at(dir: &str) -> (Signex, Registered) {
    let (mut app, registered) = unread_project_at(dir);
    let dir = registered.0.clone();
    land_font_read(&mut app, &dir);
    (app, registered)
}

/// The font read of the project in `dir` landed: DejaVu's faces kept for
/// [`FAMILY`], with the export checks the read makes of each face off the
/// UI thread.
pub(super) fn land_font_read(app: &mut Signex, dir: &Path) {
    let faces = vec![(
        font_file(),
        pcb_geom::project_faces(&font_file(), Arc::new(DEJAVU.to_vec())),
    )];
    let checks: Vec<_> = (faces.iter())
        .flat_map(|(_, of_file)| of_file.iter())
        .map(|face| {
            (
                face.face.id().clone(),
                signex_output::check_export_face(&face.face),
            )
        })
        .collect();
    let read = crate::app::core::board_faces::ListedRead::Verified;
    let listing = [(font_file(), (vec![pcb_geom::listed_family(FAMILY)], read))];
    (app.document_state).keep_board_faces(dir, &faces, listing.into_iter().collect());
    (app.document_state).keep_export_checks(&checks);
}

/// A note in [`FAMILY`]: what the export prints in the project face.
pub(super) fn note_in_family() -> TextNote {
    TextNote {
        uuid: uuid::Uuid::from_u128(0x4410),
        text: "HEH".to_string(),
        position: Point::new(20.0, 20.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: Some(FAMILY.to_string()),
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

/// The project font list naming `file` for [`FAMILY`].
pub(super) fn font_list(file: &str) -> serde_json::Value {
    json!([{
        "family": FAMILY,
        "files": [{"path": file, "embedding": "installable"}]
    }])
}

/// [`project_at`] before its font read landed: the note and the font
/// list, no faces kept yet.
fn unread_project_at(dir: &str) -> (Signex, Registered) {
    let mut app = placed_app(dir, &["top.snxsch"], &[], Vec::new());
    let top = top_at(dir);
    let mut sheet = app.document_state.engines[&top].document().clone();
    sheet.text_notes.push(note_in_family());
    open_with(&mut app.document_state, &top, sheet);
    let registered = list_font(&mut app);
    (app, registered)
}

/// The first project lists DejaVu's file for [`FAMILY`], and the fonts tab
/// accepted it.
pub(super) fn list_font(app: &mut Signex) -> Registered {
    let project = &mut app.document_state.projects[0];
    project
        .data
        .restore_project_fonts_raw(Some(font_list(&font_file())));
    let dir = project.dir().to_path_buf();
    project_fonts::register_sourced(&dir, vec![(FAMILY.to_string(), vec![font_file()])]);
    Registered(dir)
}

/// The project's families stay registered while this lives: dropped, even
/// by a failing assert, the process-wide registry forgets them.
pub(super) struct Registered(PathBuf);

impl Drop for Registered {
    fn drop(&mut self) {
        project_fonts::forget(&self.0);
    }
}

fn send(app: &mut Signex, message: Message) {
    let task = app.update(message);
    settle(app, task);
}

/// The request the open dialog's Export PDF button sends.
fn request(app: &Signex) -> Box<crate::app::state::PdfExportRequest> {
    let preview = app.document_view.preview.as_ref().expect("dialog open");
    Box::new(crate::app::state::PdfExportRequest {
        source: preview.source.clone(),
        options: preview.pdf_options.clone(),
        files: preview.selected_files.clone(),
        descended_placement: None,
        listed: preview.listed_pages(),
    })
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

#[test]
fn an_accepted_project_font_is_embedded_by_the_pdf_export() {
    let (mut app, _registered) = project();
    send(&mut app, Message::PrintPreview(PrintPreviewMsg::Requested));

    let asked = request(&app);
    let job = super::super::pdf_netlist::pdf_job(&mut app, *asked);
    let job = job.unwrap_or_else(|_| panic!("the export has pages"));
    assert!(
        !job.options.project_faces.is_empty(),
        "the export's options carry the accepted face"
    );

    let out_dir = tempfile::tempdir().expect("temp dir");
    let out = out_dir.path().join("fonts.pdf");
    let request = request(&app);
    send(
        &mut app,
        Message::Export(ExportMsg::PdfFinished {
            request,
            result: Ok(crate::io_ports::SavePick::for_test(out.clone())),
        }),
    );
    let pdf = latin1(&std::fs::read(&out).expect("the PDF was written"));
    assert!(
        pdf.lines()
            .any(|l| l.starts_with("/P1 ") && l.ends_with(" Tf")),
        "the content stream selects the project face"
    );
    assert!(pdf.contains("+DejaVuSansMono"), "the PDF embeds it");
}

/// A family the export could not draw from its project file is named once,
/// with why, as the project's fonts spell it. (Moved here from
/// `export/tests.rs` with the spelling case added.)
#[test]
fn an_undrawn_project_family_is_named_in_the_export_warnings() {
    let undrawn = [(pcb_geom::listed_family(FAMILY), UndrawnFont::NotEmbeddable)];
    let none = ProjectFamilies::from_families(Vec::<String>::new());
    let warnings: Vec<String> = undrawn_fonts_warnings(&undrawn, &none).collect();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("dejavu sans mono"), "{}", warnings[0]);
    assert!(
        warnings[0].contains("does not allow embedding"),
        "{}",
        warnings[0]
    );
    assert_eq!(undrawn_fonts_warnings(&[], &none).count(), 0);

    let project = ProjectFamilies::from_families([FAMILY]);
    let named: Vec<String> = undrawn_fonts_warnings(&undrawn, &project).collect();
    assert!(named[0].contains(FAMILY), "{}", named[0]);
    assert!(!named[0].contains("dejavu sans mono"), "{}", named[0]);
}

/// Every reason has its own line.
#[test]
fn each_reason_says_its_own_why() {
    let reasons = [
        (UndrawnFont::NotTrueType, "no TrueType outlines"),
        (UndrawnFont::Unreadable, "could not be read"),
        (UndrawnFont::Damaged, "is damaged"),
        (UndrawnFont::NotEmbeddable, "does not allow embedding"),
        (UndrawnFont::NoSubsetting, "embedded whole"),
        (UndrawnFont::BitmapOnly, "only bitmaps"),
        (UndrawnFont::TooManyFaces, "project font faces"),
        (UndrawnFont::TooMuchFontData, "MB of project font data"),
        (
            UndrawnFont::VariableWeight {
                weight: 700,
                default: 400,
            },
            "is a variable font, and an export draws it only at its default weight",
        ),
        (
            UndrawnFont::NoBoldFace { weight: 400 },
            "the project's font files hold no bold face",
        ),
    ];
    let project = ProjectFamilies::from_families([FAMILY]);
    for (why, says) in reasons {
        let undrawn = [(pcb_geom::listed_family(FAMILY), why)];
        let line: Vec<String> = undrawn_fonts_warnings(&undrawn, &project).collect();
        assert!(line[0].contains(says), "{why:?}: {}", line[0]);
    }
}

/// One planned schematic output of `kind`, named `name`, file `file`.
fn planned(
    name: &str,
    kind: signex_types::output_job::OutputKind,
    file: &str,
) -> signex_types::output_job::PlannedOutput {
    signex_types::output_job::PlannedOutput {
        name: name.to_string(),
        kind,
        file: file.to_string(),
        // Low, so the PNG pages draw fast; the text still covers pixels.
        dpi: 50,
        odb_folder: false,
        gerber: Default::default(),
    }
}

/// The files and warnings of each output of `plan`, run as an Export Job
/// of the project in `dir`.
fn run_job(
    app: &Signex,
    dir: &str,
    plan: &[signex_types::output_job::PlannedOutput],
) -> Vec<(
    Vec<crate::app::handlers::menu::export::job_outputs::JobFile>,
    Vec<String>,
)> {
    let build = app
        .output_job_work(&top_at(dir), plan, signex_types::project::BASE_VARIANT)
        .unwrap_or_else(|why| panic!("the job has work: {why}"));
    (build.work.into_iter())
        .map(|work| work.render().unwrap_or_else(|why| panic!("built: {why}")))
        .collect()
}

/// From the review of #4481. Adapted: its own project folder (see
/// [`top_at`]).
#[test]
fn an_export_jobs_pdf_draws_the_project_font_as_the_dialog_does() {
    use signex_types::output_job::{OutputKind, PlannedOutput};
    const JOB_DIR: &str = "/w/export_project_font_job";
    let (app, _registered) = project_at(JOB_DIR);
    let plan = [PlannedOutput {
        name: "PDF".to_string(),
        kind: OutputKind::SchematicPdf,
        file: "top.pdf".to_string(),
        dpi: 300,
        odb_folder: false,
        gerber: Default::default(),
    }];
    let build = app
        .output_job_work(&top_at(JOB_DIR), &plan, signex_types::project::BASE_VARIANT)
        .unwrap_or_else(|why| panic!("the job has work: {why}"));
    let work = build.work.into_iter().next().expect("the PDF output");
    let (files, warnings) = work.render().unwrap_or_else(|why| panic!("built: {why}"));
    let pdf = latin1(&files[0].bytes);
    assert!(
        pdf.contains("+DejaVuSansMono") || !warnings.is_empty(),
        "the job printed the bundled font and said nothing: {warnings:?}"
    );
}

/// The job's PDF embeds the face itself, with nothing to say, and its PNG
/// pages draw it too: they differ from the pages of the same job before the
/// font read landed, which says why.
#[test]
fn an_export_jobs_pdf_and_png_draw_the_project_face() {
    use signex_types::output_job::OutputKind;
    const READ_DIR: &str = "/w/export_project_font_job_read";
    const UNREAD_DIR: &str = "/w/export_project_font_job_unread";
    let plan = [
        planned("PDF", OutputKind::SchematicPdf, "top.pdf"),
        planned("PNG", OutputKind::SchematicPng, "top.png"),
    ];
    let (app, _registered) = project_at(READ_DIR);
    let read = run_job(&app, READ_DIR, &plan);
    let (pdf, pdf_warnings) = &read[0];
    assert!(latin1(&pdf[0].bytes).contains("+DejaVuSansMono"));
    assert!(pdf_warnings.is_empty(), "{pdf_warnings:?}");
    assert!(read[1].1.is_empty(), "{:?}", read[1].1);

    let (app, _registered_unread) = unread_project_at(UNREAD_DIR);
    let unread = run_job(&app, UNREAD_DIR, &plan);
    assert!(!latin1(&unread[0].0[0].bytes).contains("DejaVuSansMono"));
    assert_ne!(
        unread[1].0[0].bytes, read[1].0[0].bytes,
        "the PNG page is drawn from the project face"
    );
}

/// An export before the project's font read landed prints the bundled
/// default and says so in one line, from the job and from the dialog.
#[test]
fn an_export_before_the_font_read_says_the_fonts_are_not_read_yet() {
    use signex_types::output_job::OutputKind;
    const UNREAD_DIR: &str = "/w/export_project_font_unread";
    const READ_DIR: &str = "/w/export_project_font_unread_then_read";
    let (mut app, _registered) = unread_project_at(UNREAD_DIR);
    let plan = [
        planned("PDF", OutputKind::SchematicPdf, "top.pdf"),
        planned("PNG", OutputKind::SchematicPng, "top.png"),
    ];
    for (_, warnings) in run_job(&app, UNREAD_DIR, &plan) {
        let unread: Vec<&String> = (warnings.iter())
            .filter(|line| line.contains("were not read yet"))
            .collect();
        assert_eq!(unread.len(), 1, "{warnings:?}");
    }

    send(&mut app, Message::PrintPreview(PrintPreviewMsg::Requested));
    let asked = request(&app);
    let job = super::super::pdf_netlist::pdf_job(&mut app, *asked);
    let job = job.unwrap_or_else(|_| panic!("the export has pages"));
    let said: Vec<String> = job.fonts.warnings(&[]).collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("bundled default font"), "{}", said[0]);

    // Once the read landed, nothing is said.
    let (app, _registered_read) = project_at(READ_DIR);
    for (_, warnings) in run_job(&app, READ_DIR, &plan) {
        assert!(warnings.is_empty(), "{warnings:?}");
    }
}

/// #4480: an export while the project's fonts are read again, its font
/// list having changed since the last read landed, is told the same as
/// one before the first read: those texts print in the bundled default and
/// the export says the fonts are not read yet, once. It never draws as if
/// the project accepted no font and says nothing. Once the read of the new
/// list lands, it draws the project face again.
#[test]
fn an_export_while_the_fonts_are_read_again_says_they_are_not_read_yet() {
    use signex_types::output_job::OutputKind;
    const REREAD_DIR: &str = "/w/export_project_font_reread";
    let (mut app, registered) = project_at(REREAD_DIR);
    let plan = [planned("PDF", OutputKind::SchematicPdf, "top.pdf")];
    let dir = registered.0.clone();
    let id = app.document_state.projects[0].id;
    let listed_now = |app: &Signex| {
        let fonts = (app.document_state.projects[0].data)
            .project_fonts()
            .unwrap_or_default();
        crate::app::core::board_faces::listed_fonts(&fonts)
    };
    // The read landed for the list as it is: the export draws the face.
    let listed = listed_now(&app);
    (app.document_state).note_board_fonts_read_for(&dir, id, listed);
    app.document_state.note_board_font_lists();
    let read = run_job(&app, REREAD_DIR, &plan);
    assert!(latin1(&read[0].0[0].bytes).contains("+DejaVuSansMono"));
    assert!(read[0].1.is_empty(), "control: {:?}", read[0].1);

    // A family added to the list: its read is out.
    let list = json!([
        {"family": FAMILY, "files": [{"path": font_file(), "embedding": "installable"}]},
        {"family": "House", "files": [{"path": "assets/fonts/house.ttf", "embedding": "installable"}]}
    ]);
    (app.document_state.projects[0].data).restore_project_fonts_raw(Some(list));
    app.document_state.note_board_font_lists();
    let rereading = run_job(&app, REREAD_DIR, &plan);
    let (files, warnings) = &rereading[0];
    let unread: Vec<&String> = (warnings.iter())
        .filter(|line| line.contains("were not read yet"))
        .collect();
    assert_eq!(unread.len(), 1, "{warnings:?}");
    assert!(!latin1(&files[0].bytes).contains("DejaVuSansMono"));

    // The read of the new list landed.
    let listed = listed_now(&app);
    (app.document_state).note_board_fonts_read_for(&dir, id, listed);
    let read = run_job(&app, REREAD_DIR, &plan);
    assert!(latin1(&read[0].0[0].bytes).contains("+DejaVuSansMono"));
    assert!(read[0].1.is_empty(), "{:?}", read[0].1);
}
