//! #1273: a partner's zone is read on its own sheet's paper and frame; the
//! frame is its template's (#3510).

use std::path::PathBuf;

use signex_output::template::{Template, TemplateId};
use signex_types::schematic::{Point, SchematicSheet};

use super::{canvas_marks, zone_of};
use crate::app::sheet_templates::{TemplateOrigin, TemplateSet, UserTemplate};
use crate::schematic_runtime::label::canvas_flag;

/// #4403 review: on the canvas the mark is placed past the flag the canvas
/// draws, not past the printed one. A port in a family the export prints in
/// another face (here one the canvas boxes at its stored 40 mm width) has a
/// far longer canvas flag than printed flag; the mark clears the canvas one.
#[test]
fn a_canvas_mark_clears_the_flag_the_canvas_draws() {
    use signex_output::cross_ref::{CrossRefTarget, PageCrossRefs, lower_cross_refs};
    use signex_types::schematic::{InstancePath, Label, LabelType, TextExtents};

    crate::fonts::measure::install_hermetic();
    let mut sheet = SchematicSheet::default();
    let mut label = Label::new("MWMW", Point::new(100.0, 50.0), LabelType::Global);
    label.font_family = Some("Arial".into());
    let uuid = label.uuid;
    sheet.labels.push(label);
    sheet.text_extents = TextExtents::default().refreshed(&sheet, |_| Some(40.0));
    let target = CrossRefTarget {
        page: 2,
        zone: None,
        x_mm: 12.0,
        y_mm: 34.0,
    };
    let page = PageCrossRefs {
        path: PathBuf::from("/p/a.snxsch"),
        placement: InstancePath::root(),
        labels: vec![(uuid, vec![target])],
    };

    let label = &sheet.labels[0];
    let flag_end = (canvas_flag(&sheet, label).world_outline(label).iter())
        .map(|p| p.0)
        .fold(f64::MIN, f64::max);
    assert!(flag_end > label.position.x + 40.0, "{flag_end}");
    let canvas = &canvas_marks(&sheet, &page)[0];
    assert!(
        canvas.x > flag_end,
        "mark at {} inside {flag_end}",
        canvas.x
    );
    // The printed flag is far shorter: an export's mark stays beside it.
    let printed = &lower_cross_refs(&sheet, &page)[0];
    assert!(printed.x < flag_end, "{}", printed.x);
}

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
