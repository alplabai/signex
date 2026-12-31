//! #4410: a schematic PDF export draws a text in a project family from the
//! file the project's fonts tab accepted for it, and names a family it
//! could not draw as the project spells it. Driven through
//! `Signex::update`, from opening the dialog to the written file. The font
//! is one the repository already holds; no font is added for the tests.

use std::path::PathBuf;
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
const DEJAVU: &[u8] =
    include_bytes!("../../../../../../../signex-notebook/fonts/DejaVuSansMono.ttf");
const FAMILY: &str = "DejaVu Sans Mono";

/// DejaVu's file as Add font file names it.
fn font_file() -> String {
    format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(DEJAVU)
    )
}

fn top() -> PathBuf {
    PathBuf::from(DIR).join("top.snxsch")
}

/// The project with a note in DejaVu Sans Mono on its top sheet, the
/// family listed with DejaVu's file, the fonts tab having accepted it and
/// the project's font read having kept its faces and their export checks.
fn project() -> (Signex, Registered) {
    let mut app = placed_app(DIR, &["top.snxsch"], &[], Vec::new());
    let mut sheet = app.document_state.engines[&top()].document().clone();
    sheet.text_notes.push(TextNote {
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
    });
    open_with(&mut app.document_state, &top(), sheet);

    let list = json!([{
        "family": FAMILY,
        "files": [{"path": font_file(), "embedding": "installable"}]
    }]);
    let project = &mut app.document_state.projects[0];
    project.data.restore_project_fonts_raw(Some(list));
    let dir = project.dir().to_path_buf();
    project_fonts::register_sourced(&dir, vec![(FAMILY.to_string(), vec![font_file()])]);
    let faces = vec![(
        font_file(),
        pcb_geom::project_faces(&font_file(), Arc::new(DEJAVU.to_vec())),
    )];
    // The export checks the read makes, off the UI thread, of each face.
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
    (app.document_state).keep_board_faces(&dir, &faces, listing.into_iter().collect());
    (app.document_state).keep_export_checks(&checks);
    (app, Registered(dir))
}

/// The project's families stay registered while this lives: dropped, even
/// by a failing assert, the process-wide registry forgets them.
struct Registered(PathBuf);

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
    ];
    let project = ProjectFamilies::from_families([FAMILY]);
    for (why, says) in reasons {
        let undrawn = [(pcb_geom::listed_family(FAMILY), why)];
        let line: Vec<String> = undrawn_fonts_warnings(&undrawn, &project).collect();
        assert!(line[0].contains(says), "{why:?}: {}", line[0]);
    }
}
