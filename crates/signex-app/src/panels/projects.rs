//! Projects and Navigator panel views plus the project-tree model.

use super::project_rooms::{RoomRow, board_rooms_group, sheet_room_nodes};
use super::*;
use signex_i18n::I18n;

/// Per-sheet info for the project tree.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetInfo {
    pub name: String,
    pub filename: String,
    pub sym_count: usize,
    pub wire_count: usize,
    pub label_count: usize,
    /// True when this sheet is currently in `document_state.tabs`.
    /// Drives the small open dot on the tree row.
    pub is_open: bool,
    /// True when the open tab for this sheet has unsaved edits.
    /// Drives the bright red dot on the tree row.
    pub is_dirty: bool,
    /// True when this sheet is the document the user is currently
    /// viewing (`document_state.tabs[active_tab].path == sheet path`).
    /// Drives the highlighted row background and the accent edge.
    pub is_active: bool,
    /// F24 (2026-05-03) — `true` when the file backing this entry
    /// is registered on the project but no longer exists on disk
    /// (orphan reference, e.g. user moved/deleted outside Signex).
    /// Drives the `(missing)` suffix in `build_project_tree` so the
    /// user sees the broken state at a glance instead of having to
    /// double-click and read an error.
    pub missing: bool,
    /// True for a row that is not a `.snxprj` page but a sheet a symbol on
    /// its parent references (#1618). With `missing` it is a symbol whose
    /// file does not exist: activating it offers to create the sheet.
    pub is_child_reference: bool,
    /// The comparison key of a child reference's resolved file, under its
    /// project's case rule; empty on a top-level page row.
    pub file_key: String,
    /// True when the sheet is one of the `.snxprj` pages. A nested row that is
    /// not has no project entry to exclude or rename.
    pub in_project_list: bool,
    /// The file exists but could not be read or parsed.
    pub unreadable: bool,
    /// The sheets this sheet's symbols reference, nested under it.
    pub children: Vec<SheetInfo>,
    /// The `ChildSheet.uuid` of every symbol placing this file at this level.
    /// A sheet placed several times is one row with several placements; each
    /// placement's room is a row under it (#3305).
    pub placements: Vec<uuid::Uuid>,
}

/// Per-project bundle surfaced to the Projects panel. One entry per
/// `LoadedProject` in `DocumentState.projects`. `build_project_tree`
/// iterates this list to emit one tree root per project.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectPanelInfo {
    pub id: crate::app::ProjectId,
    /// The project's case rule, which the rows' `file_key` was folded by.
    pub case_fold: crate::app::CaseFold,
    /// Display name (project stem — "MyBoard" from "MyBoard.snxprj").
    pub name: String,
    /// Root schematic filename shown as the "project file" under each
    /// root, when present.
    pub project_file: Option<String>,
    /// Open / dirty state for the root schematic, mirrors the same
    /// flags that `SheetInfo` carries for inner sheets.
    pub project_file_open: bool,
    pub project_file_dirty: bool,
    pub project_file_active: bool,
    /// F24 — same `(missing)` indicator as on `SheetInfo` but for the
    /// project's root schematic.
    pub project_file_missing: bool,
    /// Companion PCB filename, when present.
    pub pcb_file: Option<String>,
    pub pcb_file_open: bool,
    pub pcb_file_dirty: bool,
    pub pcb_file_active: bool,
    /// F24 — `(missing)` indicator for the companion PCB file.
    pub pcb_file_missing: bool,
    /// The project's Design Notebook file is on disk: the tree lists it
    /// under Notebook (mockup row 19).
    pub has_notebook: bool,
    pub sheets: Vec<SheetInfo>,
    /// The rooms of the project's board, when the board is open (#3305).
    pub rooms: Vec<RoomRow>,
    /// Component libraries attached to this project. One entry per
    /// `Project::libraries[]`. Drives the `Libraries` branch under
    /// the project root — each entry renders as a `*.snxlib` leaf
    /// and (when the library is mounted) a small list of cached
    /// components beneath it.
    pub libraries: Vec<LibraryNodeInfo>,
    /// Whether this is the currently-active project — drives accent
    /// styling on the root node.
    pub is_active: bool,
    /// `.snxprj` dirty state — flips when in-memory project metadata
    /// (sheet list / pcb / libraries) has changed and not yet been
    /// written via `write_project`. Drives the red dirty indicator
    /// on the project root row so the user knows Save is pending.
    pub is_dirty: bool,
    /// The project has local version control on (`.snxprj` `enable_git`).
    /// Drives the "git" pill on the Graphite project card.
    pub version_control: bool,
    /// The block diagrams held open in the project's folder (they are not
    /// listed in `.snxprj`).
    pub block_diagrams: Vec<DiagramRow>,
}

/// A held block diagram's row under Source Documents.
#[derive(Debug, Clone, PartialEq)]
pub struct DiagramRow {
    /// Relative to the project folder, `/`-separated.
    pub filename: String,
    pub is_open: bool,
    pub is_dirty: bool,
    pub is_active: bool,
}

/// Per-library bundle for the project tree's `Libraries` group.
/// Mirrors what [`signex_types::project::LibraryEntry`] records on
/// the project, plus a couple of cached fields the panel pulls from
/// `LibraryState` so the view doesn't have to re-borrow the library
/// crate at render time.
///
/// The library renders as a single leaf in the project tree under
/// the v0.9 `.snxlib`-as-file model — symbols / footprints / sims
/// are not surfaced here. Browsing the library's contents is the
/// Library Browser tab's job; double-clicking the leaf opens it.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryNodeInfo {
    /// Display name for the row — `<entry.path>.file_name()` or the
    /// manifest name when the library is mounted.
    pub display_name: String,
    /// Absolute on-disk path of the `.snxlib` file — feeds the
    /// right-click menu (Add New ▸ Component pre-selects this path)
    /// and the double-click → Library Browser open dispatch.
    pub root: std::path::PathBuf,
    /// True when the library is currently mounted in
    /// `LibraryState::open_libraries`. Drives the icon tint —
    /// unmounted entries render in the muted "missing" colour.
    pub mounted: bool,
    /// F24 — `true` when the `.snxlib` file is registered on the
    /// project but no longer exists on disk. Drives the `(missing)`
    /// suffix in the tree so the user spots orphan references
    /// without double-clicking through to a "Library not mounted"
    /// recovery message.
    pub missing: bool,
    /// v0.13 — `true` when this `.snxlib` is currently open as a tab
    /// (Library Browser). Drives the white open-dot indicator in the
    /// project tree, matching schematic / pcb sheet open status.
    pub is_open: bool,
    /// v0.13 — `true` when the `.snxlib` has unsaved changes. Drives
    /// the red dirty-dot indicator in the project tree.
    pub is_dirty: bool,
}

// ─── Projects Panel (TreeView) ────────────────────────────────

/// Build the project tree from panel context data. Produces one root
/// per loaded project so multi-project workspaces show all their
/// projects side by side. Single-project users see the same shape as
/// before (one root). `PanelContext::projects` is the source of truth;
/// the legacy `project_name` / `sheets` singletons are ignored here so
/// we never emit a duplicate root for the active project.
pub fn build_project_tree(ctx: &PanelContext) -> Vec<TreeNode> {
    if ctx.projects.is_empty() {
        return vec![];
    }

    ctx.projects
        .iter()
        .map(|project| project_root_node(project, &ctx.i18n))
        .collect()
}

/// Every placement the sheet rows of `sheets` carry, nested rows included.
fn claimed_placements(sheets: &[SheetInfo]) -> Vec<uuid::Uuid> {
    sheets
        .iter()
        .flat_map(|s| {
            s.placements
                .iter()
                .copied()
                .chain(claimed_placements(&s.children))
        })
        .collect()
}

/// F24 — surface a `(missing)` suffix on every leaf whose backing
/// file is registered on the project but absent from disk. Catches
/// orphan references (e.g. user moved/deleted a file outside Signex,
/// or a previous library-create attempt left an entry behind without
/// the file). User sees the broken state at a glance instead of
/// having to double-click and read an error.
fn missing_label(filename: &str, is_missing: bool) -> String {
    if is_missing {
        format!("{filename}{MISSING_MARK}")
    } else {
        filename.to_string()
    }
}

/// The mark the cached tree appends to a missing file's row. Navigation
/// strips it to find the file; the view shows it from the catalog.
pub(crate) const MISSING_MARK: &str = "  (missing)";
/// The mark of a sheet the walk could not read.
pub(crate) const UNREADABLE_MARK: &str = "  (unreadable)";
/// Keys (and cached labels) of the Libraries and Settings branches; the
/// view names them from the catalog.
pub(super) const LIBRARIES_KEY: &str = "Libraries";
pub(super) const SETTINGS_KEY: &str = "Settings";

/// [`missing_label`], plus the `(unreadable)` mark of a sheet the walk could
/// not read.
fn sheet_label(sheet: &SheetInfo) -> String {
    if sheet.unreadable {
        format!("{}{UNREADABLE_MARK}", sheet.filename)
    } else {
        missing_label(&sheet.filename, sheet.missing)
    }
}

/// The row for a sheet and, nested under it, the sheets its symbols place
/// (#1618). A page keeps its file name as key; a nested row is keyed by its
/// file too, which is unique among siblings because a file is shown once.
fn sheet_node(sheet: &SheetInfo, i18n: &I18n, rooms: &[RoomRow]) -> TreeNode {
    // A sheet symbol places a sheet, so its row can be activated whatever the
    // file's extension is: the open creates a missing one, or says why not.
    let icon = if sheet.is_child_reference {
        TreeIcon::SnxSchematic
    } else {
        TreeIcon::for_path(&sheet.filename)
    };
    let label = sheet_label(sheet);
    // Its rooms follow the sheets it places (#3305).
    let mut children: Vec<TreeNode> = (sheet.children.iter())
        .map(|child| sheet_node(child, i18n, rooms))
        .collect();
    children.extend(sheet_room_nodes(i18n, rooms, &sheet.placements));
    let node = if children.is_empty() {
        TreeNode::leaf(label, icon)
    } else {
        TreeNode::branch(label, icon, children)
    };
    node.with_key(sheet.filename.clone())
        .with_open(sheet.is_open)
        .with_dirty(sheet.is_dirty)
        .with_active(sheet.is_active)
}

/// Key of the Design Notebook row: its path in the project folder, which no
/// sheet or board row can have.
pub(crate) const NOTEBOOK_ROW_KEY: &str = "notebook/design.snxnbk";

/// The Design Notebook row: the file name, keyed by its project path.
fn notebook_node() -> TreeNode {
    TreeNode::leaf(signex_notebook::DEFAULT_NOTEBOOK_FILE, TreeIcon::File)
        .with_key(NOTEBOOK_ROW_KEY)
}

/// One project root — "Source Documents" / "Libraries" / "Settings".
/// The Libraries branch lists this project's mounted `*.snxlib`
/// entries (right-click → Add New ▸ Component Library to add one);
/// it renders empty when the project has no libraries rather than
/// inheriting a workspace-wide symbol count.
fn project_root_node(project: &ProjectPanelInfo, i18n: &I18n) -> TreeNode {
    let mut source_docs: Vec<TreeNode> = Vec::new();
    // Each room under its sheet row, or the nearest listed ancestor's.
    let listed = claimed_placements(&project.sheets);
    let rooms: Vec<RoomRow> = (project.rooms.iter())
        .map(|room| room.clone().owned_by(&listed))
        .collect();

    if !project.sheets.is_empty() {
        source_docs.extend((project.sheets.iter()).map(|sheet| sheet_node(sheet, i18n, &rooms)));
    } else if let Some(file) = &project.project_file {
        let icon = TreeIcon::for_path(file);
        source_docs.push(
            TreeNode::leaf(missing_label(file, project.project_file_missing), icon)
                .with_key(file.clone())
                .with_open(project.project_file_open)
                .with_dirty(project.project_file_dirty)
                .with_active(project.project_file_active),
        );
    }

    if let Some(pcb) = &project.pcb_file {
        let icon = TreeIcon::for_path(pcb);
        let label = missing_label(pcb, project.pcb_file_missing);
        // Rooms with no source sheet are the board's own: a group under the row.
        let node = match board_rooms_group(i18n, &rooms) {
            Some(group) => TreeNode::branch(label, icon, vec![group]),
            None => TreeNode::leaf(label, icon),
        };
        source_docs.push(
            node.with_key(pcb.clone())
                .with_open(project.pcb_file_open)
                .with_dirty(project.pcb_file_dirty)
                .with_active(project.pcb_file_active),
        );
    }
    source_docs.extend(project.block_diagrams.iter().map(|row| {
        TreeNode::leaf(row.filename.clone(), TreeIcon::SnxBlockDiagram)
            .with_key(row.filename.clone())
            .with_open(row.is_open)
            .with_dirty(row.is_dirty)
            .with_active(row.is_active)
    }));

    if project.has_notebook {
        source_docs.push(notebook_node());
    }

    // Render each `Project::libraries[i]` entry as a single `.snxlib`
    // leaf — no children, no chevron. Under the v0.9 `.snxlib`-as-file
    // model a library is one thing the user opens, not a folder they
    // browse. Symbols / footprints / sims are siblings on disk, but
    // surfacing them in the project tree confuses the mental model:
    // the user's contract is the `.snxlib` file, not its private
    // working directory. Double-click opens the Library Browser tab,
    // which is the proper surface for browsing the library's contents.
    //
    // When the project carries no library entries the Libraries branch
    // renders empty (matching Settings) — the user can right-click →
    // Add New ▸ Component Library to create one. We deliberately do
    // NOT mint a synthetic "N symbols loaded" child from the
    // workspace-wide library count: that pre-DBLib placeholder
    // advertised symbols the project hadn't actually mounted, which
    // caused real confusion (a project with nothing saved would show
    // "222 symbols loaded" sourced from globally-mounted libraries).
    // Libraries branch: every entry renders as a single leaf with the
    // file's full filename (incl. extension). `.snxlib` (Component
    // Libraries), `.snxsym` (Symbol Libraries), and `.snxfpt` (PCB
    // Libraries) all live as siblings under this branch. No nested Symbols / Footprints subbranches: a `.snxlib`
    // can hold thousands of primitives and surfacing them in the tree
    // would explode the panel; opening the `.snxlib` shows the
    // browser instead.
    let lib_children: Vec<TreeNode> = project
        .libraries
        .iter()
        .map(|lib| {
            let filename = lib
                .root
                .file_name()
                .and_then(|s| s.to_str())
                .map(str::to_string)
                .unwrap_or_else(|| format!("{}.snxlib", lib.display_name));
            let display = missing_label(&filename, lib.missing);
            let icon = TreeIcon::for_path(&filename);
            // v0.13 — surface the white open-dot / red dirty-dot
            // indicators on `.snxlib` leaves so library files match
            // the visual rhythm of `.snxsch` / `.snxpcb` sheets.
            TreeNode::leaf(display, icon)
                .with_key(lib.root.to_string_lossy().into_owned())
                .with_open(lib.is_open)
                .with_dirty(lib.is_dirty)
        })
        .collect();

    // Settings holds nothing today — gated until a project actually
    // carries per-project preferences. Showing an empty branch reads
    // as "this project has settings hidden behind a toggle"; the
    // honest UI is to omit the heading.
    let settings_children: Vec<TreeNode> = Vec::new();

    // Build the project's child list, skipping any heading whose
    // children list is empty so the tree never renders a bare
    // "(empty)" placeholder under Libraries / Settings.
    let mut children: Vec<TreeNode> = Vec::new();
    if !source_docs.is_empty() {
        children.push(TreeNode::branch(
            "Source Documents".to_string(),
            TreeIcon::Folder,
            source_docs,
        ));
    }
    if !lib_children.is_empty() {
        children.push(TreeNode::branch(
            LIBRARIES_KEY.to_string(),
            TreeIcon::Library,
            lib_children,
        ));
    }
    if !settings_children.is_empty() {
        let mut settings =
            TreeNode::branch(SETTINGS_KEY.to_string(), TreeIcon::File, settings_children);
        settings.expanded = false;
        children.push(settings);
    }

    TreeNode::branch(project.name.clone(), TreeIcon::Folder, children)
        .with_key(project.id.to_string())
        .with_accent(project.is_active)
        .with_dirty(project.is_dirty)
}

/// The Projects panel: the tree of every open project, or, with none open,
/// the empty card and the recent projects.
pub fn view_projects<'a>(ctx: &'a PanelContext) -> Element<'a, PanelMsg> {
    if ctx.project_tree.is_empty() {
        super::projects_graphite::empty_view(ctx)
    } else {
        super::projects_graphite::view(ctx)
    }
}
