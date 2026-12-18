//! `Signex::subscription` — keyboard / window / tick event wiring.

use super::super::*;

use crate::app::view::overlay_id::OverlayId;
mod drag;
mod edit_escape;
mod esc_ladder;
mod escape_api;
mod events;
mod modal_ids;
mod notebook_escape;
mod open_overlays;

#[cfg(test)]
mod kit_modal_tests;
mod menu_rungs;
#[cfg(test)]
mod tests;

pub(crate) use modal_ids::modal_overlay_id;

/// Which overlays are open, as the Esc ladder sees them.
///
/// **Built in `update`, not in the subscription** (#535). Until then this
/// was baked into `Subscription::with`, which forced `Hash` and — by
/// choice, not by the bound — `Copy`. That made per-modal payloads
/// unrepresentable: the per-browser delete-confirm rung could not exist,
/// because its Cancel message needs an owned `PathBuf`. Resolving against
/// live state instead drops both, and removes a one-update staleness
/// window as well, since the subscription snapshot was rebuilt only
/// *after* `update` returned — so an Esc in the same frame as a
/// click-Close saw the pre-click world.
///
/// Only [`KeyContext`] stays in the hashed subscription payload now.
#[derive(Clone, Default)]
struct OpenOverlays {
    find_replace_open: bool,
    find_similar_open: bool,
    paste_array_open: bool,
    place_image_open: bool,
    /// The Create Union popover (mockup row 158).
    union_popover_open: bool,
    /// The Smart Paste dialog (mockup row 155).
    smart_paste_open: bool,
    variant_part_edit_open: bool,
    /// The Font list's Add installed font... picker (#3401 Q13).
    installed_font_picker_open: bool,
    /// The Active Bar's Reuse Block picker (#3512).
    reuse_block_picker_open: bool,
    /// The rich note editor, painted in the `TextEdit` slot (#3248).
    rich_note_editor_open: bool,
    kbd_shortcuts_open: bool,
    about_open: bool,
    first_run_tour_open: bool,
    /// The recovery-copy prompt (#1164).
    autosave_recovery_open: bool,
    prefs_open: bool,
    annotate_open: bool,
    erc_open: bool,
    /// The ERC dialog's "Save as profile" form is showing (#1608). Esc
    /// closes it (or its overwrite question) before the dialog itself.
    erc_save_profile_open: bool,
    rename_open: bool,
    remove_open: bool,
    enable_vc_open: bool,
    library_create_options_open: bool,
    library_stock_copy_open: bool,
    passive_calculator_open: bool,
    // #514 — the rest of the Esc ladder. Each closes exactly one gap that
    // used to fall through to the `Tool::Select` reset behind the modal.
    annotate_reset_confirm_open: bool,
    reprefix_confirm_open: bool,
    app_quit_confirm_open: bool,
    project_close_confirm_open: bool,
    create_child_sheet_confirm_open: bool,
    grid_properties_open: bool,
    selection_filter_custom_open: bool,
    new_project_open: bool,
    /// File ▸ Save Project As… (#2908).
    save_project_as_open: bool,
    assign_footprints_open: bool,
    update_pcb_open: bool,
    document_setup_open: bool,
    sheet_numbering_open: bool,
    sheet_sync_open: bool,
    board_reannotate_open: bool,
    /// Remove Unused Pad Shapes or Restore Pad Shapes (#3499).
    board_pad_shapes_open: bool,
    /// Create Rooms from Sheets (#2457).
    create_rooms_open: bool,
    fab_outputs_open: bool,
    diff_pair_classes_open: bool,
    notebook_generate_open: bool,
    board_output_open: bool,
    notebook_pdf_open: bool,
    back_annotate_open: bool,
    compare_board_open: bool,
    compare_board_confirm_open: bool,
    /// Workspace layouts (mockup row 166): Save Layout, Manage Layouts, and Manage's
    /// inline Rename field, which Esc closes before the dialog.
    save_layout_open: bool,
    manage_layouts_open: bool,
    manage_layouts_renaming: bool,
    library_picker_open: bool,
    /// Change Component's compare step: Esc goes Back (mockup row 129).
    library_picker_comparing: bool,
    library_document_options_open: bool,
    library_updates_open: bool,
    library_import_open: bool,
    library_primitive_picker_open: bool,
    close_library_confirm_open: bool,
    /// "Delete Symbol?" (mockup row 137): the active symbol editor's warning.
    symbol_delete_open: bool,
    /// "Delete group X?" (mockup row 107) up in the Length Matching tab
    /// in front.
    length_group_delete_confirm_open: bool,
    /// `None` while no library-recovery dialog is open. `RecoveryDialog`
    /// (`crate::library::recovery`) itself carries a `PathBuf` (and, for
    /// the broken-binding case, a `String`/`Uuid`), so it can't be
    /// embedded directly in this plain-data struct — this discriminant
    /// is the cheap stand-in that lets Esc still pick the right one of
    /// the three dialogs' own Cancel-choice messages.
    recovery_kind: Option<RecoveryKind>,
    error_notice_open: bool,
    /// The notice lives in its own window: it no longer blocks the stack here.
    error_notice_detached: bool,
    netlist_incomplete_prompt_open: bool,
    netlist_prompt_detached: bool,
    print_preview_open: bool,
    bom_preview_open: bool,
    net_color_custom_open: bool,
    /// The `.snxlib` whose Library Browser has a delete-row confirm open,
    /// if any.
    ///
    /// A payload, not a `bool`, because
    /// `LibraryMessage::BrowserDeleteRowCancel` is addressed to a specific
    /// library — the modal is per-browser-tab. This is the field that
    /// could not exist while the struct travelled through
    /// `Subscription::with` as a `Copy` type, which is why this modal was
    /// the one documented hole in the ladder (#514, #526).
    delete_confirm: Option<std::path::PathBuf>,
    /// The `.snxlib` whose Library Browser has the Edit Component
    /// Details modal open, if any. Per-library, like `delete_confirm`.
    edit_row_modal: Option<std::path::PathBuf>,
    /// The canvas, document-tab and Projects-tree right-click menus and the
    /// grid picker: Esc closes the popup and leaves the tool alone (#2349).
    canvas_context_menu_open: bool,
    tab_context_menu_open: bool,
    project_tree_context_menu_open: bool,
    grid_picker_open: bool,
    /// The zoom pill's preset menu is painted (Graphite mockup #64).
    zoom_presets_open: bool,
    /// The status bar's Grid & Snap popover: Esc closes it, not the tool.
    grid_snap_popover_open: bool,
    /// A board counter's popover (#2460): Esc closes it, not the tool.
    board_status_popover_open: bool,
    /// The message that closes an extension title bar item's open popover
    /// (#3072): Esc closes it, not the tool.
    title_bar_popover: Option<Message>,
    /// The Properties part ⋯ menu's close message, for the window whose
    /// panel holds it (#3063).
    part_menu: Option<Message>,
    /// A document pane's ⋯ menu is painted (mockup row 207, #3251).
    pane_menu_open: bool,
    /// The Variant segment's popover (#3152): Esc closes it, not the tool.
    variant_popover_open: bool,
    /// The "Allow agent connections?" confirm an extension asked for
    /// (#4039): a confirm, so it locks the system menu's model rows.
    agent_connections_ask_open: bool,
    /// A full-window surface stands in place of the documents of the window
    /// the Esc is for (#4039). Not an overlay: the canvas overlays then claim
    /// no Esc, as `view::overlay_id` does not paint them, so the first Esc
    /// leaves the surface.
    surface_covers_canvas: bool,
    /// The keys of every open `kit::modal`, by the overlay that paints it. A
    /// modal built on the kit registers its Esc here through its own spec,
    /// so it cannot leak Esc to the canvas tool (#511, #513). The list has
    /// no order: which one is in front is read from `PAINT_ORDER`.
    kit_modals: Vec<(OverlayId, crate::kit::modal::ModalKeys<Message>)>,
}

// `KeyContext` used to live here — the slice of modal state the
// subscription closure branched on before producing any message. #557
// phase 1 deleted it along with the closure: those branches now run in
// `app/dispatch/input.rs` against live state, so the keyboard
// subscription carries no state at all and its identity is constant for
// the process lifetime.

/// Which of the three library-recovery flows is open — see
/// `OpenOverlays::recovery_kind`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum RecoveryKind {
    LibraryMissing,
    GitMissing,
    BrokenBinding,
}
