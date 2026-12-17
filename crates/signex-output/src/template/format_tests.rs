//! `.snxsht` through the output model (#3510): every built-in survives a
//! write and a read, page sizes map one to one, and foreign content and the
//! newer-minor flag reach the [`Template`].

use super::*;
use crate::template::{all_builtin_ids, load_builtin};
use signex_types::format_version::FormatVersionError;
use signex_types::schematic::SheetOrientation;

fn builtin(id: &str) -> Template {
    load_builtin(&TemplateId::from(id)).unwrap()
}

#[test]
fn every_built_in_round_trips_through_its_file() {
    for id in all_builtin_ids() {
        let template = load_builtin(&id).unwrap();
        let text = emit_template(&template).unwrap();
        let read = parse_template(&text, "unused").unwrap();
        assert_eq!(read, template, "{id:?}");
        assert_eq!(emit_template(&read).unwrap(), text, "{id:?}");
    }
}

#[test]
fn every_named_page_size_maps_one_to_one() {
    for &(token, size) in PAGE_SIZES {
        assert_eq!(
            page_size_of(&TemplatePageSize::Named(token.into())),
            Ok(size)
        );
        assert_eq!(
            page_size_token(size),
            Ok(TemplatePageSize::Named(token.into()))
        );
    }
    let tokens: std::collections::HashSet<&str> = PAGE_SIZES.iter().map(|(t, _)| *t).collect();
    assert_eq!(tokens.len(), PAGE_SIZES.len());
}

#[test]
fn a_custom_page_round_trips() {
    let mut template = builtin("iso_a4_landscape");
    template.page_size = PageSize::Custom {
        width_mm: 250.5,
        height_mm: 180.0,
    };
    template.orientation = SheetOrientation::Portrait;
    let text = emit_template(&template).unwrap();
    assert!(text.contains("size = \"custom\""), "{text}");
    assert_eq!(parse_template(&text, "unused").unwrap(), template);
}

#[test]
fn a_page_size_this_build_does_not_know_is_named() {
    let text = emit_template(&builtin("iso_a4_landscape"))
        .unwrap()
        .replace("\"iso_a4\"", "\"iso_z9\"");
    let err = parse_template(&text, "unused").unwrap_err();
    assert_eq!(err, SnxshtError::UnknownPageSize("iso_z9".into()));
    assert!(err.to_string().contains("iso_z9"), "{err}");
}

#[test]
fn an_empty_id_takes_the_fallback() {
    let text = emit_template(&builtin("ansi_c_landscape"))
        .unwrap()
        .replace("id = \"ansi_c_landscape\"", "id = \"\"");
    let read = parse_template(&text, "my_sheet").unwrap();
    assert_eq!(read.id, TemplateId::from("my_sheet"));
}

#[test]
fn a_file_error_is_typed_not_a_panic() {
    let err = parse_template("id = \"x\"\n", "x").unwrap_err();
    assert!(matches!(
        err,
        SnxshtError::File(SheetTemplateError::Version(
            FormatVersionError::Missing { .. }
        ))
    ));
    assert!(matches!(
        parse_template("not toml [", "x"),
        Err(SnxshtError::File(SheetTemplateError::Toml(_)))
    ));
}

#[test]
fn foreign_content_and_the_newer_minor_flag_reach_the_template() {
    let text = emit_template(&builtin("iso_a3_landscape"))
        .unwrap()
        .replace("\"snxsht/1\"", "\"snxsht/1\"\nvendor_note = \"keep\"")
        .replace("value_style\n", "value_style  future\n");
    // Every cell row gains a cell under the new column.
    let text = text
        .lines()
        .map(|line| {
            let cell_row = ["  normal", "  bold", "  italic"]
                .iter()
                .any(|style| line.ends_with(style));
            if cell_row {
                format!("{line}  7\n")
            } else {
                format!("{line}\n")
            }
        })
        .collect::<String>();
    let read = parse_template(&text, "unused").unwrap();
    assert!(!read.is_from_newer_minor());
    assert_eq!(
        read.title_block.cells[0].unknown_columns.get("future"),
        Some("7")
    );
    let out = emit_template(&read).unwrap();
    assert!(out.contains("vendor_note = \"keep\""), "{out}");
    assert!(out.contains("future"), "{out}");

    let newer = text.replace("\"snxsht/1\"", "\"snxsht/1.1\"");
    let read = parse_template(&newer, "unused").unwrap();
    assert!(read.is_from_newer_minor());
    assert!(matches!(
        emit_template(&read),
        Err(SnxshtError::File(SheetTemplateError::Version(
            FormatVersionError::NewerReadOnly { .. }
        )))
    ));
}
