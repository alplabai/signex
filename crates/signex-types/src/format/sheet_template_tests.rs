//! `.snxsht` sheet templates (#3510): the `snxsht/1` codec round-trips
//! exactly, keeps foreign keys and columns, and refuses bad input with a
//! typed error, never a panic.

use super::*;
use crate::format_version::FormatVersionError;
use crate::schematic::SheetOrientation;

/// A small template as Signex writes it, byte for byte.
const CANONICAL: &str = r#"format = "snxsht/1"
id = "acme_a4"
display_name = "Acme A4"

[page]
size = "iso_a4"
orientation = "landscape"

[frame]
border_margin = 10000000
show_border = true
show_zone_markers = true
horizontal_zones = 8
vertical_zones = 6

[title_block]
width = 110000000
height = 28000000

[title_block.cells]
content = """
x  y  w          h        caption  value     font_family  value_size  value_style
0  0  110000000  9000000  Title    ${TITLE}  Roboto       3500000     bold
"""

[title_block.fields]
content = """
name  x        y        font_family  font_size  font_style  default_text
Note  2000000  2000000  Roboto       2500000    italic      "Drawn by ${DRAWNBY}"
"""
"#;

fn cell(x_mm: f64, caption: &str, value: &str, style: TemplateFontStyle) -> TemplateCell {
    TemplateCell {
        x_mm,
        y_mm: 4.25,
        w_mm: 30.0,
        h_mm: 7.0,
        caption: caption.into(),
        value: value.into(),
        font_family: "Roboto".into(),
        value_size_mm: 2.5,
        value_style: style,
        unknown_columns: UnknownColumns::default(),
    }
}

fn field(name: &str, text: &str, style: TemplateFontStyle) -> TemplateField {
    TemplateField {
        name: name.into(),
        x_mm: -1.5,
        y_mm: 0.1,
        font_family: "Noto Sans".into(),
        font_size_mm: 1.8,
        font_style: style,
        default_text: text.into(),
        unknown_columns: UnknownColumns::default(),
    }
}

/// Every part of the model set: a custom page, cells and fields in every
/// font style.
fn full_template() -> SheetTemplateFile {
    SheetTemplateFile {
        id: "acme_custom".into(),
        display_name: "Acme custom page".into(),
        page_size: TemplatePageSize::Custom {
            width_mm: 420.5,
            height_mm: 297.25,
        },
        orientation: SheetOrientation::Portrait,
        frame: TemplateFrame {
            border_margin_mm: 7.5,
            show_border: true,
            show_zone_markers: false,
            horizontal_zones: 12,
            vertical_zones: 0,
        },
        title_block: TemplateTitleBlock {
            width_mm: 180.0,
            height_mm: 32.0,
            cells: vec![
                cell(0.0, "Title", "${TITLE}", TemplateFontStyle::Bold),
                cell(30.0, "Rev", "${REV}", TemplateFontStyle::Normal),
                cell(60.0, "File", "${FILENAME}", TemplateFontStyle::Italic),
                cell(
                    90.0,
                    "Sheet",
                    "${SHEETNUMBER} of ${SHEETCOUNT}",
                    TemplateFontStyle::BoldItalic,
                ),
            ],
            fields: vec![
                field("Note", "Drawn by ${DRAWNBY}", TemplateFontStyle::BoldItalic),
                field("Stamp", "", TemplateFontStyle::Normal),
            ],
        },
        unknown: SheetTemplateUnknown::default(),
    }
}

fn parse(text: &str) -> SheetTemplateFile {
    SheetTemplateFile::parse(text).unwrap()
}

fn parse_err(text: &str) -> SheetTemplateError {
    SheetTemplateFile::parse(text).unwrap_err()
}

fn write(template: &SheetTemplateFile) -> String {
    template.write_string().unwrap()
}

#[test]
fn a_full_template_round_trips_exactly() {
    let template = full_template();
    let text = write(&template);
    let read = parse(&text);
    assert_eq!(read, template);
    assert_eq!(write(&read), text);
}

#[test]
fn the_canonical_file_reads_and_writes_byte_identical() {
    let read = parse(CANONICAL);
    assert_eq!(read.id, "acme_a4");
    assert_eq!(read.page_size, TemplatePageSize::Named("iso_a4".into()));
    assert_eq!(read.orientation, SheetOrientation::Landscape);
    assert_eq!(
        read.title_block.cells[0].value_style,
        TemplateFontStyle::Bold
    );
    assert_eq!(read.title_block.cells[0].value_size_mm, 3.5);
    assert_eq!(
        read.title_block.fields[0].default_text,
        "Drawn by ${DRAWNBY}"
    );
    assert!(!read.is_newer_minor());
    assert_eq!(write(&read), CANONICAL);
}

#[test]
fn cells_with_tabs_newlines_backslashes_and_quotes_round_trip() {
    let mut template = full_template();
    template.title_block.cells = vec![
        cell(0.0, "a\tb", "line one\nline two", TemplateFontStyle::Normal),
        cell(
            1.0,
            "C:\\fonts\\",
            "say \"hi\" \"\"\"",
            TemplateFontStyle::Bold,
        ),
        cell(2.0, "-", "", TemplateFontStyle::Italic),
        cell(
            3.0,
            "cr\r",
            "\\n is not a newline",
            TemplateFontStyle::Normal,
        ),
    ];
    template.title_block.fields[0].default_text = "tab\there \"q\" \\".into();
    template.display_name = "Quote \" and \\ and\nnewline".into();
    let text = write(&template);
    let read = parse(&text);
    assert_eq!(read, template);
    assert_eq!(write(&read), text);
}

#[test]
fn unknown_keys_and_columns_survive_a_round_trip() {
    let text = CANONICAL
        .replace(
            "display_name = \"Acme A4\"\n",
            "display_name = \"Acme A4\"\nvendor_note = \"keep me\"\n",
        )
        .replace(
            "orientation = \"landscape\"\n",
            "orientation = \"landscape\"\npaper_tray = 2\n",
        )
        .replace(
            "vertical_zones = 6\n",
            "vertical_zones = 6\nzone_font = \"mono\"\n",
        )
        .replace(
            "height = 28000000\n",
            "height = 28000000\nlogo = \"acme.svg\"\n",
        )
        .replace("value_style\n", "value_style  future\n")
        .replace("     bold\n", "     bold         7\n");
    let text = format!("{text}\n[vendor]\nseal = true\n");
    let read = parse(&text);
    assert!(read.unknown.manifest.contains_key("vendor_note"));
    assert!(read.unknown.manifest.contains_key("vendor"));
    assert!(read.unknown.page.contains_key("paper_tray"));
    assert!(read.unknown.frame.contains_key("zone_font"));
    assert!(read.unknown.title_block.contains_key("logo"));
    assert_eq!(
        read.title_block.cells[0].unknown_columns.get("future"),
        Some("7")
    );
    let out = write(&read);
    for kept in [
        "vendor_note = \"keep me\"",
        "paper_tray = 2",
        "zone_font = \"mono\"",
        "logo = \"acme.svg\"",
        "[vendor]",
        "seal = true",
        "future",
    ] {
        assert!(out.contains(kept), "{kept} lost:\n{out}");
    }
    assert_eq!(parse(&out), read);
    assert_eq!(write(&parse(&out)), out);
}

#[test]
fn a_file_without_a_token_is_refused() {
    let text = CANONICAL.replace("format = \"snxsht/1\"\n", "");
    assert!(matches!(
        parse_err(&text),
        SheetTemplateError::Version(FormatVersionError::Missing { .. })
    ));
}

#[test]
fn a_newer_minor_reads_flagged_and_refuses_a_save() {
    let text = CANONICAL.replace("snxsht/1\"", "snxsht/1.3\"\nnew_key = 1");
    let read = parse(&text);
    assert!(read.is_newer_minor());
    assert_eq!(
        read.unknown.newer_minor_source.as_deref(),
        Some("snxsht/1.3")
    );
    assert!(matches!(
        read.write_string(),
        Err(SheetTemplateError::Version(
            FormatVersionError::NewerReadOnly { .. }
        ))
    ));
}

#[test]
fn a_newer_major_is_refused() {
    let text = CANONICAL.replace("snxsht/1\"", "snxsht/2\"");
    assert!(matches!(
        parse_err(&text),
        SheetTemplateError::Version(FormatVersionError::Newer { .. })
    ));
}

#[test]
fn a_bad_row_names_its_block_and_row() {
    let text = CANONICAL.replace(
        "     bold\n",
        "     bold\n0  9000000  1  1  Rev  A  Roboto  1  heavy\n",
    );
    let err = parse_err(&text);
    let SheetTemplateError::BadRow { block, row, why } = &err else {
        panic!("{err:?}");
    };
    assert_eq!((block.as_str(), *row), ("title_block.cells", 2));
    assert!(
        why.contains("value_style") && why.contains("heavy"),
        "{why}"
    );
    let shown = err.to_string();
    assert!(shown.contains("[title_block.cells] row 2"), "{shown}");

    let text = CANONICAL.replace("Note  2000000", "Note  2.5e6x");
    let err = parse_err(&text);
    assert!(
        matches!(&err, SheetTemplateError::BadRow { block, row: 1, why }
            if block == "title_block.fields" && why.contains("`x`")),
        "{err:?}"
    );

    let text = CANONICAL.replace("  bold\n", "  bold  extra\n");
    assert!(matches!(
        parse_err(&text),
        SheetTemplateError::BadRow { row: 1, .. }
    ));
}

/// A block of `rows` copies of a valid cell row.
fn with_cell_rows(rows: usize) -> String {
    let row = "0  0  1  1  c  v  f  1  normal\n";
    CANONICAL.replace(
        "0  0  110000000  9000000  Title    ${TITLE}  Roboto       3500000     bold\n",
        &row.repeat(rows),
    )
}

#[test]
fn row_counts_over_the_cap_are_refused_both_ways() {
    assert_eq!(
        parse(&with_cell_rows(MAX_TEMPLATE_CELLS))
            .title_block
            .cells
            .len(),
        MAX_TEMPLATE_CELLS
    );
    assert!(matches!(
        parse_err(&with_cell_rows(MAX_TEMPLATE_CELLS + 1)),
        SheetTemplateError::TooManyRows { count, max, .. }
            if count == MAX_TEMPLATE_CELLS + 1 && max == MAX_TEMPLATE_CELLS
    ));

    let mut template = full_template();
    let one = template.title_block.fields[0].clone();
    template.title_block.fields = vec![one; MAX_TEMPLATE_FIELDS + 1];
    assert!(matches!(
        template.write_string(),
        Err(SheetTemplateError::TooManyRows { block, .. }) if block == "title_block.fields"
    ));
}

#[test]
fn non_finite_and_out_of_range_numbers_are_refused_on_write() {
    let mut template = full_template();
    template.frame.border_margin_mm = f64::NAN;
    assert!(matches!(
        template.write_string(),
        Err(SheetTemplateError::BadNumber { key, .. }) if key == "frame.border_margin"
    ));

    let mut template = full_template();
    template.title_block.cells[1].x_mm = f64::INFINITY;
    assert!(matches!(
        template.write_string(),
        Err(SheetTemplateError::BadRow { row: 2, why, .. }) if why.contains("`x`")
    ));

    let mut template = full_template();
    template.title_block.fields[1].font_size_mm = -1.0;
    assert!(matches!(
        template.write_string(),
        Err(SheetTemplateError::BadRow { row: 2, .. })
    ));

    let mut template = full_template();
    template.page_size = TemplatePageSize::Custom {
        width_mm: 2.0,
        height_mm: 100.0,
    };
    assert!(matches!(
        template.write_string(),
        Err(SheetTemplateError::BadNumber { key, .. }) if key == "page.width"
    ));
}

#[test]
fn non_finite_and_out_of_range_numbers_are_refused_on_read() {
    let bad_number = |from: &str, to: &str, key: &str| {
        let err = parse_err(&CANONICAL.replace(from, to));
        assert!(
            matches!(&err, SheetTemplateError::BadNumber { key: k, .. } if k == key),
            "{to}: {err:?}"
        );
    };
    bad_number(
        "border_margin = 10000000",
        "border_margin = -1",
        "frame.border_margin",
    );
    bad_number(
        "border_margin = 10000000",
        "border_margin = 9223372036854775807",
        "frame.border_margin",
    );
    bad_number(
        "horizontal_zones = 8",
        "horizontal_zones = 300",
        "frame.horizontal_zones",
    );
    bad_number(
        "show_border = true",
        "show_border = true\nscale = nan",
        "frame.scale",
    );
    bad_number(
        "size = \"iso_a4\"",
        "size = \"custom\"\nwidth = 1\nheight = 100000000",
        "page.width",
    );
    bad_number("size = \"iso_a4\"", "size = \"custom\"", "page.width");
    bad_number(
        "size = \"iso_a4\"",
        "size = \"iso_a4\"\nheight = 1",
        "page.height",
    );

    let err =
        parse_err(&CANONICAL.replace("  110000000  9000000", "  9223372036854775807  9000000"));
    assert!(
        matches!(err, SheetTemplateError::BadRow { row: 1, .. }),
        "{err:?}"
    );
}

#[test]
fn bad_tokens_and_bad_toml_are_refused() {
    let err = parse_err(&CANONICAL.replace("\"landscape\"", "\"sideways\""));
    assert!(
        matches!(&err, SheetTemplateError::BadToken { key, value, .. }
            if key == "page.orientation" && value == "sideways"),
        "{err:?}"
    );
    let err = parse_err(&CANONICAL.replace("\"iso_a4\"", "\"\""));
    assert!(
        matches!(err, SheetTemplateError::BadToken { .. }),
        "{err:?}"
    );
    let err = parse_err("format = \"snxsht/1\"\n[page\n");
    assert!(matches!(err, SheetTemplateError::Toml(_)), "{err:?}");
    let err = parse_err(&CANONICAL.replace("[frame]\n", "[framework]\n"));
    assert!(matches!(err, SheetTemplateError::Toml(_)), "{err:?}");
    let err = parse_err(&CANONICAL.replace(
        "[title_block.fields]\ncontent",
        "[title_block.fields]\nstray = 1\ncontent",
    ));
    assert!(matches!(err, SheetTemplateError::Toml(_)), "{err:?}");
}

#[test]
fn a_template_without_rows_writes_both_headers_and_reads_back() {
    let mut template = full_template();
    template.title_block.cells.clear();
    template.title_block.fields.clear();
    let text = write(&template);
    assert!(text.contains("[title_block.cells]"), "{text}");
    assert!(text.contains("[title_block.fields]"), "{text}");
    assert_eq!(parse(&text), template);
}
