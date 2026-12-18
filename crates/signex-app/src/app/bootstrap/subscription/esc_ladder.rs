//! The Esc ladder: which open overlay a bare Esc dismisses.

use super::*;

impl OpenOverlays {
    /// The Esc ladder: which modal a bare Esc dismisses. `None` means no
    /// modal claimed the key, so the caller falls through to
    /// `Message::EscapePressed` (the tool reset).
    ///
    /// **Ordering is not decided here.** It is read off
    /// [`PAINT_ORDER`](crate::app::view::overlay_id::PAINT_ORDER) walked
    /// BACKWARD — whatever paints on top wins Esc — so a reorder happens
    /// in exactly one place and reaches the painter and this ladder at
    /// once. Until #535 part 2 this was 25 hand-written `if`s that a doc
    /// comment asked you to keep in the exact reverse of a list in
    /// another file; every ordering bug found across #514's review rounds
    /// was that request not honoured in one spot, and patching the pairs
    /// one at a time kept reintroducing new violations elsewhere.
    ///
    /// [`visible`](crate::app::view::overlay_id::visible) supplies the
    /// blocking-modal cutoff, so the "resolve only within the visible
    /// five" guard is no longer written out here either — it falls out of
    /// walking a shorter slice.
    ///
    /// What this still does NOT quantify over is every modal in the app —
    /// only over *fields of `OpenOverlays`*. That gap is real (see
    /// `every_modal_claims_escape` at the foot of this file) and is
    /// exactly what let #511 (the passive calculator) and #514 (~14 more
    /// modals) ship with no rung at all. A field that IS here and has no
    /// rung is a live bug: Esc falls through and silently resets the
    /// active canvas tool *behind* the open modal.
    /// `every_ladder_field_claims_escape` fails if a new field arrives
    /// without one.
    pub(super) fn escape_message(&self) -> Option<Message> {
        let front = self.front()?;
        match self.kit_keys(front) {
            Some(keys) => Some(keys.escape.clone()),
            None => self.rung(front),
        }
    }

    /// The frontmost overlay that claims Esc: the last one in the visible
    /// part of `PAINT_ORDER` that is open, by its rung or its kit keys. A
    /// canvas overlay under a full-window surface is skipped before either
    /// is read, so a kit modal painted as one claims nothing there (#4039).
    fn front(&self) -> Option<OverlayId> {
        crate::app::view::overlay_id::visible(self.has_blocking_modal())
            .iter()
            .rev()
            .copied()
            .filter(|id| !self.hidden_by_surface(*id))
            .find(|id| self.kit_keys(*id).is_some() || self.rung(*id).is_some())
    }

    /// The painter's gate, term for term (`view::overlay_id::extend_overlay`,
    /// docs/DETACHED_MODALS.md): a canvas overlay under a full-window
    /// surface is not painted (#4039).
    fn hidden_by_surface(&self, id: OverlayId) -> bool {
        self.surface_covers_canvas && id.is_canvas_overlay()
    }

    /// The keys a kit modal painted as `id` registered, if it is open.
    fn kit_keys(&self, id: OverlayId) -> Option<&crate::kit::modal::ModalKeys<Message>> {
        (self.kit_modals.iter())
            .find(|(painted_as, _)| *painted_as == id)
            .map(|(_, keys)| keys)
    }

    /// The kit modal in front, whose spec owns Esc and Enter: `None` when
    /// nothing is open or the frontmost overlay is not a kit modal, so a
    /// kit modal under another dialog or a blocking notice claims nothing.
    pub(super) fn kit_modal_in_front(&self) -> Option<&crate::kit::modal::ModalKeys<Message>> {
        self.kit_keys(self.front()?)
    }

    /// Whether a blocking modal owns the overlay stack — i.e. whether
    /// everything painted after the pre-blocking block is suppressed.
    ///
    /// Mirrors `Signex::has_blocking_modal`
    /// (`app/view/overlays/bars.rs`). The two agreed on three of their
    /// four terms until #547: `print_preview_open` was already false here
    /// once Print Preview had been detached into its own OS window, while
    /// the painter's predicate ignored detachment and kept suppressing —
    /// so the main window painted ZERO overlays behind a detached
    /// preview while Esc still resolved against the ones it wasn't
    /// painting. The painter now carries the same filter and the terms
    /// match one for one.
    fn has_blocking_modal(&self) -> bool {
        (self.error_notice_open && !self.error_notice_detached)
            || (self.netlist_incomplete_prompt_open && !self.netlist_prompt_detached)
            || self.print_preview_open
            || self.net_color_custom_open
    }

    /// Whether a confirm or warning dialog is open, the class that locks
    /// the system menu bar's model rows. Tool windows (ERC, BOM, Preferences,
    /// Annotate, Print Preview, calculator, find/replace, shortcuts) do not.
    pub(super) fn has_locking_confirm(&self) -> bool {
        self.error_notice_open
            || self.netlist_incomplete_prompt_open
            || self.app_quit_confirm_open
            || self.project_close_confirm_open
            || self.create_child_sheet_confirm_open
            || self.new_project_open
            || self.save_project_as_open
            || self.document_setup_open
            || self.rename_open
            || self.remove_open
            || self.annotate_reset_confirm_open
            || self.close_library_confirm_open
            || self.symbol_delete_open
            || self.length_group_delete_confirm_open
            || self.delete_confirm.is_some()
            || self.recovery_kind.is_some()
            || self.autosave_recovery_open
            || self.agent_connections_ask_open
    }

    /// The Cancel/Close message `id` claims for Esc, or `None` when that
    /// overlay is closed — or has no rung by design.
    ///
    /// Arms are listed in `PAINT_ORDER` sequence so a reviewer can read
    /// the array and this match side by side. The match is exhaustive,
    /// which is what makes "a new overlay silently has no Esc" a compile
    /// error instead of a bug report.
    pub(super) fn rung(&self, id: OverlayId) -> Option<Message> {
        // A canvas overlay a surface hides claims no Esc (#4039).
        if self.hidden_by_surface(id) {
            return None;
        }
        match id {
            // ── Pre-blocking block ──────────────────────────────────
            // When a blocking modal is up these five are the ONLY ids
            // `visible` hands back, which is what stops Esc cancelling an
            // invisible dialog behind an export-error card: Alt+F4 sets
            // `app_quit_confirm` with no modal check on that path, and
            // keymap strokes are not modal-gated either, so those flags
            // really can be set while only the blocking card paints.
            //
            // `BomPreview` sits in this prefix without being one of the
            // four blocking members — the "five, not four" oddity the old
            // guard spelled out in prose.
            OverlayId::ErrorNotice => self
                .error_notice_open
                .then(|| Message::Overlay(OverlayMsg::DismissErrorNotice)),
            // Cancel path only — the prompt's other action is "Export
            // anyway (incomplete)", which Esc must never trigger.
            OverlayId::NetlistIncompletePrompt => self
                .netlist_incomplete_prompt_open
                .then(|| Message::Export(ExportMsg::NetlistCancelIncomplete)),
            OverlayId::PrintPreview => self
                .print_preview_open
                .then(|| Message::PrintPreview(PrintPreviewMsg::Close)),
            OverlayId::BomPreview => self
                .bom_preview_open
                .then(|| Message::BomPreview(BomPreviewMsg::Close)),
            OverlayId::NetColorCustom => self
                .net_color_custom_open
                .then(|| Message::NetColor(NetColorMsg::CustomShow(false))),
            OverlayId::LengthGroupDeleteConfirm => self.length_group_delete_confirm_open.then(|| {
                Message::Dock(crate::dock::DockMessage::Panel(
                    crate::panels::PanelMsg::LengthMatching(
                        crate::panels::length_matching::LengthMatchingMsg::GroupDeleteCancelled,
                    ),
                ))
            }),

            // ── Right-click menus and popovers: `menu_rungs.rs` ─────
            OverlayId::ContextMenu
            | OverlayId::TabContextMenu
            | OverlayId::ProjectTreeContextMenu
            | OverlayId::PartMenu
            | OverlayId::GridPicker
            | OverlayId::ZoomPresets
            | OverlayId::GridSnapPopover
            | OverlayId::TitleBarPopover
            | OverlayId::BoardStatusPopover
            | OverlayId::VariantPopover
            | OverlayId::PaneMenu => self.menu_rung(id),

            // The rich note editor shares the in-place text slot; Esc cancels
            // it even when a toolbar button, not the source, has the focus
            // (#3248). The one-line text edit has its own Esc.
            OverlayId::TextEdit => self
                .rich_note_editor_open
                .then(|| Message::from(crate::app::rich_note::RichNoteMsg::CancelPressed)),

            // ── Editor chrome, menus, pickers, panels: no rung ───────
            // None of these is a modal. The symbol editor's menu closes from
            // its own Esc (`escape_editor_or_tool_reset`).
            //
            // `FootprintAlign` looks like an omission and is not. #370
            // gives the footprint Align… dialog an Esc of its own,
            // resolved in `dispatch/mod.rs` AFTER this ladder returns
            // `None`. Folding it in here would rank it at paint slot 11,
            // i.e. above `BomPreview` at slot 4, changing what Esc does
            // when both are open. Arguably a fix — align does paint on
            // top — but a behaviour change, and part 2 is a derivation.
            OverlayId::PlacementPaused
            | OverlayId::AgentApproval
            | OverlayId::SchematicActiveBar
            | OverlayId::CanvasZoomPill
            | OverlayId::CanvasOrientation
            | OverlayId::FootprintActiveBar
            | OverlayId::FootprintContextMenu
            | OverlayId::FootprintMoveBy
            | OverlayId::FootprintAlign
            | OverlayId::SymbolEditorActiveBar
            | OverlayId::PcbActiveBar
            | OverlayId::SymbolMoveBy
            | OverlayId::SymbolContextMenu
            | OverlayId::ActiveBarMenu
            | OverlayId::ComponentsRowContextMenu
            | OverlayId::StartRowContextMenu
            // Its Esc is `layout_row_menu_escape` (`dispatch/escape.rs`).
            | OverlayId::LayoutRowMenu
            | OverlayId::LayerTabContextMenu
            | OverlayId::PanelList
            | OverlayId::DockDragZone
            | OverlayId::ComponentsRowDragLabel
            | OverlayId::FloatingPanels
            | OverlayId::DockDropTargetLabel
            // A toast is not a modal: it times out, and Esc stays the canvas's.
            | OverlayId::ShellToasts => None,

            // ── Dialogs ─────────────────────────────────────────────
            OverlayId::Preferences => self
                .prefs_open
                .then(|| Message::Preferences(PreferencesMsg::Close)),
            OverlayId::FindReplace => self
                .find_replace_open
                .then(|| Message::FindReplaceMsg(crate::find_replace::FindReplaceMsg::Close)),
            OverlayId::FindSimilar => self.find_similar_open.then(|| {
                Message::Selection(
                    crate::app::selection_request::SelectionRequest::FindSimilar(
                        crate::find_similar::FindSimilarMsg::Closed,
                    ),
                )
            }),
            OverlayId::PasteArray
            | OverlayId::UnionPopover
            | OverlayId::SmartPaste
            | OverlayId::PlaceImage
            | OverlayId::VariantPartEdit
            | OverlayId::InstalledFontPicker
            | OverlayId::ReuseBlockPicker => self.edit_escape(id),
            OverlayId::KeyboardShortcuts => self
                .kbd_shortcuts_open
                .then(|| Message::Overlay(OverlayMsg::CloseKeyboardShortcuts)),
            OverlayId::About => self
                .about_open
                .then(|| Message::Overlay(OverlayMsg::CloseAbout)),
            OverlayId::PassiveCalculator => self
                .passive_calculator_open
                .then(|| Message::Overlay(OverlayMsg::ClosePassiveCalculator)),
            OverlayId::FirstRunTour => self
                .first_run_tour_open
                .then(|| Message::Overlay(OverlayMsg::DismissFirstRunTour)),
            // "Decide later": Esc must neither load nor delete the copy.
            OverlayId::AutosaveRecovery => self.autosave_recovery_open.then(|| {
                Message::Autosave(crate::autosave::AutosaveMsg::Recovery(
                    crate::autosave::RecoveryChoice::Later,
                ))
            }),
            OverlayId::RenameDialog => self.rename_open.then(|| Message::Rename(RenameMsg::Close)),
            OverlayId::RemoveDialog => self.remove_open.then(|| Message::Remove(RemoveMsg::Close)),
            OverlayId::ProjectCloseConfirm => self
                .project_close_confirm_open
                .then(|| Message::Project(ProjectMsg::CloseConfirm(ProjectCloseChoice::Cancel))),
            OverlayId::CreateChildSheetConfirm => self
                .create_child_sheet_confirm_open
                .then(|| Message::Project(ProjectMsg::CreateChildSheetAnswered { create: false })),
            OverlayId::AppQuitConfirm => self
                .app_quit_confirm_open
                .then(|| Message::Project(ProjectMsg::AppQuitConfirm(ProjectCloseChoice::Cancel))),
            OverlayId::EnableVersionControl => self
                .enable_vc_open
                .then(|| Message::EnableVersionControl(EnableVersionControlMsg::Close)),
            OverlayId::GridProperties => self
                .grid_properties_open
                .then(|| Message::GridProperties(GridPropertiesMsg::Close)),
            OverlayId::SelectionFilterCustom => self
                .selection_filter_custom_open
                .then(|| Message::SelectionFilter(SelectionFilterMsg::CloseCustom)),
            OverlayId::NewProject => self
                .new_project_open
                .then(|| Message::from(crate::app::NewProjectMsg::CancelRequested)),
            // Waits, like Cancel, while the copy is written.
            OverlayId::SaveProjectAs => self
                .save_project_as_open
                .then(|| Message::from(crate::app::SaveProjectAsMsg::CancelRequested)),
            OverlayId::AssignFootprints => self
                .assign_footprints_open
                .then(|| Message::from(crate::app::AssignFootprintsMsg::CancelRequested)),
            OverlayId::SheetNumbering => self
                .sheet_numbering_open
                .then(|| Message::from(crate::app::SheetNumberingMsg::CancelRequested)),
            OverlayId::SheetSync => self
                .sheet_sync_open
                .then(|| Message::from(crate::app::SheetSyncMsg::CancelRequested)),
            // A kit modal: its own spec claims Esc first (`kit_modals`).
            OverlayId::DeviceSheetPicker => None,
            OverlayId::BoardReannotate => self
                .board_reannotate_open
                .then(|| Message::from(crate::app::BoardReannotateMsg::CancelRequested)),
            OverlayId::BoardPadShapes => self
                .board_pad_shapes_open
                .then(|| Message::from(crate::app::PadShapesMsg::CancelRequested)),
            OverlayId::CreateRooms => self
                .create_rooms_open
                .then(|| Message::from(crate::app::rooms::CreateRoomsMsg::Cancelled)),
            OverlayId::FabOutputs => self
                .fab_outputs_open
                .then(|| Message::from(crate::app::FabOutputsMsg::CancelRequested)),
            OverlayId::DiffPairClasses => self
                .diff_pair_classes_open
                .then(|| Message::from(crate::app::DiffPairClassesMsg::CancelRequested)),
            OverlayId::NotebookGenerate | OverlayId::NotebookPdf => self.notebook_escape(id),
            OverlayId::BoardOutput => self
                .board_output_open
                .then(|| Message::from(crate::app::BoardOutputMsg::Closed)),
            OverlayId::BackAnnotate => self
                .back_annotate_open
                .then(|| Message::from(crate::app::BackAnnotateMsg::CloseRequested)),
            OverlayId::CompareBoard => self
                .compare_board_open
                .then(|| Message::from(crate::app::CompareBoardMsg::CloseRequested)),
            // The child confirmation outranks its dialog: Esc cancels it
            // and leaves the report open.
            OverlayId::CompareBoardConfirm => self
                .compare_board_confirm_open
                .then(|| Message::from(crate::app::CompareBoardMsg::ApplyCancelled)),
            OverlayId::AnnotateDialog => self
                .annotate_open
                .then(|| Message::Annotate(AnnotateMsg::CloseDialog)),
            // Child confirm of the annotate dialog, with its own Cancel
            // (`CloseResetConfirm`, not `CloseDialog`). It outranks its
            // parent — closing the parent first would orphan the confirm —
            // and it outranks it because it paints later, which
            // `PAINT_ORDER` now states instead of a comment asking you to
            // take it on trust.
            OverlayId::AnnotateResetConfirm => self
                .annotate_reset_confirm_open
                .then(|| Message::Annotate(AnnotateMsg::CloseResetConfirm)),
            // Child of the annotate dialog like the reset confirm; Esc cancels,
            // it must never confirm a rewrite of the whole project.
            OverlayId::ReprefixConfirm => self
                .reprefix_confirm_open
                .then(|| Message::Annotate(AnnotateMsg::ReprefixCancelled)),
            // The Save-as form is a child panel of the dialog: Esc closes it
            // (or steps back from its overwrite question) and never writes.
            OverlayId::ErcDialog => self.erc_open.then(|| {
                if self.erc_save_profile_open {
                    Message::Erc(ErcMsg::ProfileSaveCancelled)
                } else {
                    Message::Erc(ErcMsg::CloseDialog)
                }
            }),
            OverlayId::UpdatePcb => self
                .update_pcb_open
                .then(|| Message::from(crate::app::UpdatePcbMsg::CloseRequested)),
            OverlayId::DocumentSetup => self
                .document_setup_open
                .then(|| Message::from(crate::app::DocumentSetupMsg::CancelRequested)),
            // An open Rename field closes first and keeps the dialog.
            OverlayId::ManageLayouts => self.manage_layouts_open.then(|| {
                use crate::workspace_layouts::ManageLayoutsMsg;
                if self.manage_layouts_renaming {
                    Message::from(ManageLayoutsMsg::RenameCancelled)
                } else {
                    Message::from(ManageLayoutsMsg::Closed)
                }
            }),
            OverlayId::SaveLayout => self
                .save_layout_open
                .then(|| Message::from(crate::workspace_layouts::SaveLayoutMsg::Cancelled)),

            // ── Library modals ──────────────────────────────────────
            OverlayId::LibraryPicker => self.library_picker_open.then(|| {
                use crate::library::messages::{LibraryMessage, PlacedPartMsg};
                Message::Library(if self.library_picker_comparing {
                    LibraryMessage::PlacedPart(PlacedPartMsg::ChangeBackPressed)
                } else {
                    LibraryMessage::ClosePicker
                })
            }),
            // Addressed to ONE library, like `DeleteConfirm`.
            OverlayId::EditRowModal => self.edit_row_modal.clone().map(|library_path| {
                Message::Library(crate::library::messages::LibraryMessage::BrowserEdit {
                    library_path,
                    msg: crate::library::messages::BrowserEditMsg::Cancel,
                })
            }),
            // The one rung carrying owned data, and the reason the ladder
            // moved out of the subscription in part 1: this Cancel is
            // addressed to ONE library, and a `PathBuf` could not ride
            // inside the old `Copy` payload.
            OverlayId::DeleteConfirm => self.delete_confirm.clone().map(|library_path| {
                Message::Library(
                    crate::library::messages::LibraryMessage::BrowserDeleteRowCancel {
                        library_path,
                    },
                )
            }),
            OverlayId::PrimitivePicker => self.library_primitive_picker_open.then(|| {
                Message::Library(crate::library::messages::LibraryMessage::PrimitivePicker(
                    crate::library::messages::PrimitivePickerMsg::Cancel,
                ))
            }),
            OverlayId::DocumentOptions => self.library_document_options_open.then(|| {
                Message::Library(crate::library::messages::LibraryMessage::DocumentOptionsCancel)
            }),
            OverlayId::CreateOptions => self.library_create_options_open.then(|| {
                Message::Library(
                    crate::library::messages::LibraryMessage::LibraryCreateOptionsCancel,
                )
            }),
            OverlayId::CloseLibraryConfirm => self.close_library_confirm_open.then(|| {
                Message::Library(
                    crate::library::messages::LibraryMessage::CloseLibraryConfirm(
                        crate::library::messages::CloseLibraryChoice::Cancel,
                    ),
                )
            }),
            OverlayId::LibraryRecovery => self.recovery_kind.map(|kind| match kind {
                RecoveryKind::LibraryMissing => Message::Library(
                    crate::library::messages::LibraryMessage::RecoveryLibraryMissing(
                        crate::library::recovery::LibraryMissingChoice::Cancel,
                    ),
                ),
                RecoveryKind::GitMissing => Message::Library(
                    crate::library::messages::LibraryMessage::RecoveryGitMissing(
                        crate::library::recovery::GitMissingChoice::Cancel,
                    ),
                ),
                RecoveryKind::BrokenBinding => Message::Library(
                    crate::library::messages::LibraryMessage::RecoveryBrokenBinding(
                        crate::library::recovery::BrokenBindingChoice::Cancel,
                    ),
                ),
            }),
            OverlayId::SymbolDeleteConfirm => self.symbol_delete_open.then(|| {
                Message::Dock(crate::dock::DockMessage::Panel(
                    crate::panels::PanelMsg::SchLibraryDeleteCancelled,
                ))
            }),
            // A kit confirm: its own spec claims Esc (Cancel) first (#4039);
            // the rung is the same Cancel.
            OverlayId::AgentConnectionsAsk => self.agent_connections_ask_open.then(|| {
                Message::Preferences(crate::app::PreferencesMsg::AgentConnectionsAnswered(false))
            }),

            // ── Painted last ────────────────────────────────────────
            // The command palette and the chord recorder swallow keyboard
            // input wholesale before the ladder is reached, so their Esc
            // lives in `app/dispatch/input.rs` — `claim_command_palette`
            // and `claim_keymap_recorder`, which resolve against live
            // `ui_state` and never reach this table (#557). The hover
            // tooltip is not dismissible at all.
            OverlayId::CommandPalette | OverlayId::HoverTooltip => None,
            OverlayId::StockCopy => self.library_stock_copy_open.then(|| {
                Message::Library(crate::library::messages::LibraryMessage::StockCopy(
                    crate::library::stock_copy::StockCopyMsg::Cancelled,
                ))
            }),
            OverlayId::LibraryUpdates => self.library_updates_open.then(|| {
                Message::Library(crate::library::messages::LibraryMessage::LibraryUpdatesCancel)
            }),
            OverlayId::LibraryImport => self.library_import_open.then(|| {
                Message::Library(crate::library::import_dialog::msg(
                    crate::library::import_dialog::ImportDialogMsg::Closed,
                ))
            }),
        }
    }
}
