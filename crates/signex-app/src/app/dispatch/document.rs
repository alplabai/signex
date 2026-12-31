use iced::Task;

use super::super::*;
use crate::app::state::document_kinds::show_parked_document;

impl Signex {
    /// Edit-command message handler (namespaced family, ADR-0001 D3).
    /// Delete / undo / redo / rotate / mirror / clipboard (copy, cut,
    /// paste, smart-paste) / duplicate. Routed from `dispatch_update`
    /// via `Message::Edit`.
    pub(crate) fn dispatch_edit_message(&mut self, msg: EditMsg) -> Task<Message> {
        dispatch_edit_message(self, msg)
    }

    /// File / save message handler (namespaced family, ADR-0001 D3).
    /// Covers open / new-project / save / save-as / save-primitive-as
    /// plus the async `SchematicOpenFinished` / `PcbOpenFinished`
    /// completions.
    pub(crate) fn dispatch_file_message(&mut self, msg: FileMsg) -> Task<Message> {
        dispatch_file_message(self, msg)
    }

    /// Export subsystem message handler (namespaced family, ADR-0001 D3).
    /// PDF / netlist / BOM export lifecycle plus the export-error modal
    /// dismiss. Some arms delegate to helpers in
    /// `app/handlers/menu/export.rs`.
    pub(crate) fn dispatch_export_message(&mut self, msg: ExportMsg) -> Task<Message> {
        dispatch_export_message(self, msg)
    }

    /// BOM-preview modal message handler (namespaced family, ADR-0001 D3).
    pub(crate) fn dispatch_bom_preview_message(&mut self, msg: BomPreviewMsg) -> Task<Message> {
        dispatch_bom_preview_message(self, msg)
    }

    fn dispatch_bom_preview_message_inner(&mut self, msg: BomPreviewMsg) -> Task<Message> {
        dispatch_bom_preview_message_inner(self, msg)
    }

    /// Apply one print-preview option, then re-rasterise the page when
    /// `rerender` is set (the option changes what the page shows).
    fn set_pdf_option(
        &mut self,
        rerender: bool,
        set: impl FnOnce(&mut crate::app::state::PreviewState),
    ) -> Task<Message> {
        set_pdf_option(self, rerender, set)
    }

    /// Print-preview modal message handler (namespaced family, ADR-0001 D3).
    pub(crate) fn dispatch_print_preview_message(&mut self, msg: PrintPreviewMsg) -> Task<Message> {
        dispatch_print_preview_message(self, msg)
    }
}

fn dispatch_edit_message(app: &mut Signex, msg: EditMsg) -> Task<Message> {
    match msg {
        EditMsg::UpdateDrawingField(uuid, edit) => app.handle_update_drawing_field(uuid, edit),
        EditMsg::DeleteSelected => {
            // v0.20 — if the active tab is a footprint editor,
            // route the Delete key to FootprintDeleteSelected so
            // the selected pad / silk graphic is removed via the
            // footprint dispatcher. A board in sketch mode deletes
            // the sketch selection the same way, never the board
            // items hidden under it (#3246). Otherwise fall through
            // to the board's or the schematic engine's delete
            // (Component Preview is read-only, so it's a no-op there).
            let task = if let Some(path) = app.footprint_key_target() {
                app.update(Message::Library(
                    crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
                        path,
                        msg: crate::library::messages::PrimitiveEdit::Footprint(
                            crate::library::messages::FootprintEditorMsg::DeleteSelected,
                        ),
                    },
                ))
            } else if let Some(task) = app.delete_pcb_selection() {
                // A board deletes its own selection (#2240).
                task
            } else if app.delete_picked_keepout() {
                // A picked keepout with nothing selected on the sheet (#4142).
                Task::none()
            } else {
                app.delete_sheet_selection()
            };
            Task::batch([task, app.finish_update()])
        }
        EditMsg::Undo => {
            app.cancel_move_pick();
            let rerun = app.step_main_window_history(true);
            Task::batch([rerun, app.finish_update()])
        }
        EditMsg::Redo => {
            app.cancel_move_pick();
            let rerun = app.step_main_window_history(false);
            Task::batch([rerun, app.finish_update()])
        }
        EditMsg::RotateSelectedClockwise => {
            let task = app.handle_selection_rotate_requested(true);
            Task::batch([task, app.finish_update()])
        }
        EditMsg::RotateSelectedCounterclockwise => {
            let task = app.handle_selection_rotate_requested(false);
            Task::batch([task, app.finish_update()])
        }
        EditMsg::MirrorSelectedX => {
            let task = app.handle_selection_mirror_x_requested();
            Task::batch([task, app.finish_update()])
        }
        EditMsg::MirrorSelectedY => {
            let task = app.handle_selection_mirror_y_requested();
            Task::batch([task, app.finish_update()])
        }
        EditMsg::FlipSelection => {
            let task = app.handle_flip_selection_requested();
            Task::batch([task, app.finish_update()])
        }
        // A board runs its own clipboard (#2361).
        EditMsg::Cut => match app.cut_pcb_selection() {
            Some(write) => Task::batch([write, app.finish_update()]),
            None => app.handle_selection_cut_requested(),
        },
        EditMsg::Copy => {
            let write = match app.copy_pcb_selection() {
                Some(write) => write,
                None => app.copy_and_write_clipboard_task(),
            };
            Task::batch([write, app.finish_update()])
        }
        EditMsg::Paste if app.paste_on_pcb() => app.finish_update(),
        EditMsg::Paste => app.request_paste(PasteIntent::Paste),
        EditMsg::SmartPaste if app.paste_special_on_pcb() => app.finish_update(),
        EditMsg::SmartPaste => app.request_paste(PasteIntent::SmartPaste),
        EditMsg::PasteArrayRequested => app.request_paste(PasteIntent::Array),
        EditMsg::PasteTextRead { request, text } => app.handle_paste_text_read(request, text),
        EditMsg::PasteCountersSeeded { request, seed } => {
            // An open Paste Array dialog's read is not a waiting paste.
            if request.intent != PasteIntent::ArraySeed {
                let path = request.path.as_deref();
                app.ui_state.command_replay.note_paste_answered(path);
            }
            app.handle_paste_counters_seeded(request, &seed)
        }
        EditMsg::PasteArray(msg) => app.handle_paste_array_message(msg),
        EditMsg::RubberStampCopy => app.handle_rubber_stamp_requested(),
        EditMsg::Duplicate => match app.duplicate_pcb_selection() {
            Some(write) => Task::batch([write, app.finish_update()]),
            None => app.handle_selection_duplicate_requested(),
        },
        EditMsg::RepeatLastItem => app.handle_repeat_last_item_requested(),
        EditMsg::ArrangeDrawings(arrange) => {
            let task = app.handle_drawings_arrange_requested(arrange);
            Task::batch([task, app.finish_update()])
        }
        EditMsg::Extras(msg) => app.dispatch_placement_extras(msg),
        EditMsg::SheetSwap(msg) => {
            let task = app.handle_sheet_swap(msg);
            Task::batch([task, app.finish_update()])
        }
        EditMsg::SheetSync(msg) => app.dispatch_sheet_sync(msg),
        EditMsg::DeviceSheet(msg) => app.dispatch_device_sheet(msg),
        EditMsg::RailRename(msg) => app.dispatch_rail_rename(msg),
        EditMsg::Tables(msg) => app.dispatch_tables(msg),
        EditMsg::Images(msg) => app.dispatch_images(msg),
        EditMsg::Timing(msg) => app.dispatch_timing(msg),
        EditMsg::GripDropped(drop) => {
            app.grip_dropped(drop);
            app.finish_update()
        }
        EditMsg::Unions(msg) => {
            let task = app.handle_unions_message(msg);
            Task::batch([task, app.finish_update()])
        }
        EditMsg::Modules(msg) => {
            let task = app.handle_modules_message(msg);
            Task::batch([task, app.finish_update()])
        }
        EditMsg::SmartPasteDialog(msg) => app.handle_smart_paste_message(msg),
    }
}

fn dispatch_file_message(app: &mut Signex, msg: FileMsg) -> Task<Message> {
    match msg {
        FileMsg::Opened(path) => {
            let task = app.handle_document_file_opened(path);
            Task::batch([task, app.finish_update()])
        }
        FileMsg::NewProject(path) => {
            let task = app.handle_new_project_file(path);
            Task::batch([task, app.finish_update()])
        }
        FileMsg::NewProjectWritten {
            path,
            result,
            profile_writes,
            rules_from,
        } => {
            if let Some(ended) = &profile_writes {
                app.end_ran_profile_writes(ended);
            }
            if let (Ok(project), Some(profile)) = (&result, &rules_from) {
                app.note_new_project_rules_lack(project, profile, profile_writes.as_ref());
            }
            let task = app.handle_new_project_written(path, result);
            Task::batch([task, app.finish_update()])
        }
        FileMsg::SampleProjectUnpacked(result) => {
            let task = app.handle_sample_project_unpacked(result);
            Task::batch([task, app.finish_update()])
        }
        FileMsg::AltiumImportPicked(path) => {
            let task = app.handle_altium_import_picked(path);
            Task::batch([task, app.finish_update()])
        }
        FileMsg::AltiumImportFinished(result) => {
            let task = app.handle_altium_import_finished(result);
            Task::batch([task, app.finish_update()])
        }
        FileMsg::Save => {
            let task = app.handle_active_document_save_requested();
            iced::Task::batch([task, app.finish_update()])
        }
        FileMsg::SaveAs { from_path, to_path } => {
            let task = app.handle_active_document_save_as_requested(from_path, to_path);
            iced::Task::batch([task, app.finish_update()])
        }
        FileMsg::DocumentSaveWaitFailed(reason) => {
            crate::diagnostics::log_error(
                "Could not confirm that document writes finished before exit",
                &anyhow::anyhow!(reason),
            );
            app.finish_update()
        }
        FileMsg::DiskReloadFinished {
            path,
            edit_stamp,
            result,
        } => {
            let task = app.handle_disk_reload_finished(path, edit_stamp, result);
            // The queries that waited for the reload go on.
            let queries = app.reads_after_wait();
            Task::batch([task, queries, app.finish_update()])
        }
        FileMsg::DocumentDiskPolled(seen) => app.handle_document_disk_polled(seen),
        FileMsg::PortSave(msg) => {
            let task = app.dispatch_port_save(msg);
            iced::Task::batch([task, app.finish_update()])
        }
        FileMsg::PrimitiveSaved(done) => {
            let task = app.handle_primitive_saved(*done);
            iced::Task::batch([task, app.finish_update()])
        }
        FileMsg::SaveAllProbed(plan) => {
            app.document_state.finish_save_all_probe();
            let task = app.begin_save_all_planned(*plan);
            iced::Task::batch([task, app.finish_update()])
        }
        FileMsg::DirCaseProbed { dir, answer } => {
            let task = app.handle_dir_case_probed(dir, answer);
            iced::Task::batch([task, app.finish_update()])
        }
        FileMsg::SaveAllSettled(settle) => {
            let task = app.handle_save_all_settled(*settle);
            iced::Task::batch([task, app.finish_update()])
        }
        FileMsg::SavePrimitiveAs { from_path, to_path } => {
            let task = match app.handle_save_primitive_as(&from_path, &to_path) {
                Ok(task) => task,
                Err(error) => {
                    app.report_save_failure("Save As failed", &error);
                    Task::none()
                }
            };
            iced::Task::batch([task, app.finish_update()])
        }
        FileMsg::DiskConflictSaveAsPicked {
            conflicted,
            picked,
            same_on_disk,
        } => {
            let task = app.handle_disk_conflict_save_as_picked(conflicted, *picked, same_on_disk);
            iced::Task::batch([task, app.finish_update()])
        }
        FileMsg::SaveAsProjectPatched(done) => {
            app.handle_save_as_project_patched(*done);
            app.finish_update()
        }
        FileMsg::RecentProjectSpelled { given, spelled } => {
            app.finish_recent_project_spelled(&given, spelled)
        }
        FileMsg::DocumentReadFinished { request, result } => {
            let task = app.handle_document_read_finished(request, result);
            Task::batch([task, app.finish_update()])
        }
        FileMsg::HistoryRestoreFinished {
            request,
            sha,
            edit_stamp,
            result,
            asked_by,
        } => {
            let task =
                app.handle_history_restore_finished(request, &sha, edit_stamp, result, asked_by);
            Task::batch([task, app.finish_update()])
        }
        FileMsg::SchematicOpenFinished {
            path,
            title,
            result,
            disk,
        } => {
            let task = app.schematic_open_finished(path.clone(), title, result, disk);
            // An open of this sheet that was deduplicated against this
            // read answers now (#1756).
            Task::batch([task, app.settle_untracked_open(&path)])
        }
        FileMsg::InstanceNoteReady(note) => {
            match note {
                Ok(Some(note)) => crate::diagnostics::log_info(note),
                Ok(None) => {}
                Err(error) => crate::diagnostics::log_warning(format!(
                    "Sheet-placement designator note failed: {error}"
                )),
            }
            app.finish_update()
        }
        FileMsg::PcbOpenFinished {
            path,
            title,
            result,
            disk,
        } => {
            // #478 review — same in-flight guard clear as above.
            let behind = app.document_state.pending_opens.is_behind(&path);
            let quiet = app.document_state.pending_opens.is_quiet(&path);
            app.document_state.pending_opens.remove_untracked(&path);
            let reopened_stack = app.ui_state.project_git.take_reopened_stack(&path);
            if app.is_open_result_superseded(&path, &result) {
                // Behind the person's tab, a parked board's tab is added
                // without taking the front (#3044).
                if result.is_ok() && behind {
                    if !app.has_tab_for(&path) {
                        show_parked_document(app, &path, &title, false);
                    }
                } else if result.is_ok() {
                    app.attach_parked_tab_for_superseded_open(&path, title);
                }
                if !behind {
                    app.activate_tab_for_path(&path);
                }
                app.resume_tree_room(&path);
                return app.finish_update();
            }
            match result {
                Ok(_) if app.has_tab_for(&path) => Signex::log_duplicate_open(&path),
                Ok(board) => {
                    if let Some(disk) = &disk
                        && app.alias_if_open(&path, disk, !behind)
                    {
                        app.resume_tree_room(&path);
                        return app.finish_update();
                    }
                    if behind {
                        app.open_pcb_tab_behind(path.clone(), title, *board);
                    } else {
                        app.open_pcb_tab(path.clone(), title, *board);
                    }
                    if let Some(disk) = disk {
                        app.record_disk_read(&path, disk);
                    }
                    if let Some(takes_focus) = reopened_stack {
                        app.restore_layer_stack_tab(path.clone(), takes_focus);
                    }
                }
                Err(message) => {
                    app.note_command_refusal(&path, &message);
                    app.report_open_failure_of(message, quiet);
                }
            }
            // A room row clicked while the board was closed (#3381).
            app.resume_tree_room(&path);
            app.finish_update()
        }
    }
}

fn dispatch_export_message(app: &mut Signex, msg: ExportMsg) -> Task<Message> {
    match msg {
        ExportMsg::PdfFinished { request, result } => {
            let task = app.handle_export_pdf_finished(request, result);
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::NetlistFinished { source, result } => {
            let task = app.handle_export_netlist_finished(source, result);
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::PdfOpenDialog => {
            let task = app.handle_export_pdf_open_dialog();
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::NetlistExportAnyway => {
            let task = app.handle_netlist_export_anyway();
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::NetlistCancelIncomplete => {
            app.handle_netlist_cancel_incomplete();
            app.finish_update()
        }
        ExportMsg::BomRequested => {
            let task = app.handle_bom_preview_open();
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::BomFinished {
            source,
            options,
            result,
        } => {
            let task = app.handle_export_bom_finished(source, *options, result);
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::ErcReportPathChosen(result) => {
            let task = app.handle_erc_report_path_chosen(result);
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::FileWritten(outcome) => {
            let task = app.handle_export_written(*outcome);
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::CommandWritten(written) => {
            let task = app.finish_command_export(*written);
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::BomWritten { source, outcome } => {
            let task = app.handle_bom_written(source, *outcome);
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::OutputJob(msg) => {
            let task = app.dispatch_output_job_message(msg);
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::BomStudio(msg) => {
            let task = app.dispatch_bom_studio_message(msg);
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::BlockDiagram(msg) => {
            let task = app.handle_block_diagram_export(msg);
            iced::Task::batch([task, app.finish_update()])
        }
        ExportMsg::NotebookPdf(msg) => {
            let task = app.dispatch_notebook_pdf_message(msg);
            iced::Task::batch([task, app.finish_update()])
        }
    }
}

fn dispatch_bom_preview_message(app: &mut Signex, msg: BomPreviewMsg) -> Task<Message> {
    if app.bom_edit_waits_for_save(&msg) {
        return Task::none();
    }
    // Pure pointer/UI-state messages cannot change the rows on screen;
    // every other message (and any future one) re-sorts, re-filters and
    // re-flags after it ran.
    let reorders = !matches!(
        msg,
        BomPreviewMsg::ColumnHoverEnter(_)
            | BomPreviewMsg::ColumnHoverExit(_)
            | BomPreviewMsg::ColumnDragStart(_)
            | BomPreviewMsg::ColumnResizeStart(_)
            | BomPreviewMsg::ColumnResizeEnd
            | BomPreviewMsg::SetSidebarTab(_)
            | BomPreviewMsg::RowSelected(_)
            | BomPreviewMsg::BodyScrolled(_)
            | BomPreviewMsg::HeaderScrolled(_)
            | BomPreviewMsg::BoardsSubmitted
    );
    let task = app.dispatch_bom_preview_message_inner(msg);
    if reorders && let Some(p) = app.document_view.bom_preview.as_mut() {
        p.refresh_rows();
    }
    task
}

fn dispatch_bom_preview_message_inner(app: &mut Signex, msg: BomPreviewMsg) -> Task<Message> {
    match msg {
        BomPreviewMsg::SetGrouping(g) => {
            app.handle_bom_preview_set_grouping(g);
            app.finish_update()
        }
        BomPreviewMsg::SetFormat(f) => {
            app.handle_bom_preview_set_format(f);
            app.finish_update()
        }
        BomPreviewMsg::NotFittedIncludedToggled(include) => {
            app.handle_bom_preview_include_not_fitted(include);
            app.finish_update()
        }
        BomPreviewMsg::BoardsChanged(typed) => {
            let task = app.handle_bom_preview_boards_changed(typed);
            iced::Task::batch([task, app.finish_update()])
        }
        BomPreviewMsg::BoardsSubmitted => {
            app.handle_bom_preview_boards_submitted();
            app.finish_update()
        }
        BomPreviewMsg::FilterChanged(text) => {
            if let Some(p) = app.document_view.bom_preview.as_mut() {
                p.filter = text;
            }
            app.finish_update()
        }
        BomPreviewMsg::RowSelected(row) => {
            if let Some(p) = app.document_view.bom_preview.as_mut() {
                p.selected_row = Some(row);
            }
            app.finish_update()
        }
        BomPreviewMsg::IssueSelected(issue) => {
            let task = app.handle_bom_preview_issue_selected(issue);
            iced::Task::batch([task, app.finish_update()])
        }
        BomPreviewMsg::BodyScrolled(x) => {
            let task = app.handle_bom_preview_body_scrolled(x);
            iced::Task::batch([task, app.finish_update()])
        }
        BomPreviewMsg::HeaderScrolled(x) => {
            let task = app.handle_bom_preview_header_scrolled(x);
            iced::Task::batch([task, app.finish_update()])
        }
        BomPreviewMsg::SetRule(rule, enabled) => {
            app.handle_bom_preview_set_rule(rule, enabled);
            app.finish_update()
        }
        BomPreviewMsg::ColumnSet(msg) => {
            let task = app.handle_bom_column_set(msg);
            iced::Task::batch([task, app.finish_update()])
        }
        BomPreviewMsg::ToggleColumn(col) => {
            app.handle_bom_preview_toggle_column(col);
            app.finish_update()
        }
        BomPreviewMsg::SetVariant(v) => {
            app.handle_bom_preview_set_variant(v);
            app.finish_update()
        }
        BomPreviewMsg::SortColumn(idx) => {
            app.handle_bom_preview_sort_column(idx);
            app.finish_update()
        }
        BomPreviewMsg::ColumnDragStart(idx) => {
            app.handle_bom_preview_column_drag_start(idx);
            app.finish_update()
        }
        BomPreviewMsg::ColumnDragDrop(idx) => {
            app.handle_bom_preview_column_drag_drop(idx);
            app.finish_update()
        }
        BomPreviewMsg::ColumnHoverEnter(idx) => {
            if let Some(p) = app.document_view.bom_preview.as_mut() {
                p.column_hover = Some(idx);
            }
            app.finish_update()
        }
        BomPreviewMsg::ColumnHoverExit(idx) => {
            if let Some(p) = app.document_view.bom_preview.as_mut()
                && p.column_hover == Some(idx)
            {
                p.column_hover = None;
            }
            app.finish_update()
        }
        BomPreviewMsg::ColumnResizeStart(idx) => {
            let cursor_x = app.interaction_state.last_mouse_pos.0;
            if let Some(p) = app.document_view.bom_preview.as_mut() {
                let start_width = p.column_widths.get(&idx).copied().unwrap_or_else(|| {
                    // Fall back to the per-BomColumn default
                    // table the view function uses.
                    p.options
                        .columns
                        .get(idx)
                        .map_or(120.0, crate::app::view::dialogs::bom_default_column_width)
                });
                p.column_resize = Some(crate::app::state::ColumnResizeState {
                    idx,
                    start_x: cursor_x,
                    start_width,
                });
            }
            app.finish_update()
        }
        BomPreviewMsg::ColumnResizeEnd => {
            if let Some(p) = app.document_view.bom_preview.as_mut() {
                p.column_resize = None;
            }
            app.finish_update()
        }
        BomPreviewMsg::SetSidebarTab(tab) => {
            if let Some(p) = app.document_view.bom_preview.as_mut() {
                p.sidebar_tab = tab;
            }
            app.finish_update()
        }
        BomPreviewMsg::Export => {
            let task = app
                .handle_bom_preview_export()
                .unwrap_or_else(iced::Task::none);
            iced::Task::batch([task, app.finish_update()])
        }
        BomPreviewMsg::Close => {
            let task = app.handle_bom_preview_close();
            iced::Task::batch([task, app.finish_update()])
        }
    }
}

fn set_pdf_option(
    app: &mut Signex,
    rerender: bool,
    set: impl FnOnce(&mut crate::app::state::PreviewState),
) -> Task<Message> {
    if let Some(p) = app.document_view.preview.as_mut() {
        set(p);
    }
    if rerender {
        let task = app.handle_print_preview_rerender();
        Task::batch([task, app.finish_update()])
    } else {
        app.finish_update()
    }
}

fn dispatch_print_preview_message(app: &mut Signex, msg: PrintPreviewMsg) -> Task<Message> {
    if !msg.keeps_export_status()
        && let Some(preview) = app.document_view.preview.as_mut()
    {
        preview.export_status = None;
    }
    match msg {
        PrintPreviewMsg::Requested => {
            let task = app.handle_print_preview_requested();
            iced::Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::Rasterized {
            generation,
            outline,
            pages,
            images,
            image_warnings,
        } => {
            let task = app.handle_print_preview_rasterized(
                generation,
                &outline,
                pages,
                images,
                &image_warnings,
            );
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::PagesRasterized { generation, pages } => {
            app.handle_print_preview_pages_rasterized(generation, pages);
            app.finish_update()
        }
        PrintPreviewMsg::RasterFailed { generation, reason } => {
            app.handle_print_preview_raster_failed(generation, &reason);
            app.finish_update()
        }
        PrintPreviewMsg::SelectPage(idx) => {
            let task = app.handle_print_preview_select_page(idx);
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetColourMode(mode) => {
            let task = app.handle_print_preview_set_colour_mode(mode);
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetPageRangeAll => {
            let task = app.handle_print_preview_set_page_range_all();
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetPageRangeCurrent => {
            let task = app.handle_print_preview_set_page_range_current();
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetPageRangeSpecific => {
            let task = app.handle_print_preview_set_page_range_specific();
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetSpecificPageInput(value) => {
            let task = app.handle_print_preview_set_specific_page_input(value);
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetPageSize(size) => {
            let task = app.handle_print_preview_set_page_size(size);
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetOrientation(orientation) => {
            let task = app.handle_print_preview_set_orientation(orientation);
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetCustomWidth(text) => {
            let task = app.handle_print_preview_set_custom_dimension(true, text);
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetCustomHeight(text) => {
            let task = app.handle_print_preview_set_custom_dimension(false, text);
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetMargin(edge, text) => {
            let task = app.handle_print_preview_set_margin(edge, text);
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetScaleMode(mode) => {
            let task = app.handle_print_preview_set_scale_mode(mode);
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetScalePercent(text) => {
            let task = app.handle_print_preview_set_scale_percent(text);
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetIncludeTitleBlock(include) => {
            let task = app.handle_print_preview_set_include_title_block(include);
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::Zoom(delta) => {
            app.handle_print_preview_zoom(delta);
            app.finish_update()
        }
        PrintPreviewMsg::Export => {
            let task = app
                .handle_print_preview_export()
                .unwrap_or_else(iced::Task::none);
            iced::Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::Close => {
            let task = app.handle_print_preview_close();
            iced::Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SectionToggled(section) => {
            app.handle_print_preview_section_toggled(section);
            app.finish_update()
        }
        PrintPreviewMsg::ZoomFitPressed => {
            app.handle_print_preview_zoom_fit();
            app.finish_update()
        }
        // Watermark, PDF Layers and Bookmarks (#1298): no re-render, the
        // preview draws the watermark over the page. Timing diagrams
        // (#3522) change the page.
        PrintPreviewMsg::PdfOption(msg) => {
            let redraws = msg.redraws_pages();
            app.handle_print_preview_pdf_option(msg);
            if redraws {
                let task = app.handle_print_preview_rerender();
                Task::batch([task, app.finish_update()])
            } else {
                app.finish_update()
            }
        }
        PrintPreviewMsg::PanStart => {
            app.handle_print_preview_pan_start();
            app.finish_update()
        }
        PrintPreviewMsg::PanFinished => {
            app.handle_print_preview_pan_finished();
            app.finish_update()
        }
        PrintPreviewMsg::ToggleFile(page) => {
            let task = app.handle_print_preview_toggle_file(page);
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SelectAllFiles => {
            let task = app.handle_print_preview_select_all_files();
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::ClearAllFiles => {
            let task = app.handle_print_preview_clear_all_files();
            Task::batch([task, app.finish_update()])
        }
        PrintPreviewMsg::SetVariant(v) => {
            let task = app.handle_print_preview_set_variant(v);
            Task::batch([task, app.finish_update()])
        }
        // Visual toggles (No-ERC Markers, No-Connect Markers, Notes,
        // Net Parameters, Net Blankets, Compile Masks, Differential
        // Pairs) — affect what the SVG renderer
        // emits, so we mutate `pdf_options` directly and trigger a
        // rerasterize so the Preview tab reflects the change
        // immediately.
        PrintPreviewMsg::SetIncludeNoErcMarkers(v) => {
            app.set_pdf_option(true, |p| p.pdf_options.include_no_erc_markers = v)
        }
        PrintPreviewMsg::SetIncludeNoConnectMarkers(v) => {
            app.set_pdf_option(true, |p| p.pdf_options.include_no_connect_markers = v)
        }
        PrintPreviewMsg::SetIncludeNotes(v) => {
            app.set_pdf_option(true, |p| p.pdf_options.include_notes = v)
        }
        PrintPreviewMsg::SetIncludeParameterSets(v) => {
            app.set_pdf_option(true, |p| p.pdf_options.include_parameter_sets = v)
        }
        PrintPreviewMsg::SetIncludeBlankets(v) => {
            app.set_pdf_option(true, |p| p.pdf_options.include_blankets = v)
        }
        PrintPreviewMsg::SetIncludeCompileMasks(v) => {
            app.set_pdf_option(true, |p| p.pdf_options.include_compile_masks = v)
        }
        PrintPreviewMsg::SetIncludeDiffPairs(v) => {
            app.set_pdf_option(true, |p| p.pdf_options.include_diff_pairs = v)
        }
        // Bookkeeping toggles — stored on `pdf_options` for the
        // exporter to honour later (Probes and Collapsed Notes have
        // no drawing yet), so skip the rerasterize. Adding render
        // support is a one-line move into the visual-toggle group
        // above.
        PrintPreviewMsg::SetUsePhysicalStructure(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.use_physical_structure = v)
        }
        PrintPreviewMsg::SetPhysicalDesignators(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.physical_designators = v)
        }
        PrintPreviewMsg::SetPhysicalNetLabels(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.physical_net_labels = v)
        }
        PrintPreviewMsg::SetPhysicalPorts(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.physical_ports = v)
        }
        PrintPreviewMsg::SetPhysicalSheetNumber(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.physical_sheet_number = v)
        }
        PrintPreviewMsg::SetPhysicalDocumentNumber(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.physical_document_number = v)
        }
        PrintPreviewMsg::SetIncludeProbes(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.include_probes = v)
        }
        PrintPreviewMsg::SetIncludeCollapsedNotes(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.include_collapsed_notes = v)
        }
        // Visual toggle: the preview rasterises at the new DPI at once.
        PrintPreviewMsg::SetQuality(q) => app.set_pdf_option(true, |p| p.quality = q),
        PrintPreviewMsg::SetBookmarkZoom(z) => {
            app.set_pdf_option(false, |p| p.pdf_options.bookmark_zoom = z.clamp(0.0, 1.0))
        }
        PrintPreviewMsg::SetGenerateNetsInfo(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.generate_nets_info = v)
        }
        PrintPreviewMsg::SetBookmarkPins(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.bookmark_pins = v)
        }
        PrintPreviewMsg::SetBookmarkNetLabels(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.bookmark_net_labels = v)
        }
        PrintPreviewMsg::SetBookmarkPorts(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.bookmark_ports = v)
        }
        PrintPreviewMsg::SetGlobalBookmarks(v) => {
            app.set_pdf_option(false, |p| p.pdf_options.global_bookmarks = v)
        }
        PrintPreviewMsg::SetPcbColourMode(m) => {
            app.set_pdf_option(false, |p| p.pdf_options.pcb_colour_mode = m)
        }
    }
}
