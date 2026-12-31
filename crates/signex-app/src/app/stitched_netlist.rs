//! The stitched project netlist of the project that owns a document.
//!
//! Same sheet set, graph and roots the export derives its netlist from
//! (`menu::export::build_scope`): open tabs supply their live content and
//! every other sheet the hierarchy or the project list reaches is read from
//! disk. A consumer that must agree with the exported connectivity (the
//! net-class styling of the canvas) calls this instead of resolving a net on
//! one sheet alone.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, Weak};

use signex_types::net::Netlist;
use signex_types::project::ChannelNaming;

use super::project_sheets::{
    AssembledGraph, OpenSheets, ProjectSheetSet, project_graph_quiet, project_graph_with,
    stitch_issue_message,
};
use super::sheet_templates::TemplateSet;
use super::state::ProjectId;
use super::state::net_class_styles::ProjectKey;
use super::state::scope::CaseFold;

/// A stitched netlist and what went wrong while assembling it.
pub(crate) struct Stitched {
    /// `None` when the root sheet never assembled, so there is no
    /// connectivity to answer with.
    pub(crate) netlist: Option<Netlist>,
    /// One line per unreadable sheet and stitch issue, as the Messages panel
    /// shows them for the project netlist the canvas and ERC read.
    pub(crate) warnings: Vec<String>,
    /// What sits on each net, when the caller asked for it
    /// ([`stitched_index_from`]); `None` otherwise.
    pub(crate) index: Option<signex_net::NetIndex>,
    /// The file each sheet key of `index` was assembled from.
    pub(crate) sheet_paths: HashMap<signex_net::SheetKey, PathBuf>,
    /// The off-sheet cross references of the Global labels (#1273), with
    /// `index`; empty otherwise.
    pub(crate) cross_refs: signex_output::PortCrossRefs,
}

impl Stitched {
    fn without_netlist(warnings: Vec<String>) -> Self {
        Self {
            netlist: None,
            warnings,
            index: None,
            sheet_paths: HashMap::new(),
            cross_refs: signex_output::PortCrossRefs::default(),
        }
    }
}

/// The project netlist rooted at `root`, without the net index. Test seam for
/// the cases that read only the netlist.
#[cfg(test)]
pub(crate) fn stitched_project_netlist_from(
    open: &OpenSheets,
    pages: &[PathBuf],
    root: &Path,
    fold: CaseFold,
    project_dir: Option<PathBuf>,
) -> Stitched {
    let set = super::project_sheets::assemble_project_sheets_from(open, pages, root, fold);
    netlist_of_set(&set, project_dir, &ChannelNaming::default())
}

/// The project netlist rooted at `root` and an index of what sits on each net
/// (navigation, highlight, hover), over a snapshot of the open sheets, so it
/// can run on a blocking thread (it must not run inside `update`): only the
/// sheets absent from `open` are read from disk. `project_name` picks the
/// manual page numbers the cross references print, `templates` the frames
/// their zones are read on.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stitched_index_from(
    open: &OpenSheets,
    pages: &[PathBuf],
    root: &Path,
    fold: CaseFold,
    project_dir: Option<PathBuf>,
    naming: &ChannelNaming,
    project_name: &str,
    templates: &TemplateSet,
) -> Stitched {
    let set = super::project_sheets::assemble_project_sheets_from(open, pages, root, fold);
    stitch_set(
        &set,
        project_dir,
        Some((project_name, templates)),
        naming,
        project_graph_with,
    )
}

/// One project's stitch, computed by whichever of the net-class style job and
/// the net index job runs first; the other waits for it and reads the same
/// answer, so one connectivity commit stitches a project once.
pub(crate) type StitchSlot = Arc<OnceLock<Stitched>>;

/// The slot each project's in-flight jobs share, by the key they resolve.
/// Holds the slot weakly: it lives as long as a job holds it, so a request
/// made after both finished stitches again and reads current disk content.
/// Sharing therefore needs both jobs planned before either finishes: the net
/// index job is planned on demand (hover, highlight, jump), the style job
/// after each commit, and a job planned after the other finished stitches
/// again. Entries whose jobs are gone are dropped on the next claim.
#[derive(Default)]
pub struct StitchShare {
    slots: HashMap<ProjectId, (ProjectKey, Weak<OnceLock<Stitched>>)>,
}

impl StitchShare {
    /// The files of `project` changed: a job planned from now on shares no
    /// stitch with one that may have read them before.
    pub(crate) fn forget(&mut self, project: ProjectId) {
        self.slots.remove(&project);
    }

    /// The slot for `project` at `key`: the live one when a job already holds
    /// it, else a new empty one.
    pub(crate) fn claim(&mut self, project: ProjectId, key: &ProjectKey) -> StitchSlot {
        self.slots.retain(|_, (_, weak)| weak.strong_count() > 0);
        if let Some((held, weak)) = self.slots.get(&project)
            && held == key
            && let Some(slot) = weak.upgrade()
        {
            return slot;
        }
        let slot = StitchSlot::default();
        self.slots
            .insert(project, (key.clone(), Arc::downgrade(&slot)));
        slot
    }
}

/// The Messages line for a sheet that exists but would not read or parse. The
/// panel keeps only the first ~157 bytes and a parser error can be long, so
/// the file name comes right after a short reason and the full path last.
fn unreadable_message(path: &Path, why: &str) -> String {
    format!(
        "Netlist: {} {why}; net-class styles missing: '{}'",
        path.file_name().unwrap_or_default().to_string_lossy(),
        path.display()
    )
}

/// The stitched netlist of an already assembled sheet set, so a caller that
/// needs the set for other things reads the disk once.
pub(crate) fn netlist_of_set(
    set: &ProjectSheetSet,
    project_dir: Option<PathBuf>,
    naming: &ChannelNaming,
) -> Stitched {
    stitch_set(set, project_dir, None, naming, project_graph_with)
}

/// [`netlist_of_set`] for a check that only asks (#2549): a refused child
/// reference raises no Messages line, the style job already reports it.
pub(crate) fn netlist_of_set_quiet(
    set: &ProjectSheetSet,
    project_dir: Option<PathBuf>,
    naming: &ChannelNaming,
) -> Stitched {
    stitch_set(set, project_dir, None, naming, project_graph_quiet)
}

/// How the sheet graph is assembled: logging refused child references or not.
type AssembleGraph = fn(
    &HashMap<PathBuf, signex_types::schematic::SchematicSheet>,
    Option<&Path>,
    Option<&Path>,
    CaseFold,
) -> AssembledGraph;

#[cfg(test)]
thread_local! {
    /// How many project stitches this test thread ran.
    pub(crate) static STITCH_RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `index_for` is the project's name and the frame templates when the net
/// index and the cross references are wanted, `None` for the netlist alone.
fn stitch_set(
    set: &ProjectSheetSet,
    project_dir: Option<PathBuf>,
    index_for: Option<(&str, &TemplateSet)>,
    naming: &ChannelNaming,
    assemble: AssembleGraph,
) -> Stitched {
    #[cfg(test)]
    STITCH_RUNS.with(|runs| runs.set(runs.get() + 1));
    let mut warnings: Vec<String> = set
        .unreadable
        .iter()
        .map(|(path, why)| unreadable_message(path, why))
        .collect();
    let Some(root_path) = set.root.clone() else {
        return Stitched::without_netlist(warnings);
    };
    let base_dir: Option<PathBuf> = project_dir.or_else(|| root_path.parent().map(PathBuf::from));
    let fold = set.fold;
    let graph = assemble(&set.sheets, base_dir.as_deref(), Some(&root_path), fold);
    let root_key = super::project_sheets::sheet_key_with(&root_path, base_dir.as_deref(), fold);
    if !graph.sheets.contains_key(&root_key) {
        warnings.extend(graph.issues.iter().map(stitch_issue_message));
        warnings.push(format!(
            "Netlist: {} is not part of the assembled project; net-class styles not \
             refreshed: '{}'",
            root_path.file_name().unwrap_or_default().to_string_lossy(),
            root_path.display()
        ));
        return Stitched::without_netlist(warnings);
    }
    let roots =
        super::project_sheets::project_roots(root_key, set, &graph, base_dir.as_deref(), fold);
    let project = signex_net::ProjectGraph {
        sheets: &graph.sheets,
        resolved: &graph.resolved,
        roots: &roots,
    };
    let (result, index) = if index_for.is_some() {
        let (result, index) = signex_net::build_project_netlist_indexed_named(&project, naming);
        (result, Some(index))
    } else {
        (
            signex_net::build_project_netlist_named(&project, naming),
            None,
        )
    };
    let cross_refs = match (&index, index_for) {
        (Some(index), Some((project_name, templates))) => {
            let (numbering, _) = signex_net::sheet_numbering(&project, project_name);
            let paths = &graph.paths;
            super::cross_refs::project_cross_refs(&project, paths, index, &numbering, templates)
        }
        _ => signex_output::PortCrossRefs::default(),
    };
    warnings.extend(graph.issues.iter().map(stitch_issue_message));
    warnings.extend(result.issues.iter().map(stitch_issue_message));
    Stitched {
        netlist: Some(result.netlist),
        warnings,
        sheet_paths: if index.is_some() {
            graph.paths
        } else {
            HashMap::new()
        },
        index,
        cross_refs,
    }
}

/// Test seam: the netlist of the project of the active document, planned like
/// the net-class job does (declared root, open tabs live, no extra pages).
#[cfg(test)]
pub(crate) fn stitched_for_active_project(document: &super::state::DocumentState) -> Stitched {
    let root = super::project_sheets::resolve_netlist_root(document).expect("an active document");
    let project = document.active_document_project();
    let fold = super::state::project_case::fold_of(project);
    let project_dir = project.map(|p| p.dir().to_path_buf());
    stitched_project_netlist_from(
        &super::project_sheets::open_sheets_snapshot(document),
        &[],
        &root,
        fold,
        project_dir,
    )
}

#[cfg(test)]
mod tests;
