//! #1299: the pages of a schematic as PNG files, through the palette row and
//! its folder picker and through the headless path, at the resolution asked.

use std::collections::BTreeMap;
use std::path::Path;

use signex_output::svg::{SvgElement, SvgEvaluatorInputs, SvgPathCommand, SvgRenderContext};
use signex_output::{DrawnValues, PlacedFits};
use signex_types::output_job::DEFAULT_PNG_DPI;
use signex_types::project::{VALUE_PARAMETER, VariantPart, VariantSettings};
use signex_types::schematic::{FillType, Graphic, LibGraphic, Point, TextProp};
use uuid::Uuid;

use super::OutputJobMsg;
use super::tests::{files_in, headless, project_app, refusal};
use crate::app::command::CommandOutcome;
use crate::app::handlers::menu::export::job_outputs::JobWork;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::reserved_folders;
use crate::app::{Message, Signex};
use crate::io_ports::FolderPick;
use crate::menu_bar::MenuMessage;

/// Width and height of a PNG file, from its header.
fn png_size(bytes: &[u8]) -> (u32, u32) {
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "a PNG");
    let word =
        |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    (word(16), word(20))
}

#[test]
fn the_cli_writes_each_page_at_the_resolution_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let sheet = format!("document={}", dir.path().join("main.snxsch").display());
    let folder = dir.path().join("png");
    let path = format!("path={}", folder.display());
    let CommandOutcome::Answered(answer) =
        headless(&mut app, "export_sheet_png", &[&sheet, &path, "dpi=50"])
    else {
        panic!("not answered");
    };
    assert_eq!(answer["outputs"][0]["files"][0], "ProjectA-1.png");
    assert_eq!(answer["folder"], folder.display().to_string());
    let files = files_in(&folder);
    let (low_w, low_h) = png_size(&files["ProjectA-1.png"]);

    let finer = dir.path().join("finer");
    let path = format!("path={}", finer.display());
    let outcome = headless(&mut app, "export_sheet_png", &[&sheet, &path, "dpi=100"]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let (w, h) = png_size(&files_in(&finer)["ProjectA-1.png"]);
    assert!(w > low_w && h > low_h, "twice the dpi, more pixels");
    assert!((f64::from(w) / f64::from(low_w) - 2.0).abs() < 0.05);
}

#[test]
fn a_resolution_out_of_range_or_a_missing_sheet_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let sheet = format!("document={}", dir.path().join("main.snxsch").display());
    let folder = dir.path().join("png");
    let path = format!("path={}", folder.display());
    for dpi in ["dpi=5", "dpi=5000", "dpi=72.5", "dpi=high"] {
        let refused = headless(&mut app, "export_sheet_png", &[&sheet, &path, dpi]);
        assert!(refusal(&refused).contains("`dpi`"), "{dpi}: {refused:?}");
    }
    let closed = format!("document={}", dir.path().join("other.snxsch").display());
    let refused = headless(&mut app, "export_sheet_png", &[&closed, &path]);
    assert!(
        matches!(refused, CommandOutcome::Disabled { .. }),
        "{refused:?}"
    );
    assert!(!folder.exists(), "nothing written");
}

#[test]
fn the_cli_writes_no_page_into_a_reserved_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let sheet = format!("document={}", dir.path().join("main.snxsch").display());
    for (folder, word) in reserved_folders(dir.path()) {
        let path = format!("path={}", folder.display());
        let refused = headless(&mut app, "export_sheet_png", &[&sheet, &path, "dpi=50"]);
        assert!(refusal(&refused).contains(word), "{refused:?}");
        assert!(!folder.exists(), "nothing written");
    }
}

/// A Signex document as the last name of the folder, in any case and
/// whatever comes before it, is refused before anything is made: a design
/// file keeps its bytes and a library folder gains no file.
#[test]
fn a_design_file_as_the_folder_is_refused_and_keeps_its_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let sheet = format!("document={}", dir.path().join("main.snxsch").display());
    let climb = dir.path().join("out").join("..");
    for name in [
        "BOARD.SNXPCB",
        "Other.SnxSch",
        "Other.SNXPRJ",
        "parts.snxSym",
    ] {
        let design = dir.path().join(name);
        std::fs::write(&design, b"a design file").unwrap();
        for folder in [design.clone(), climb.join(name)] {
            let path = format!("path={}", folder.display());
            let refused = headless(&mut app, "export_sheet_png", &[&sheet, &path, "dpi=50"]);
            let reason = refusal(&refused);
            assert!(reason.contains("Signex document"), "{reason}");
            assert_eq!(std::fs::read(&design).unwrap(), b"a design file");
            assert!(!dir.path().join("out").exists(), "nothing made");
        }
    }
    // A library is a folder: nothing is written into it.
    let library = dir.path().join("libs").join("parts.SNXLIB");
    std::fs::create_dir_all(&library).unwrap();
    let inside = library.join("R.snxsym");
    std::fs::write(&inside, b"a symbol").unwrap();
    let path = format!("path={}", library.display());
    let refused = headless(&mut app, "export_sheet_png", &[&sheet, &path, "dpi=50"]);
    let reason = refusal(&refused);
    assert!(reason.contains("Signex document"), "{reason}");
    assert_eq!(std::fs::read(&inside).unwrap(), b"a symbol");
    assert_eq!(
        std::fs::read_dir(&library).unwrap().count(),
        1,
        "no new entry"
    );
}

/// Caner, #4313: a folder whose name only starts with `snx`
/// (`out.snx_backup`, any case) is refused by the command, as the #4254
/// rule refuses it, before any folder is made.
#[test]
fn a_snx_named_folder_is_refused_by_the_command() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let sheet = format!("document={}", dir.path().join("main.snxsch").display());
    for name in ["out.snx_backup", "Pages.SNX_OLD"] {
        let folder = dir.path().join(name);
        let path = format!("path={}", folder.display());
        let refused = headless(&mut app, "export_sheet_png", &[&sheet, &path, "dpi=50"]);
        let reason = refusal(&refused);
        assert!(reason.contains("Signex document"), "{name}: {reason}");
        assert!(!folder.exists(), "{name}: nothing made");
    }
}

/// The palette row opens the folder picker and writes every page at the
/// default resolution.
#[test]
fn the_palette_row_writes_the_pages_into_the_picked_folder() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    // A small paper keeps the 300 dpi page quick to draw.
    let sheet = dir.path().join("main.snxsch");
    if let Some(engine) = app.document_state.engines.get_mut(&sheet) {
        let mut doc = engine.document().clone();
        doc.paper_size = "A5".into();
        *engine = signex_engine::Engine::new(doc).expect("engine");
    }
    let folder = dir.path().join("pages");
    let asked = app.update(Message::Menu(MenuMessage::command("export_sheet_png")));
    assert!(asked.units() > 0, "the folder dialog is asked");
    // The dialog's answer: a window's, which no headless run stands in for.
    drop(asked);
    let task = app.update(Message::from(OutputJobMsg::PngFolderPicked {
        source: sheet,
        folder: Some(FolderPick::for_test(&folder)),
    }));
    settle(&mut app, task);
    let files = files_in(&folder);
    let (w, h) = png_size(&files["ProjectA-1.png"]);
    // A5 is 210 x 148 mm, either way round.
    let expect = |mm: f64| (mm / 25.4 * f64::from(DEFAULT_PNG_DPI)) as u32;
    assert!(w.max(h).abs_diff(expect(210.0)) <= 2, "{w} x {h}");
    assert!(w.min(h).abs_diff(expect(148.0)) <= 2, "{w} x {h}");
    assert!(app.document_view.error_notice.is_none());
}

/// [`project_app`] with a body on the `Device:R` symbol and a second part,
/// R2 (value 10k, shown). The project's stored active variant is Lite,
/// which leaves R1 out and gives R2 the value 4k7.
fn lite_project(dir: &Path) -> Signex {
    let mut app = project_app(dir);
    let sheet = dir.join("main.snxsch");
    let engine = (app.document_state.engines.get_mut(&sheet)).expect("the sheet is open");
    let mut doc = engine.document().clone();
    let lib = doc.lib_symbols.get_mut("Device:R").expect("R's library");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(-2.0, -1.0),
            end: Point::new(2.0, 1.0),
            width: 0.25,
            fill: FillType::None,
        },
        authored_fill: None,
    });
    let mut r2 = doc.symbols[0].clone();
    r2.uuid = Uuid::now_v7();
    r2.reference = "R2".to_string();
    r2.value = "10k".to_string();
    r2.position = Point::new(r2.position.x + 20.0, r2.position.y);
    r2.val_text = Some(TextProp {
        position: Point::new(r2.position.x, r2.position.y + 5.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: Default::default(),
        justify_v: Default::default(),
        hidden: false,
    });
    doc.symbols.push(r2);
    *engine = signex_engine::Engine::new(doc).expect("engine");
    let data = &mut app.document_state.projects[0].data;
    data.variant_definitions = vec!["Lite".to_string()];
    data.active_variant = Some("Lite".to_string());
    let lite = |designator: &str| VariantPart {
        variant: "Lite".into(),
        designator: designator.into(),
        ..VariantPart::default()
    };
    data.variant_settings = VariantSettings {
        parts: vec![
            VariantPart {
                fitted: Some(false),
                ..lite("R1")
            },
            VariantPart {
                parameters: BTreeMap::from([(VALUE_PARAMETER.to_string(), "4k7".to_string())]),
                ..lite("R2")
            },
        ],
        ..VariantSettings::default()
    };
    app
}

/// What the page `export_sheet_png` draws for `sheet`, from the work the
/// command builds (`Signex::sheet_png_work`): its variant, its texts and how
/// many strokes in the error ink cross a part out. The fits and values are
/// passed here as the page raster passes them, so this pins the work's
/// context and options, not the raster's own wiring.
struct PngPage {
    variant: String,
    texts: Vec<String>,
    crosses: usize,
}

fn png_page(app: &Signex, sheet: &Path) -> PngPage {
    let (work, variant) = app.sheet_png_work(sheet, "page.png", 40).expect("the work");
    let JobWork::Png { ctx, options, .. } = work else {
        panic!("not the PNG work");
    };
    let pdf = &options.pdf;
    let printed = pdf.variant.as_deref();
    let fits = (pdf.draw_not_fitted).then(|| PlacedFits::of_context(&ctx, printed));
    let values = DrawnValues::of_context(&ctx, printed);
    let (refdes, nets) = Default::default();
    let inputs = SvgEvaluatorInputs {
        special_strings: None,
        global_refdes: &refdes,
        net_name_by_symbol_pin: &nets,
        cell: "",
        variant_settings: Some(&ctx.metadata.variant_settings),
        placed_fits: fits.as_ref(),
        drawn_values: (!values.is_empty()).then_some(&values),
    };
    let page = SvgRenderContext::from_sheet(&ctx.sheets[0], pdf, 297.0, 210.0, 1.0, Some(&inputs));
    let mut texts = Vec::new();
    let mut crosses = 0;
    for element in &page.elements {
        match element {
            SvgElement::Text { text, .. } => texts.push(text.clone()),
            SvgElement::Path { commands, style } => {
                // One open line, as each stroke of the cross is drawn.
                let points = commands
                    .iter()
                    .filter(|c| matches!(c, SvgPathCommand::MoveTo(_) | SvgPathCommand::LineTo(_)))
                    .count();
                let closed = commands.iter().any(|c| matches!(c, SvgPathCommand::Close));
                let line = points == 2 && !closed;
                if line && style.stroke_rgb == Some(pdf.palette.error) {
                    crosses += 1;
                }
            }
            SvgElement::Image { .. } => {}
        }
    }
    PngPage {
        variant,
        texts,
        crosses,
    }
}

/// The CLI's PNG pages follow the project's stored active variant: in Lite
/// R1 draws crossed out and R2 draws Lite's value; on Base the same page
/// draws R2's own value and nothing crossed out.
#[test]
fn the_cli_sheet_png_follows_the_stored_variant() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = lite_project(dir.path());
    let main = dir.path().join("main.snxsch");
    let sheet = format!("document={}", main.display());
    let folder = dir.path().join("lite");
    let path = format!("path={}", folder.display());
    let CommandOutcome::Answered(answer) =
        headless(&mut app, "export_sheet_png", &[&sheet, &path, "dpi=40"])
    else {
        panic!("not answered");
    };
    assert_eq!(answer["variant"], "Lite", "the stored active variant");
    assert!(files_in(&folder).contains_key("ProjectA-1.png"));
    let lite = png_page(&app, &main);
    assert_eq!(lite.variant, "Lite");
    assert_eq!(lite.crosses, 2, "R1 is crossed out: {:?}", lite.texts);
    assert!(lite.texts.iter().any(|t| t == "4k7"), "{:?}", lite.texts);
    assert!(!lite.texts.iter().any(|t| t == "10k"), "{:?}", lite.texts);

    app.document_state.projects[0].data.active_variant = None;
    let folder = dir.path().join("base");
    let path = format!("path={}", folder.display());
    let CommandOutcome::Answered(answer) =
        headless(&mut app, "export_sheet_png", &[&sheet, &path, "dpi=40"])
    else {
        panic!("not answered");
    };
    assert_eq!(answer["variant"], "Base");
    let base = png_page(&app, &main);
    assert_eq!(base.variant, "Base");
    assert_eq!(base.crosses, 0, "nothing crossed out on Base");
    assert!(base.texts.iter().any(|t| t == "10k"), "{:?}", base.texts);
    assert!(!base.texts.iter().any(|t| t == "4k7"), "{:?}", base.texts);
}

/// #4287: the command refuses a library folder, a folder below a
/// document's name and an open library's own folder, and writes nothing.
#[test]
fn the_cli_refuses_a_folder_below_a_document_or_a_library_folder() {
    use crate::app::handlers::menu::export::tests::{document_folders, names_in, open_library_in};
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let sheet = format!("document={}", dir.path().join("main.snxsch").display());
    let library = dir.path().join("parts.SNXLIB");
    let mut folders = document_folders(dir.path());
    let own = dir.path().join("Lib");
    open_library_in(&mut app, &own);
    folders.push((own.clone(), "a place of the library"));
    let (library_names, own_names) = (names_in(&library), names_in(&own));
    for (folder, why) in folders {
        let path = format!("path={}", folder.display());
        let said = refusal(&headless(&mut app, "export_sheet_png", &[&sheet, &path]));
        assert!(said.contains(why), "{why}: {said}");
        assert!(!folder.join("ProjectA-1.png").exists(), "{why}");
        assert_eq!(
            std::fs::read(library.join("R.snxsym")).unwrap(),
            b"a symbol"
        );
        assert_eq!(std::fs::read(own.join("Lib.snxlib")).unwrap(), b"");
        assert_eq!(names_in(&library), library_names, "{why}");
        assert_eq!(names_in(&own), own_names, "{why}");
    }
    assert!(!dir.path().join("board.snxpcb").join("out").exists());
}

/// #4287: the sheet PNG folder picker refuses what the command refuses,
/// before anything is written: a library folder, a folder below a
/// document's name, one inside `.git`, and an open library's folder.
#[test]
fn the_picker_refuses_a_folder_no_export_writes_into() {
    use crate::app::handlers::menu::export::tests::{document_folders, names_in, open_library_in};
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let sheet = dir.path().join("main.snxsch");
    let library = dir.path().join("parts.SNXLIB");
    let mut folders = document_folders(dir.path());
    folders.extend(reserved_folders(dir.path()));
    let open = dir.path().join("Lib");
    open_library_in(&mut app, &open);
    folders.push((open.clone(), "a place of the library"));
    let library_names = names_in(&library);
    let open_names = names_in(&open);
    for (folder, why) in folders {
        let task = app.update(Message::from(OutputJobMsg::PngFolderPicked {
            source: sheet.clone(),
            folder: Some(FolderPick::for_test(&folder)),
        }));
        settle(&mut app, task);
        assert_eq!(
            std::fs::read(library.join("R.snxsym")).unwrap(),
            b"a symbol"
        );
        assert_eq!(names_in(&library), library_names, "{why}");
        assert_eq!(names_in(&open), open_names, "{why}");
        assert!(!folder.join("ProjectA-1.png").exists(), "{why}");
    }
    assert!(!dir.path().join("board.snxpcb").join("out").exists());
}
