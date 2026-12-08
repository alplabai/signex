//! #3665: Run ERC measures each sheet's layout with the helper
//! `signex-batch erc` calls, and the app's frame templates give the same
//! frame as the batch run's for the templates both can read: the project's
//! and the built-ins.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_output::template::{FrameSet, Template, TemplateId};
use signex_types::schematic::{Aabb, Label, LabelType, Point, SchematicSheet};
use uuid::Uuid;

use super::erc_layouts;
use crate::app::sheet_templates::{TemplateOrigin, TemplateSet, UserTemplate};

/// A project template with a 40 mm margin.
fn wide() -> Template {
    let mut wide = Template::standard();
    wide.id = TemplateId::from("acme_wide");
    wide.frame.border_margin_mm = 40.0;
    wide
}

/// An A4 sheet naming `template`, with one net label.
fn sheet(template: Option<&str>) -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".into(),
        page_template: template.map(str::to_string),
        labels: vec![Label::with_id(
            Uuid::from_u128(0x3665_0100),
            "SDA",
            Point::new(60.0, 40.0),
            LabelType::Net,
        )],
        ..SchematicSheet::default()
    }
}

#[test]
fn the_app_and_the_batch_run_measure_the_same_layout() {
    let app_templates = TemplateSet::new(vec![UserTemplate {
        origin: TemplateOrigin::Project,
        file: PathBuf::from("/p/templates/frames/acme_wide.snxsht"),
        template: wide(),
    }]);
    let mut batch_templates = FrameSet::default();
    batch_templates.add(wide()).expect("a new id");
    let sheets: HashMap<PathBuf, SchematicSheet> = [
        ("/p/plain.snxsch", None),
        ("/p/wide.snxsch", Some("acme_wide")),
        ("/p/a3.snxsch", Some("iso_a3_landscape")),
    ]
    .into_iter()
    .map(|(path, template)| (PathBuf::from(path), sheet(template)))
    .collect();

    let app = erc_layouts(&sheets, &app_templates);
    let known = |sheet: &SchematicSheet| batch_templates.known_for_sheet(sheet);
    let batch = signex_output::erc_layout::sheet_layouts(&sheets, &known);

    assert_eq!(app, batch);
    let wide = &app[&PathBuf::from("/p/wide.snxsch")];
    assert_eq!(wide.inner_border, Some(Aabb::new(40.0, 40.0, 257.0, 170.0)));
    assert_eq!(wide.text_boxes.len(), 1, "the label's box");
    assert_eq!(
        app[&PathBuf::from("/p/plain.snxsch")].inner_border,
        Some(Aabb::new(10.0, 10.0, 287.0, 200.0)),
        "no template: the standard frame it draws"
    );
}

/// Run ERC checks the frame on screen: a template id nothing holds draws
/// the standard frame, so that is its border and title block.
#[test]
fn an_unknown_template_is_checked_on_the_standard_frame_it_draws() {
    let sheets = HashMap::from([(
        PathBuf::from("/p/unknown.snxsch"),
        sheet(Some("no_such_template")),
    )]);

    let app = erc_layouts(&sheets, &TemplateSet::default());

    let layout = &app[&PathBuf::from("/p/unknown.snxsch")];
    assert_eq!(
        layout.inner_border,
        Some(Aabb::new(10.0, 10.0, 287.0, 200.0))
    );
    assert_eq!(
        layout.title_block,
        Some(Aabb::new(177.0, 172.0, 287.0, 200.0))
    );
}
