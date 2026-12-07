//! The shared per-kind work: each kind's bytes are the direct exporter's, and
//! the names, the format choice and the refusal order are fixed here.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_net::StitchIssue;
use signex_types::net::Netlist;
use signex_types::schematic::Symbol;
use uuid::Uuid;

use super::*;
use crate::{
    BomExporter, BomFormat, BomOptions, ExportContext, Exporter, NetlistExporter, NetlistFormat,
    NetlistOptions, PdfExporter, PdfOptions, PreviewOptions, PreviewRasterizer,
};

fn pages(count: usize) -> ExportContext {
    crate::pdf::tests::sample_ctx(count)
}

fn at(dpi: f64) -> PreviewOptions {
    PreviewOptions {
        dpi,
        ..Default::default()
    }
}

fn ctx_with_a_part() -> ExportContext {
    let mut ctx = pages(1);
    ctx.sheets[0].schematic.symbols.push(Symbol {
        uuid: Uuid::nil(),
        lib_id: "Device:R".to_string(),
        reference: "R1".to_string(),
        value: "10k".to_string(),
        footprint: "R_0603".to_string(),
        ..Default::default()
    });
    ctx
}

fn no_gaps<'a>() -> NetlistGaps<'a> {
    NetlistGaps {
        stitch: &[],
        missing_pages: &[],
        unreadable: &[],
    }
}

fn shared_reference() -> StitchIssue {
    StitchIssue::SharedReferenceAcrossInstances {
        filename: "child.snxsch".to_string(),
        reference: "R1".to_string(),
    }
}

#[test]
fn a_pdf_output_is_the_pdf_writers_bytes() {
    let ctx = pages(2);
    let options = PdfOptions::default();
    let job = pdf_file("Docs", "docs.pdf", &ctx, &options).expect("pdf");
    let direct = PdfExporter.export(&ctx, &options).expect("direct");
    assert_eq!(job.file.file, "docs.pdf");
    assert_eq!(job.file.bytes, direct.bytes);
    assert_eq!(job.uncovered_chars, direct.uncovered_chars);
    assert_eq!(job.unfinished_notes, direct.unfinished_notes);
}

#[test]
fn png_pages_are_named_by_print_position_and_are_the_rasterisers_bytes() {
    let ctx = {
        let mut ctx = pages(3);
        for (sheet, number) in ctx.sheets.iter_mut().zip(1..) {
            sheet.sheet_number = number;
        }
        ctx
    };
    let out = png_files("Sheets", "demo.png", &ctx, &at(20.0)).expect("png");
    let names: Vec<&str> = out.files.iter().map(|f| f.file.as_str()).collect();
    assert_eq!(names, ["demo-1.png", "demo-2.png", "demo-3.png"]);
    let direct = PreviewRasterizer.render_png(&ctx, &at(20.0));
    assert_eq!(out.files.len(), direct.len());
    for (file, page) in out.files.iter().zip(&direct) {
        assert_eq!(file.bytes, page.bytes);
    }
    assert!(out.warnings.is_empty());
}

#[test]
fn a_png_file_name_without_an_extension_still_gets_page_names() {
    let out = png_files("Sheets", "sheets", &pages(1), &at(20.0)).expect("png");
    assert_eq!(out.files[0].file, "sheets-1.png");
}

#[test]
fn no_page_to_draw_is_refused_by_name() {
    let err = png_files("Sheets", "a.png", &pages(0), &at(20.0)).expect_err("refused");
    assert_eq!(err, "Sheets: no page to draw");
}

#[test]
fn a_capped_resolution_warns_with_the_output_name() {
    let out = png_files("Sheets", "a.png", &pages(1), &at(100_000.0)).expect("png");
    assert_eq!(out.warnings.len(), 1);
    assert!(
        out.warnings[0].starts_with("Sheets: at 100000 dpi the page is past "),
        "{}",
        out.warnings[0]
    );
}

fn bom_bytes(ctx: &ExportContext, format: BomFormat) -> Vec<u8> {
    let options = BomOptions {
        format,
        ..BomOptions::default()
    };
    BomExporter.export(ctx, &options).expect("direct").bytes
}

fn bom_job(ctx: &ExportContext, file: &str) -> BomJob {
    bom_file("Bom", file, ctx, &HashMap::new(), BomOptions::default()).expect("bom")
}

#[test]
fn the_bom_format_follows_the_files_extension() {
    let ctx = ctx_with_a_part();
    assert_eq!(
        bom_job(&ctx, "bom.csv").file.bytes,
        bom_bytes(&ctx, BomFormat::Csv)
    );
    assert_eq!(
        bom_job(&ctx, "bom.html").file.bytes,
        bom_bytes(&ctx, BomFormat::Html)
    );
    assert_eq!(
        bom_job(&ctx, "BOM.HTM").file.bytes,
        bom_bytes(&ctx, BomFormat::Html)
    );
    // A workbook is a zip; its bytes carry no promise beyond that.
    assert!(bom_job(&ctx, "bom.xlsx").file.bytes.starts_with(b"PK"));
    assert!(bom_job(&ctx, "bom.XLSX").file.bytes.starts_with(b"PK"));
}

#[test]
fn an_unknown_or_missing_bom_extension_is_csv() {
    let ctx = ctx_with_a_part();
    let csv = bom_bytes(&ctx, BomFormat::Csv);
    assert_eq!(bom_job(&ctx, "bom.unknown").file.bytes, csv);
    assert_eq!(bom_job(&ctx, "bom").file.bytes, csv);
}

#[test]
fn a_bom_overrides_the_options_format_with_its_extension() {
    let ctx = ctx_with_a_part();
    let options = BomOptions {
        format: BomFormat::Html,
        ..BomOptions::default()
    };
    let job = bom_file("Bom", "bom.csv", &ctx, &HashMap::new(), options).expect("bom");
    assert_eq!(job.file.bytes, bom_bytes(&ctx, BomFormat::Csv));
}

#[test]
fn a_bom_without_a_derived_hierarchy_warns_by_name() {
    let job = bom_job(&ctx_with_a_part(), "bom.csv");
    assert_eq!(
        job.warnings.first().map(String::as_str),
        Some(
            "Bom: the project hierarchy could not be derived, so parts on child sheets are not listed"
        )
    );
}

#[test]
fn a_netlist_is_the_netlist_writers_bytes() {
    let mut ctx = pages(1);
    ctx.netlist = Some(Netlist::default());
    for format in [NetlistFormat::Listing, NetlistFormat::NetText] {
        let file = netlist_file("Net", "a.net", &ctx, &no_gaps(), format).expect("netlist");
        let direct = NetlistExporter
            .export(
                &ctx,
                &NetlistOptions {
                    format,
                    ..NetlistOptions::default()
                },
            )
            .expect("direct");
        assert_eq!(file.file, "a.net");
        assert_eq!(file.bytes, direct.bytes);
    }
}

#[test]
fn a_netlist_without_connectivity_is_a_named_export_error() {
    let err = netlist_file(
        "Net",
        "a.net",
        &pages(1),
        &no_gaps(),
        NetlistFormat::NetText,
    )
    .expect_err("no netlist");
    assert!(err.starts_with("Net: netlist export failed: "), "{err}");
}

#[test]
fn a_hole_in_the_netlist_is_refused_with_its_messages() {
    let ctx = pages(1);
    let missing = [PathBuf::from("gone.snxsch")];
    let gaps = NetlistGaps {
        missing_pages: &missing,
        ..no_gaps()
    };
    assert_eq!(
        netlist_refusal(&ctx, &gaps),
        Some(NetlistRefusal::Incomplete)
    );
    let err = netlist_file("Net", "a.net", &ctx, &gaps, NetlistFormat::NetText).expect_err("hole");
    assert_eq!(
        err,
        format!(
            "Net: the project netlist is incomplete, and a run never writes a partial netlist: {}",
            gaps.messages().join("; ")
        )
    );
}

#[test]
fn a_shared_designator_is_refused_before_a_hole() {
    let ctx = pages(1);
    let stitch = [shared_reference()];
    let missing = [PathBuf::from("gone.snxsch")];
    let gaps = NetlistGaps {
        stitch: &stitch,
        missing_pages: &missing,
        unreadable: &[],
    };
    let reason = crate::context::shared_reference_refusal(&stitch, &ctx).expect("shared");
    assert_eq!(
        netlist_refusal(&ctx, &gaps),
        Some(NetlistRefusal::SharedReference(reason.clone()))
    );
    let err =
        netlist_file("Net", "a.net", &ctx, &gaps, NetlistFormat::NetText).expect_err("shared");
    assert_eq!(err, format!("Net: {reason}"));
}

#[test]
fn a_complete_netlist_has_no_refusal() {
    assert_eq!(netlist_refusal(&pages(1), &no_gaps()), None);
}

#[test]
fn a_scope_without_a_sheet_prints_no_page() {
    let mut ctx = pages(1);
    ctx.sheets.clear();
    let err = job_pdf_options(&ctx, JobPageInputs::default(), "Base").expect_err("no sheet");
    assert_eq!(err, NO_PAGE_TO_PRINT);
}

#[test]
fn the_job_pages_take_the_first_sheets_paper_and_the_callers_inputs() {
    let ctx = pages(2);
    let (size, orientation) = ctx.sheets[0].schematic.sheet_size();
    let (page_size, page_orientation) = crate::PageSize::from_sheet_size(&size, orientation);
    let mut inputs = JobPageInputs::default();
    inputs.sheet_templates.insert(
        PathBuf::from("a.snxsch"),
        crate::template::Template::standard(),
    );
    let (_, options) = job_pdf_options(&ctx, inputs, "Base").expect("pages");
    assert_eq!(options.page_size, page_size);
    assert_eq!(options.orientation, page_orientation);
    assert!(
        options
            .sheet_templates
            .contains_key(&PathBuf::from("a.snxsch"))
    );
    assert_eq!(options.variant, None, "the base variant prints no name");
}

#[test]
fn a_named_variant_is_printed_and_set_on_the_scope() {
    let (ctx, options) =
        job_pdf_options(&pages(1), JobPageInputs::default(), "Lite").expect("pages");
    assert_eq!(options.variant.as_deref(), Some("Lite"));
    assert_eq!(
        ctx.metadata
            .custom_fields
            .get("active_variant")
            .map(String::as_str),
        Some("Lite")
    );
}

/// #3650: the job prints the placed images and the port cross references
/// its caller resolved, as the Export dialog does.
#[test]
fn the_job_pages_carry_the_read_images_and_the_port_cross_references() {
    let mut inputs = JobPageInputs::default();
    inputs
        .images
        .insert("assets/images/a.svg", "h", std::sync::Arc::from(&b"x"[..]));
    inputs.port_cross_refs.push(
        std::path::Path::new("a.snxsch"),
        &Default::default(),
        Uuid::nil(),
        Vec::new(),
    );
    let (_, options) = job_pdf_options(&pages(1), inputs, "Base").expect("pages");
    assert_eq!(options.images.len(), 1);
    assert_eq!(options.port_cross_refs.pages().len(), 1);
}
