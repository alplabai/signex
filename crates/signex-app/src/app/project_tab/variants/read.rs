//! The Variants section's parts read (#1293): every sheet of the project
//! (open ones from memory with their unsaved edits, closed ones from disk),
//! each child once per placement as the BOM counts it, turned into the parts
//! by variants matrix by `signex_output::variant_matrix`. Off the UI thread;
//! the result lands as `ProjectTabMsg::VariantPartsRead`.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_output::{ExportContext, MatrixChannels, ProjectMetadata, VariantMatrix};

use super::super::ProjectTabMsg;
use super::super::general::tab_message;
use super::PartsReadError;
use crate::app::agent::{RunFolders, assemble_project_sheets_for_run, sheet_outside_run};
use crate::app::handlers::menu::export::export_metadata_with;
use crate::app::handlers::menu::export::placements::{
    netlist_placements, stamp_channel_designators,
};
use crate::app::project_sheets::{
    OpenSheets, open_sheets_snapshot, project_graph_quiet, project_pages, project_root_sheet_path,
    project_roots, sheet_key_with,
};
use crate::app::saved_channel_naming::SavedChannelNaming;
use crate::app::state::scope::CaseFold;
use crate::app::state::{LoadedProject, ProjectId};
use crate::app::{Message, Signex};

/// What a parts read depends on besides the sheets' content: a project edit
/// that changes any of it makes the read not current, while a variant
/// setting edit (Set as default, a fit pick, an override) leaves it current
/// (#3135). Everything the read takes from the project is here.
#[derive(Debug, Clone, PartialEq)]
pub struct PartsReadInputs {
    parameters: BTreeMap<String, String>,
    name: String,
    pages: Vec<PathBuf>,
    root: Option<PathBuf>,
    naming: SavedChannelNaming,
    /// What a value's `active_variant` evaluates to (the read's metadata):
    /// switching the active variant makes the read not current.
    active_variant: Option<String>,
    /// How the read folds sheet names: a case-probe answer that changes it
    /// makes the read not current.
    fold: CaseFold,
}

impl PartsReadInputs {
    /// The inputs `project` gives a parts read now.
    pub(super) fn of(project: &LoadedProject) -> Self {
        let metadata = export_metadata_with(Some(project), &HashMap::new());
        Self {
            parameters: project.data.parameters.clone(),
            name: project.data.name.clone(),
            pages: project_pages(Some(project)),
            root: project_root_sheet_path(project),
            naming: SavedChannelNaming::of(&project.data),
            active_variant: metadata.custom_fields.get("active_variant").cloned(),
            fold: crate::app::state::project_case::fold_of(Some(project)),
        }
    }
}

/// What the read needs, captured from memory.
struct PartsRead {
    open: OpenSheets,
    pages: Vec<PathBuf>,
    root: Option<PathBuf>,
    dir: PathBuf,
    fold: CaseFold,
    variants: Vec<String>,
    /// The project's parameters and the document facts (clock, file times),
    /// so a value evaluates on its sheet as the BOM evaluates it (#1986).
    metadata: ProjectMetadata,
    /// The project's saved channel naming.
    naming: SavedChannelNaming,
    /// For a command client of a headless run, its folders: no sheet
    /// outside them is read.
    run: Option<RunFolders>,
}

/// A parts read made now, and the first project sheet it left out because
/// it is outside a headless run's folders, with why. A write that sets
/// parts the read may not list (every channel's copy, Duplicate's sheet
/// fits) is refused whole with that reason.
pub(in crate::app::project_tab) struct PartsReadNow {
    pub(in crate::app::project_tab) matrix: VariantMatrix,
    /// `None` when no sheet was left out, and always in the window or an
    /// attached run.
    pub(in crate::app::project_tab) outside: Option<String>,
}

impl Signex {
    /// Read the project's parts for the Variant Manager. Without `force`,
    /// only while its tab is open and when the last read no longer holds
    /// (another sheet content count, other variant names or other project
    /// inputs). A closed project reads nothing.
    pub(in crate::app::project_tab) fn read_variant_parts(
        &mut self,
        project_id: ProjectId,
        force: bool,
    ) -> Task<Message> {
        read_variant_parts(self, project_id, force)
    }

    /// A parts read landed: keep it when it is the newest one started. A
    /// read for a project closed since is dropped. The board in view decides
    /// its parts on closed sheets from it (#3377).
    pub(in crate::app::project_tab) fn install_variant_parts(
        &mut self,
        project_id: ProjectId,
        generation: u64,
        epoch: u64,
        parts: Arc<Result<VariantMatrix, PartsReadError>>,
    ) {
        install_variant_parts(self, project_id, generation, epoch, parts)
    }

    /// The project's parts as the Variant Manager reads them, read now: the
    /// headless variant edits (#3038) name a part as the matrix lists it.
    /// Blocking, as the other catalog queries over the project's sheets.
    pub(in crate::app::project_tab) fn read_variant_parts_now(
        &self,
        project: &crate::app::state::LoadedProject,
    ) -> Result<PartsReadNow, PartsReadError> {
        // A command client of a headless run reads no sheet outside its
        // folders.
        let read = PartsRead {
            run: self.run_folders().cloned(),
            ..self.parts_read_of(project)
        };
        read_parts_now(read)
    }

    /// What a parts read of `project` needs, captured from memory.
    fn parts_read_of(&self, project: &crate::app::state::LoadedProject) -> PartsRead {
        parts_read_of(self, project)
    }
}

fn read_variant_parts(app: &mut Signex, project_id: ProjectId, force: bool) -> Task<Message> {
    let epoch = app.document_state.sheet_content_epoch;
    let shown = app.variant_manager_is_open(project_id);
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return Task::none();
    };
    let current = app
        .document_view
        .project_tabs
        .get(&project_id)
        .is_none_or(|tab| {
            !shown
                || tab.variant_parts.as_deref().is_some_and(|parts| {
                    parts
                        .as_ref()
                        .is_ok_and(|matrix| super::read_holds(tab, matrix, project, epoch))
                })
        });
    if current && !force {
        return Task::none();
    }
    let inputs = PartsReadInputs::of(project);
    let read = app.parts_read_of(project);
    let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) else {
        return Task::none();
    };
    tab.variant_parts_inputs = Some(inputs);
    tab.variant_parts_generation += 1;
    tab.variant_parts_reading = true;
    let generation = tab.variant_parts_generation;
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || read_parts(read))
                .await
                .map_err(|error| PartsReadError::Interrupted(error.to_string()))
                .and_then(|parts| parts)
        },
        move |parts| {
            tab_message(ProjectTabMsg::VariantPartsRead {
                project_id,
                generation,
                epoch,
                parts: Arc::new(parts),
            })
        },
    )
}

fn install_variant_parts(
    app: &mut Signex,
    project_id: ProjectId,
    generation: u64,
    epoch: u64,
    parts: Arc<Result<VariantMatrix, PartsReadError>>,
) {
    let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) else {
        return;
    };
    if tab.variant_parts_generation != generation {
        return;
    }
    tab.variant_parts = Some(parts);
    tab.variant_parts_epoch = epoch;
    tab.variant_parts_reading = false;
    app.refresh_board_not_fitted();
}

fn parts_read_of(app: &Signex, project: &crate::app::state::LoadedProject) -> PartsRead {
    let mut metadata = export_metadata_with(Some(project), &HashMap::new());
    // The clock and file times the computed tokens print, as the BOM
    // export reads them.
    metadata.document_facts = app.document_state.times.facts();
    PartsRead {
        open: open_sheets_snapshot(&app.document_state),
        pages: project_pages(Some(project)),
        root: project_root_sheet_path(project),
        dir: project.dir().to_path_buf(),
        fold: crate::app::state::project_case::fold_of(Some(project)),
        variants: project.data.variant_definitions.clone(),
        metadata,
        naming: SavedChannelNaming::of(&project.data),
        run: None,
    }
}

/// The matrix of the project's parts. Blocking: reads closed sheets.
/// Refused when the project has no root sheet or it could not be read.
fn read_parts(read: PartsRead) -> Result<VariantMatrix, PartsReadError> {
    read_parts_now(read).map(|read| read.matrix)
}

/// [`read_parts`] with the sheet a headless run's read left out.
fn read_parts_now(read: PartsRead) -> Result<PartsReadNow, PartsReadError> {
    let Some(root) = read.root else {
        return Err(PartsReadError::NoRootSheet);
    };
    let run = read.run.as_ref();
    let set = assemble_project_sheets_for_run(&read.open, &read.pages, &root, read.fold, run);
    let outside = run.and_then(|run| sheet_outside_run(&set, run));
    let dir = Some(read.dir.as_path());
    let graph = project_graph_quiet(&set.sheets, dir, Some(root.as_path()), set.fold);
    let root_key = sheet_key_with(&root, dir, set.fold);
    if !graph.sheets.contains_key(&root_key) {
        return Err(PartsReadError::RootUnreadable(root.clone()));
    }
    let roots = project_roots(root_key, &set, &graph, dir, set.fold);
    let walk = signex_net::ProjectGraph {
        sheets: &graph.sheets,
        resolved: &graph.resolved,
        roots: &roots,
    };
    let naming = read
        .naming
        .for_design(&walk)
        .map_err(|_| PartsReadError::ChannelNamingUnreadable)?;
    let occurrences = signex_net::project_occurrences(&walk);
    let channels = signex_net::ChannelDesignators::of_project(&walk, naming);
    let mut keyed: Vec<_> = graph.sheets.into_iter().collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    let keys: Vec<_> = keyed.iter().map(|(key, _)| key.clone()).collect();
    let placements = netlist_placements(&keys, occurrences);
    let mut netlist_sheets: Vec<_> = keyed.into_iter().map(|(_, sheet)| sheet).collect();
    stamp_channel_designators(&mut netlist_sheets, &placements, &channels);
    let ctx = ExportContext {
        sheets: Vec::new(),
        metadata: read.metadata,
        netlist: None,
        netlist_placements: placements,
        netlist_sheets,
        current_sheet: None,
    };
    let matrix = signex_output::variant_matrix_in_channels(
        &ctx,
        &read.variants,
        &matrix_channels(&channels),
    );
    Ok(PartsReadNow { matrix, outside })
}

/// The walk's channel placements as the matrix reads them. A channel inside
/// another is named by its channels, outermost first (`A1/CH2`).
fn matrix_channels(channels: &signex_net::ChannelDesignators) -> MatrixChannels {
    let mut out = MatrixChannels::default();
    for (path, logical, inside) in channels.channel_placements() {
        let name = inside
            .iter()
            .map(|channel| channel.name.as_str())
            .collect::<Vec<_>>()
            .join("/");
        out.insert(path.clone(), logical.clone(), name);
    }
    out
}
