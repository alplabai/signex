//! #3665: `erc` measures each sheet's layout with the helper Run ERC calls,
//! its frame read on the project's own frame templates.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_erc::LayoutText;
use signex_output::template::{Template, TemplateId, emit_template};
use signex_types::schematic::{Aabb, Label, LabelType, Point, SchematicSheet};
use uuid::Uuid;

use super::erc_layouts;
use crate::testing::MemoryFiles;

/// A template `id` with a 40 mm margin, as its `.snxsht` file.
fn wide_file(id: &str) -> String {
    let mut wide = Template::standard();
    wide.id = TemplateId::from(id);
    wide.frame.border_margin_mm = 40.0;
    emit_template(&wide).expect("a built template writes")
}

fn a4(template: Option<&str>) -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".into(),
        page_template: template.map(str::to_string),
        ..SchematicSheet::default()
    }
}

#[test]
fn the_frame_is_read_on_the_projects_templates() {
    let files = MemoryFiles::new()
        .with("/work/p/templates/frames/acme_wide.snxsht", wide_file("acme_wide"))
        .with("/work/p/templates/frames/copy.snxsht", wide_file("acme_wide"));
    let sheets = HashMap::from([
        (PathBuf::from("/work/p/wide.snxsch"), a4(Some("acme_wide"))),
        (PathBuf::from("/work/p/plain.snxsch"), a4(None)),
    ]);
    let mut notes = Vec::new();

    let layouts = erc_layouts(&files, Path::new("/work/p"), &sheets, &mut notes);

    assert_eq!(
        layouts[&PathBuf::from("/work/p/wide.snxsch")].inner_border,
        Some(Aabb::new(40.0, 40.0, 257.0, 170.0))
    );
    assert_eq!(
        layouts[&PathBuf::from("/work/p/plain.snxsch")].inner_border,
        Some(Aabb::new(10.0, 10.0, 287.0, 200.0)),
        "no template: the standard frame it draws"
    );
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].starts_with("ERC: frame template") && notes[0].contains("acme_wide"),
        "{notes:?}"
    );
}

/// A template neither the project nor the built-ins hold (an open library's
/// in the app) is not guessed: no border or title block, the rest measured.
#[test]
fn an_unresolved_template_leaves_only_the_frame_out() {
    let mut sheet = a4(Some("a_library_frame"));
    let label = Label::with_id(
        Uuid::from_u128(0x3665_0200),
        "SCL",
        Point::new(60.0, 40.0),
        LabelType::Net,
    );
    sheet.labels = vec![label.clone()];
    let path = PathBuf::from("/work/p/lib.snxsch");
    let sheets = HashMap::from([(path.clone(), sheet)]);
    let mut notes = Vec::new();

    let layouts = erc_layouts(&MemoryFiles::new(), Path::new("/work/p"), &sheets, &mut notes);

    let layout = &layouts[&path];
    assert_eq!(layout.inner_border, None);
    assert_eq!(layout.title_block, None);
    assert!(
        layout
            .text_boxes
            .contains_key(&(label.uuid, LayoutText::Label)),
        "the label is still measured"
    );
    assert!(notes.is_empty(), "{notes:?}");
}
