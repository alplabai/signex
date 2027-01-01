//! Off-sheet port cross references (#1273): beside each Global label, the
//! page and zone of every other page its net continues on.
//!
//! Which labels are partners comes from the stitched project's net index
//! (`signex_net::NetIndex::port_cross_refs`), built with the index off the
//! UI thread; this module names each partner's page and frame zone, keyed by
//! the printed page (file and placement), and lays the marks out for the
//! canvas. The PDF export reads the same table (`menu::export`). Rules:
//! docs/PDF_EXPORT.md, "Cross references".

use std::path::Path;

use signex_output::cross_ref::{CrossRefMark, PageCrossRefs};
use signex_output::template::FramePrimitive;
use signex_types::schematic::{Label, SchematicSheet};

use crate::app::Signex;
use crate::schematic_runtime::label::canvas_flag;
// The cross references of every page of a project, and the frame zone of a
// point, shared with the export scope builder; a `TemplateSet` is the
// templates they read the frames on (#3510).
pub(crate) use signex_output::context::project_cross_refs;
#[cfg(test)]
pub(crate) use signex_output::context::zone_of;

impl Signex {
    /// The cross-reference marks of the schematic at `path`, as frame text for
    /// the canvas, from the newest index its project has (an older one stays
    /// drawn until the rebuild an edit asked for lands). Empty for a sheet in
    /// no project or with no Global label that leaves its page.
    pub(crate) fn cross_ref_frame_text(&self, path: &Path) -> Vec<FramePrimitive> {
        let document_state = &self.document_state;
        let (Some(engine), Some(project)) = (
            document_state.engines.get(path),
            document_state.document_project(path),
        ) else {
            return Vec::new();
        };
        let Some(data) = self.document_view.net_nav.index.latest(project.id) else {
            return Vec::new();
        };
        let placement = self.document_view.tab_placements.get(path);
        let Some(page) = data.cross_refs.for_page(path, placement) else {
            return Vec::new();
        };
        canvas_marks(engine.document(), page)
            .iter()
            .map(CrossRefMark::frame_text)
            .collect()
    }
}

/// The marks of `page` on `sheet` as the canvas draws them: past the flag the
/// canvas draws, measured in the label's installed family (#4403 review); an
/// export places its marks past the printed flag instead.
fn canvas_marks(sheet: &SchematicSheet, page: &PageCrossRefs) -> Vec<CrossRefMark> {
    let flag_of = |label: &Label, _: Option<&str>| canvas_flag(sheet, label);
    signex_output::cross_ref::lower_cross_refs_with(sheet, page, &flag_of)
}

#[cfg(test)]
mod tests;
