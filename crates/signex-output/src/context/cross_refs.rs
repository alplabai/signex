//! Off-sheet port cross references (#1273) for an export scope: beside each
//! Global label, the page and zone of every other page its net continues on.
//!
//! Which labels are partners comes from the stitched project's net index
//! (`signex_net::NetIndex::port_cross_refs`); this module names each
//! partner's page and frame zone, keyed by the printed page (file and
//! placement). The canvas reads the same table. Rules: docs/PDF_EXPORT.md,
//! "Cross references".

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;

use signex_net::{NetIndex, ProjectGraph, SheetKey, SheetNumbering};
use signex_types::schematic::{Point, SchematicSheet};

use crate::template::{Template, TemplateId, load_builtin, zone_at};
use crate::{CrossRefTarget, PortCrossRefs};

/// The frame template each sheet draws with (#3510). The canvas, the cross
/// references, the PDF and the print preview all ask it, so they never
/// disagree.
pub trait FrameTemplates {
    /// The template `sheet` draws its frame and title block with.
    fn for_sheet(&self, sheet: &SchematicSheet) -> Cow<'_, Template>;
}

/// The built-in templates alone, with no user template: the template a
/// sheet's `page_template` names when it is a built-in, else
/// [`Template::standard`], also for an id nothing has.
#[derive(Debug, Clone, Copy, Default)]
pub struct BuiltinTemplates;

impl FrameTemplates for BuiltinTemplates {
    fn for_sheet(&self, sheet: &SchematicSheet) -> Cow<'_, Template> {
        let builtin = sheet
            .page_template
            .as_deref()
            .and_then(|id| load_builtin(&TemplateId::from(id)));
        Cow::Owned(builtin.unwrap_or_else(Template::standard))
    }
}

/// The cross references of every page of `project`, keyed by the file each
/// sheet was assembled from (`paths`) and numbered by `numbering`, the
/// project numbering the export prints. A label whose net stays on its page
/// is left out. A partner's zone is read on the frame of its sheet's
/// template in `templates` (#3510).
pub fn project_cross_refs(
    project: &ProjectGraph<'_>,
    paths: &HashMap<SheetKey, PathBuf>,
    index: &NetIndex,
    numbering: &SheetNumbering,
    templates: &dyn FrameTemplates,
) -> PortCrossRefs {
    let mut out = PortCrossRefs::default();
    for port in index.port_cross_refs(numbering) {
        if port.partners.is_empty() {
            continue;
        }
        let Some(path) = paths.get(&port.sheet) else {
            continue;
        };
        let targets = port
            .partners
            .iter()
            .map(|partner| CrossRefTarget {
                page: partner.page,
                zone: project
                    .sheets
                    .get(&partner.sheet)
                    .and_then(|sheet| zone_of(sheet, templates, partner.at)),
                x_mm: partner.at.x,
                y_mm: partner.at.y,
            })
            .collect();
        out.push(path, &port.occurrence, port.label, targets);
    }
    out
}

/// The frame zone `at` lies in on `sheet`, with the frame the canvas draws
/// for it from its template; `None` when the sheet shows no zones.
pub fn zone_of(
    sheet: &SchematicSheet,
    templates: &dyn FrameTemplates,
    at: Point,
) -> Option<String> {
    let (width, height) = sheet.paper_mm();
    let (frame, _) = templates.for_sheet(sheet).sheet_frame(&sheet.frame);
    zone_at(width, height, &frame, at.x, at.y)
}
