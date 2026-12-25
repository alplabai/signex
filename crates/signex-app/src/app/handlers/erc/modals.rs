//! ERC/annotate dialogs, modal drag, undock/detach handlers. Split from `handlers/erc.rs`.

use iced::Task;

use super::super::super::state::ModalId;
use super::super::super::*;

use crate::library::messages::LibraryMessage;

impl Signex {
    pub(crate) fn handle_open_erc_dialog(&mut self) -> Task<Message> {
        handle_open_erc_dialog(self)
    }

    pub(crate) fn handle_close_erc_dialog(&mut self) -> Task<Message> {
        handle_close_erc_dialog(self)
    }

    pub(crate) fn handle_erc_severity_changed(
        &mut self,
        rule: signex_erc::RuleKind,
        severity: signex_erc::Severity,
    ) -> Task<Message> {
        handle_erc_severity_changed(self, rule, severity)
    }

    pub(crate) fn handle_open_annotate_reset_confirm(&mut self) -> Task<Message> {
        handle_open_annotate_reset_confirm(self)
    }

    pub(crate) fn handle_close_annotate_reset_confirm(&mut self) -> Task<Message> {
        handle_close_annotate_reset_confirm(self)
    }

    pub(crate) fn handle_modal_drag_start(
        &mut self,
        modal: super::super::super::state::ModalId,
        x: f32,
        y: f32,
    ) -> Task<Message> {
        handle_modal_drag_start(self, modal, x, y)
    }

    pub(crate) fn handle_modal_drag_end(&mut self) -> Task<Message> {
        handle_modal_drag_end(self)
    }

    /// Pop tab `idx` into its own OS window. The tab stays in
    /// `document_state.tabs` so reattach is a pure UI flip — closing the
    /// popped-out window via `SecondaryWindowClosed` just drops the entry
    /// from `ui_state.windows` and the tab re-appears in the tab bar.
    pub(crate) fn handle_undock_tab(&mut self, idx: usize) -> Task<Message> {
        handle_undock_tab(self, idx)
    }

    /// Remove the floating panel at `idx` and open an OS window that
    /// renders that panel's content. Where the dialog windows are borderless
    /// so is this one, and it draws the Graphite title strip with Dock back
    /// (mockup row 8, `view/detached_panel.rs`). Closing the OS window re-docks the
    /// panel in its home region — see `SecondaryWindowClosed` in
    /// dispatch/mod.rs.
    pub(crate) fn handle_detach_floating_panel(&mut self, idx: usize) -> Task<Message> {
        handle_detach_floating_panel(self, idx)
    }

    /// The message the modal's own close control sends. The OS close button
    /// of a detached modal's native title bar goes through this, so it runs
    /// the same close logic (dirty guard, state reset, window close) as the
    /// in-body close did. `None` for modals without a dedicated close
    /// message, which fall back to closing the window directly.
    pub(crate) fn detached_modal_close_message(modal: ModalId) -> Option<Message> {
        detached_modal_close_message(modal)
    }

    /// Find any OS window that currently hosts `modal` and request the
    /// OS to close it. Used by the in-body Close button so pressing Close
    /// inside a detached modal both dismisses the modal state and cleans
    /// up the popped-out window — without this, the window would stay
    /// open rendering an orphaned modal body.
    pub(crate) fn close_detached_modal(
        &mut self,
        modal: super::super::super::state::ModalId,
    ) -> Task<Message> {
        close_detached_modal(self, modal)
    }

    /// Pop `modal` out of the main window into its own OS window. The
    /// window's initial size matches the modal's in-app dimensions so the
    /// user sees continuity; position falls back to default (centered on
    /// the OS) since we don't know where to anchor absent monitor query.
    pub(crate) fn handle_detach_modal(
        &mut self,
        modal: super::super::super::state::ModalId,
    ) -> Task<Message> {
        handle_detach_modal(self, modal)
    }

    pub(crate) fn handle_open_move_selection_dialog(&mut self) -> Task<Message> {
        handle_open_move_selection_dialog(self)
    }

    pub(crate) fn handle_close_move_selection_dialog(&mut self) -> Task<Message> {
        handle_close_move_selection_dialog(self)
    }

    pub(crate) fn handle_move_selection_apply(&mut self) -> Task<Message> {
        handle_move_selection_apply(self)
    }

    /// The dialog is done: its state and its own window both go (#2766).
    fn finish_move_selection(&mut self) -> Task<Message> {
        finish_move_selection(self)
    }
}

fn handle_open_erc_dialog(app: &mut Signex) -> Task<Message> {
    app.ui_state.erc_dialog_open = true;
    app.ui_state.erc_profile_menu_open = false;
    app.interaction_state.context_menu = None;
    let drift = app.check_profile_drift_task();
    let detach = app.handle_detach_modal(super::super::super::state::ModalId::ErcDialog);
    Task::batch([detach, drift])
}

fn handle_close_erc_dialog(app: &mut Signex) -> Task<Message> {
    app.ui_state.erc_dialog_open = false;
    app.ui_state.erc_profile_menu_open = false;
    app.ui_state.pending_profile_update = None;
    app.ui_state.save_profile_dialog = None;
    // The Layout page's draft goes with the dialog, which opens on Rules
    // next time unless a layout row opens it (#3666).
    app.ui_state.schematic_layout.page = None;
    app.ui_state.schematic_layout.erc_page = Default::default();
    app.close_detached_modal(super::super::super::state::ModalId::ErcDialog)
}

fn handle_erc_severity_changed(
    app: &mut Signex,
    rule: signex_erc::RuleKind,
    severity: signex_erc::Severity,
) -> Task<Message> {
    // A project that stores its own rules is edited in place (undoable,
    // saved with the `.snxprj`); the machine's rules stay untouched.
    if app.edit_project_erc_rules(|rules| {
        signex_erc::project_rules::set_severity(rules, rule, severity)
    }) {
        return Task::none();
    }
    // No rules in the project: the edit goes to the machine's rules, the
    // `User Default` profile (#1608).
    app.set_machine_severity(rule, severity)
}

fn handle_open_annotate_reset_confirm(app: &mut Signex) -> Task<Message> {
    app.ui_state.annotate_reset_confirm = true;
    app.handle_detach_modal(super::super::super::state::ModalId::AnnotateResetConfirm)
}

fn handle_close_annotate_reset_confirm(app: &mut Signex) -> Task<Message> {
    app.ui_state.annotate_reset_confirm = false;
    app.close_detached_modal(super::super::super::state::ModalId::AnnotateResetConfirm)
}

fn handle_modal_drag_start(
    app: &mut Signex,
    modal: super::super::super::state::ModalId,
    x: f32,
    y: f32,
) -> Task<Message> {
    app.ui_state.modal_dragging = Some((modal, x, y));
    Task::none()
}

fn handle_modal_drag_end(app: &mut Signex) -> Task<Message> {
    app.ui_state.modal_dragging = None;
    app.ui_state.tab_dragging = None;
    Task::none()
}

fn handle_undock_tab(app: &mut Signex, idx: usize) -> Task<Message> {
    let Some(tab) = app.document_state.tabs.get(idx) else {
        return Task::none();
    };
    // A Project tab stays docked (#1202): commands typed in an undocked
    // window act on the main window's active tab, so Ctrl+Z / Ctrl+S
    // there would reach another document.
    if tab.kind.is_project_page() {
        // End the tab drag so the next move past the edge does not ask
        // (and log the refusal) again.
        app.ui_state.tab_dragging = None;
        crate::diagnostics::log_warning(
            "The Project tab stays in the main window; it cannot be undocked yet",
        );
        return Task::none();
    }
    // The Gerber Viewer (mockup row 193), an Export Job (mockup row 114)
    // and a block diagram (mockup row 171) draw in the main window only.
    if tab.kind.is_gerber_viewer() || tab.kind.is_output_job() || tab.kind.is_block_diagram() {
        app.ui_state.tab_dragging = None;
        return Task::none();
    }
    let path = tab.path.clone();
    // Component Preview tabs undock to a window with
    // `WindowKind::ComponentEditor` so the editor view dispatch
    // picks it up. Schematic / PCB tabs use
    // `WindowKind::UndockedTab` as before.
    let component_editor = tab.kind.as_component_editor().cloned();

    // Don't re-undock a tab that already has a window.
    let already_undocked = match component_editor.as_ref() {
            Some(ce) => app.ui_state.windows.values().any(|k| {
                matches!(
                    k,
                    super::super::super::state::WindowKind::ComponentEditor {
                        library_path,
                        table,
                        row_id,
                    } if library_path == &ce.library_path
                        && table == &ce.table
                        && row_id == &ce.row_id
                )
            }),
            None => app.ui_state.windows.values().any(
                |k| matches!(k, super::super::super::state::WindowKind::UndockedTab { path: p, .. } if p == &path),
            ),
        };
    if already_undocked {
        return Task::none();
    }
    let title = tab.title.clone();
    // Sketch mode is drawn in the main window only, so the board leaves
    // it, its changes applied, or stays docked (#2234).
    if !app.leave_board_sketch_of(&path) {
        app.ui_state.tab_dragging = None;
        return Task::none();
    }

    // Main stays on the tab it shows. If that is this one,
    // `UndockedTabOpened` moves it to a docked tab.
    let size = iced::Size::new(1400.0, 900.0);
    let position = app.new_window_position(
        size,
        crate::app::handlers::window_placement::Anchor::SourceCenter,
        iced::window::Position::Default,
    );
    let (id, open_task) = iced::window::open(iced::window::Settings {
        size,
        resizable: true,
        decorations: true,
        exit_on_close_request: false,
        position,
        platform_specific: crate::app::bootstrap::window_platform_specific(),
        ..Default::default()
    });
    // Stash immediately so the first frame in the new window has a
    // target; `UndockedTabOpened` refreshes the title afterwards.
    if let Some(ce) = component_editor {
        app.ui_state.windows.insert(
            id,
            super::super::super::state::WindowKind::ComponentEditor {
                library_path: ce.library_path.clone(),
                table: ce.table.clone(),
                row_id: ce.row_id,
            },
        );
        // Component Editor windows don't need the
        // `UndockedTabOpened` follow-up (no per-window canvas to
        // wire); the editor view picks the entry up directly off
        // `library.editors` via the address it already has.
        return open_task.discard();
    }
    app.ui_state.windows.insert(
        id,
        super::super::super::state::WindowKind::UndockedTab {
            path: path.clone(),
            title,
        },
    );
    // The first resize event comes later; until then it has this size.
    app.ui_state
        .set_undocked_window_size(id, (size.width, size.height));
    open_task.map(move |settled_id| {
        Message::Window(WindowMsg::UndockedTabOpened {
            path: path.clone(),
            id: settled_id,
        })
    })
}

fn handle_detach_floating_panel(app: &mut Signex, idx: usize) -> Task<Message> {
    let Some(fp) = app.document_view.dock.floating.get(idx) else {
        return Task::none();
    };
    let kind = fp.kind;
    let size = iced::Size::new(fp.width.max(420.0), fp.height.max(360.0));
    app.document_view.dock.floating.remove(idx);
    // The drag that detached it ends here and no DragEnd follows, so
    // its drop preview goes with it.
    app.document_view.dock.drop_preview = None;

    let position = app.new_window_position(
        size,
        crate::app::handlers::window_placement::Anchor::SourceCenter,
        iced::window::Position::Default,
    );
    let borderless = app.dialog_windows_borderless();
    let (id, open_task) =
        iced::window::open(detached_panel_window_settings(size, position, borderless));
    app.ui_state.windows.insert(
        id,
        super::super::super::state::WindowKind::DetachedPanel(kind),
    );
    app.note_dialog_window(id, borderless);
    open_task.map(move |settled_id| {
        Message::Window(WindowMsg::DetachedPanelOpened {
            kind,
            id: settled_id,
        })
    })
}

fn detached_modal_close_message(modal: ModalId) -> Option<Message> {
    match modal {
        ModalId::AnnotateDialog => Some(Message::Annotate(AnnotateMsg::CloseDialog)),
        ModalId::AnnotateResetConfirm => Some(Message::Annotate(AnnotateMsg::CloseResetConfirm)),
        ModalId::ReprefixConfirm => Some(Message::Annotate(AnnotateMsg::ReprefixCancelled)),
        ModalId::ErcDialog => Some(Message::Erc(ErcMsg::CloseDialog)),
        ModalId::MoveSelection => Some(Message::MoveSelection(MoveSelectionMsg::Close)),
        ModalId::NetColorPalette => Some(Message::NetColor(NetColorMsg::Close)),
        ModalId::ParameterManager => Some(Message::ParameterManager(ParameterManagerMsg::Close)),
        ModalId::ParameterImport => {
            Some(crate::app::parameter_io::ParameterIoMsg::PreviewCancelled.into())
        }
        ModalId::PinImport => Some(crate::app::pin_import::PinImportMsg::PreviewCancelled.into()),
        ModalId::Preferences => Some(Message::Preferences(PreferencesMsg::Close)),
        ModalId::PrintPreview => Some(Message::PrintPreview(PrintPreviewMsg::Close)),
        ModalId::BomPreview => Some(Message::BomPreview(BomPreviewMsg::Close)),
        ModalId::NewProject => Some(Message::from(NewProjectMsg::CancelRequested)),
        ModalId::FindReplace => Some(Message::FindReplaceMsg(
            crate::find_replace::FindReplaceMsg::Close,
        )),
        ModalId::RenameDialog => Some(Message::Rename(RenameMsg::Close)),
        ModalId::RemoveDialog => Some(Message::Remove(RemoveMsg::Close)),
        ModalId::EnableVersionControl => Some(Message::EnableVersionControl(
            EnableVersionControlMsg::Close,
        )),
        // The OS close is the Cancel button: one click closes the
        // dialog, even with a preview label open.
        ModalId::GridProperties => Some(Message::GridProperties(GridPropertiesMsg::CancelPressed)),
        ModalId::SelectionFilterCustom => {
            Some(Message::SelectionFilter(SelectionFilterMsg::CloseCustom))
        }
        ModalId::About => Some(Message::Overlay(OverlayMsg::CloseAbout)),
        ModalId::KeyboardShortcuts => Some(Message::Overlay(OverlayMsg::CloseKeyboardShortcuts)),
        ModalId::PassiveCalculator => Some(Message::Overlay(OverlayMsg::ClosePassiveCalculator)),
        ModalId::FirstRunTour => Some(Message::Overlay(OverlayMsg::DismissFirstRunTour)),
        ModalId::CreateChildSheet => Some(Message::Project(ProjectMsg::CreateChildSheetAnswered {
            create: false,
        })),
        ModalId::ErrorNotice => Some(Message::Overlay(OverlayMsg::DismissErrorNotice)),
        ModalId::NetlistIncompletePrompt => {
            Some(Message::Export(ExportMsg::NetlistCancelIncomplete))
        }
        // The safe choice for each: the copy is kept, nothing is saved,
        // discarded or exited by closing the window.
        ModalId::AutosaveRecovery => Some(Message::Autosave(
            crate::autosave::AutosaveMsg::Recovery(crate::autosave::RecoveryChoice::Later),
        )),
        ModalId::ProjectCloseConfirm => Some(Message::Project(ProjectMsg::CloseConfirm(
            ProjectCloseChoice::Cancel,
        ))),
        ModalId::AppQuitConfirm => Some(Message::Project(ProjectMsg::AppQuitConfirm(
            ProjectCloseChoice::Cancel,
        ))),
        // Library dialogs: Cancel, never a write or a delete. The
        // per-browser ones and the recovery prompt (whose choice depends
        // on which recovery is open) are answered by
        // `window_close_message`, which knows the window.
        ModalId::LibraryPicker => Some(Message::Library(LibraryMessage::ClosePicker)),
        ModalId::LibraryPrimitivePicker => Some(Message::Library(LibraryMessage::PrimitivePicker(
            crate::library::messages::PrimitivePickerMsg::Cancel,
        ))),
        ModalId::LibraryDocumentOptions => {
            Some(Message::Library(LibraryMessage::DocumentOptionsCancel))
        }
        ModalId::LibraryCreateOptions => {
            Some(Message::Library(LibraryMessage::LibraryCreateOptionsCancel))
        }
        ModalId::LibraryStockCopy => Some(Message::Library(LibraryMessage::StockCopy(
            crate::library::stock_copy::StockCopyMsg::Cancelled,
        ))),
        ModalId::LibraryUpdates => Some(Message::Library(LibraryMessage::LibraryUpdatesCancel)),
        ModalId::LibraryImport => Some(Message::Library(crate::library::import_dialog::msg(
            crate::library::import_dialog::ImportDialogMsg::Closed,
        ))),
        ModalId::LibraryCloseConfirm => {
            Some(Message::Library(LibraryMessage::CloseLibraryConfirm(
                crate::library::messages::CloseLibraryChoice::Cancel,
            )))
        }
        ModalId::NetColorCustom => Some(Message::NetColor(NetColorMsg::CustomShow(false))),
        ModalId::LibraryEditRow | ModalId::LibraryDeleteConfirm | ModalId::LibraryRecovery => None,
    }
}

fn close_detached_modal(
    app: &mut Signex,
    modal: super::super::super::state::ModalId,
) -> Task<Message> {
    use super::super::super::state::WindowKind;
    let maybe_id = app.ui_state.windows.iter().find_map(|(id, kind)| {
        if matches!(kind, WindowKind::DetachedModal(m) if *m == modal) {
            Some(*id)
        } else {
            None
        }
    });
    if let Some(id) = maybe_id {
        app.ui_state.windows.remove(&id);
        app.ui_state.modal_window_sizes.remove(&id);
        iced::window::close(id)
    } else {
        Task::none()
    }
}

fn handle_detach_modal(
    app: &mut Signex,
    modal: super::super::super::state::ModalId,
) -> Task<Message> {
    // Don't open a second window for the same modal — treat detach
    // on an already-detached modal as a no-op.
    if app.ui_state.windows.values().any(
            |kind| matches!(kind, super::super::super::state::WindowKind::DetachedModal(m) if *m == modal),
        ) {
            return Task::none();
        }

    let (settings, borderless) = app.dialog_window_settings(modal);
    let (id, open_task) = iced::window::open(settings);
    app.note_dialog_window(id, borderless);
    // Stash the mapping right away — view(id) for the new window
    // fires before open_task resolves on some platforms, and without
    // the entry the detached window would render empty.
    app.ui_state.windows.insert(
        id,
        super::super::super::state::WindowKind::DetachedModal(modal),
    );
    // When the OS finishes opening the window, forward the id so the
    // update can double-check and clear any leftover drag state.
    open_task.map(move |settled_id| {
        Message::Window(WindowMsg::DetachedModalOpened {
            modal,
            id: settled_id,
        })
    })
}

fn handle_open_move_selection_dialog(app: &mut Signex) -> Task<Message> {
    app.ui_state.move_selection = super::super::super::state::MoveSelectionState {
        open: true,
        dx: "0".to_string(),
        dy: "0".to_string(),
        sheet: app.document_state.active_path.clone(),
    };
    app.handle_detach_modal(super::super::super::state::ModalId::MoveSelection)
}

fn handle_close_move_selection_dialog(app: &mut Signex) -> Task<Message> {
    app.ui_state.move_selection.open = false;
    Task::none()
}

fn handle_move_selection_apply(app: &mut Signex) -> Task<Message> {
    // The dialog paints in the main window, so Apply arrives untagged:
    // run it against the sheet it was opened on (#1910).
    if let Some(sheet) = app.ui_state.move_selection.sheet.clone()
        && app.document_state.active_path.as_ref() != Some(&sheet)
    {
        if let Some(window) = app.undocked_canvas_window(&sheet) {
            return app.run_in_window_document(window, |app| app.handle_move_selection_apply());
        }
        crate::diagnostics::log_info(
            "Move Selection closed: the sheet it was opened on is no longer shown",
        );
        return app.finish_move_selection();
    }
    // Classify both axes before acting: a refused axis must not be read
    // as "0 on that axis" while the other still moves the selection.
    // The dialog stays open so the user can fix the named box.
    let unit = app.ui_state.unit;
    let dx = move_offset("Move Selection X", &app.ui_state.move_selection.dx, unit);
    let dy = move_offset("Move Selection Y", &app.ui_state.move_selection.dy, unit);
    let (Some(dx), Some(dy)) = (dx, dy) else {
        return Task::none();
    };
    if dx == 0.0 && dy == 0.0 {
        return app.finish_move_selection();
    }
    let items = app.interaction_state.active_canvas_mut().selected.clone();
    if items.is_empty() {
        return app.finish_move_selection();
    }
    let closed = app.finish_move_selection();
    // Through the mutation gateway, not `engine.execute` directly: the
    // gateway consumes the `CommandResult` this used to discard, so the
    // sheet is marked dirty — without it the quit guard sees a
    // clean workspace and the move goes out with the process (#585) —
    // and it re-derives the project netlist and invalidates only what
    // the move touched instead of the whole canvas.
    app.apply_engine_command(
        signex_engine::Command::MoveSelection {
            items,
            dx,
            dy: crate::app::handlers::editing_commands::move_selection_dialog::stored_dy(dy),
            keep_wires: app.ui_state.move_keeps_wires,
            wiring: signex_types::corner::DragWiringMode::Auto,
        },
        true,
        true,
    );
    closed
}

fn finish_move_selection(app: &mut Signex) -> Task<Message> {
    app.ui_state.move_selection.open = false;
    app.close_detached_modal(super::super::super::state::ModalId::MoveSelection)
}

/// A Move Selection offset in mm, read as the preview reads it
/// (`move_selection_dialog::offset_mm`). `None` means refused, and the
/// refusal is logged naming the box (`field`).
fn move_offset(field: &str, text: &str, unit: signex_types::coord::Unit) -> Option<f64> {
    use crate::app::handlers::editing_commands::move_selection_dialog::offset_mm;
    offset_mm(text, unit)
        .map_err(|reason| crate::diagnostics::log_warning(format!("{field} refused: {reason}")))
        .ok()
}

/// The initial window size of `modal`: its in-window dimensions, so the user
/// sees continuity.
pub(crate) fn modal_size(modal: ModalId) -> iced::Size {
    match modal {
        ModalId::AnnotateDialog => iced::Size::new(1000.0, 680.0),
        ModalId::ErcDialog => iced::Size::new(1000.0, 600.0),
        ModalId::AnnotateResetConfirm => iced::Size::new(440.0, 261.0),
        ModalId::ReprefixConfirm => iced::Size::new(560.0, 500.0),
        // Content-fit (#66, #71): heights from the type scale.
        ModalId::MoveSelection => iced::Size::new(
            360.0,
            crate::app::handlers::editing_commands::move_selection_dialog::window_height(),
        ),
        ModalId::NetColorPalette => iced::Size::new(
            crate::app::handlers::editing_commands::net_color_palette::PALETTE_WIDTH,
            crate::app::handlers::editing_commands::net_color_palette::palette_window_height(0),
        ),
        ModalId::ParameterManager => iced::Size::new(900.0, 560.0),
        // Authored at the 11 px base, so it follows the type scale.
        ModalId::ParameterImport => iced::Size::new(
            crate::styles::chrome_px(620.0),
            crate::styles::chrome_px(460.0),
        ),
        ModalId::PinImport => iced::Size::new(
            crate::styles::chrome_px(720.0),
            crate::styles::chrome_px(560.0),
        ),
        ModalId::Preferences => iced::Size::new(900.0, 620.0),
        // One size for the window and the fallback card (mockup row 21).
        ModalId::NewProject => {
            let (w, h) = crate::app::view::dialogs::NEW_PROJECT_SIZE;
            iced::Size::new(w, h)
        }
        ModalId::FindReplace => iced::Size::new(440.0, 320.0),
        ModalId::RenameDialog => iced::Size::new(460.0, 151.0),
        ModalId::RemoveDialog => iced::Size::new(520.0, 221.0),
        ModalId::PrintPreview => iced::Size::new(1000.0, 700.0),
        ModalId::BomPreview => iced::Size::new(1080.0, 700.0),
        // The height follows the file list (`modal_sizing`).
        ModalId::EnableVersionControl => iced::Size::new(580.0, 480.0),
        ModalId::GridProperties => iced::Size::new(480.0, 281.0),
        ModalId::SelectionFilterCustom => iced::Size::new(440.0, 323.0),
        ModalId::About => iced::Size::new(400.0, 272.0),
        ModalId::KeyboardShortcuts => iced::Size::new(720.0, 560.0),
        // The 680 px card less its header (the OS title bar names it).
        ModalId::PassiveCalculator => iced::Size::new(680.0, 556.0),
        ModalId::FirstRunTour => iced::Size::new(320.0, 226.0),
        ModalId::CreateChildSheet => iced::Size::new(520.0, 206.0),
        ModalId::ErrorNotice => iced::Size::new(480.0, 260.0),
        ModalId::NetlistIncompletePrompt => iced::Size::new(580.0, 360.0),
        // The two version rows and the notes; tall enough for the
        // saved-file-newer case, which adds the Restore caption (#2262).
        ModalId::AutosaveRecovery => iced::Size::new(540.0, 360.0),
        ModalId::ProjectCloseConfirm => iced::Size::new(540.0, 310.0),
        ModalId::AppQuitConfirm => iced::Size::new(500.0, 310.0),
        ModalId::LibraryPicker => iced::Size::new(560.0, 540.0),
        ModalId::LibraryEditRow => iced::Size::new(860.0, 640.0),
        ModalId::LibraryPrimitivePicker => iced::Size::new(760.0, 600.0),
        ModalId::LibraryDocumentOptions => iced::Size::new(580.0, 360.0),
        ModalId::LibraryCreateOptions => iced::Size::new(600.0, 310.0),
        ModalId::LibraryStockCopy => iced::Size::new(520.0, 301.0),
        ModalId::LibraryUpdates => iced::Size::new(800.0, 500.0),
        ModalId::LibraryImport => iced::Size::new(
            crate::library::import_dialog::CARD_W,
            crate::library::import_dialog::CARD_H,
        ),
        ModalId::LibraryCloseConfirm => iced::Size::new(500.0, 234.0),
        ModalId::LibraryDeleteConfirm => iced::Size::new(520.0, 100.0),
        ModalId::LibraryRecovery => iced::Size::new(560.0, 194.0),
        // Height follows the type scale (authored at the 11 px base). The
        // 8 x 6 quick pick (#72) leaves the right column the tallest.
        ModalId::NetColorCustom => iced::Size::new(600.0, crate::styles::chrome_px(300.0)),
    }
}

/// Dialogs that are fixed-size: the confirm and warning class, and the small
/// dialogs. They are not resizable (which disables the maximise / zoom button
/// in winit) and cannot be minimised. The large tool windows (Preferences, ERC,
/// BOM, Print Preview, Annotate, Parameter Manager, Find / Replace, shortcuts,
/// calculator, edit row) keep the normal window behaviour.
pub(crate) fn modal_is_fixed(modal: ModalId) -> bool {
    match modal {
        ModalId::AppQuitConfirm
        | ModalId::ProjectCloseConfirm
        | ModalId::ErrorNotice
        | ModalId::NetlistIncompletePrompt
        | ModalId::AutosaveRecovery
        | ModalId::LibraryRecovery
        | ModalId::RenameDialog
        | ModalId::RemoveDialog
        | ModalId::AnnotateResetConfirm
        | ModalId::ReprefixConfirm
        | ModalId::CreateChildSheet
        | ModalId::LibraryCloseConfirm
        | ModalId::LibraryDeleteConfirm
        | ModalId::About
        | ModalId::GridProperties
        | ModalId::SelectionFilterCustom
        | ModalId::EnableVersionControl
        | ModalId::NetColorCustom
        | ModalId::LibraryPicker
        | ModalId::LibraryPrimitivePicker
        | ModalId::LibraryDocumentOptions
        | ModalId::LibraryCreateOptions
        | ModalId::LibraryStockCopy => true,
        ModalId::AnnotateDialog
        | ModalId::ErcDialog
        | ModalId::MoveSelection
        | ModalId::NetColorPalette
        | ModalId::ParameterManager
        | ModalId::ParameterImport
        | ModalId::PinImport
        | ModalId::Preferences
        | ModalId::FindReplace
        | ModalId::PrintPreview
        | ModalId::BomPreview
        | ModalId::NewProject
        | ModalId::KeyboardShortcuts
        | ModalId::PassiveCalculator
        | ModalId::FirstRunTour
        | ModalId::LibraryEditRow
        | ModalId::LibraryUpdates
        | ModalId::LibraryImport => false,
    }
}

/// The smallest a resizable dialog window may be dragged to, in the units of
/// [`modal_size`]: room for the left column, the preview pane and the footer.
pub(crate) fn modal_min_size(modal: ModalId) -> Option<iced::Size> {
    (modal == ModalId::NewProject).then(|| iced::Size::new(760.0, 380.0))
}

/// The settings `modal`'s window opens with: its size, and fixed (not
/// resizable, not minimisable) when [`modal_is_fixed`].
pub(crate) fn modal_window_settings(modal: ModalId, size: iced::Size) -> iced::window::Settings {
    let fixed = modal_is_fixed(modal);
    iced::window::Settings {
        resizable: !fixed,
        minimizable: !fixed,
        min_size: modal_min_size(modal),
        ..detached_modal_settings(size)
    }
}

/// Window settings for a detached modal.
///
/// The level is `Normal` and the window keeps the OS decorations. A
/// detached modal is therefore a first-class window: it stacks like any
/// other window (never floats above other applications and never covers
/// the in-window modals painted in the main window), shows in the
/// taskbar / Dock, can be moved and resized from its native title bar, and
/// can be raised again after the main window covers it.
///
/// iced 0.14.0 offers no owner/parent relationship: `window::Settings` has
/// no `parent_window`, and `iced_winit` never calls winit's
/// `with_parent_window` / `with_transient_for`. "Stay above my owner only"
/// is therefore not requestable, which is why the window needs to be
/// recoverable on its own. The window title is not a `Settings` field in
/// iced; it comes from `Signex::title`, which uses `view::detached_title::detached_modal_title`.
pub(crate) fn detached_modal_settings(size: iced::Size) -> iced::window::Settings {
    iced::window::Settings {
        size,
        resizable: true,
        decorations: true,
        // The close request must reach `WindowCloseRequested`, which runs
        // the modal's own close message (the Preferences dirty guard).
        exit_on_close_request: false,
        level: iced::window::Level::Normal,
        // iced 0.14 can centre on the screen, not on the owner window (the
        // main window's position is not tracked); see docs/DETACHED_MODALS.md.
        position: iced::window::Position::Centered,
        platform_specific: crate::app::bootstrap::window_platform_specific(),
        ..Default::default()
    }
}

/// Window settings for a detached panel at `position`: resizable, and
/// without the OS decorations when `borderless` (the window then draws its
/// own title strip, mockup row 8). The close request reaches `WindowCloseRequested`.
pub(crate) fn detached_panel_window_settings(
    size: iced::Size,
    position: iced::window::Position,
    borderless: bool,
) -> iced::window::Settings {
    iced::window::Settings {
        size,
        resizable: true,
        decorations: !borderless,
        exit_on_close_request: false,
        position,
        platform_specific: crate::app::bootstrap::window_platform_specific(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{detached_modal_settings, detached_panel_window_settings, move_offset};
    use signex_types::coord::Unit::Mm;

    /// Mockup row 8: a detached panel window drops the OS decorations where it draws
    /// the Graphite title strip, and keeps them where the OS draws the
    /// controls.
    #[test]
    fn a_detached_panel_window_is_borderless_like_the_dialogs() {
        let size = iced::Size::new(420.0, 360.0);
        let at = iced::window::Position::Default;
        let s = detached_panel_window_settings(size, at, true);
        assert!(!s.decorations && s.resizable && !s.exit_on_close_request);
        assert_eq!(s.size, size);
        assert!(detached_panel_window_settings(size, at, false).decorations);
    }

    /// #828 -- `inf` / `nan` / an overflow must not become a move offset.
    #[test]
    fn move_offset_refuses_non_finite_text() {
        for bad in ["nan", "NaN", "inf", "-inf", "1e999", "-1e999"] {
            assert_eq!(move_offset("Move Selection X", bad, Mm), None, "{bad:?}");
        }
    }

    #[test]
    fn move_offset_reads_ordinary_text() {
        assert_eq!(move_offset("Move Selection X", " 2.5 ", Mm), Some(2.5));
        assert_eq!(move_offset("Move Selection X", "-1", Mm), Some(-1.0));
        assert_eq!(move_offset("Move Selection X", "", Mm), Some(0.0));
    }

    /// The desktop names and draws a window by its app id, so a detached
    /// window without one shows up nameless and without an icon.
    #[cfg(target_os = "linux")]
    #[test]
    fn every_window_carries_the_linux_app_id() {
        let size = iced::Size::new(420.0, 360.0);
        let at = iced::window::Position::Default;
        let windows = [
            detached_modal_settings(size),
            detached_panel_window_settings(size, at, true),
            super::modal_window_settings(super::ModalId::NewProject, size),
        ];
        for s in windows {
            let id = s.platform_specific.application_id;
            assert_eq!(id, crate::app::bootstrap::LINUX_APP_ID);
        }
    }

    #[test]
    fn detached_modal_is_not_always_on_top() {
        let s = detached_modal_settings(iced::Size::new(420.0, 180.0));
        assert_eq!(s.level, iced::window::Level::Normal);
    }

    #[test]
    fn confirms_and_small_dialogs_are_fixed_and_tool_windows_are_not() {
        use crate::app::state::ModalId;
        for fixed in [
            ModalId::AppQuitConfirm,
            ModalId::ErrorNotice,
            ModalId::CreateChildSheet,
            ModalId::About,
            ModalId::LibraryDeleteConfirm,
        ] {
            let s = super::modal_window_settings(fixed, super::modal_size(fixed));
            assert!(!s.resizable && !s.minimizable, "{fixed:?}");
        }
        for tool in [
            ModalId::Preferences,
            ModalId::ErcDialog,
            ModalId::BomPreview,
            ModalId::LibraryEditRow,
        ] {
            let s = super::modal_window_settings(tool, super::modal_size(tool));
            assert!(s.resizable && s.minimizable, "{tool:?}");
        }
    }

    #[test]
    fn detached_modal_keeps_requested_size_and_native_decorations() {
        let size = iced::Size::new(900.0, 620.0);
        let s = detached_modal_settings(size);
        assert_eq!(s.size, size);
        assert!(s.resizable);
        assert!(s.decorations);
        assert!(!s.exit_on_close_request);
    }
}
