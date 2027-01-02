//! The BOM of a project over its sheets, already read or held: each child
//! sheet once per placement, the library's current part names, one variant,
//! and the parts whose board footprint the BOM leaves out (#2365). Unpriced.
//! Reads no file. `handlers::requirements_check::bom` reads the sheets for
//! the checks and `query_bom`; `state::reads` has them read for
//! `query_rail_budget`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_output::bom::{BomGrouping, BomOptions, BomTable, rollup_with_validation};
use signex_output::context::apply_printed_variant;
use signex_output::{ExportContext, ProjectMetadata};
use signex_types::pcb::SymbolLink;

use crate::app::handlers::menu::export::export_metadata_with;
use crate::app::handlers::menu::export::placements::{
    netlist_placements, stamp_channel_designators,
};
use crate::app::project_sheets::{
    ProjectSheetSet, project_graph_quiet, project_root_sheet_path, project_roots, sheet_key_with,
    stitch_issue_message,
};
use crate::app::saved_channel_naming::SavedChannelNaming;
use crate::app::state::{DocumentState, LoadedProject};

/// What the BOM takes from the project file and the library.
pub(crate) struct BomPlan {
    root: Option<PathBuf>,
    dir: PathBuf,
    /// The library's current part names (`library::drift`).
    names: HashMap<String, String>,
    variant: Option<String>,
    /// The variants the Part lifecycle requirements name (#2686), by
    /// `signex_req::variant_key`: the BOM variant to build (`None`: Base),
    /// or why the project has no such variant.
    part_variants: Vec<(String, Result<Option<String>, String>)>,
    /// The project's saved channel naming.
    naming: SavedChannelNaming,
    /// The project's metadata as the BOM export reads it, so the variant
    /// settings (fit and values), the project parameters and the document
    /// facts apply here too. Each BOM built names its own variant in it.
    metadata: ProjectMetadata,
}

/// The BOM grouped as it is bought, one row per part, and what could not be
/// read on the way.
pub(crate) struct Boms {
    pub(crate) grouped: BomTable,
    pub(crate) parts: BomTable,
    /// One row per part for each variant a Part lifecycle requirement
    /// names, by `signex_req::variant_key`.
    pub(crate) variant_parts: HashMap<String, Result<BomTable, String>>,
    pub(crate) warnings: Vec<String>,
}

/// The BOM variant `name` stands for in `data`: `None` for Base, the
/// definition's own spelling for a variant, or why there is none.
fn bom_variant(
    data: &signex_types::project::ProjectData,
    name: &str,
) -> Result<Option<String>, String> {
    if signex_types::project::is_base_variant(name) {
        return Ok(None);
    }
    data.variant_definitions
        .iter()
        .find(|defined| defined.eq_ignore_ascii_case(name.trim()))
        .map(|defined| Some(defined.clone()))
        .ok_or_else(|| format!("the project has no variant `{}`", name.trim()))
}

impl BomPlan {
    /// The plan of the project's active variant, with the part `names` of the
    /// open libraries.
    pub(crate) fn of(
        docs: &DocumentState,
        project: &LoadedProject,
        names: HashMap<String, String>,
    ) -> Self {
        let variant = project
            .data
            .active_variant
            .clone()
            .filter(|v| !signex_types::project::is_base_variant(v));
        let part_variants = signex_req::part_variants(&project.data.requirements)
            .into_iter()
            .map(|name| {
                let built = bom_variant(&project.data, &name);
                (signex_req::variant_key(&name), built)
            })
            .collect();
        let mut metadata = export_metadata_with(Some(project), &HashMap::new());
        // The clock and file times the computed tokens print, as the BOM
        // export reads them.
        metadata.document_facts = docs.times.facts();
        Self {
            part_variants,
            root: project_root_sheet_path(project),
            dir: project.dir().to_path_buf(),
            names,
            variant,
            naming: SavedChannelNaming::of(&project.data),
            metadata,
        }
    }

    /// The BOM of `variant` (`None`: the base design) instead of the
    /// project's active one.
    pub(crate) fn for_variant(self, variant: Option<String>) -> Self {
        Self { variant, ..self }
    }

    /// The root sheet; refused for a project that has none.
    pub(crate) fn root(&self) -> Result<&Path, String> {
        let root = self.root.as_deref();
        root.ok_or_else(|| "the project has no root sheet".to_string())
    }

    /// The BOMs over `set` without the parts `left_out` by the board. Refused
    /// when the project has no root sheet or `set` does not hold it.
    pub(crate) fn boms(
        self,
        set: &ProjectSheetSet,
        left_out: Vec<SymbolLink>,
    ) -> Result<Boms, String> {
        let root = self.root()?;
        let mut warnings: Vec<String> = set
            .unreadable
            .iter()
            .map(|(path, why)| format!("BOM: sheet {} {why}", path.display()))
            .collect();
        let dir = Some(self.dir.as_path());
        let graph = project_graph_quiet(&set.sheets, dir, Some(root), set.fold);
        warnings.extend(
            graph
                .issues
                .iter()
                .map(|issue| format!("BOM: {}", stitch_issue_message(issue))),
        );
        let root_key = sheet_key_with(root, dir, set.fold);
        if !graph.sheets.contains_key(&root_key) {
            return Err(format!(
                "the root sheet {} could not be read",
                root.display()
            ));
        }
        let roots = project_roots(root_key, set, &graph, dir, set.fold);
        let walk = signex_net::ProjectGraph {
            sheets: &graph.sheets,
            resolved: &graph.resolved,
            roots: &roots,
        };
        let naming = self
            .naming
            .for_design(&walk)
            .map_err(|refused| refused.to_string())?;
        let occurrences = signex_net::project_occurrences(&walk);
        let channels = signex_net::ChannelDesignators::of_project(&walk, naming);
        let mut keyed: Vec<_> = graph.sheets.into_iter().collect();
        keyed.sort_by(|a, b| a.0.cmp(&b.0));
        let keys: Vec<_> = keyed.iter().map(|(key, _)| key.clone()).collect();
        let placements = netlist_placements(&keys, occurrences);
        let mut netlist_sheets: Vec<_> = keyed.into_iter().map(|(_, sheet)| sheet).collect();
        stamp_channel_designators(&mut netlist_sheets, &placements, &channels);
        let mut ctx = ExportContext {
            sheets: Vec::new(),
            metadata: self.metadata,
            netlist: None,
            netlist_placements: placements,
            netlist_sheets,
            current_sheet: None,
        };
        let options = BomOptions {
            active_variant: self.variant,
            board_left_out: left_out,
            library_names: self.names,
            ..BomOptions::default()
        };
        name_variant(&mut ctx.metadata, options.active_variant.as_deref());
        let (grouped, _) = rollup_with_validation(&ctx, &options);
        // Every part, the not-fitted ones listed with no fitted quantity, so a
        // Part lifecycle requirement with Fitted parts only off can check them
        // (#2686); with it on (the default) it keeps the fitted ones, as before.
        let ungrouped = BomOptions {
            grouping: BomGrouping::Ungrouped,
            include_dnp: true,
            include_not_fitted: true,
            ..options
        };
        let (parts, _) = rollup_with_validation(&ctx, &ungrouped);
        let mut variant_parts = HashMap::new();
        for (key, variant) in self.part_variants {
            let table = variant.map(|active_variant| {
                name_variant(&mut ctx.metadata, active_variant.as_deref());
                let options = BomOptions {
                    active_variant,
                    ..ungrouped.clone()
                };
                rollup_with_validation(&ctx, &options).0
            });
            variant_parts.insert(key, table);
        }
        Ok(Boms {
            grouped,
            parts,
            variant_parts,
            warnings,
        })
    }
}

/// Name `variant` (`None`: Base) as the variant a value's `active_variant`
/// reads, as print and PDF do (`apply_printed_variant`, #2430): the BOM of
/// another variant than the project's active one shows its own values.
fn name_variant(metadata: &mut ProjectMetadata, variant: Option<&str>) {
    let mut named = variant.map(str::to_string);
    apply_printed_variant(metadata, &mut named);
}
