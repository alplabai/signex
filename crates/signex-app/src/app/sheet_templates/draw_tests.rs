//! The sheet's template on the canvas and in a PDF (#3510): a user
//! template's margin and title block, a built-in, an id nothing has (the
//! standard frame, one Messages line, the id kept), and the canvas and the
//! PDF drawing from the same template.

use std::path::{Path, PathBuf};

use signex_output::template::{
    FramePrimitive, Template, TemplateId, TitleBlock, TitleBlockCell, load_builtin,
    lower_sheet_frame, standard_title_block,
};
use signex_output::{ExportContext, ProjectMetadata, SheetSnapshot};
use signex_types::schematic::SchematicSheet;

use super::{FrameListing, TemplateOrigin, UserTemplate};
use crate::app::{Message, Signex, TabInfo, TabKind, UiMsg};

/// A4 landscape, the paper the test sheets name.
const W: f32 = 297.0;
const H: f32 = 210.0;

/// An app with one open A4 sheet `file` naming `page_template`, and a landed
/// listing of the folders in view holding `listed`.
fn app_with(file: &str, page_template: Option<&str>, listed: Vec<Template>) -> (Signex, PathBuf) {
    let path = PathBuf::from(file);
    let (mut app, _boot) = Signex::new();
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::from_u128(7),
        paper_size: "A4".to_string(),
        page_template: page_template.map(str::to_string),
        ..Default::default()
    };
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: file.to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path.clone());
    // The sheet in view, which the listing sync reads.
    app.sync_canvas_from_visible_schematic(crate::schematic_runtime::RenderInvalidation::FULL);
    let listing = FrameListing {
        templates: (listed.into_iter())
            .map(|template| UserTemplate {
                origin: TemplateOrigin::Project,
                file: PathBuf::from(format!("/p/templates/frames/{}.snxsht", template.id.0)),
                template,
            })
            .collect(),
        problems: Vec::new(),
    };
    let roots = app.sheet_template_roots();
    let templates = &mut app.ui_state.sheet_templates;
    let generation = templates.begin_listing(roots);
    templates.take_listing(generation, &listing);
    (app, path)
}

/// A template with a 6 mm margin and one title-block cell.
fn acme() -> Template {
    let mut template = Template::standard();
    template.id = TemplateId::from("acme_a4");
    template.frame.border_margin_mm = 6.0;
    template.title_block = TitleBlock {
        width_mm: 60.0,
        height_mm: 12.0,
        fields: Vec::new(),
        cells: vec![TitleBlockCell {
            w_mm: 60.0,
            h_mm: 12.0,
            caption: "Owner".into(),
            value: "ACME CORP".into(),
            ..standard_title_block().cells[0].clone()
        }],
    };
    template
}

fn texts(frame: &[FramePrimitive]) -> Vec<&str> {
    (frame.iter())
        .filter_map(|primitive| match primitive {
            FramePrimitive::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// Whether a rectangle of `frame` starts `mm` into the sheet.
fn rect_at(frame: &[FramePrimitive], mm: f64) -> bool {
    frame.iter().any(|primitive| match primitive {
        FramePrimitive::Rect { x, y, .. } => (x - mm).abs() < 1e-9 && (y - mm).abs() < 1e-9,
        _ => false,
    })
}

/// What `template` lowers to on the sheet at `path`, its fields resolved as
/// the canvas resolves them.
fn lowered(app: &Signex, path: &Path, template: &Template) -> Vec<FramePrimitive> {
    let special = app.special_strings_for_path(path).expect("an open sheet");
    let sheet = app.document_state.engines[path].document();
    let (frame, block) = template.sheet_frame(&sheet.frame);
    lower_sheet_frame(f64::from(W), f64::from(H), &frame, block, |text| {
        special.resolve(text)
    })
}

#[test]
fn a_user_template_draws_its_title_block_and_margin_on_the_canvas() {
    let (app, path) = app_with("acme-frame.snxsch", Some("acme_a4"), vec![acme()]);
    let frame = app.sheet_frame_for_path(&path, W, H);
    let shown = texts(&frame);
    assert!(
        shown.contains(&"ACME CORP") && shown.contains(&"Owner"),
        "{shown:?}"
    );
    assert!(!shown.contains(&"Doc No"), "no standard cell: {shown:?}");
    // The standard frame's border is at 10 mm, its zone strip at 5 mm.
    assert!(rect_at(&frame, 6.0) && !rect_at(&frame, 10.0), "{frame:?}");
    assert_eq!(frame, lowered(&app, &path, &acme()));
}

#[test]
fn a_built_in_id_draws_the_built_in() {
    let (app, path) = app_with("builtin-frame.snxsch", Some("ansi_b_landscape"), Vec::new());
    let builtin = load_builtin(&TemplateId::from("ansi_b_landscape")).expect("a built-in");
    let frame = app.sheet_frame_for_path(&path, W, H);
    assert_eq!(frame, lowered(&app, &path, &builtin));
    assert!(texts(&frame).contains(&"Doc No"));
}

/// A missing id draws the standard frame, keeps the id, and is said in
/// Messages once: by `update`, not by drawing, and not again.
#[test]
fn a_missing_id_draws_the_standard_frame_and_is_said_once() {
    let (mut app, path) = app_with("missing-frame.snxsch", Some("gone_3510"), Vec::new());
    // Drawing and `update` both run on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let said = || caught.count("gone_3510");

    let frame = app.sheet_frame_for_path(&path, W, H);
    assert_eq!(frame, lowered(&app, &path, &Template::standard()));
    assert_eq!(said(), 0, "drawing says nothing");

    let _ = app.update(Message::Ui(UiMsg::Noop));
    assert_eq!(said(), 1, "the first update says it");
    let _ = app.update(Message::Ui(UiMsg::Noop));
    let _ = app.sheet_frame_for_path(&path, W, H);
    assert_eq!(said(), 1, "said once");

    let sheet = app.document_state.engines[&path].document();
    assert_eq!(sheet.page_template.as_deref(), Some("gone_3510"));
}

/// The PDF is handed the template the canvas draws, so the frames agree;
/// the page drawing it is `signex-output`'s
/// `a_sheet_with_a_user_template_prints_its_title_block_and_margin`.
#[test]
fn the_pdf_prints_the_template_the_canvas_draws() {
    let (app, path) = app_with("agree-frame.snxsch", Some("acme_a4"), vec![acme()]);
    let ctx = ExportContext {
        sheets: vec![SheetSnapshot {
            path: path.clone(),
            schematic: app.document_state.engines[&path].document().clone(),
            sheet_name: "agree-frame".into(),
            sheet_number: 1,
            sheet_count: 1,
            placement: Default::default(),
        }],
        metadata: ProjectMetadata::default(),
        netlist: None,
        netlist_sheets: Vec::new(),
        netlist_placements: Vec::new(),
        current_sheet: None,
    };
    let options = app.sheet_pdf_options(&ctx, &path);
    let printed = &options.sheet_templates[&path];
    assert_eq!(printed, &acme(), "the PDF gets the user template");
    let canvas = app.sheet_frame_for_path(&path, W, H);
    assert_eq!(canvas, lowered(&app, &path, printed));
}
