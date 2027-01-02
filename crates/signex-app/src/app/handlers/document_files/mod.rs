//! Document-file open / save / git / history handler impls for `Signex`.

use std::path::PathBuf;

use super::super::*;

mod altium_import;
#[cfg(test)]
mod block_diagram_restore_tests;
mod board_save;
pub(crate) use board_save::{begin_board_save, begin_board_save_as};
mod board_save_as;
pub(crate) use board_save_as::apply_board_saved_as;
#[cfg(test)]
mod board_spelling_tests;
#[cfg(test)]
mod commit_bind_tests;
#[cfg(test)]
mod commit_bytes_tests;
#[cfg(test)]
mod commit_order_tests;
mod dir_case;
mod disk_poll;
mod external_change;
#[cfg(test)]
mod external_change_tests;
mod file_store_save;
mod first_open;
pub(crate) use first_open::pcb_open_finished;
#[cfg(test)]
mod file_store_save_tests;
pub(crate) use dir_case::FoldAnswer;
pub(crate) use external_change::ReloadedFile;
pub(crate) use file_store_save::{
    FileContent, FileRead, FileWrite, FileWriteEnd, WaitingFileWrites, run_file_save,
};
#[cfg(test)]
mod dir_case_tests;
mod git;
pub(crate) use git::{CommitRequest, say_not_committed};
mod git_record;
pub(crate) use git_record::admit_commit;
#[cfg(test)]
mod git_summary_close_tests;
#[cfg(test)]
mod git_summary_tests;
#[cfg(test)]
mod git_tests;
mod history;
#[cfg(test)]
pub(crate) use history::restore_kind_of;
mod install_loaded;
pub(crate) use install_loaded::{
    install_loaded_board, install_loaded_footprint, install_loaded_sheet, install_loaded_symbol,
};
mod instance_note;
#[cfg(test)]
mod lfs_skipped_tests;
pub(crate) mod new_project;
#[cfg(test)]
mod new_project_selection_tests;
mod open;
pub(crate) use open::{
    open_pcb_file, open_primitive_file, open_project_file, open_schematic_file, say_still_saving,
    still_saving,
};
#[cfg(test)]
mod open_asker_tests;
mod open_behind;
mod open_read;
#[cfg(test)]
mod open_read_tests;
mod overwrite;
pub(crate) use overwrite::{
    log_overwriting, overwrite_board_at, overwrite_primitive_at, overwrite_project_at,
    overwrite_sheet_at,
};
#[cfg(test)]
mod overwrite_tests;
mod page_save;
pub(crate) use page_save::{
    PageExpect, PageFile, PageLanded, PageRefused, begin_command_writes, begin_notebook_page,
    begin_page_save_asked, begin_report_page,
};
#[cfg(test)]
mod page_save_tests;
mod pinned;
#[cfg(test)]
mod project_open_tests;
mod project_save;
#[cfg(test)]
mod project_save_tests;
mod project_store_save;
#[cfg(test)]
mod project_store_save_tests;
#[cfg(test)]
mod read_back_tests;
mod recent;
mod reload_install;
pub(crate) use reload_install::{
    drop_unread_block_diagram, drop_unread_board, drop_unread_primitive, drop_unread_sheet,
    install_board, install_footprint, install_sheet, install_symbol,
};
#[cfg(test)]
mod reload_install_tests;
mod reload_pause;
mod reload_sheet;
#[cfg(test)]
mod restore_cancel_tests;
#[cfg(test)]
pub(crate) mod restore_commit_tests;
#[cfg(test)]
mod restore_epoch_tests;
#[cfg(test)]
mod restore_kinds_tests;
#[cfg(test)]
mod restore_lease_tests;
#[cfg(test)]
mod restore_library_tests;
#[cfg(test)]
mod restore_pending_commit_tests;
#[cfg(test)]
mod restore_project_tests;
mod restore_store;
pub(crate) use restore_store::VersionSource;
#[cfg(test)]
mod restore_store_tests;
mod save;
mod save_as_retarget;
mod save_as_settled;
pub(crate) use save_as_settled::sheets_followed;
#[cfg(test)]
mod save_as_target_tests;
#[cfg(test)]
mod save_attach_library_tests;
#[cfg(test)]
mod save_in_flight_tests;
mod schematic_open_finished;
mod start_reads;
#[cfg(test)]
mod start_reads_tests;
mod start_rows;
#[cfg(test)]
mod start_rows_tests;
pub(crate) mod store_create;
#[cfg(test)]
mod store_create_tests;
pub(crate) mod store_path_op;
mod store_write;
pub(crate) use store_write::{SaveExpect, version_of};
#[cfg(test)]
mod undocked_primitive_save_tests;
pub(crate) use save::{
    begin_sheet_path_save, follow_moved_primitive, log_foreign_column_offenders, refuse_tab_save,
    save_on_tab,
};
#[cfg(test)]
mod save_all_store_tests;
mod save_as_project;
#[cfg(test)]
mod save_as_project_tests;
#[cfg(test)]
mod save_as_rekey_tests;
mod save_async;
pub(crate) use save_async::{apply_sheet_saved_as, is_pcb_path};
mod sheet_save;
pub(crate) use sheet_save::begin_sheet_save;
mod save_port;
#[cfg(test)]
pub(crate) use save_port::begin_again;
pub(crate) use save_port::{PortSaveMsg, UnboundSave};
#[cfg(test)]
mod board_store_save_tests;
#[cfg(test)]
pub(crate) mod save_async_tests;
#[cfg(test)]
mod save_extension_tests;
#[cfg(test)]
mod save_fold_tests;
#[cfg(test)]
mod save_loose_tests;
#[cfg(test)]
mod save_misnamed_sheet_tests;
#[cfg(test)]
pub(crate) mod save_port_tests;
#[cfg(test)]
mod save_rest_tests;
mod save_start;
pub(crate) use save_start::may_save_start;
#[cfg(test)]
mod save_start_tests;
mod save_step;
#[cfg(test)]
mod save_unbound_tests;
mod spelling;
#[cfg(test)]
mod spelling_tests;
#[cfg(test)]
mod symbol_restore_tests;

/// Save-As dialog Task for a symbol / footprint, used by the first save
/// of a new primitive and by File > Save As (#671). The dialog defaults
/// to the suggested path's parent + filename so the common case is a
/// single Enter key; the user can pick a global library directory
/// outside the project. Cancel = no save (editor stays dirty). The
/// result carries the source path (`from_path`) so the (non-modal)
/// dialog cannot redirect the write to whichever tab is active when it
/// returns; the picked path is passed through unresolved and
/// `handle_save_primitive_as` applies the extension and overwrite check.
pub(crate) fn spawn_save_as_for_primitive(
    picker: crate::io_ports::Picker,
    i18n: &signex_i18n::I18n,
    suggested: PathBuf,
) -> iced::Task<Message> {
    spawn_primitive_save_dialog(picker, i18n, suggested)
}

fn primitive_save_as_message(from_path: PathBuf, to_path: PathBuf) -> Message {
    Message::File(FileMsg::SavePrimitiveAs { from_path, to_path })
}

/// Extension of the primitive kind the source path belongs to.
pub(crate) fn primitive_extension(from_path: &std::path::Path) -> &'static str {
    // Case-folded, as the open path does: `X.SNXFPT` is a footprint.
    match from_path.extension().and_then(|s| s.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("snxfpt") => "snxfpt",
        _ => "snxsym",
    }
}

/// Append the kind's extension to a picked path that has none (an
/// extensionless "foo" would be written but rejected by reopen). A path
/// that already carries an extension is left alone.
pub(crate) fn with_primitive_extension(to_path: PathBuf, ext: &str) -> PathBuf {
    if to_path.extension().is_some() {
        return to_path;
    }
    let mut name = to_path.into_os_string();
    name.push(".");
    name.push(ext);
    PathBuf::from(name)
}

fn spawn_primitive_save_dialog(
    picker: crate::io_ports::Picker,
    i18n: &signex_i18n::I18n,
    suggested: PathBuf,
) -> iced::Task<Message> {
    use signex_i18n::ids;
    let filter_ext = primitive_extension(&suggested);
    let (filter_label, title) = match filter_ext {
        "snxfpt" => (
            ids::FILE_FILTER_FOOTPRINT,
            ids::FILE_DIALOG_SAVE_FOOTPRINT_AS,
        ),
        _ => (ids::FILE_FILTER_SYMBOL, ids::FILE_DIALOG_SAVE_SYMBOL_AS),
    };
    let dialog = picker
        .dialog()
        .title_in(i18n, title)
        .filter_in(i18n, filter_label, &[filter_ext]);
    let default_dir = suggested
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let default_name = suggested
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("New.{filter_ext}"));
    let from = suggested;

    iced::Task::perform(
        async move {
            dialog
                .set_directory(&default_dir)
                .set_file_name(&default_name)
                .save_file()
                .await
                .map(crate::io_ports::SavePick::into_path)
        },
        move |picked| match picked {
            Some(to_path) => primitive_save_as_message(from.clone(), to_path),
            None => Message::noop(),
        },
    )
}

/// Build the bare-minimum [`SchematicSheet`] used as the starting state
/// for File ▸ New Project. Only the fields that don't have a serde
/// default need explicit values; everything else falls through to the
/// per-field defaults the writer/parser already round-trip.
pub(crate) fn blank_schematic_sheet_for_new_doc() -> signex_types::schematic::SchematicSheet {
    blank_schematic_sheet()
}

fn blank_schematic_sheet() -> signex_types::schematic::SchematicSheet {
    signex_types::schematic::SchematicSheet {
        unknown: Default::default(),
        uuid: crate::app::engine_ids::next_app_id(),
        version: 1,
        generator: "signex".into(),
        generator_version: env!("CARGO_PKG_VERSION").into(),
        paper_size: "A4".into(),
        root_sheet_page: "1".into(),
        grid_mm: signex_types::schematic::DEFAULT_SHEET_GRID_MM,
        symbols: Vec::new(),
        net_parameters: Default::default(),
        wires: Vec::new(),
        junctions: Vec::new(),
        labels: Vec::new(),
        child_sheets: Vec::new(),
        no_connects: Vec::new(),
        text_notes: Vec::new(),
        buses: Vec::new(),
        bus_entries: Vec::new(),
        drawings: Vec::new(),
        no_erc_directives: Vec::new(),
        directives: Vec::new(),
        harness: Default::default(),
        unions: Vec::new(),
        title_block: Default::default(),
        variables: Default::default(),
        lib_symbols: Default::default(),
        text_widths: Default::default(),
        text_extents: Default::default(),
        net_colors: Default::default(),
        drawing_placements: Default::default(),
        frame: Default::default(),
        page: Default::default(),
        page_template: None,
        font_family: None,
        typst_release: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_result_carries_the_source_path() {
        let msg = primitive_save_as_message("a.snxsym".into(), "b.snxsym".into());
        assert!(matches!(
            msg,
            Message::File(FileMsg::SavePrimitiveAs { from_path, to_path })
                if from_path.as_path() == std::path::Path::new("a.snxsym")
                    && to_path.as_path() == std::path::Path::new("b.snxsym")
        ));
    }

    #[test]
    fn extensionless_pick_gets_the_kind_extension() {
        assert_eq!(
            with_primitive_extension(PathBuf::from("/x/foo"), "snxsym"),
            PathBuf::from("/x/foo.snxsym")
        );
    }

    #[test]
    fn picked_extension_is_left_alone() {
        assert_eq!(
            with_primitive_extension(PathBuf::from("/x/foo.snxfpt"), "snxfpt"),
            PathBuf::from("/x/foo.snxfpt")
        );
    }
}
