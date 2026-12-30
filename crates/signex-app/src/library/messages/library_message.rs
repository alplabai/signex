//! `LibraryMessage` — the top-level library message enum, folded into
//! `Message::Library`. Split from `library/messages/mod.rs`.

use std::path::PathBuf;

use signex_library::{PrimitiveKind, RowId, UseSite};

use super::super::state::PrimitivePickerTarget;
use super::{
    BrowserEditMsg, CloseLibraryChoice, EditorMsg, FootprintEditorMsg, PickerMsg, PrimitiveEdit,
    PrimitivePickerMsg, SettingsMsg,
};
use crate::app::core::editor_address::EditorAddress;
use crate::app::core::resolved_placement::ResolvedPlacement;

/// Top-level library message — folded into [`Message::Library`](crate::app::Message::Library).
#[derive(Debug, Clone)]
pub enum LibraryMessage {
    /// File ▸ Library ▸ Open Library… — runs the file picker
    /// on the directory level and lands in [`LibraryMessage::OpenLibraryAt`].
    OpenLibraryDialog,
    /// Result of the `rfd` directory pick. `None` = user cancelled.
    OpenLibraryAt(Option<PathBuf>),
    /// Close an open library (drops the adapter + every editor window
    /// pointing at it). No-op when the path isn't currently open.
    CloseLibrary(PathBuf),
    /// Show the close-library confirmation modal carrying the list of
    /// dirty editor addresses the user is about to lose. Keyed by
    /// `EditorAddress` because Component Preview editors live as tabs,
    /// not as OS windows.
    ConfirmCloseLibrary {
        library_path: PathBuf,
        dirty_editors: Vec<EditorAddress>,
    },
    /// User picked Save All / Discard All / Cancel in the close prompt.
    CloseLibraryConfirm(CloseLibraryChoice),
    /// File ▸ Library ▸ Place Component… — opens the picker modal.
    OpenPicker,
    /// Dismiss the picker modal (Esc / X / outside click).
    ClosePicker,
    // ── New Component flow ────────────────────────────────────────────
    /// File ▸ Library ▸ New Component… — opens the New Component modal.
    NewComponent,
    /// Project tree → right-click → Add New to Project ▸ Component
    /// Library. Carries the active project's root directory; the
    /// dispatcher opens the file picker's save dialog with
    /// `.snxlib` filter so the user picks the library's name and
    /// location (defaults to `<root>/<project>-lib/<project>-lib.snxlib` for the
    /// common project-local case, but the user can navigate anywhere
    /// for a shared library). On confirm, dispatches
    /// `CreateLibraryAtPath` with the chosen path.
    CreateLibraryAt(std::path::PathBuf),
    /// Resolution of the "New Component Library" save-as dialog —
    /// `project_path` is the project the library should attach to
    /// (the same file the original `CreateLibraryAt` carried);
    /// `lib_path` is the user's chosen `.snxlib/` directory path.
    /// Opens the New Library dialog seeded with `(project_path,
    /// lib_path, use_lfs = false)` so the user can opt into Git LFS
    /// for binary 3D models. Confirming the modal calls
    /// `crate::library::commands::register_pending_library` —
    /// nothing hits disk until the user saves the project (Ctrl+S).
    CreateLibraryAtPath {
        project_path: std::path::PathBuf,
        lib_path: std::path::PathBuf,
    },
    /// New Library dialog — toggle the "Use Git LFS for binary
    /// 3D models" switch. Default is off.
    LibraryCreateOptionsToggleLfs,
    /// Toggle the "Enable version control" switch on the New
    /// Library dialog. Off by default — fresh libraries land
    /// as plain files; flipping this on triggers `git init` at
    /// create time.
    LibraryCreateOptionsToggleGit,
    /// New Library dialog — Create Library button. Registers
    /// a pending library via
    /// `commands::register_pending_library` and stashes the spec on
    /// `LoadedProject.pending_libraries`. The actual `.snxlib/`
    /// directory + git scaffolding are deferred to project save
    /// (`commands::create_pending_library`), per the
    /// "wait for explicit user save" invariant.
    LibraryCreateOptionsConfirm,
    /// New Library dialog — Cancel button (or Esc). Drops the
    /// modal state without creating anything.
    LibraryCreateOptionsCancel,
    /// New Library dialog — "Choose another location…" on the refusal
    /// banner. Closes the dialog and reopens the New Library save-as
    /// picker for the same project; nothing is written.
    LibraryCreateOptionsRelocateRequested,
    /// New Library dialog — "Open existing library" on the banner shown when
    /// a library is already at the path. Closes the dialog and opens it.
    LibraryCreateOptionsOpenExistingRequested,
    /// F34 — Save-As dialog confirmed for a new symbol library file
    /// (`.snxsym`). Writes an empty `SymbolFile` to the picked path,
    /// refreshes the cached library file enumeration so the project
    /// tree shows the new node, and opens the file as a primitive
    /// editor tab.
    AddLibrarySymbolFilePicked {
        project_id: crate::app::ProjectId,
        path: PathBuf,
    },
    /// F34 — Save-As dialog confirmed for a new footprint library
    /// file (`.snxfpt`). Writes an empty `Footprint` to the picked
    /// path, refreshes the cached library file enumeration, and
    /// opens the file as a primitive editor tab.
    AddLibraryFootprintFilePicked {
        project_id: crate::app::ProjectId,
        path: PathBuf,
    },
    /// The off-thread write behind `AddLibrary{Symbol,Footprint}FilePicked`
    /// finished; on success the file is registered on `project_id` (the
    /// project the dialog was opened for) and opened as a primitive tab.
    AddLibraryFileWritten {
        project_id: crate::app::ProjectId,
        path: PathBuf,
        result: Result<(), String>,
    },
    /// Library Browser tab strip → "+ Add Table". Flips the
    /// browser into add-table mode where the strip's right edge
    /// shows a name input + Confirm/Cancel.
    BrowserBeginAddTable {
        library_path: PathBuf,
    },
    /// Live-edit of the `+ Add Table` name buffer.
    BrowserSetNewTableName {
        library_path: PathBuf,
        value: String,
    },
    /// Cancel the inline `+ Add Table` form without writing.
    BrowserCancelAddTable {
        library_path: PathBuf,
    },
    /// Confirm `+ Add Table` — calls `create_empty_table` on the
    /// adapter, refreshes the browser cache, switches the active
    /// tab to the new table.
    BrowserConfirmAddTable {
        library_path: PathBuf,
    },
    /// Remove an empty table, from its sidebar row's right-click menu.
    /// Adapter refuses non-empty deletes with `Conflict`; the error
    /// surfaces in `LibraryBrowserState.delete_error` so the sidebar
    /// can show "table is not empty" inline.
    BrowserDeleteTable {
        library_path: PathBuf,
        table: String,
    },
    /// A sidebar table row was right-clicked: open or close its menu
    /// (Rename, Remove).
    BrowserTableMenuToggled {
        library_path: PathBuf,
        table: String,
    },
    /// Dismiss the inline delete-table error message.
    BrowserDismissDeleteError {
        library_path: PathBuf,
    },
    /// "Commit now" on the uncommitted-changes banner: retry the git commit
    /// of everything the library saved without one (#858).
    BrowserCommitPending {
        library_path: PathBuf,
    },
    /// The off-thread "Commit now" finished.
    BrowserCommitPendingDone {
        library_path: PathBuf,
        result: Result<signex_library::CommitOutcome, String>,
        /// What no commit of the library holds after it, if that was told.
        commits: Option<(uuid::Uuid, crate::library::access::CommitState)>,
        /// Where the store kept the library open for it.
        at: Option<crate::library::access::OpenAt>,
    },
    /// Rename, from a sidebar table row's right-click menu — flip the
    /// matching row into edit mode (text input replaces label).
    BrowserBeginRenameTable {
        library_path: PathBuf,
        table: String,
    },
    /// Live-edit of the inline rename buffer.
    BrowserSetRenameName {
        library_path: PathBuf,
        value: String,
    },
    /// Cancel the inline rename without writing.
    BrowserCancelRenameTable {
        library_path: PathBuf,
    },
    /// Confirm — calls `rename_table` on the adapter, swaps every
    /// in-memory reference to the table over to the new name.
    BrowserConfirmRenameTable {
        library_path: PathBuf,
    },
    // ─────────────────────────────────────────────────────────────────
    /// Open a Component Preview tab for the row identified by
    /// `(library_path, table, row_id)`.
    OpenComponentRow {
        library_path: PathBuf,
        table: String,
        row_id: RowId,
    },
    /// Open the `.snxsym` / `.snxfpt` at `path` in its editor tab. Fired
    /// by the Component Preview's Open Symbol / Footprint Editor buttons;
    /// a stock primitive goes to Copy to Library (#813).
    OpenPrimitiveEditor {
        path: PathBuf,
    },
    /// [`Self::OpenPrimitiveEditor`] for a footprint, remembering the row
    /// the button was on: Renumber Pads names that row's symbol pins (#3286).
    OpenFootprintEditorFromRow {
        path: PathBuf,
        row: EditorAddress,
    },
    /// Inner Component Preview message — keyed by
    /// `(library_path, table, row_id)`.
    EditorEvent {
        library_path: PathBuf,
        table: String,
        row_id: RowId,
        msg: EditorMsg,
    },
    /// Picker modal interaction.
    Picker(PickerMsg),
    /// Settings ▸ Library ▸ Distributor APIs panel updates.
    Settings(SettingsMsg),
    /// Click a Where-Used row in the editor → jump to the project /
    /// sheet / instance.
    JumpToUseSite(UseSite),
    /// No-op sink — used by the diff preview canvases in the History tab.
    Noop,
    /// Picker → user clicked Place. Embeds the library row into the
    /// active schematic engine.
    PlaceLibraryComponent {
        library_path: PathBuf,
        table: String,
        row_id: RowId,
    },
    /// Completion of the off-thread read behind `PlaceLibraryComponent`.
    /// `target_sheet` is the sheet that was active when the gesture
    /// started; the handler refuses to arm anywhere else, and `arm_epoch`
    /// (the placement epoch then) lets it ignore a read the user cancelled.
    LibraryComponentResolved {
        target_sheet: PathBuf,
        arm_epoch: u64,
        library_path: PathBuf,
        result: Result<Box<ResolvedPlacement>, String>,
    },
    /// Completion of the off-thread read of a row placed on a board (#2364).
    /// `board` and `window` are where the gesture started; `arm_epoch` lets
    /// the handler ignore a read the user cancelled.
    BoardPartResolved {
        board: PathBuf,
        window: Option<iced::window::Id>,
        arm_epoch: u64,
        result: Result<Box<ResolvedBoardPart>, BoardPartError>,
    },
    /// The off-thread designator scan of a project finished; `generation`
    /// is the request it answers, an older one is dropped.
    DesignatorsScanned {
        generation: u64,
        result: std::sync::Arc<
            Result<std::sync::Arc<crate::app::designator_scan::DesignatorScan>, String>,
        >,
    },
    /// Completion of the off-thread read behind a placed symbol's switch
    /// to another drawing of its row (#1230). `target_sheet` is the sheet
    /// that was active when the switch started.
    SymbolChoiceResolved {
        target_sheet: PathBuf,
        /// The engine instance that held the sheet when the switch started;
        /// a re-opened document is a different instance.
        engine_instance: u64,
        symbol_id: uuid::Uuid,
        /// Request number among the switches of `symbol_id`.
        request: u64,
        /// The drawing's name in the row ("IEC"), for messages.
        label: String,
        result: Result<Box<ResolvedSymbolChoice>, String>,
    },
    /// An action on the selected placed part: Open Datasheet, Edit Symbol,
    /// Change Component (#1301, #1262, #1260), and their follow-ups.
    PlacedPart(super::PlacedPartMsg),
    /// Internal trace-only signal: a Component Preview tab was
    /// opened for the given address. Fired alongside
    /// `OpenComponentRow` so downstream observers can attach to a
    /// single message.
    ComponentPreviewOpened {
        path: PathBuf,
        table: String,
        row_id: RowId,
    },
    /// Inner-message envelope for events fired from a standalone
    /// primitive editor tab (`.snxsym` / `.snxfpt`). Keyed by file
    /// path so the dispatcher can locate the matching
    /// `SymbolDocument` / `FootprintDocument` in
    /// `DocumentState.symbol_editors` / `footprint_editors`. Mirrors
    /// the `EditorEvent` shape used for Component Preview tabs but
    /// with a path identity instead of `(library_path, table, row_id)`.
    PrimitiveEditorEvent {
        path: PathBuf,
        msg: PrimitiveEdit,
    },
    /// The footprint canvas ticked a sketch drag (`SketchMovePoint` or
    /// `SketchMoveLine`) in the editor at `path`. A footprint tab runs it as
    /// `footprint_sketch_move`; a board sketch as its own edit (#3720).
    SketchDragTicked {
        path: PathBuf,
        tick: FootprintEditorMsg,
    },
    // ── Library Browser tab ──────────────────────────────────────────
    /// Open the Library Browser tab for `.snxlib` at `library_path`.
    /// Mounts the library if not already mounted, then pushes a
    /// `TabKind::LibraryBrowser(path)` tab (or activates the existing
    /// one when the path is already open).
    OpenLibraryBrowser(PathBuf),
    /// Tools ▸ Library Editor was chosen: focus an open Library Browser
    /// tab, else open the first open library's (#2247).
    LibraryEditorRequested,
    /// A `.snxlib` mount prepared off the UI thread has finished — issue
    /// #99 part 2c. Produced by
    /// `library::mount::prepare_mount_off_thread`, handled in
    /// `app/dispatch/library/mod.rs`.
    ///
    /// Carries only the path plus a one-shot cell. What happens next —
    /// open a Library Browser tab, or stay silent — is deliberately
    /// *not* in this message: the handler reads the intent from
    /// `LibraryState::pending_mounts`, because a second request for the
    /// same path can have upgraded it while this preparation was in
    /// flight. A cell whose path is no longer pending was cancelled by
    /// `close_library` and is discarded.
    MountFinished {
        path: PathBuf,
        prepared: crate::library::mount::PreparedMountCell,
    },
    /// Confirm on the Trust this library server card: save `origin` as
    /// confirmed, then mount `path` again with `intent`.
    OriginTrustConfirmed {
        origin: String,
        path: PathBuf,
        intent: crate::library::mount::MountIntent,
    },
    /// The confirmed origin was written to the user's settings (`saved`), so
    /// the mount of `path` can be requested again.
    OriginTrustSaved {
        origin: String,
        path: PathBuf,
        intent: crate::library::mount::MountIntent,
        saved: bool,
    },
    /// A library write that `update` handed to a worker (#893) is over.
    WriteFinished(Box<crate::library::writes::WriteDone>),
    /// An off-thread library refresh (#1374) has read the library. Applied
    /// only while `generation` is still the latest for `path`; a result
    /// superseded by a newer refresh, or for a closed library, is dropped.
    RefreshFinished {
        path: PathBuf,
        generation: u64,
        snapshot: crate::library::refresh::RefreshSnapshotCell,
    },
    /// The worker that re-resolves open Component Previews after a
    /// primitive save has read (#859). Applied only while it is the newest
    /// plan for its library; a stale one is dropped.
    PreviewsReread {
        readout: crate::library::preview_refresh::PreviewReadoutCell,
    },
    /// A Component Preview's row was re-read off the UI thread (#859).
    /// Applied only if it is still the newest reload of that preview.
    EditorReloaded {
        readout: crate::library::shared_resolver::OneShotCell<
            crate::library::preview_reads::EditorReloadOutcome,
        >,
    },
    /// The primitives a Component Preview tab shows were looked up off the
    /// UI thread the first time it was visited (#859).
    PreviewTabResolved {
        readout: crate::library::shared_resolver::OneShotCell<
            crate::library::preview_reads::TabResolveOutcome,
        >,
    },
    /// The symbol Renumber Pads read for its Mapped pin column landed
    /// (#3286): the footprint editor at `path`, the row and the symbol the
    /// read was asked for.
    RenumberSymbolRead {
        path: PathBuf,
        address: EditorAddress,
        symbol: signex_library::PrimitiveRef,
        readout: crate::library::shared_resolver::OneShotCell<
            crate::library::editor::footprint::PinNames,
        >,
    },
    /// The two symbols of an alternate-symbol pick were looked up off the UI
    /// thread (#1756). Applied only to the preview, as it still is, that the
    /// pick was made on.
    AlternateSymbolResolved {
        readout: crate::library::shared_resolver::OneShotCell<
            crate::library::alternate_reads::AlternateOutcome,
        >,
    },
    /// The bindings of the selected library row were looked up off the UI
    /// thread for the Properties panel (#859). Kept only while it is the
    /// read that was asked for.
    RowSummariesRead {
        generation: u64,
        readout: crate::library::shared_resolver::OneShotCell<
            crate::library::row_summaries::RowSummaries,
        >,
    },
    /// Active table change inside a Library Browser tab — clicked one
    /// of the category tabs in the strip.
    BrowserSelectTable {
        library_path: PathBuf,
        table: String,
    },
    /// Search-buffer edit inside a Library Browser tab.
    BrowserSearchChanged {
        library_path: PathBuf,
        value: String,
    },
    /// A range filter on a parameter column of this Library Browser tab.
    BrowserRangeFilter {
        library_path: PathBuf,
        msg: super::RangeFilterMsg,
    },
    /// Column-header click — toggles sort direction on the matching
    /// key, or sets ascending sort if a different column is clicked.
    /// Stage 8 of `v0.9-snxlib-as-file-plan.md`. The `column_key` is
    /// the stable identifier from `ColumnKind::sort_key()`
    /// (`"internal_pn"`, `"manufacturer"`, `"mpn"`, `"tags"`, or
    /// `"parameters.<key>"`).
    BrowserSortColumn {
        library_path: PathBuf,
        column_key: String,
    },
    /// Row click inside the browser grid — selects the row, drives
    /// the side preview pane.
    BrowserSelectRow {
        library_path: PathBuf,
        table: String,
        row_id: RowId,
    },
    /// The browser grid's scrollable moved. Carries the scroll offset the
    /// grid windows its rows from.
    BrowserGridScrolled {
        library_path: PathBuf,
        offset_y: f32,
    },
    /// The browser grid was laid out at a new height (a resize, including
    /// one the scrollable does not report because the rows now fit).
    BrowserGridResized {
        library_path: PathBuf,
        viewport_h: f32,
    },
    /// User clicked the Add Component button (inside the empty-state
    /// CTA, the action row, or the "+" tab). Pre-sets the New
    /// Component modal to the active library + table.
    BrowserAddComponent {
        library_path: PathBuf,
        /// Pre-selected destination table — `None` from the empty
        /// state CTA when the library has no tables yet.
        table: Option<String>,
    },
    /// User clicked Delete Selected on the browser action row. Phase 2
    /// — opens the confirm modal; the actual delete happens via
    /// `BrowserDeleteRowConfirm` only if the user confirms.
    BrowserDeleteRowRequest {
        library_path: PathBuf,
        table: String,
        row_id: RowId,
    },
    /// User clicked Delete in the confirm modal — fires the actual
    /// `adapter.delete_row` call.
    BrowserDeleteRowConfirm {
        library_path: PathBuf,
        table: String,
        row_id: RowId,
    },
    /// User dismissed the delete confirm modal without deleting.
    BrowserDeleteRowCancel {
        library_path: PathBuf,
    },
    /// Open the Symbol/Footprint primitive picker modal. `target`
    /// determines what happens when the user picks something.
    OpenPrimitivePicker {
        kind: PrimitiveKind,
        target: PrimitivePickerTarget,
    },
    /// Inner-message envelope for primitive picker events.
    PrimitivePicker(PrimitivePickerMsg),
    /// "Edit Details" on the selected browser row → opens the Edit
    /// Component Details modal. Loads the row from the cached tables
    /// and seeds `EditRowModalState.draft`.
    BrowserOpenEditModal {
        library_path: PathBuf,
        table: String,
        row_id: RowId,
    },
    /// Inner-message envelope for events fired by the Edit Component
    /// Details modal. Keyed by library_path so the dispatcher can find
    /// the matching `LibraryBrowserState.edit_modal`.
    BrowserEdit {
        library_path: PathBuf,
        msg: BrowserEditMsg,
    },
    /// Live edit of a cell in the browser grid (Deliverable C).
    /// Updates the per-cell edit buffer; the change is flushed to the
    /// row on `BrowserCellCommit` (Enter / blur).
    BrowserCellEdit {
        library_path: PathBuf,
        row_id: RowId,
        column: String,
        value: String,
    },
    /// Commit the per-cell edit buffer to the row and persist via
    /// `adapter.update_row`. Drops the buffer entry on success.
    BrowserCellCommit {
        library_path: PathBuf,
        table: String,
        row_id: RowId,
        column: String,
    },
    /// Drop the per-cell edit buffer (Esc).
    BrowserCellCancel {
        library_path: PathBuf,
        row_id: RowId,
        column: String,
    },
    /// Pick a lifecycle filter mode for the active Library Browser tab.
    /// Drives which rows render in the grid (Stage 18 of
    /// `v0.9-snxlib-as-file-plan.md` — surfaces `ComponentRow.state` as
    /// a first-class browser filter).
    BrowserSetLifecycleFilter {
        library_path: PathBuf,
        filter: super::super::state::LifecycleFilter,
    },
    /// Toggle the per-class filter. `Some(key)` sets it; passing
    /// the currently-active key flips back to `None`.
    BrowserClassFilterClicked {
        library_path: PathBuf,
        key: String,
    },
    // ── Tools ▸ Document Options modal ──────────────────────────────
    /// Tools menu fired Document Options for the library at
    /// `library_path`. Opens the modal pre-filled with the library's
    /// current display settings.
    OpenDocumentOptions {
        library_path: PathBuf,
    },
    /// Modal — pick a new sheet color preset.
    DocumentOptionsSetSheetColor(crate::panels::SheetColor),
    /// Modal — toggle the visible-grid switch.
    DocumentOptionsToggleGrid,
    /// Modal — a grid spacing preset (mm, one of
    /// `crate::canvas::grid::GRID_SIZES_MM`) was picked.
    DocumentOptionsGridSpacingPicked(f32),
    /// Modal — a coordinate display unit was picked.
    DocumentOptionsUnitPicked(signex_types::coord::Unit),
    /// Modal — apply the draft to the library and close.
    DocumentOptionsApply,
    /// Modal — drop the draft and close.
    DocumentOptionsCancel,

    // Recovery dialogs (Stage 10 of v0.9-snxlib-as-file).
    RecoveryLibraryMissing(super::super::recovery::LibraryMissingChoice),
    RecoveryLibraryMissingLocateResult(Option<PathBuf>),
    RecoveryGitMissing(super::super::recovery::GitMissingChoice),
    /// The off-thread git re-init of a library whose `.git` is missing
    /// finished (#893).
    GitReinitFinished {
        path: PathBuf,
        result: Result<(), String>,
    },
    RecoveryBrokenBinding(super::super::recovery::BrokenBindingChoice),

    // ── Library Updates Available modal (Stage 16) ─────────────────────
    /// Internal: the schematic-open scan finished and produced drift —
    /// open the modal in Team mode, or silently apply in Personal
    /// mode. Carried as a single message so the dispatcher's open path
    /// stays linear (scan first, decide branch, fire this message).
    /// The dispatcher mounts the state directly when this fires; no
    /// payload because the state is already on `LibraryState`.
    /// Toggle one row's checkbox in the modal — the symbol_uuid keys
    /// the entry inside the modal state's `entries` vec.
    LibraryUpdatesToggleSelection(uuid::Uuid),
    /// The user answered a conflict of one part: keep its own value or take
    /// the library's (#2004).
    LibraryUpdatesConflictAnswered {
        symbol_uuid: uuid::Uuid,
        field: signex_types::schematic::StampField,
        choice: crate::library::part_sync::Choice,
    },
    /// User clicked Update Selected Components — apply the picked
    /// updates to the schematic engine + dirty-mark + close modal.
    LibraryUpdatesApply,
    /// User clicked Skip All — close the modal and remember the offered
    /// versions for the sheet (`skipped_versions`) so they are not offered
    /// again.
    LibraryUpdatesSkipAll,
    /// User dismissed the modal (Cancel / Esc / X). No state mutates;
    /// drift is left pinned and the schematic stays clean.
    LibraryUpdatesCancel,
    /// The table's header checkbox was clicked: every row is cleared when
    /// all are ticked, else every row is ticked.
    LibraryUpdatesSelectAllToggled,

    // ── Components Panel (Stage 9 of v0.9-snxlib-as-file) ───────────
    /// Expand or collapse the library mounted at this root in the list.
    ComponentsPanelToggleLibrary(std::path::PathBuf),
    /// A source chip under the search box was picked; `None` is "All".
    ComponentsPanelSourceFilterChanged(Option<super::super::state::ComponentsMountSource>),
    /// The header "+ Add" button was pressed: open or close its menu.
    ComponentsPanelAddMenuToggled,
    /// The pointer went down on a Components panel row: it is selected (the
    /// details section fills) and a drag onto the schematic is armed. A
    /// click, double click included, only selects; it never places a part
    /// and never opens a tab.
    ComponentsPanelRowPressed(super::super::state::ComponentsPanelRowKey),
    /// A Components panel row was right-clicked: it is selected and its
    /// menu (Place / Open) opens at the pointer.
    ComponentsPanelRowRightClicked(super::super::state::ComponentsPanelRowKey),
    /// The pointer entered a row.
    ComponentsPanelRowEntered(super::super::state::ComponentsPanelRowKey),
    /// The pointer left a row.
    ComponentsPanelRowExited(super::super::state::ComponentsPanelRowKey),
    /// The row menu was dismissed without a pick.
    ComponentsPanelRowMenuDismissed,
    /// A row menu item was picked.
    ComponentsPanelRowMenuPicked(super::super::state::ComponentsRowAction),
    /// The divider above the details section was pressed; the pointer now
    /// drives the list height until release.
    ComponentsPanelSplitDragStarted,
    /// The pointer entered (`true`) or left the divider above the details.
    ComponentsPanelSplitHovered(bool),
    /// A zoom, pan or fit gesture landed on one preview of the details card.
    ComponentsPanelPreviewMoved(
        crate::panels::components_panel::details::preview_view::PreviewPane,
        crate::panels::components_panel::details::preview_view::PreviewGesture,
    ),
    /// The off-thread read of a row's details finished. A result for a row
    /// that is no longer the selected one is dropped.
    ComponentsPanelDetailsLoaded {
        key: super::super::state::ComponentsPanelRowKey,
        /// Which read of the row this is; an older one is dropped.
        generation: u64,
        result: Result<Box<crate::panels::components_panel::details::ComponentDetails>, String>,
    },
    /// The off-thread read of the selected placed part's footprint for its
    /// Properties FOOTPRINT card finished. A read for a key nothing waits
    /// for any more is dropped.
    PropertiesFootprintCardLoaded {
        key: crate::panels::FootprintCardKey,
        result: Result<std::sync::Arc<crate::panels::FootprintCardFacts>, String>,
    },
    /// A footprint was picked in the details view of the selected row
    /// (#1234): the details preview shows it and Place builds the part with it.
    ComponentsPanelFootprintPicked(signex_library::primitive::PrimitiveRef),
    /// Live edit of the Components Panel filter input. Substring
    /// matched across mpn / manufacturer / internal_pn / library
    /// name. Stage 9 ships this; the rich syntax (plan §5) is
    /// follow-up work.
    ComponentsPanelSetFilter(String),
    /// The user dismissed the shared-library-id notices at the top of the
    /// Components panel (#1908).
    IdClashNoticesDismissed,
    /// A "+ Add" menu item (Project / Installed / Global). Opens the file picker with `*.snxlib`
    /// filter and lands in `ComponentsPanelAddLibraryAt`.
    ComponentsPanelAddLibrary(super::super::state::ComponentsMountSource),
    /// Result of the Add Library file dialog. `None` = user
    /// cancelled. Carries the source the picker was opened against
    /// so the dispatcher knows whether to push onto
    /// `installed_libraries` or `global_libraries`.
    ComponentsPanelAddLibraryAt {
        source: super::super::state::ComponentsMountSource,
        path: Option<PathBuf>,
    },
    /// Promote an Installed library to Global — moves the path from
    /// the session-scoped Vec to the persisted TOML file. No-op when
    /// the path isn't currently Installed.
    ComponentsPanelPromoteToGlobal(PathBuf),
    /// "Place into Schematic" button on a Components Panel row.
    /// Wired to the row's "Place" button (#1160); places on the active
    /// schematic like the Place Component picker.
    ComponentsPanelPlace {
        library_path: PathBuf,
        table: String,
        row_id: RowId,
    },
    /// The external-edit poll timer fired (#531). The handler starts the
    /// off-thread `stat` of every mounted `.snxlib`.
    ExternalEditsPollTicked,
    /// The `stat` pass finished, or timed out (#827); see
    /// [`crate::library::external_poll::PollOutcome`].
    ExternalEditsPolled(crate::library::external_poll::PollOutcome),
    /// The edit lock of an open row of a library server: opened, renewed,
    /// lost or released (#3425).
    Lock(crate::library::edit_locks::RowLockMsg),
    /// The off-thread drift pass finished (#912): which embedded library
    /// symbols differ from the mounted libraries' current ones.
    DriftChecked(Box<crate::library::drift::DriftReport>),
    /// The off-thread read of the project's closed sheets finished for a
    /// pending symbol Delete (#1903).
    SymbolDeleteClosedSheetsScanned(Box<crate::library::closed_sheets::ClosedSheetsReport>),
    /// The closed sheets a clean scan read were stated again before the
    /// delete ran (#1903): which of them changed since.
    SymbolDeleteClosedSheetsVerified(Box<crate::library::closed_sheets::ClosedSheetsVerdict>),
    /// The off-thread library read behind the Library Updates modal's Apply
    /// finished; the update itself is applied from this result.
    LibraryUpdateSymbolsRead(Box<crate::library::drift::SymbolsRead>),
    /// The closed sheets of the project that read loaded were stated again
    /// before the project-wide update loads them (#2212).
    LibraryUpdateClosedSheetsChecked(Box<crate::library::drift::ClosedSheetsChecked>),
    /// The background Refresh All Pricing walk finished. `Err` is a failure
    /// of the walk as a whole (library unreadable, write refused); per-row
    /// failures are inside the report.
    PricingRefreshFinished {
        library_path: PathBuf,
        outcome: std::sync::Arc<Result<signex_library::PricingRefreshReport, String>>,
    },
    /// The Copy to Library dialog, or the copy it started (#813).
    StockCopy(crate::library::stock_copy::StockCopyMsg),
    /// A library import run through a converter (#3113, #3114).
    Import(super::LibraryImportMsg),
    /// The Components panel's "Previews" switch was flipped (#2535): the
    /// row style picked, remembered as a preference.
    ComponentsPanelRowStylePicked(super::super::state::ComponentsRowStyle),
    /// The off-thread read of row symbol thumbnails finished (#2535); `None`
    /// marks a symbol that could not be read, so it is not asked for again.
    ComponentsPanelThumbnailsLoaded(
        Vec<(
            signex_library::primitive::PrimitiveRef,
            Option<std::sync::Arc<signex_types::schematic::LibSymbol>>,
        )>,
    ),
    /// The empty Components panel's "Open Project…" was pressed (#2535).
    ComponentsPanelOpenProjectClicked,
    /// The Components panel table: category, columns, sort, grouping,
    /// range filters and pins (mockup row 52).
    ComponentsTable(super::ComponentsTableMsg),
    /// The Favorites panel, and the star on a Components panel row (#3504).
    Favorites(super::FavoritesMsg),
    /// The off-thread read behind a Library Browser preview pane finished
    /// (mockup row 118). A result for a row that is no longer selected, or
    /// from an older read, is dropped.
    BrowserPreviewLoaded {
        key: super::super::state::ComponentsPanelRowKey,
        /// Which read of the row this is; an older one is dropped.
        generation: u64,
        result: Result<
            Box<crate::panels::components_panel::details::ComponentDetails>,
            super::super::state::BrowserPreviewError,
        >,
    },
    /// The preview pane's ⋯ button was pressed: its menu opened or closed.
    BrowserMoreMenuToggled {
        library_path: PathBuf,
    },
    /// The column button at the right of the count line was pressed: the
    /// column chooser opened or closed (mockup row 118).
    BrowserColumnsMenuToggled {
        library_path: PathBuf,
    },
    /// A column was turned on or off in the chooser, by its sort key.
    BrowserColumnToggled {
        library_path: PathBuf,
        column_key: String,
    },
    /// The toggle on the folded preview's rail was pressed: the pane shows
    /// again, or folds back (#2701).
    BrowserPreviewToggled {
        library_path: PathBuf,
    },
}

/// The drawing a placed symbol is switched to, read off-thread: the
/// converted symbol and its `"<library uuid>:<symbol uuid>"` key.
#[derive(Debug, Clone)]
pub struct ResolvedSymbolChoice {
    pub lib_id: String,
    pub lib_symbol: signex_types::schematic::LibSymbol,
}

/// A library row read for placing on a board (#2364): the part as the
/// schematic would place it, for its designator and value, and its board
/// footprint in top-side form.
#[derive(Debug, Clone)]
pub struct ResolvedBoardPart {
    pub placement: ResolvedPlacement,
    pub footprint: signex_types::pcb::Footprint,
}

/// Why a row was not read for placing on a board.
#[derive(Debug, Clone)]
pub enum BoardPartError {
    /// The library, the row or its symbol could not be read.
    Read(String),
    /// The part binds no footprint, or one the board cannot hold.
    Refused { part: String, reason: String },
}
