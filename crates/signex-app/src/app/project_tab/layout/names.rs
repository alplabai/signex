//! The names a layout edit is checked against: the project's part
//! designators and net names over every sheet, the open ones as edited.
//! Blocking: the closed sheets are read now, as the Variant Manager's part
//! edits read them (`read_variant_parts_now`).

use std::collections::BTreeSet;

use crate::app::Signex;
use crate::app::project_sheets::{
    ProjectSheetSet, assemble_project_sheets_quiet_from, open_sheets_snapshot, project_pages,
    project_root_sheet_path,
};
use crate::app::state::ProjectId;

impl Signex {
    /// The project's sheets, assembled from its root.
    fn layout_sheet_set(&self, id: ProjectId) -> Result<ProjectSheetSet, String> {
        let project = self
            .document_state
            .project_by_id(id)
            .ok_or("the project is no longer open")?;
        let pages = project_pages(Some(project));
        let root = project_root_sheet_path(project)
            .or_else(|| pages.first().cloned())
            .ok_or("the project lists no sheet")?;
        let fold = crate::app::state::project_case::fold_of(Some(project));
        let open = open_sheets_snapshot(&self.document_state);
        Ok(assemble_project_sheets_quiet_from(
            &open, &pages, &root, fold,
        ))
    }

    /// The designators of the project's parts (power symbols are not
    /// parts), each placement of a repeated sheet's part counted.
    pub(super) fn layout_part_names(&self, id: ProjectId) -> Result<BTreeSet<String>, String> {
        let set = self.layout_sheet_set(id)?;
        let mut parts = BTreeSet::new();
        for symbol in set.sheets.values().flat_map(|sheet| &sheet.symbols) {
            if symbol.is_power {
                continue;
            }
            parts.insert(symbol.reference.clone());
            parts.extend(
                symbol
                    .valid_instance_entries()
                    .map(|(_, reference)| reference.to_string()),
            );
        }
        Ok(parts)
    }

    /// The names of the project's nets, as its stitched netlist names them.
    pub(super) fn layout_net_names(&self, id: ProjectId) -> Result<BTreeSet<String>, String> {
        let set = self.layout_sheet_set(id)?;
        let project = self
            .document_state
            .project_by_id(id)
            .ok_or("the project is no longer open")?;
        let naming = &project.data.schematic_design.channel_naming;
        let stitched = crate::app::stitched_netlist::netlist_of_set_quiet(
            &set,
            Some(project.dir().to_path_buf()),
            naming,
        );
        let netlist = stitched
            .netlist
            .ok_or("the project's sheets did not assemble into a netlist")?;
        Ok(netlist.nets.into_iter().map(|net| net.name).collect())
    }
}
