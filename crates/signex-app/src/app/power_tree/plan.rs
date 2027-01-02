//! The power tree of a project over its sheets, already read or held: the
//! parts on the power nets, the tree and the budget per sheet for one
//! variant. Reads no file. `state::reads` answers `query_power_tree` with it
//! and `super::job` reads the sheets for the window.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_net::power_tree::{listed_rails, power_topology, power_tree, sheet_budgets};
use signex_types::project::RailSpec;
use signex_types::schematic::Symbol;

use super::answer::{AnswerContext, power_tree_answer};
use crate::app::core::power_tree_read::PowerTreeRead;
use crate::app::project_sheets::{
    ProjectSheetSet, project_graph_quiet, project_root_sheet_path, project_roots, sheet_key_with,
    stitch_issue_message,
};
use crate::app::saved_channel_naming::SavedChannelNaming;
use crate::app::state::LoadedProject;

/// What the run takes from the project file.
pub(crate) struct PowerTreePlan {
    root: Option<PathBuf>,
    dir: PathBuf,
    naming: SavedChannelNaming,
    /// The variant whose fitted parts count; `None` is Base.
    variant: Option<String>,
    /// The project's rail list, or why it cannot be read (#3052). Read by
    /// `ProjectData::rails`, as the rail budget reads it; a rail it does not
    /// list takes the voltage its net name spells.
    rails: Result<BTreeMap<String, RailSpec>, String>,
    project_file: PathBuf,
}

impl PowerTreePlan {
    /// The plan of `project` for `variant` (`None` is Base).
    pub(crate) fn of(project: &LoadedProject, variant: Option<String>) -> Self {
        Self {
            root: project_root_sheet_path(project),
            dir: project.dir().to_path_buf(),
            naming: SavedChannelNaming::of(&project.data),
            variant,
            rails: project.data.rails(),
            project_file: project.path.clone(),
        }
    }

    /// The root sheet; refused for a project that has none.
    pub(crate) fn root(&self) -> Result<&Path, String> {
        let root = self.root.as_deref();
        root.ok_or_else(|| "the project has no root sheet".to_string())
    }

    /// The `query_power_tree` answer over `set`; refused as [`Self::read`].
    pub(crate) fn answer(&self, set: &ProjectSheetSet) -> Result<Value, String> {
        let read = self.read(set)?;
        let budgets = sheet_budgets(&read.topology, &read.tree);
        let context = AnswerContext {
            project: &self.project_file,
            dir: &self.dir,
            variant: self.variant.as_deref(),
            paths: &read.sheet_paths,
            warnings: read.warnings.clone(),
        };
        Ok(power_tree_answer(
            &read.topology,
            &read.tree,
            &budgets,
            context,
        ))
    }

    /// Stitch `set` and build its power tree. Refused when the project has
    /// no root sheet, `set` does not hold it, or the channel naming cannot be
    /// read for a design that repeats sheets.
    pub(super) fn read(&self, set: &ProjectSheetSet) -> Result<PowerTreeRead, String> {
        let root = self.root()?;
        let mut warnings: Vec<String> = set
            .unreadable
            .iter()
            .map(|(path, why)| format!("Power tree: sheet {} {why}", path.display()))
            .collect();
        let dir = Some(self.dir.as_path());
        let graph = project_graph_quiet(&set.sheets, dir, Some(root), set.fold);
        warnings.extend(
            graph
                .issues
                .iter()
                .map(|issue| format!("Power tree: {}", stitch_issue_message(issue))),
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
        let variant = self.variant.as_deref();
        let fitted = |units: &[&Symbol]| signex_output::part_is_fitted(units, variant);
        let listed = match &self.rails {
            Ok(rails) => listed_rails(rails),
            Err(why) => {
                warnings.push(format!(
                    "Power tree: the project's rails cannot be read ({why}), so every voltage comes from its net name"
                ));
                BTreeMap::new()
            }
        };
        let listed_nets: BTreeSet<String> = listed.keys().cloned().collect();
        let topology = power_topology(&walk, naming, &listed_nets, &fitted);
        let tree = power_tree(&topology, &listed);
        Ok(PowerTreeRead {
            variant: self.variant.clone(),
            topology,
            tree,
            warnings,
            sheet_paths: graph.paths,
        })
    }
}
