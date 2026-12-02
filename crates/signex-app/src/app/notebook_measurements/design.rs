//! The part values a stale mark is judged against: every placed part's
//! designator and value, as the schematic holds them now. Captured in
//! `update` (the open sheets, with their unsaved edits), assembled off the
//! UI thread with the sheets that are not open read from disk.

use std::path::{Path, PathBuf};

use signex_notebook::attachment::DesignValues;
use signex_notebook::export::DesignNames;

use crate::app::CaseFold;
use crate::app::project_sheets::{self, OpenSheets};
use crate::app::state::LoadedProject;
use crate::app::state::project_case::fold_of;

/// What the design's part values are read from.
pub(crate) struct DesignInputs {
    open: OpenSheets,
    pages: Vec<PathBuf>,
    root: PathBuf,
    fold: CaseFold,
    project_dir: PathBuf,
    /// For a headless or agent run, the project folder a sheet that is not
    /// open is read from disk only inside (#3080).
    confine: Option<PathBuf>,
}

impl DesignInputs {
    /// The inputs of `project`, with the open sheets `open`. `None` when
    /// the project has no sheet to start from.
    pub(crate) fn of(project: &LoadedProject, open: OpenSheets) -> Option<Self> {
        let pages = project_sheets::project_pages(Some(project));
        let root =
            project_sheets::project_root_sheet_path(project).or_else(|| pages.first().cloned())?;
        Some(Self {
            open,
            pages,
            root,
            fold: fold_of(Some(project)),
            project_dir: project.dir().to_path_buf(),
            confine: None,
        })
    }

    /// These inputs reading a sheet from disk only as
    /// `document_ids::confined_read_in` allows under `confine`: one that is
    /// not is unreadable, and then no value or name is known (#3080).
    pub(crate) fn confined(self, confine: Option<PathBuf>) -> Self {
        Self { confine, ..self }
    }

    /// The project's sheets, open ones with their unsaved edits.
    fn assemble(&self) -> project_sheets::ProjectSheetSet {
        let confine = self.confine.as_deref();
        let guard = |path: &Path| crate::app::document_ids::confined_read_in(confine, path);
        // A sheet the person opened through a link out is not taken either.
        let open = crate::app::document_ids::open_sheets_inside(&self.open, confine);
        project_sheets::assemble_project_sheets_guarded_from(
            &open,
            &self.pages,
            &self.root,
            self.fold,
            &guard,
        )
    }

    /// The part values of the design, under the designator each placement
    /// gives its part (`R1_A`, `R1_B` for a sheet placed twice), as the
    /// notebook names them (#3019). Empty when a sheet could not be read or
    /// is missing: a part there would wrongly read as changed or gone. Empty
    /// too when the design cannot be stitched (#3082).
    pub(crate) fn values(&self) -> DesignValues {
        let set = self.assemble();
        if !set.unreadable.is_empty() || !set.absent.is_empty() {
            return DesignValues::new();
        }
        placed_values_of(crate::app::design_read::DesignGraph::read(
            &set,
            &self.project_dir,
        ))
    }

    /// The designators, pins and nets of the design, read whole from the
    /// project in `project_dir` (the open sheets with their unsaved edits):
    /// what the PDF export's stale check reads (mockup row 202). `None`
    /// when a sheet could not be read or is missing, or the design cannot
    /// be stitched: then nothing is known to be gone. Blocking.
    pub(crate) fn names(&self, project_dir: &Path) -> Option<DesignNames> {
        let set = self.assemble();
        if !set.unreadable.is_empty() || !set.absent.is_empty() {
            return None;
        }
        let design = crate::app::notebook_references::read_design(&set, project_dir)?;
        let components = design
            .parts()
            .iter()
            .map(|part| part.designator.clone())
            .collect();
        let pins = design
            .parts()
            .iter()
            .flat_map(|part| {
                part.pins.iter().flat_map(move |pin| {
                    let by_number = format!("{}.{}", part.designator, pin.number);
                    let by_name =
                        (!pin.name.is_empty()).then(|| format!("{}.{}", part.designator, pin.name));
                    std::iter::once(by_number).chain(by_name)
                })
            })
            .collect();
        let nets = design.nets().iter().map(|net| net.name.clone()).collect();
        Some(DesignNames {
            components: Some(components),
            pins: Some(pins),
            nets: Some(nets),
        })
    }
}

/// The part values of the design `read`, under each placement's
/// designator. A design that could not be stitched gives none: bare
/// designators (`R1` for `R1_A` and `R1_B`) would let Mark still valid
/// write a `taken-with` without the reused sheet's instances, so it refuses
/// instead (#3082).
pub(crate) fn placed_values_of(
    read: Result<crate::app::design_read::DesignGraph, String>,
) -> DesignValues {
    let Ok(graph) = read else {
        return DesignValues::new();
    };
    let placed = graph.placed();
    let names: Vec<String> = placed
        .iter()
        .map(|(_, _, path)| path.display().to_string())
        .collect();
    let sheets: Vec<signex_notebook::PlacedSheet<'_>> = placed
        .iter()
        .zip(&names)
        .map(
            |((placement, sheet, _), file)| signex_notebook::PlacedSheet {
                file,
                placement,
                sheet,
            },
        )
        .collect();
    signex_notebook::placed_values(&sheets)
}
