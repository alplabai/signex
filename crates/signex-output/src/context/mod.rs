//! The export context every exporter reads ([`ExportContext`]), built from
//! plain data: the parsed project (or none, for loose documents), the
//! assembled `path → sheet` set and the sheet the user is looking at (#1304).
//!
//! The GUI and a headless reader both call [`build`], so they write the same
//! files. No IO: the caller reads the project and the sheets (through
//! `signex_net::assemble`) and hands them in; what goes wrong comes back in
//! [`ContextIssues`] for the caller to report.
//!
//! The issues are handed back rather than acted on here, because severity is
//! a per-deliverable policy, not a property of the scope: the `.net` file is
//! machine-consumed and refuses on a hole, the PDF is human-consumed and
//! degrades loudly.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_net::assemble::{project_graph, project_roots, sheet_key_with};
use signex_net::{ChannelDesignators, ProjectGraph};
use signex_types::net::{Netlist, SheetPlacement};
use signex_types::path_key::{CaseFold, fold_key};
use signex_types::project::{ChannelNaming, ProjectData};
use signex_types::schematic::SchematicSheet;

use crate::{DocumentFacts, ExportContext, SheetSnapshot};

mod cross_refs;
mod issues;
mod metadata;
mod numbering;
mod pages;
mod printed_variant;

pub use cross_refs::{BuiltinTemplates, FrameTemplates, project_cross_refs, zone_of};
pub use issues::{
    ContextIssues, ScopeWalk, erc_unchecked_lines, issue_messages, netlist_is_incomplete,
    shared_reference_refusal, stitch_issue_message,
};
pub use metadata::{apply_printed_variant, export_metadata};
pub use numbering::ScopeNumbering;
pub use pages::{netlist_placements, stamp_channel_designators};
pub use printed_variant::{UnknownVariant, printed_variant_name};

#[cfg(test)]
mod erc_lines_tests;
#[cfg(test)]
mod tests;

/// The project that owns the exported document.
#[derive(Clone, Copy)]
pub struct ProjectInput<'a> {
    /// The parsed `.snxprj`.
    pub data: &'a ProjectData,
    /// The directory holding the `.snxprj`: every sheet key is relative to it.
    pub dir: &'a Path,
    /// The declared pages' absolute paths, one per `data.sheets` entry.
    pub pages: &'a [PathBuf],
}

/// Everything [`build`] reads.
pub struct ContextInput<'a> {
    /// The owning project; `None` for a loose document.
    pub project: Option<ProjectInput<'a>>,
    /// A loose document's printed pages (read when `project` is `None`).
    pub loose_pages: Vec<SheetSnapshot>,
    /// The assembled sheets: the declared pages plus everything reachable
    /// from them and from the root down `child_sheets`.
    pub sheets: &'a HashMap<PathBuf, SchematicSheet>,
    /// The sheet the netlist is rooted at; `None` derives no netlist.
    pub root: Option<&'a Path>,
    /// Declared pages the root's hierarchy does not reach (#430).
    pub pages_outside_the_hierarchy: &'a [PathBuf],
    /// Sheets that exist but could not be read: `(path, why)`.
    pub unreadable: &'a [(PathBuf, String)],
    /// The project's path rules (#694); every key built here uses it.
    pub fold: CaseFold,
    /// The sheet the user is looking at, for "Current page".
    pub current: &'a Path,
    /// The current sheet's own title block, laid over the project's values.
    pub title_block: &'a HashMap<String, String>,
    /// The clock and file times the computed tokens print.
    pub document_facts: DocumentFacts,
    /// The frame templates the cross-reference zones are read on (#3510).
    pub templates: &'a dyn FrameTemplates,
}

/// The netlist derived for a scope, with the sheets it was derived from.
struct Derived {
    netlist: Netlist,
    sheets: Vec<SchematicSheet>,
    placements: Vec<SheetPlacement>,
}

/// The export's page set, metadata and project netlist, alongside what went
/// wrong while deriving that netlist.
///
/// Printed pages follow the hierarchy the netlist was derived from: a sheet
/// reached once prints as that placement, one reached N times prints N page
/// copies (#829), numbered by the project (#1081). Without a derived
/// hierarchy the pages print as they are.
pub fn build(mut input: ContextInput<'_>) -> (ExportContext, ContextIssues) {
    let mut issues = ContextIssues::default();
    let loose_pages = std::mem::take(&mut input.loose_pages);
    let pages = match &input.project {
        Some(project) => pages::owned_pages(
            project.data,
            project.pages,
            input.sheets,
            &mut issues.skipped_pages,
        ),
        None => loose_pages,
    };
    let data = input.project.map(|project| project.data);
    let mut metadata = export_metadata(data, input.title_block);
    metadata.document_facts = std::mem::take(&mut input.document_facts);
    // The current sheet's page, matched under the project's case rules
    // (#694): `A.snxsch` and `a.snxsch` are one file on a case-insensitive
    // volume, but `ExportContext` compares paths exactly. Hand it the page's
    // own spelling.
    let active_key = fold_key(input.current, input.fold);
    let current_sheet = pages
        .iter()
        .find(|s| fold_key(&s.path, input.fold) == active_key)
        .map_or_else(|| input.current.to_path_buf(), |s| s.path.clone());

    let derived = input
        .root
        .and_then(|root| derive(&input, root, &mut issues));
    let sheets = match &issues.walk.keying {
        Some((base_dir, fold)) => {
            let copies = pages::page_copies(
                pages,
                &issues.walk.occurrences,
                base_dir.as_deref(),
                *fold,
                &issues.walk.channels,
            );
            match &issues.sheet_numbering {
                Some(numbering) => numbering.numbered_pages(copies),
                None => copies,
            }
        }
        None => pages,
    };
    let (netlist, netlist_sheets, netlist_placements) = match derived {
        Some(d) => (Some(d.netlist), d.sheets, d.placements),
        None => (None, Vec::new(), Vec::new()),
    };
    let mut ctx = ExportContext {
        sheets,
        metadata,
        netlist,
        netlist_sheets,
        netlist_placements,
        current_sheet: Some(current_sheet),
    };
    // Every output prints references as the project's standard shows them.
    ctx.show_references_for(data.and_then(ProjectData::designator_standard));
    (ctx, issues)
}

/// Derive the authoritative project netlist off the assembled sheet set, so
/// the netlist exporter reads the contract instead of re-deriving
/// connectivity (ADR-0002 D7). The graph is keyed by resolved path, per
/// parent (ADR-0002 D8, #466), not by the bare `ChildSheet.filename` string.
/// `None` when the root never assembled; `issues` then says so.
fn derive(input: &ContextInput<'_>, root: &Path, issues: &mut ContextIssues) -> Option<Derived> {
    // A declared page that exists and was read but that nothing
    // hierarchically references is stitched in below as its own independent
    // top-level page (#430), so it is only a genuine shortfall here when it
    // could not be loaded at all. A page that exists but will not parse is
    // reported as `unreadable`, so it must not also be reported as missing.
    let unreadable: HashSet<&PathBuf> = input.unreadable.iter().map(|(path, _)| path).collect();
    for path in input.pages_outside_the_hierarchy {
        if !unreadable.contains(path) && !input.sheets.contains_key(path) {
            issues.missing_pages.push(path.clone());
        }
    }
    issues.unreadable = input.unreadable.to_vec();
    let base_dir = input
        .project
        .map(|project| project.dir.to_path_buf())
        .or_else(|| root.parent().map(PathBuf::from));
    let fold = input.fold;
    let refused = &mut issues.refused_references;
    let graph = project_graph(input.sheets, base_dir.as_deref(), Some(root), fold, |r| {
        refused.push(r.clone());
    });
    let root_key = sheet_key_with(root, base_dir.as_deref(), fold);
    if !graph.sheets.contains_key(&root_key) {
        // The root is exempt from losing a SheetKey collision (#536), so
        // reaching here means it was never loaded at all — absent, or
        // present and unparseable. There is no netlist to derive, but the
        // user still has to be told.
        issues.stitch.extend(graph.issues);
        issues.root_not_assembled = Some(root.to_path_buf());
        return None;
    }
    // Root + every declared page its hierarchy never reaches (#430): a flat
    // multi-page project stitches into one netlist only if each page is
    // named as a root of its own.
    let roots = project_roots(
        root_key,
        input.pages_outside_the_hierarchy,
        &graph,
        base_dir.as_deref(),
        fold,
    );
    let project = ProjectGraph {
        sheets: &graph.sheets,
        resolved: &graph.resolved,
        roots: &roots,
    };
    let (saved, saved_is_unreadable) = match input.project {
        Some(owner) => (
            owner.data.schematic_design.channel_naming.clone(),
            owner.data.has_unreadable_schematic_design(),
        ),
        None => (ChannelNaming::default(), false),
    };
    let default_naming = ChannelNaming::default();
    let naming = signex_net::naming_for_design(&saved, saved_is_unreadable, &project);
    issues.channel_naming_unreadable = naming.is_none();
    let naming = naming.unwrap_or(&default_naming);
    // Always a netlist; what it could not stitch is reported in-band.
    let (result, index) = signex_net::build_project_netlist_indexed_named(&project, naming);
    let channels = ChannelDesignators::of_project(&project, naming);
    let occurrences = signex_net::project_occurrences(&project);
    // One project numbering (#1081), from the same walk; loose documents
    // keep the export-order numbers.
    if let Some(owner) = input.project {
        let (numbering, numbering_issues) = signex_net::sheet_numbering(&project, &owner.data.name);
        // The off-sheet cross references the PDF prints (#1273).
        let refs = project_cross_refs(&project, &graph.paths, &index, &numbering, input.templates);
        issues.sheet_numbering = Some(
            ScopeNumbering::new(numbering, numbering_issues, base_dir.clone(), fold)
                .with_cross_refs(refs),
        );
    }
    // Hand the exporters the very sheets the netlist was derived from, in key
    // order so the output is deterministic: hierarchical children are not
    // printed pages, yet their parts sit in the netlist's terminals.
    // Placements come from the same occurrence walk: the BOM multiplies a
    // child by how often it is placed (#730) and the `.NET` file resolves
    // designators per placement. A sheet the walk never reaches counts zero.
    let mut keyed: Vec<_> = graph.sheets.into_iter().collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    let keys: Vec<_> = keyed.iter().map(|(key, _)| key.clone()).collect();
    let placements = netlist_placements(&keys, occurrences.clone());
    let mut sheets: Vec<SchematicSheet> = keyed.into_iter().map(|(_, sheet)| sheet).collect();
    stamp_channel_designators(&mut sheets, &placements, &channels);
    issues.walk = ScopeWalk {
        occurrences,
        keying: Some((base_dir, fold)),
        channels,
    };
    let mut stitch = result.issues;
    stitch.extend(graph.issues);
    issues.stitch = stitch;
    Some(Derived {
        netlist: result.netlist,
        sheets,
        placements,
    })
}
