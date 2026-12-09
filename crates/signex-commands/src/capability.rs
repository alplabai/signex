//! The capability groups a command needs (#1923): every catalog command needs
//! exactly one. `signex-cli` grants them to a run (`read,edit` unless it names
//! more) and the app's agent channel reads the same group to class a request
//! for its permission mode (#2274, `crate::permission`): one decision, one
//! helper. A command that reaches the network needs `network-read` as well
//! (#3065).

use std::collections::BTreeSet;
use std::fmt;

use serde::Serialize;

use crate::catalog::{CommandMetadata, NETWORK_READ_GRANT};
use crate::permission::PermissionClass;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Capability {
    /// Inspect or select; changes no document.
    Read,
    /// Change a document in memory (undoable edits, undo, redo).
    Edit,
    /// Write a document or project to disk, or create one.
    Save,
    /// Write a report or an export file.
    Export,
    /// Remove files. No catalog command does yet; the group exists so the
    /// first one cannot run unnamed.
    Delete,
    /// Change a library.
    LibraryWrite,
    /// Read from the network: a distributor price or stock search, a
    /// library server (#3065). A run holds it only when named, so a headless
    /// run stays offline by default.
    NetworkRead,
    /// Run the Design Notebook's Python cells (#2977): never held unless
    /// named (DECISIONS 2026-11-27, Q66).
    RunCells,
}

impl Capability {
    pub const ALL: [Self; 8] = [
        Self::Read,
        Self::Edit,
        Self::Save,
        Self::Export,
        Self::Delete,
        Self::LibraryWrite,
        Self::NetworkRead,
        Self::RunCells,
    ];

    /// What a run holds when it names nothing.
    pub const DEFAULT: [Self; 2] = [Self::Read, Self::Edit];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Edit => "edit",
            Self::Save => "save",
            Self::Export => "export",
            Self::Delete => "delete",
            Self::LibraryWrite => "library-write",
            Self::NetworkRead => NETWORK_READ_GRANT,
            Self::RunCells => "run-cells",
        }
    }

    /// Whether a path operand of a command in this group is written to or
    /// removed, rather than read.
    pub const fn writes_files(self) -> bool {
        matches!(
            self,
            Self::Save | Self::Export | Self::Delete | Self::LibraryWrite
        )
    }

    /// The class a permission mode decides on (#2274): a read, an edit in
    /// memory, or a write to disk (every group that writes or removes files).
    /// Running cells writes their output under the project (#2977), so it
    /// is a write too, though its path operand is only read. A network read
    /// changes nothing local, so it is a read; its own grant gates it (#3065).
    pub const fn permission_class(self) -> PermissionClass {
        match self {
            Self::Read | Self::NetworkRead => PermissionClass::Read,
            Self::Edit => PermissionClass::Edit,
            Self::Save | Self::Export | Self::Delete | Self::LibraryWrite | Self::RunCells => {
                PermissionClass::DiskWrite
            }
        }
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `read,edit` style list; a name that is not a capability is an error.
pub fn parse_list(text: &str) -> Result<BTreeSet<Capability>, String> {
    text.split(',')
        .map(|name| {
            Capability::ALL
                .into_iter()
                .find(|cap| cap.name() == name.trim())
                .ok_or_else(|| {
                    let all: Vec<_> = Capability::ALL.iter().map(|cap| cap.name()).collect();
                    format!(
                        "`{}` is not a capability (one of {})",
                        name.trim(),
                        all.join(", ")
                    )
                })
        })
        .collect()
}

/// The one capability `command` needs: its catalog `capability` when it
/// names one (a read, a file write, an export outside `reports`, a `reports`
/// row that only reads, running cells), else derived from its flags and
/// category. `None` is unclassified, which admission denies (ADR-0008 D7):
/// nothing is a read by default, so a built-in row that only reads names
/// `read`, and a row that names nothing and that no flag classes is denied
/// rather than taken for a read. An installed extension's row keeps the
/// derivation it had until it declares its capability (Extension API v2).
pub fn capability_of(command: &CommandMetadata) -> Option<Capability> {
    let derived = if let Some(named) = command.capability {
        named
    } else if command.category == "reports" {
        Capability::Export
    } else if command.category == "library" && command.flags.mutates_doc {
        Capability::LibraryWrite
    } else if command.flags.mutates_doc {
        Capability::Edit
    } else if reaches_network(command) {
        Capability::NetworkRead
    } else if crate::is_extension_id(command.id) {
        Capability::Read
    } else {
        return None;
    };
    Some(derived)
}

/// Does a headless run of `command` reach the network? A window-only row
/// never runs headless, so it keeps the group it had (#3065); a network
/// command that also edits or writes needs `network-read` on top of that
/// group (`policy::Policy::authorize`).
pub fn reaches_network(command: &CommandMetadata) -> bool {
    command.needs_network && !command.flags.gui_only
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{all_command_ids, metadata_for_str};

    fn cap(id: &str) -> Capability {
        capability_of(metadata_for_str(id).expect("a catalog command"))
            .unwrap_or_else(|| panic!("`{id}` is unclassified"))
    }

    fn row(
        id: &'static str,
        category: &'static str,
        capability: Option<Capability>,
    ) -> CommandMetadata {
        CommandMetadata {
            id,
            category,
            capability,
            ..CommandMetadata::DEFAULT
        }
    }

    /// ADR-0008 D7: classification fails closed. A built-in row that names no
    /// capability and that no flag classes is unclassified, not a read.
    #[test]
    fn a_built_in_row_that_names_and_derives_nothing_is_unclassified() {
        assert_eq!(capability_of(&row("probe_reads", "view", None)), None);
        let named = row("probe_reads", "view", Some(Capability::Read));
        assert_eq!(capability_of(&named), Some(Capability::Read));
    }

    /// ADR-0008 D7: an extension row keeps today's derivation until it
    /// declares its capability (Extension API v2).
    #[test]
    fn an_extension_row_keeps_todays_derivation() {
        let read = row("ext.example.say_hello", "ext", None);
        assert_eq!(capability_of(&read), Some(Capability::Read));
    }

    #[test]
    fn only_the_file_writing_groups_write_files() {
        let writers: Vec<_> = Capability::ALL
            .into_iter()
            .filter(|cap| cap.writes_files())
            .collect();
        assert_eq!(
            writers,
            [
                Capability::Save,
                Capability::Export,
                Capability::Delete,
                Capability::LibraryWrite
            ]
        );
    }

    #[test]
    fn every_catalog_command_maps_to_one_named_capability() {
        let mut seen = BTreeSet::new();
        for id in all_command_ids() {
            seen.insert(cap(id));
        }
        // The names round-trip, so `--allow <name>` can ask for each one.
        for found in &seen {
            assert_eq!(parse_list(found.name()).unwrap(), BTreeSet::from([*found]));
        }
        assert!(seen.contains(&Capability::Read) && seen.contains(&Capability::Edit));
    }

    /// #2274: a permission mode reads a capability as a read, an edit in
    /// memory or a write to disk; every group that writes files is a write.
    #[test]
    fn each_capability_has_one_permission_class() {
        for capability in Capability::ALL {
            let want = match capability {
                Capability::Read | Capability::NetworkRead => PermissionClass::Read,
                Capability::Edit => PermissionClass::Edit,
                _ => PermissionClass::DiskWrite,
            };
            assert_eq!(capability.permission_class(), want, "{capability}");
            // Running cells writes its output, but its path operand (the
            // notebook) is read (#2977).
            let writes_path =
                want == PermissionClass::DiskWrite && capability != Capability::RunCells;
            assert_eq!(capability.writes_files(), writes_path, "{capability}");
        }
        assert_eq!(
            Capability::RunCells.permission_class(),
            PermissionClass::DiskWrite
        );
        assert_eq!(
            cap("save_document").permission_class(),
            PermissionClass::DiskWrite
        );
        assert_eq!(cap("color_net").permission_class(), PermissionClass::Edit);
        assert_eq!(
            cap("list_documents").permission_class(),
            PermissionClass::Read
        );
    }

    /// An agent's edit list and its revert change a document in memory only:
    /// `edit`, never `save`.
    #[test]
    fn an_agents_edit_list_and_its_revert_need_the_edit_capability() {
        assert_eq!(cap("apply_edits"), Capability::Edit);
        assert_eq!(cap("revert"), Capability::Edit);
    }

    /// #2936, #2937: the footprint edits change a document in memory as one
    /// undo step; the assignment query only reads.
    #[test]
    fn the_footprint_edits_need_edit_and_their_query_read() {
        for id in [
            "set_footprint_position",
            "set_footprint_rotation",
            "set_footprint_side",
            "assign_footprint",
            "change_footprint",
        ] {
            assert_eq!(cap(id), Capability::Edit, "{id}");
        }
        assert_eq!(cap("query_footprint_assignments"), Capability::Read);
    }

    /// #2457, #2941: the rooms commands change the board in memory, one
    /// undo step each; none writes a file.
    #[test]
    fn the_rooms_commands_need_the_edit_capability() {
        for id in [
            "place_board_room",
            "create_rooms_from_sheets",
            "arrange_in_room",
            "auto_place",
        ] {
            assert_eq!(cap(id), Capability::Edit, "{id}");
        }
    }

    /// #2462, #2460: comparing the board with the schematic and reading the
    /// board's status change nothing; applying differences edits the board
    /// and the sheets in memory (a closed sheet is loaded, not written).
    #[test]
    fn the_board_against_schematic_reads_and_its_apply_form_edits() {
        assert_eq!(cap("check_board_against_schematic"), Capability::Read);
        assert_eq!(cap("board_status"), Capability::Read);
        assert_eq!(cap("apply_board_schematic_differences"), Capability::Edit);
    }

    /// #2506: Repour All clears `unfilled` on the board's pours as an undo
    /// step, so a read-only grant may not run it.
    #[test]
    fn repour_all_needs_the_edit_capability() {
        assert_eq!(cap("repour_all"), Capability::Edit);
    }

    /// #3013: a library dialog's command that writes a file needs `save`; one
    /// that changes a project or a sheet in memory needs `edit`; Document
    /// Options, a view setting held for the session, needs `read`.
    #[test]
    fn the_library_dialog_commands_need_their_capability() {
        assert_eq!(cap("copy_stock_to_library"), Capability::Save);
        assert_eq!(cap("recover_library"), Capability::Save);
        assert_eq!(cap("new_library"), Capability::Edit);
        assert_eq!(cap("apply_library_updates"), Capability::Edit);
        assert_eq!(cap("set_library_document_options"), Capability::Read);
    }

    /// #2944: a library row write is committed to the library at once, so it
    /// needs `library-write`; the query that reads the rows needs `read`.
    #[test]
    fn the_library_row_commands_need_library_write() {
        for id in [
            "library_add_row",
            "library_set_row",
            "library_remove_row",
            "library_set_state",
            "library_set_part",
        ] {
            assert_eq!(cap(id), Capability::LibraryWrite, "{id}");
        }
        assert_eq!(cap("query_library"), Capability::Read);
    }

    /// #2470: New PCB opens the board unsaved and the numbering commands
    /// change documents in memory: none writes a file, so none needs `save`.
    #[test]
    fn a_new_board_and_the_numbering_commands_need_the_edit_capability() {
        for id in [
            "new_pcb_document",
            "annotate_schematic_quietly",
            "force_annotate_all_schematics",
            "reannotate_board",
            "back_annotate_schematics",
        ] {
            assert_eq!(cap(id), Capability::Edit, "{id}");
        }
    }

    /// #2470: a route or a via from operands is an undo step on the board in
    /// memory, never a write: `edit`.
    #[test]
    fn the_routing_tools_need_the_edit_capability() {
        for id in [
            "place_board_route",
            "place_board_track",
            "place_board_quick_route",
            "place_board_diff_pair",
            "place_board_multi_route",
            "place_board_via",
        ] {
            assert_eq!(cap(id), Capability::Edit, "{id}");
        }
    }

    /// #2470: the area tools add an area to the board in memory: `edit`.
    #[test]
    fn the_area_tools_need_the_edit_capability() {
        for id in [
            "place_board_fill",
            "place_board_region",
            "place_board_polygon_pour",
            "place_board_keepout",
            "place_board_pour_cutout",
        ] {
            assert_eq!(cap(id), Capability::Edit, "{id}");
        }
    }

    /// #2940: a DRC fix edits the board in memory as an undo step, its dry
    /// run included: `edit`, never `save`.
    #[test]
    fn the_drc_fixes_need_the_edit_capability() {
        assert_eq!(cap("fix_drc"), Capability::Edit);
        assert_eq!(cap("fix_drc_violation"), Capability::Edit);
    }

    /// #2942: setting the layout plan is a board undo step, so it needs
    /// `edit`; reading it and its status only read.
    #[test]
    fn the_layout_plan_is_set_with_edit_and_read_with_read() {
        assert_eq!(cap("layout_plan_set"), Capability::Edit);
        assert_eq!(cap("layout_plan_get"), Capability::Read);
        assert_eq!(cap("layout_plan_status"), Capability::Read);
    }

    /// #2938, #1297: the alternates and the swap change a project or a sheet
    /// in memory (`edit`, written only by a save); the priced BOM and the
    /// part search read cached data and write nothing (`read`, not the
    /// `export` of a BOM file).
    #[test]
    fn the_bom_and_part_search_commands_need_edit_or_read() {
        for id in [
            "bom_add_alternate",
            "bom_remove_alternate",
            "bom_set_alternate_order",
            "change_component",
        ] {
            assert_eq!(cap(id), Capability::Edit, "{id}");
        }
        assert_eq!(cap("query_bom"), Capability::Read);
        assert_eq!(cap("search_parts"), Capability::Read);
    }

    #[test]
    fn the_catalogs_writers_and_exporters_are_pinned() {
        let non_default: BTreeSet<_> = all_command_ids()
            .filter(|id| !Capability::DEFAULT.contains(&cap(id)))
            .map(|id| (cap(id), id))
            .collect();
        let pinned = BTreeSet::from([
            (Capability::Save, "new_document"),
            (Capability::Save, "new_project_with_profile"),
            (Capability::Save, "new_schematic_sheet"),
            (Capability::Save, "save_document"),
            (Capability::Save, "save_document_as"),
            (Capability::Save, "save_all"),
            (Capability::Save, "save_project_as"),
            (Capability::Save, "save_board_reuse_block"),
            (Capability::Save, "save_snippet"),
            (Capability::Save, "save_layer_set"),
            (Capability::Save, "save_workspace_layout"),
            (Capability::Save, "project_save_checklist_template"),
            (Capability::Save, "copy_stock_to_library"),
            (Capability::Save, "recover_library"),
            (Capability::Save, "generate_block_diagram"),
            (Capability::Save, "regenerate_block_diagram"),
            (Capability::Save, "mark_notebook_attachment_valid"),
            (Capability::Save, "attach_notebook_file"),
            (Capability::Save, "generate_design_notebook"),
            (Capability::Save, "project_add_font"),
            (Capability::Save, "keymap_assign"),
            (Capability::Save, "keymap_clear"),
            (Capability::Save, "remove_recent_project"),
            (Capability::Save, "locate_project"),
            (Capability::Export, "print"),
            (Capability::Export, "report_manager_bom"),
            (Capability::Export, "export_board_report"),
            (Capability::Export, "export_board_pdf"),
            (Capability::Export, "export_schematic_pdf"),
            (Capability::Export, "export_assembly_svg"),
            (Capability::Export, "export_board_step"),
            // #2923: Tools ▸ Reports board rows.
            (Capability::Export, "board_print"),
            (Capability::Export, "export_net_lengths_csv"),
            // #1299: PNG pages, and an Export Job's outputs.
            (Capability::Export, "export_sheet_png"),
            (Capability::Export, "run_output_job"),
            // Mockup row 114: the Export Job edits write its file.
            (Capability::Save, "new_output_job"),
            (Capability::Save, "add_job_output"),
            (Capability::Save, "set_job_output"),
            (Capability::Save, "set_job_profile"),
            (Capability::Save, "set_job_triggers"),
            (Capability::Save, "set_job_gerber_units"),
            (Capability::Save, "set_job_gerber_format"),
            (Capability::Save, "set_job_gerber_zeros"),
            (Capability::Save, "set_job_gerber_layers"),
            (Capability::Save, "set_job_gerber_apertures"),
            (Capability::Export, "project_export_checklist_csv"),
            (Capability::Export, "export_block_diagram"),
            (Capability::Export, "export_notebook_timeline"),
            // #3522: a `reports` row; with `path` it writes the SVG.
            (Capability::Export, "notebook_timing_svg"),
            (Capability::Export, "export_notebook_pdf"),
            (Capability::Export, "fabrication_outputs"),
            (Capability::RunCells, "run_notebook_cells"),
            // #2944: the library row writes.
            (Capability::LibraryWrite, "library_add_row"),
            (Capability::LibraryWrite, "library_set_row"),
            (Capability::LibraryWrite, "library_remove_row"),
            (Capability::LibraryWrite, "library_set_state"),
            (Capability::LibraryWrite, "library_set_part"),
            // ADR-0008 D7 (#3720): rows that write and used to derive `read`.
            (Capability::Save, "add_table_of_contents"),
            (Capability::Save, "create_sheet_from_sheet_symbol"),
            (Capability::Save, "import_library"),
            (Capability::Save, "delete_layer_set"),
            (Capability::Save, "keep_workspace_snapshot"),
            (Capability::Save, "reset_workspace_layout"),
            (Capability::Export, "export_parameters"),
        ]);
        assert_eq!(non_default, pinned);
    }

    /// #2977, Q66: running cells is its own capability, never held by a
    /// run that does not name it.
    #[test]
    fn running_notebook_cells_needs_its_own_capability() {
        assert_eq!(cap("run_notebook_cells"), Capability::RunCells);
        assert!(!Capability::DEFAULT.contains(&Capability::RunCells));
        assert!(!Capability::RunCells.writes_files());
        assert_eq!(
            parse_list("read,run-cells").unwrap(),
            BTreeSet::from([Capability::Read, Capability::RunCells])
        );
    }

    /// #2959: the capability moved from hand-kept name lists onto the catalog
    /// rows. The old lists, written out: each id keeps its group, and no
    /// other row names a capability of its own.
    #[test]
    fn the_catalog_capability_field_holds_what_the_old_lists_held() {
        let saves = [
            "save_document",
            "save_document_as",
            "save_all",
            "save_project_as",
            "new_document",
            "new_project_with_profile",
            "new_schematic_sheet",
            "save_board_reuse_block",
            "save_snippet",
            "save_layer_set",
            "save_workspace_layout",
            "new_output_job",
            "add_job_output",
            "set_job_output",
            "set_job_profile",
            "set_job_triggers",
            "set_job_gerber_units",
            "set_job_gerber_format",
            "set_job_gerber_zeros",
            "set_job_gerber_layers",
            "set_job_gerber_apertures",
            "project_save_checklist_template",
            "copy_stock_to_library",
            "recover_library",
            "generate_block_diagram",
            "regenerate_block_diagram",
            "mark_notebook_attachment_valid",
            "attach_notebook_file",
            "generate_design_notebook",
            "project_add_font",
            "keymap_assign",
            "keymap_clear",
            "remove_recent_project",
            "locate_project",
        ];
        let exports = ["print", "export_notebook_pdf", "fabrication_outputs"];
        let reads = ["notebook_compile"];
        let runs_cells = ["run_notebook_cells"];
        // ADR-0008 D7 (#3720): window rows that write but used to derive
        // `read` now name what they do.
        let named_writes = [
            ("add_table_of_contents", Capability::Save),
            ("create_sheet_from_sheet_symbol", Capability::Save),
            ("import_library", Capability::Save),
            ("delete_layer_set", Capability::Save),
            ("keep_workspace_snapshot", Capability::Save),
            ("reset_workspace_layout", Capability::Save),
            ("export_parameters", Capability::Export),
            ("footprint_renumber_pads", Capability::Edit),
            ("number_schematic_sheets", Capability::Edit),
            ("repour_selected", Capability::Edit),
            ("import_parameters", Capability::Edit),
            ("import_pin_assignments", Capability::Edit),
            ("new_pcb_with_different_setup", Capability::Edit),
            ("clear_net_color", Capability::Edit),
            ("footprint_attach_step", Capability::Edit),
        ];
        let mut table: Vec<(&str, Capability)> = Vec::new();
        table.extend(saves.map(|id| (id, Capability::Save)));
        table.extend(exports.map(|id| (id, Capability::Export)));
        table.extend(reads.map(|id| (id, Capability::Read)));
        table.extend(runs_cells.map(|id| (id, Capability::RunCells)));
        table.extend(named_writes);
        for (id, want) in &table {
            let meta = metadata_for_str(id).unwrap_or_else(|| panic!("{id} left the catalog"));
            assert_eq!(meta.capability, Some(*want), "{id}");
            assert_eq!(capability_of(meta), Some(*want), "{id}");
        }
        // ADR-0008 D7 (l.241-242): since the derived read went, every
        // built-in read row names `read`; past those, the rows that name a
        // capability are still exactly the old lists.
        let names_other_than_read = |id: &&str| {
            metadata_for_str(id)
                .and_then(|meta| meta.capability)
                .is_some_and(|named| named != Capability::Read)
        };
        let named: BTreeSet<&str> = all_command_ids().filter(names_other_than_read).collect();
        let listed: BTreeSet<&str> = (table.iter())
            .filter(|(_, want)| *want != Capability::Read)
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(
            named, listed,
            "a row names a capability the old lists did not"
        );
        for id in all_command_ids().filter(|id| cap(id) == Capability::Read) {
            let named = metadata_for_str(id).and_then(|meta| meta.capability);
            assert_eq!(named, Some(Capability::Read), "{id} reads: name it");
        }
        for id in all_command_ids().filter(|id| id.contains("save")) {
            assert_eq!(
                cap(id),
                Capability::Save,
                "{id} writes: give it a capability"
            );
        }
    }

    #[test]
    fn a_list_names_capabilities_and_refuses_others() {
        assert_eq!(
            parse_list("save, export").unwrap(),
            BTreeSet::from([Capability::Save, Capability::Export])
        );
        let err = parse_list("read,nuke").unwrap_err();
        assert!(err.contains("`nuke` is not a capability"), "{err}");
    }

    /// A catalog row that reads from the network, as a distributor search
    /// would declare it (#3065).
    const NETWORK_QUERY: CommandMetadata = CommandMetadata {
        id: "network_query",
        category: "library",
        flags: crate::catalog::CommandFlags::RUNS_HEADLESS,
        needs_network: true,
        ..CommandMetadata::DEFAULT
    };

    /// #3065: `network-read` is a named group, off by default, and it reads
    /// no file.
    #[test]
    fn network_read_is_listed_named_and_off_by_default() {
        assert!(Capability::ALL.contains(&Capability::NetworkRead));
        assert_eq!(Capability::NetworkRead.name(), "network-read");
        assert_eq!(
            parse_list("network-read").unwrap(),
            BTreeSet::from([Capability::NetworkRead])
        );
        assert_eq!(
            serde_json::to_value(Capability::NetworkRead).unwrap(),
            "network-read"
        );
        assert!(!Capability::DEFAULT.contains(&Capability::NetworkRead));
        assert!(!Capability::NetworkRead.writes_files());
    }

    /// #3065: a command that declares the network needs `network-read`; the
    /// window-only rows that already declare it keep `read`, and no catalog
    /// command needs `network-read` yet, so every existing command keeps its
    /// group (`the_catalogs_writers_and_exporters_are_pinned`).
    #[test]
    fn a_network_command_needs_network_read_and_the_catalog_is_unchanged() {
        assert_eq!(capability_of(&NETWORK_QUERY), Some(Capability::NetworkRead));
        let without = CommandMetadata {
            needs_network: false,
            ..NETWORK_QUERY
        };
        // ADR-0008 D7 (l.241-245): without the network, a row that names
        // nothing is unclassified, no longer a read.
        assert_eq!(capability_of(&without), None);
        for id in ["open_library_browser", "open_datasheet"] {
            assert!(metadata_for_str(id).unwrap().needs_network, "{id}");
            assert_eq!(cap(id), Capability::Read, "{id}");
        }
        assert!(all_command_ids().all(|id| cap(id) != Capability::NetworkRead));
    }
}
