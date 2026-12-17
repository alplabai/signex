//! #1273: a partner's zone is read on its own sheet's paper and frame; the
//! frame is its template's (#3510).

use std::path::PathBuf;

use signex_output::template::{Template, TemplateId};
use signex_types::schematic::{Point, SchematicSheet};

use super::zone_of;
use crate::app::sheet_templates::{TemplateOrigin, TemplateSet, UserTemplate};

#[test]
fn a_zone_is_read_on_the_sheets_own_paper_and_zone_counts() {
    let templates = TemplateSet::default();
    let mut sheet = SchematicSheet {
        paper_size: "A4".into(),
        ..SchematicSheet::default()
    };
    let at = Point::new(100.0, 50.0);
    // A4 landscape, 8 x 6 zones in the 277 x 190 mm drawing area.
    assert_eq!(zone_of(&sheet, &templates, at).as_deref(), Some("B3"));

    // 4 x 2 zones: 69.25 mm columns, 95 mm rows.
    sheet.frame.horizontal_zones = 4;
    sheet.frame.vertical_zones = 2;
    assert_eq!(zone_of(&sheet, &templates, at).as_deref(), Some("A2"));

    sheet.frame.show_border = false;
    assert_eq!(zone_of(&sheet, &templates, at), None);
}

/// The template decides the margin, the sheet the zone counts: a 40 mm
/// margin moves the point into another zone; a template without zone
/// markers names none; an id nothing has reads the standard frame.
#[test]
fn a_zone_is_read_on_the_frame_of_the_sheets_template() {
    let mut wide = Template::standard();
    wide.id = TemplateId::from("acme_wide");
    wide.frame.border_margin_mm = 40.0;
    let mut bare = Template::standard();
    bare.id = TemplateId::from("acme_bare");
    bare.frame.show_zone_markers = false;
    let user = |template: Template| UserTemplate {
        origin: TemplateOrigin::Project,
        file: PathBuf::from(format!("/p/templates/frames/{}.snxsht", template.id.0)),
        template,
    };
    let templates = TemplateSet::new(vec![user(wide), user(bare)]);
    let at = Point::new(100.0, 50.0);
    let named = |id: &str| SchematicSheet {
        paper_size: "A4".into(),
        page_template: Some(id.to_string()),
        ..SchematicSheet::default()
    };
    // 217 x 130 mm drawing area: 27.125 mm columns, 21.67 mm rows.
    assert_eq!(
        zone_of(&named("acme_wide"), &templates, at).as_deref(),
        Some("A3")
    );
    assert_eq!(zone_of(&named("acme_bare"), &templates, at), None);
    assert_eq!(
        zone_of(&named("gone"), &templates, at).as_deref(),
        Some("B3")
    );
}
