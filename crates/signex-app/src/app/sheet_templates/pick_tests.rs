//! A pick from Page Options ▸ Template (#3510): one undo step that names the
//! template and seeds the size, orientation, border, zones and Format; undo
//! takes all of it back; a missing id stays named and shown.

use std::path::{Path, PathBuf};

use signex_output::pdf::PageSize;
use signex_types::schematic::{
    PageFormatMode, SchematicSheet, SheetFrameSettings, SheetOrientation,
};

use super::listing_tests::template;
use super::pick::{paper_token, seeded_frame};
use super::{FrameListing, TemplateOrigin, UserTemplate};
use crate::app::{EditMsg, Message, Signex, TabInfo, TabKind};
use crate::dock::DockMessage;
use crate::panels::{PageTemplateMsg, PanelMsg};

fn app_with(sheet: SchematicSheet) -> (Signex, PathBuf) {
    let path = PathBuf::from("frame-pick.snxsch");
    let (mut app, _boot) = Signex::new();
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "frame-pick".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path.clone());
    (app, path)
}

fn a4_sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: uuid::Uuid::from_u128(1),
        paper_size: "A4".to_string(),
        ..Default::default()
    }
}

fn pick(app: &mut Signex, id: Option<&str>) {
    let panel = PanelMsg::PageTemplate(PageTemplateMsg::Picked(id.map(str::to_string)));
    let _ = app.update(Message::Dock(DockMessage::Panel(panel)));
}

fn sheet(app: &Signex, path: &Path) -> SchematicSheet {
    app.document_state.engines[path].document().clone()
}

fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
}

#[test]
fn picking_a_built_in_is_one_undo_step_that_seeds_the_page() {
    let (mut app, path) = app_with(a4_sheet());
    let before = sheet(&app, &path);
    pick(&mut app, Some("iso_a3_portrait"));
    let after = sheet(&app, &path);
    assert_eq!(after.page_template.as_deref(), Some("iso_a3_portrait"));
    assert_eq!(after.paper_size, "A3 portrait");
    assert_eq!(after.page.format, PageFormatMode::Template);
    assert_eq!(after.frame, SheetFrameSettings::default());
    assert_eq!(
        app.document_view.panel_ctx.page_format_mode,
        PageFormatMode::Template
    );

    undo(&mut app);
    let undone = sheet(&app, &path);
    assert_eq!(undone.page_template, before.page_template);
    assert_eq!(undone.paper_size, before.paper_size);
    assert_eq!(undone.page.format, before.page.format);
    assert_eq!(undone.frame, before.frame);
}

#[test]
fn picking_a_user_template_seeds_its_custom_page_and_its_frame() {
    let (mut app, path) = app_with(a4_sheet());
    let mut user = template("acme_custom", "Acme custom");
    user.page_size = PageSize::Custom {
        width_mm: 300.0,
        height_mm: 200.0,
    };
    user.frame.show_border = false;
    user.frame.show_zone_markers = false;
    let listing = FrameListing {
        templates: vec![UserTemplate {
            origin: TemplateOrigin::Library("Acme".to_string()),
            file: PathBuf::from("/lib/templates/frames/acme.snxsht"),
            template: user,
        }],
        problems: Vec::new(),
    };
    let templates = &mut app.ui_state.sheet_templates;
    let generation = templates.begin_listing(Vec::new());
    templates.take_listing(generation, &listing);

    pick(&mut app, Some("acme_custom"));
    let after = sheet(&app, &path);
    assert_eq!(after.page_template.as_deref(), Some("acme_custom"));
    assert_eq!(after.paper_size, "Custom 300x200");
    assert!(!after.frame.show_border);
    assert_eq!(
        (after.frame.horizontal_zones, after.frame.vertical_zones),
        (0, 0)
    );
    assert!(
        after.frame.show_title_block,
        "the sheet keeps its title block"
    );

    undo(&mut app);
    let undone = sheet(&app, &path);
    assert_eq!(undone.paper_size, "A4");
    assert_eq!(undone.frame, SheetFrameSettings::default());
    assert_eq!(undone.page_template, None);
}

/// A sheet naming a template nothing lists keeps the id: picking it again
/// changes nothing, and the menu shows it as missing.
#[test]
fn a_missing_id_stays_named_and_shown() {
    let named = SchematicSheet {
        page_template: Some("gone".to_string()),
        ..a4_sheet()
    };
    let (mut app, path) = app_with(named.clone());
    pick(&mut app, Some("gone"));
    let after = sheet(&app, &path);
    assert_eq!(after.page_template.as_deref(), Some("gone"));
    assert_eq!(after.paper_size, named.paper_size);
    assert_eq!(after.page.format, named.page.format);

    let facts = app.ui_state.sheet_templates.facts(Some(&after));
    assert_eq!(facts.missing_id(), Some("gone"));
}

/// "Built-in default" clears the id and keeps the paper and frame.
#[test]
fn picking_the_built_in_default_clears_the_id_only() {
    let named = SchematicSheet {
        page_template: Some("iso_a3_portrait".to_string()),
        paper_size: "A3 portrait".to_string(),
        ..a4_sheet()
    };
    let (mut app, path) = app_with(named);
    pick(&mut app, None);
    let after = sheet(&app, &path);
    assert_eq!(after.page_template, None);
    assert_eq!(after.paper_size, "A3 portrait");
    assert_eq!(after.page.format, PageFormatMode::Template);
}

#[test]
fn every_template_page_has_a_sheet_size_token() {
    let token = |id: &str, size: PageSize, orientation: SheetOrientation| {
        let mut t = template(id, id);
        t.page_size = size;
        t.orientation = orientation;
        paper_token(&t)
    };
    let landscape = SheetOrientation::Landscape;
    let portrait = SheetOrientation::Portrait;
    assert_eq!(token("a", PageSize::IsoA0, landscape), "A0");
    assert_eq!(token("b", PageSize::IsoB5, portrait), "B5 portrait");
    assert_eq!(token("c", PageSize::AnsiE, landscape), "ANSI E");
    assert_eq!(token("d", PageSize::UsLetter, portrait), "Letter portrait");
    assert_eq!(token("e", PageSize::UsLegal, landscape), "Legal");
    assert_eq!(token("f", PageSize::Tabloid, landscape), "Tabloid");
    let custom = PageSize::Custom {
        width_mm: 420.25,
        height_mm: 150.0,
    };
    assert_eq!(token("g", custom, portrait), "Custom 420.3x150");
}

#[test]
fn a_template_without_zone_markers_seeds_no_zones() {
    let mut t = template("z", "Z");
    let current = SheetFrameSettings {
        show_title_block: false,
        ..SheetFrameSettings::default()
    };
    t.frame.horizontal_zones = 4;
    t.frame.vertical_zones = 3;
    let seeded = seeded_frame(&t, current);
    assert_eq!((seeded.horizontal_zones, seeded.vertical_zones), (4, 3));
    assert!(
        !seeded.show_title_block,
        "the title block stays the sheet's"
    );
    t.frame.show_zone_markers = false;
    let seeded = seeded_frame(&t, current);
    assert_eq!((seeded.horizontal_zones, seeded.vertical_zones), (0, 0));
}

/// #3575 item 8: Esc closes the open Template ▾ menu first and goes no
/// further; the next Esc is the canvas's again.
#[test]
fn esc_closes_the_open_template_menu() {
    let (mut app, _path) = app_with(a4_sheet());
    app.ui_state.first_run_tour_open = false;
    let properties = crate::panels::PanelKind::Properties;
    app.document_view.dock.show_panel(properties);
    pick(&mut app, Some("iso_a3_portrait"));
    app.refresh_panel_ctx();
    let toggled = PanelMsg::PageTemplate(PageTemplateMsg::MenuToggled);
    let _ = app.update(Message::Dock(DockMessage::Panel(toggled)));
    let is_open = |app: &Signex| {
        app.document_view
            .panel_ctx
            .document_options
            .template_menu_open
    };
    assert!(is_open(&app));
    assert!(app.page_template_escape().is_some(), "the menu claims Esc");

    let esc = crate::app::InputMsg::EscapePressed { window: None };
    let _ = app.update(Message::Input(esc));
    assert!(!is_open(&app), "Esc closed the menu");
    assert!(app.page_template_escape().is_none(), "the next Esc goes on");
}
