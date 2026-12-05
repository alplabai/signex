//! UI-surface state — theme, tool overlays, modal flags, dropdown and
//! command-palette state. Split from `app/state.rs` as pure code motion.

use crate::render_config::GridStyle;
use signex_types::coord::Unit;
use signex_types::theme::ThemeId;

use super::{
    AnnotateOrder, KeymapRecorderState, ModalId, MoveSelectionState, NetColorCustomState,
    ReorderPicker, WindowKind,
};

/// Height of the bottom dock at first run: the tab strip, the ERC header and
/// several finding rows (#1768).
pub const DEFAULT_BOTTOM_PANEL_HEIGHT: f32 = 220.0;

pub struct UiState {
    /// What each board shown this session shows of its layers and ratsnest
    /// (#2223). Never written to the `.snxpcb`; kept per board in
    /// `prefs.json` (#2480, `board_view_prefs`).
    pub pcb_layer_views:
        std::collections::HashMap<std::path::PathBuf, signex_renderer::pcb::PcbLayerView>,
    /// The views kept by earlier launches (#2480), by board path, until
    /// their board opens and `pcb_layer_views` takes the view over. Boxed: a
    /// pointer of the size budget (#2412).
    pub saved_pcb_layer_views:
        Box<std::collections::HashMap<std::path::PathBuf, signex_renderer::pcb::PcbLayerView>>,
    /// Writes the views of `pcb_layer_views` to `prefs.json` (#2480),
    /// debounced and off the UI thread. Boxed: a pointer of the size budget
    /// (#2412).
    pub pcb_layer_view_sync: Box<crate::board_view_prefs::BoardViewSync>,
    /// The board layer strip's tab names and saved layer sets (#2394), per
    /// user in `prefs.json`.
    pub layer_strip: crate::layer_strip_prefs::LayerStripPrefs,
    /// The status bar's view-angle field while it is open (#2316).
    pub pcb_view_angle_entry: Option<crate::app::ViewAngleEntry>,
    /// What a click or box may pick on a board: the PCB selection filter
    /// (#2353), one for the editor. Session only.
    pub pcb_pick_filter: pcb_geom::PickFilter,
    /// The board filter's saved presets (#2383), the schematic's mechanism
    /// keyed on board kinds; kept in `prefs.json`.
    pub pcb_filter_presets: Vec<crate::active_bar::CustomFilterPreset<pcb_geom::PickKind>>,
    /// The preset selected for editing: chip clicks change it in place
    /// (#2873). `None`: chips change only the filter.
    pub pcb_filter_preset_editing: Option<usize>,
    /// How carried board items snap (#2353), one for the editor. Session only.
    pub pcb_snap: crate::pcb_canvas::PcbSnapOptions,
    /// The row each PCB Active Bar group last ran (#2392), kept in
    /// `prefs.json`.
    pub pcb_bar_last_tools: crate::app::pcb_bar_groups::PcbBarLastTools,
    /// The board Properties panel's tab, search text, filter menu and the
    /// grid step being typed (#2353).
    pub pcb_board_panel: crate::panels::PcbBoardPanelView,
    /// The file picker and the opener the returned tasks use (#1931).
    pub io: crate::io_ports::IoPorts,
    pub theme_id: ThemeId,
    /// The unit in use: the active document family's (#3476). Read it;
    /// change it through `Signex::set_unit`.
    pub unit: Unit,
    /// The schematic family's unit (sheets and the symbol editor), the
    /// `unit` pref.
    pub schematic_unit: Unit,
    /// The board family's unit (boards and the footprint editor), the
    /// `board_unit` pref.
    pub board_unit: Unit,
    pub grid_visible: bool,
    pub snap_enabled: bool,
    pub cursor_x: f64,
    pub cursor_y: f64,
    /// The document `cursor_x/y` was last reported over. Center View At
    /// Cursor uses the point only in that document, never in another tab or
    /// window, and does nothing before the first hover (#525).
    pub cursor_document: Option<std::path::PathBuf>,
    pub grid_size_mm: f32,
    pub visible_grid_mm: f32,
    pub snap_hotspots: bool,
    pub ui_font_name: String,
    /// User-editable component-class registry. Loaded from
    /// `prefs.json::component_classes` at boot; falls back to
    /// [`crate::fonts::default_component_classes`] when absent.
    /// Surfaced in Preferences ▸ Component Classes (add / rename /
    /// delete) and consumed by the New Component modal's class
    /// dropdown so users can extend the list without recompiling.
    pub component_classes: Vec<crate::fonts::ComponentClassEntry>,
    /// Draft mirror used by Preferences for cancel/discard
    /// semantics — mutated as the user edits, copied back into
    /// `component_classes` + persisted on Save.
    pub preferences_draft_component_classes: Vec<crate::fonts::ComponentClassEntry>,
    /// Preferences ▸ Rule Profiles (#1608).
    pub profile_manager: Box<crate::app::state::rule_profile_ui::ProfileManager>,
    /// The boot task is still reading the `User Default` profile into
    /// `erc_severity_override` / `pin_matrix_overrides`. Edits of the machine's
    /// rules wait for it: writing the maps back before they hold the file's
    /// rules would replace them with defaults.
    pub machine_rules_loading: bool,
    /// Why the machine's rules are read-only this session: the migration of
    /// the old preferences into `User Default` was refused (the preferences
    /// file could not record it, or `User Default` could not be read), so an
    /// edit now could be overwritten by that migration on a later launch.
    pub machine_rules_locked: Option<String>,
    /// Why the machine's rules are not being saved (the `User Default` file
    /// could not be read or written), shown in the ERC dialog and on the Rule
    /// Profiles page. `None` when they are.
    pub machine_rules_problem: Option<String>,
    /// The profile new projects start from; `None` means "User Default if
    /// the machine has one, else Signex Default" (#1608). Persisted in
    /// `prefs.json`.
    pub default_rule_profile: Option<String>,
    /// The open "Save as profile" dialog of the ERC dialog (#1608). Boxed:
    /// a closed dialog is one pointer of `UiState`.
    pub save_profile_dialog: Option<Box<crate::app::state::rule_profile_ui::SaveProfileDialog>>,
    /// Profile file writes waiting their turn (#1608).
    pub profile_writes: crate::app::state::rule_profile_ui::ProfileWriteQueue,
    /// Loaded keyboard-shortcut profiles (bundled Signex Standard / Classic
    /// built-ins plus any user profile in the OS config dir). Drives
    /// shortcut dispatch and the Help ▸ Keyboard Shortcuts reference.
    pub keymap_profiles: crate::keymap::ShortcutProfileSet,
    /// Active profile compiled to a fast key-sequence → command lookup.
    /// Rebuilt whenever the active profile changes.
    ///
    /// Behind an `Arc` so each view call can hand the menu bar a
    /// refcount bump instead of deep-cloning every binding (#1380).
    pub active_keymap: std::sync::Arc<crate::keymap::CompiledKeymap>,
    /// Pending multi-stroke chord buffer (e.g. Altium's `P W`). Lives in
    /// `UiState` rather than a process-global static so chords resolve in
    /// `update` under `&mut self` — sound across multiple windows. The
    /// resolver clears it on a match, a definite miss, or via the
    /// single-stroke restart retry.
    pub keymap_pending_sequence: Vec<crate::keymap::KeyStroke>,
    /// Which window the pending chord began in (#559).
    ///
    /// The buffer above is app-wide, so without this a sequence could
    /// start in one window, finish in another, and resolve against the
    /// contexts of a third. `resolve_keymap_stroke` drops the prefix
    /// whenever the next stroke arrives from a different target.
    ///
    /// `pub(crate)` unlike its neighbours: `InputTarget` is crate-private,
    /// and a `pub` field carrying it would leak a private type out of the
    /// crate's interface. Nothing outside needs to read it.
    pub(crate) keymap_pending_target: Option<crate::app::dispatch::input::InputTarget>,
    /// Set while the pending chord is a complete shortcut waiting out
    /// `CHORD_TIMEOUT` for a longer one (#1378). Gates the timer and the
    /// pointer-cancel subscriptions, so they cost nothing when idle.
    pub(crate) keymap_chord_wait: Option<crate::app::dispatch::chord::ChordWait>,
    /// Source of `ChordWait::generation`.
    pub(crate) keymap_chord_generation: u64,
    pub left_width: f32,
    pub right_width: f32,
    pub bottom_height: f32,
    pub window_size: (f32, f32),
    /// OS-reported scale factor of every open window (1.0 at 100 %, 2.0 at
    /// 200 %, ...), keyed by window id. Filled when a window opens and
    /// refreshed on `Rescaled` (it moved to a monitor with another factor);
    /// dropped when it closes (#1887). Read
    /// through [`Self::device_px_per_logical_px`].
    pub window_os_scales: std::collections::HashMap<iced::window::Id, f32>,
    /// Size of every undocked tab window, kept so its dropdown and context
    /// menu are placed inside it, not inside the main window (#1910).
    pub undocked_window_sizes: std::collections::HashMap<iced::window::Id, (f32, f32)>,
    pub panel_list_open: bool,
    /// The Grid & Snap popover a right-click on a sheet's Grid read-out
    /// opens (mockup row 6), with the window it belongs to; `None` while closed. Boxed
    /// to keep `UiState` under its size ceiling.
    pub grid_snap_popover: Option<Box<crate::status_bar::GridSnapPopover>>,
    /// The board counters' open popover and the time their DRC age is read
    /// against (#2460). Boxed to keep `UiState` under its size ceiling.
    pub board_status: Box<crate::status_bar::BoardStatusUi>,
    /// The Variant segment's popover (#3152, mockup row 59 a); `None` while
    /// closed. Boxed to keep `UiState` under its size ceiling.
    pub variant_popover: Option<Box<crate::status_bar::VariantPopover>>,
    pub preferences_open: bool,
    /// Help ▸ Keyboard Shortcuts modal — reference table over the
    /// active keyboard-shortcut profile. Toggled from the Help menu
    /// and from F1.
    pub keyboard_shortcuts_open: bool,
    /// Pre-grouped rows for the shortcuts modal, built by
    /// [`Self::refresh_shortcut_sections`] when the modal opens and again
    /// whenever `keymap_profiles` is replaced, so `view` does not rebuild
    /// the editor model every frame (#1380). `None` means "not built":
    /// the view then computes the sections inline, so a stale cache is
    /// impossible by construction.
    pub shortcut_sections: Option<Vec<crate::keyboard_shortcuts_modal::ShortcutSection>>,
    /// The installed extensions' commands as the keymap surfaces and the
    /// palette name them (#2495); empty in the Community binary. Set once,
    /// by `Signex::with_extensions`.
    pub extension_commands: crate::keymap::ExtensionCommandNames,
    /// The names the launch carries (#2958); Community's unless the binary
    /// launched through `launch::run_with`. Boxed: a pointer of the size
    /// budget (#2412).
    pub branding: Box<crate::branding::Branding>,
    /// The shortcuts sheet's filter text and scope, set afresh each time
    /// the sheet opens (#2262).
    pub shortcut_sheet: crate::keyboard_shortcuts_modal::ShortcutSheet,
    /// Help ▸ About Signex dialog.
    pub about_open: bool,
    /// File ▸ Open Recent — loaded from `prefs.json` at boot, updated on
    /// every successful project open.
    pub recent_projects: crate::recent_projects::RecentProjects,
    /// The Start screen's pinned projects (#2305), loaded from `prefs.json`
    /// at boot and saved on every pin and unpin.
    pub pinned_projects: crate::pinned_projects::PinnedProjects,
    /// The Start screen project thumbnails (mockup row 1): read from the cache
    /// at boot, rebuilt after a save. Boxed: a pointer of the size budget
    /// (#2412).
    pub project_thumbnails: Box<crate::project_thumbnail::ProjectThumbnails>,
    /// First-run tour overlay — a single dismissible card shown only
    /// before the user has dismissed it once. Initial value is read
    /// from prefs in `bootstrap`; transitions to `false` on the first
    /// dismiss gesture and the prefs file flips to "dismissed" so the
    /// card never reappears. Closes UX §4.3.
    pub first_run_tour_open: bool,
    pub find_replace: crate::find_replace::FindReplaceState,
    pub preferences_nav: crate::preferences::PrefNav,
    pub preferences_draft_theme: ThemeId,
    pub preferences_draft_font: String,
    pub grid_style: GridStyle,
    pub preferences_draft_grid_style: GridStyle,
    /// Saved "Annotate undo" preference: one undo step per annotate run for
    /// the whole project, or one per sheet. Read when an annotate run starts.
    pub annotate_undo: crate::annotate_undo::AnnotateUndo,
    /// Draft mirror of [`Self::annotate_undo`] for the Preferences dialog.
    pub preferences_draft_annotate_undo: crate::annotate_undo::AnnotateUndo,
    /// Saved "Keep wires connected when moving" preference: a schematic move
    /// (drag, Move, Move By, align) drags the wires attached to the moved
    /// symbols' pins along with them. Default on.
    pub move_keeps_wires: bool,
    /// Draft mirror of [`Self::move_keeps_wires`] for the Preferences dialog.
    pub preferences_draft_move_keeps_wires: bool,
    /// Show the net name, class and pins after a short dwell over a wire, pin
    /// or label (#1270). On by default.
    pub net_hover_enabled: bool,
    /// Draft mirror of [`Self::net_hover_enabled`] for the Preferences dialog.
    pub preferences_draft_net_hover_enabled: bool,
    /// Saved "Pan at the canvas edge" preference and its speed (#2872).
    pub edge_pan: crate::app::edge_pan::EdgePanPrefs,
    /// Draft mirror of [`Self::edge_pan`] for the Preferences dialog.
    pub preferences_draft_edge_pan: crate::app::edge_pan::EdgePanPrefs,
    /// Saved "Fill symbol bodies" preference: the body shapes a symbol
    /// leaves unfilled draw filled, in the theme tint unless the user chose
    /// a colour. On by default.
    pub symbol_body_fill: crate::symbol_fill_prefs::SymbolBodyFill,
    /// Draft mirror of [`Self::symbol_body_fill`] for the Preferences dialog.
    pub preferences_draft_symbol_body_fill: crate::symbol_fill_prefs::SymbolBodyFill,
    /// Saved "Cross out not-fitted parts" (#1294): a part that is DNP or not
    /// fitted in the active variant draws greyed with a cross, on the canvas
    /// and in PDF and SVG. On by default.
    pub cross_out_not_fitted: bool,
    /// Draft mirror of [`Self::cross_out_not_fitted`] for the Preferences
    /// dialog.
    pub preferences_draft_cross_out_not_fitted: bool,
    /// Saved PCB Defaults: what each new board dimension starts from (#2868).
    pub pcb_dimension_defaults: signex_types::pcb_dimension_style::DimensionDefaults,
    /// Draft of [`Self::pcb_dimension_defaults`] for the Preferences dialog,
    /// boxed like the other dialog drafts (#2412).
    pub preferences_pcb_defaults: Box<crate::pcb_defaults_prefs::PcbDefaultsDraft>,
    /// The fill colour field's preset palette is open (view state only).
    pub preferences_body_fill_palette_open: bool,
    /// The fill colour field's custom colour picker is open (view state only).
    pub preferences_body_fill_picker_open: bool,
    /// Saved "Two-finger scroll pans" preference: a trackpad scroll (pixel
    /// deltas) pans the canvas instead of zooming. Pinch and Ctrl/Cmd+scroll
    /// still zoom. Off by default.
    pub trackpad_pan: bool,
    /// Draft mirror of [`Self::trackpad_pan`] for the Preferences dialog.
    pub preferences_draft_trackpad_pan: bool,
    /// Saved "Mouse wheel" preference: the wheel zooms (default) or scrolls
    /// the view. Ctrl/Cmd+wheel and pinch zoom either way.
    pub wheel_mode: crate::canvas::WheelMode,
    /// Draft mirror of [`Self::wheel_mode`] for the Preferences dialog.
    pub preferences_draft_wheel_mode: crate::canvas::WheelMode,
    /// How a board picks its active layer: the tabs or a dropdown.
    pub layer_switcher: crate::layer_strip_prefs::LayerSwitcher,
    /// Draft mirror of [`Self::layer_switcher`] for the Preferences dialog.
    pub preferences_draft_layer_switcher: crate::layer_strip_prefs::LayerSwitcher,
    /// How the selected option of a segmented control looks in a dark theme.
    pub selected_segment: signex_types::theme::SelectedSegmentLook,
    /// Draft mirror of [`Self::selected_segment`] for the Preferences dialog.
    pub preferences_draft_selected_segment: signex_types::theme::SelectedSegmentLook,
    /// How large every editor's Active Bar and its flyouts draw (#2710).
    pub active_bar_size: crate::active_bar::ActiveBarSize,
    /// Draft mirror of [`Self::active_bar_size`] for the Preferences dialog.
    pub preferences_draft_active_bar_size: crate::active_bar::ActiveBarSize,
    /// The locale in force: its catalog bundle and the Language list. Shared
    /// with the menus; replaced by `Signex::set_language` (#2055).
    pub i18n: std::sync::Arc<signex_i18n::I18n>,
    /// The Project tab previews' open label, held handle and larger window.
    pub project_preview: crate::app::project_tab::ProjectPreviewUi,
    /// Each project's repository as last read, and the one branch switcher.
    pub project_git: Box<crate::app::project_git::ProjectGitState>,
    /// The Preferences language draft, dirty pages and page view state.
    /// Boxed: a pointer of the size budget (#2412).
    pub preferences_pages: Box<crate::preferences::PreferencesPagesState>,
    /// Saved "Remember window size and position" preference. Off by default.
    pub remember_window_geometry: bool,
    /// Draft mirror of [`Self::remember_window_geometry`] for Preferences.
    pub preferences_draft_remember_window_geometry: bool,
    /// Saved "Select by drag direction" preference (#1257): a box drag to
    /// the right selects what it fully contains, to the left what it touches.
    /// Off falls back to the global `selection_mode`. Default on.
    pub drag_direction_select: bool,
    /// Draft mirror of [`Self::drag_direction_select`] for Preferences.
    pub preferences_draft_drag_direction_select: bool,
    /// Saved "Increment step" (#1253): how far a repeated label placement and
    /// Paste Array move the trailing number of a text. Never zero.
    pub increment_step: i32,
    /// Draft mirror of [`Self::increment_step`] for Preferences.
    pub preferences_draft_increment_step: i32,
    /// Saved "Designators on paste" (#1263).
    pub paste_designators: crate::paste_prefs::PasteDesignators,
    /// Draft mirror of [`Self::paste_designators`] for Preferences.
    pub preferences_draft_paste_designators: crate::paste_prefs::PasteDesignators,
    /// Saved "Window controls" placement (where min/max/close go).
    pub window_controls_placement: crate::chrome::controls::WindowControlsPlacement,
    /// Draft mirror of [`Self::window_controls_placement`] for Preferences.
    pub preferences_draft_window_controls_placement:
        crate::chrome::controls::WindowControlsPlacement,
    /// The placement the main window was created with. On macOS it decides
    /// native vs drawn buttons and cannot change until a restart.
    pub window_controls_placement_at_boot: crate::chrome::controls::WindowControlsPlacement,
    /// Button arrangement the Linux desktop asked for; `None` until the
    /// startup probe lands or when the desktop gave none.
    pub desktop_button_layout: Option<crate::chrome::desktop::DesktopButtonLayout>,
    /// Last known mode of the main window (fullscreen hides the macOS inset).
    pub main_window_mode: iced::window::Mode,
    /// The window that has keyboard focus, `None` while none of ours does.
    /// The system menu bar acts on it (docs/MENU_BAR.md, "Native macOS menu").
    pub focused_window: Option<iced::window::Id>,
    /// The main window has opened (`MainWindowOpened`): dialogs may open
    /// their own windows from here on.
    pub main_window_opened: bool,
    /// Text inputs were unfocused for the confirm dialog that now locks the
    /// main window (once per lock).
    pub lock_unfocused: bool,
    /// The size each content-sized dialog window was last given.
    pub modal_window_sizes: std::collections::HashMap<iced::window::Id, (f32, f32)>,
    /// The quit confirm was refreshed because the unsaved list changed after it
    /// opened (Discard All discarded nothing); the dialog says so.
    pub quit_confirm_refreshed: bool,
    /// How often an Edit Component Details window vanished unanswered, per
    /// browser; after two it stays in the window so typed text is not lost.
    pub edit_row_window_vanished: std::collections::HashMap<std::path::PathBuf, u8>,
    /// How often a recovery prompt's window vanished without being answered;
    /// after two it stays in the main window instead of reopening.
    pub recovery_window_vanished: u8,
    /// Which library browser opened each per-browser dialog window (edit row,
    /// delete confirm): the window reads and answers for THAT browser.
    pub library_modal_owners: std::collections::HashMap<iced::window::Id, std::path::PathBuf>,
    /// Dialog windows opened without the OS frame: they draw the Graphite
    /// title bar (and resize edges) themselves.
    pub borderless_dialog_windows: std::collections::HashSet<iced::window::Id>,
    /// Logical size of the monitor holding the main window, when known.
    pub main_window_monitor_size: Option<iced::Size>,
    /// Opt-in autosave of recovery copies (#104). Off by default.
    pub autosave_enabled: bool,
    /// Draft mirror of [`Self::autosave_enabled`] for the Preferences dialog.
    pub preferences_draft_autosave_enabled: bool,
    /// "Allow agent connections" (#1924): whether this app listens on a
    /// user-only socket for agents. Off by default; see `docs/AGENT_SOCKET.md`.
    pub agent_connections_enabled: bool,
    /// Draft mirror of [`Self::agent_connections_enabled`] for Preferences.
    pub preferences_draft_agent_connections_enabled: bool,
    /// Saved PCB GPU-render toggle (experimental). The *effective* live value
    /// used by rendering is `PcbCanvas::gpu_render` (updated immediately on
    /// draft change for live preview, like `render_config` globals for
    /// grid/theme); this field is the persisted value used only for the
    /// dirty comparison + on-disk persistence. See [`Self::preferences_draft_differs`].
    pub pcb_gpu_render: bool,
    /// Draft mirror of [`Self::pcb_gpu_render`] for Preferences cancel/discard.
    pub preferences_draft_pcb_gpu_render: bool,
    /// Anti-aliasing (MSAA 4x on canvas meshes), saved; iced reads it when
    /// the window system starts, so a change applies after a restart.
    pub antialiasing: bool,
    /// Draft mirror of [`Self::antialiasing`].
    pub preferences_draft_antialiasing: bool,
    /// Default symbol-editor grid size (mm) — used when a library is
    /// first opened. Changed from Preferences ▸ Appearance ▸ Symbol Editor.
    ///
    /// #629 — these three had no committed field at all until this one and
    /// its two siblings were added: the `preferences_draft_*` mirror WAS
    /// the saved value, seeded from disk at boot and written back on every
    /// picker move. That left `revert_preferences_drafts` nothing to
    /// restore from, so Cancel silently kept the change while the four
    /// settings above it reverted.
    pub symbol_grid_size_mm: f32,
    /// Draft mirror of [`Self::symbol_grid_size_mm`].
    pub preferences_draft_symbol_grid_size_mm: f32,
    /// Fast grid 1 and Fast grid 2 (mm): the snap grids `fast_grid_1` /
    /// `fast_grid_2` pick and `cycle_fast_grid` steps between (#1672).
    pub fast_grids_mm: [f32; 2],
    /// Draft text of the two fast-grid fields, checked on Save.
    pub preferences_draft_fast_grids: [String; 2],
    /// Why the last Save was refused over a fast-grid field, shown under
    /// the fields. Cleared on open and on a Save that commits; empty
    /// renders nothing.
    pub preferences_fast_grid_status: String,
    /// Symbol-editor grid display style (Dots / Crosses / Lines).
    pub symbol_grid_style: crate::render_config::GridStyle,
    /// Draft mirror of [`Self::symbol_grid_style`]. The only one of the
    /// three with a live preview: the draft is pushed into
    /// `PanelContext::symbol_grid_style` on change, so Cancel has to push
    /// the committed value back there as well as restoring this field.
    pub preferences_draft_symbol_grid_style: crate::render_config::GridStyle,
    /// Symbol-editor pin-selection mode (pin body only / body + labels).
    pub symbol_pin_selection: crate::render_config::PinSelectionMode,
    /// Wheel-zoom speed in percent per notch (5..=50, default 10),
    /// shared by the schematic, PCB, symbol and footprint canvases.
    pub zoom_step_percent: u8,
    /// Interface scale (0.8..=2.0) laid on top of the OS display scale
    /// through the daemon's `scale_factor` hook (#1228).
    pub ui_scale: f32,
    /// Draft mirror of [`Self::ui_scale`], as a percent in 10 % steps.
    /// Applied on Save, like the other Appearance drafts.
    pub preferences_draft_ui_scale_percent: u16,
    /// How much copper off a highlighted board net dims, percent (0..=100,
    /// default 50; Preferences ▸ PCB ▸ Display, #2514).
    pub pcb_dim_others_percent: u8,
    /// Draft mirror of [`Self::pcb_dim_others_percent`]; applied on Save.
    pub preferences_draft_pcb_dim_others_percent: u8,
    /// Draft mirror of [`Self::zoom_step_percent`]. Also the *effective*
    /// value the canvases zoom with (see [`Self::effective_zoom_step`]).
    pub preferences_draft_zoom_step_percent: u8,
    /// Draft mirror of [`Self::symbol_pin_selection`].
    pub preferences_draft_symbol_pin_selection: crate::render_config::PinSelectionMode,
    /// Keyboard Shortcuts pane — editable working copy of the shortcut
    /// profile set. Seeded from [`Self::keymap_profiles`] each time the
    /// Preferences window opens (and on Discard), mutated through the
    /// [`crate::keymap::KeymapEditorModel`] API as the user edits, and
    /// committed back to `keymap_profiles` + recompiled into
    /// `active_keymap` on Save so live dispatch picks up the change.
    pub preferences_keymap_editor: crate::keymap::KeymapEditorModel,
    /// Status / error line shown under the Keyboard Shortcuts pane —
    /// carries parse failures, save failures and profile actions so no
    /// error is swallowed silently. Empty renders the default conflict
    /// summary instead. Catalog text, rendered when drawn (#3050).
    pub preferences_keymap_status: super::KeymapStatus,
    /// Boot-time keyboard-shortcut load failure, carried for the life of
    /// the session (#595). `Some` means a shortcuts file EXISTS on disk
    /// and could not be honoured — unreadable, unparseable, or naming an
    /// `active_profile` that no longer resolves — so the running set is
    /// the bundled built-in fallback rather than the user's own profiles.
    ///
    /// That is emphatically NOT the same as the user having no custom
    /// profiles: [`crate::keymap::load_profile_set_at`] returns `Ok` for a
    /// missing file, so a fresh install leaves this `None`. Treating the
    /// two alike is what let a Preferences Apply serialise the
    /// custom-profile-free fallback over the user's real file.
    ///
    /// Unlike [`Self::preferences_keymap_status`] this is NOT cleared when
    /// the Preferences dialog opens — it is a persistent banner, not
    /// transient feedback. Only a successful save clears it, because only
    /// then is the file on disk one this process wrote.
    pub keymap_load_error: Option<String>,
    /// The user's own `keyboard_shortcuts.toml` that `keymap_assign` and
    /// `keymap_clear` read and write in a headless `signex-cli` run, which
    /// otherwise works under a throwaway config root (the one carve-out,
    /// `docs/CLI.md`). `None` everywhere else: they edit the live set and its
    /// file. Set by `Signex::edit_user_shortcuts_at`.
    /// Boxed to keep `UiState` under its size ceiling (#2412).
    pub keymap_command_file: Option<Box<std::path::PathBuf>>,
    /// Path of `keyboard_shortcuts.toml.bak` when that file is on disk
    /// (#603).
    ///
    /// Distinct from [`Self::keymap_load_error`] on purpose: the backup
    /// outlives the failure that produced it. Once a successful save
    /// clears the load error the banner goes away, and before this field
    /// existed that was the last time the app ever mentioned the backup
    /// — the user's profiles sat in a file nothing could see or act on.
    /// `Some` here means the Keyboard pane offers Restore and Discard,
    /// error or no error.
    ///
    /// Refreshed on every Preferences open and after either action, the
    /// same way `prefs_load_error` is re-probed (#602). It is a cached
    /// answer to "does that file exist", not a claim about its contents.
    pub keymap_backup: Option<String>,
    /// The last known health of `prefs.json` (#602) — NOT a boot-time
    /// snapshot, unlike [`Self::keymap_load_error`] right above. It is
    /// set at boot and refreshed on every Preferences open and at the end
    /// of every Preferences Save, so the boot value only ever reaches a
    /// user through the boot `tracing::error!`:
    /// `seed_preferences_drafts_from_live` re-probes and overwrites it
    /// before the dialog first renders. The boot assignment still has to
    /// be right, because the field must not lie in the window before that
    /// first open.
    ///
    /// `Some` means the file EXISTS and could not be loaded — unreadable,
    /// unparseable, or with a non-object root — so every preference
    /// reader is silently handing back its default and
    /// [`crate::fonts::check_prefs_file`]'s sibling `update_prefs_json`
    /// is refusing every write to keep the bytes repairable. The UI looks
    /// factory-reset and nothing the user changes sticks, which is
    /// exactly the pair that has to be said out loud rather than left in
    /// the Messages panel.
    ///
    /// As with [`Self::keymap_load_error`], absence is NOT a failure:
    /// a missing (or all-whitespace) file is a fresh install, which the
    /// writer starts from happily, so this stays `None` there.
    ///
    /// Re-probing is what [`Self::keymap_load_error`] cannot do: that
    /// flag can only be cleared by a successful save, because only then
    /// is the file on disk one this process wrote. Here the check is a
    /// single file read with no state behind it, so a user who repairs
    /// `prefs.json` by hand sees the banner go on the next open, and one
    /// who breaks it mid-session sees it appear on the next Save.
    pub prefs_load_error: Option<String>,
    /// Result line for the Preferences prefs-file recovery action (#602).
    /// Transient per-action feedback — never part of the dirty
    /// predicate — and cleared on every dialog open. Empty renders nothing.
    pub preferences_prefs_status: String,
    /// Live search query for the Keyboard Shortcuts pane. Filters the
    /// grouped shortcut table case-insensitively by label / command id /
    /// trigger. Reset to empty each time Preferences opens.
    pub preferences_keymap_search: String,
    /// Graphite Preferences nav search; filters the nav rows. Reset on open.
    pub preferences_nav_search: String,
    /// Chord recorder overlay. `Some` while the user is capturing a new
    /// keystroke for a binding; the keyboard subscription routes raw
    /// strokes to the recorder instead of the live keymap resolver
    /// while it is open.
    pub preferences_keymap_recorder: Option<KeymapRecorderState>,
    /// `Some` while a Preferences save's keymap write runs (#2969).
    pub preferences_keymap_writing: Option<super::KeymapWriting>,
    pub preferences_dirty: bool,
    /// Rename-sheet modal state. Opened from the Projects-panel tree
    /// context menu; `None` when the modal is closed. Boxed: a closed dialog
    /// costs one pointer (#2412).
    pub rename_dialog: Option<Box<crate::app::RenameDialogState>>,
    /// Remove-from-project modal state (Delete / Exclude / Cancel).
    pub remove_dialog: Option<crate::app::RemoveDialogState>,
    /// "Close Project — Unsaved Edits" confirmation modal. `Some`
    /// while the user is being asked to save / discard / cancel a
    /// close request that touches a dirty document. Cleared on any
    /// of the three button choices. Boxed like `new_project`.
    pub project_close_confirm: Option<Box<crate::app::ProjectCloseConfirmState>>,
    /// "Create the missing sheet?" confirm; `Some` while it is up.
    pub create_child_sheet_confirm: Option<crate::app::contracts::CreateChildSheetConfirmState>,
    /// A Create Sheet request from the Projects tree waiting for its parent
    /// sheet to open: `(parent sheet, missing child file)` (#1618).
    pub pending_create_sheet: Option<(std::path::PathBuf, std::path::PathBuf)>,
    /// A Show History from the Projects tree waiting for its file to open
    /// (mockup row 20).
    pub pending_tree_history: Option<std::path::PathBuf>,
    /// "Exit Signex — Unsaved Edits" confirmation modal. `Some` while
    /// the user is being asked to save / discard / cancel an app-exit
    /// request that touches a dirty document. Cleared on any of the
    /// three button choices.
    pub app_quit_confirm: Option<crate::app::AppQuitConfirmState>,
    /// v0.11 Enable Version Control modal — opened from the
    /// project root context menu when the project dir has no
    /// `.git/` yet.
    pub enable_version_control: Option<crate::app::EnableVersionControlState>,
    /// v0.18.11 — Cartesian Grid Editor modal (Ctrl+G in a
    /// footprint editor). `Some` while the dialog is visible;
    /// carries the in-flight Step X / Step Y / link buffers so
    /// keystrokes don't immediately mutate the active editor. Boxed: a
    /// closed dialog costs one pointer (#2412).
    pub grid_properties: Option<Box<crate::app::GridPropertiesState>>,
    /// The New Project setup dialog, while open (#2232). Nothing is on disk
    /// until its Create. Boxed so a closed dialog costs one pointer (#2412).
    pub new_project: Option<Box<crate::app::NewProjectState>>,
    /// File ▸ Save Project As…, while open (#2908). Nothing is on disk until
    /// its Save. Boxed like `new_project`.
    pub save_project_as: Option<Box<crate::app::SaveProjectAsState>>,
    /// The New PCB or New Schematic setup dialog, while open (#2232).
    /// Nothing is made until its Create. Boxed like `new_project`.
    pub document_setup: Option<Box<crate::app::DocumentSetupState>>,
    /// The Update PCB dialog, while open, or a headless `apply=true` run
    /// (#1312). Boxed like `new_project`.
    pub update_pcb: Option<Box<crate::app::UpdatePcbState>>,
    /// The Number Schematic Sheets dialog, while open (#2247). Apply writes
    /// to memory only; the sheets are saved by the user.
    pub sheet_numbering: Option<crate::app::SheetNumberingState>,
    /// Generation of the newest Number Schematic Sheets read. Outside the
    /// dialog's state so a reopened dialog never takes an older read.
    pub sheet_numbering_reads: u64,
    /// The Synchronize Sheet Entries and Ports dialog, while open (#1276);
    /// boxed so the closed dialog costs one pointer (#2412).
    pub sheet_sync: Option<Box<crate::app::SheetSyncState>>,
    /// Generation of the newest sync dialog read, as `sheet_numbering_reads`.
    pub sheet_sync_reads: u64,
    /// Device Sheet Symbol (#3511): the picker while open, and the device
    /// sheet on the cursor. Boxed: one pointer (#2412).
    pub device_sheet: Box<crate::app::device_sheet::DeviceSheetUi>,
    /// Tools ▸ Re-Annotate Board (#1312), while open. Execute is one board
    /// undo step; nothing is written to disk.
    pub board_reannotate: Option<crate::app::BoardReannotateState>,
    /// The options Re-Annotate Board was last used with, for its next opening.
    pub board_reannotate_options: signex_engine::pcb::designators::ReannotateOptions,
    /// Rooms (#2457): the Room Properties drafts and illustration hover, and
    /// Create Rooms from Sheets while open. Boxed: a pointer of the size
    /// budget (#2412).
    pub rooms: Box<crate::app::rooms::RoomsUi>,
    /// File ▸ Fabrication Outputs (#2388), while open. Nothing is written
    /// until Generate.
    pub fab_outputs: Option<Box<crate::app::FabOutputsState>>,
    /// Design ▸ Differential Pair Classes… (#1282), while open: a copy of
    /// the project's classes until OK.
    pub diff_pair_classes: Option<Box<crate::app::DiffPairClassesState>>,
    /// Generate design notebook (#2945): its options dialog, and the newest
    /// report made in the app, unsaved.
    pub notebook_generate: Box<crate::app::NotebookGenerateUi>,
    /// Generation of the newest Fabrication Outputs write, outside the
    /// dialog so a reopened dialog never takes an older answer.
    pub fab_outputs_writes: u64,
    /// The Export Job tabs' view state, the runs and the automation
    /// (#1299). Boxed: a pointer of the size budget (#2412).
    pub output_jobs: Box<crate::app::output_job::OutputJobUi>,
    /// Board Reports and Board Print / PDF (#2404, #2402): the open dialog
    /// and the print options it was last used with.
    pub board_output: crate::app::BoardOutputState,
    /// Export Design Notebook PDF (mockup row 202): the open dialog and the
    /// checksum of each file exported this session. Boxed like
    /// `new_project`.
    pub notebook_pdf: Box<crate::app::NotebookPdfState>,
    /// Each project's Design Notebook tab (mockup row 195): the editor, the
    /// preview, the panels and the margin lane. The document it shows is in
    /// `DocumentState::notebooks`.
    pub notebook_tabs: Box<crate::app::notebook_tab::NotebookTabs>,
    /// Back Annotate (#1312), while open. Execute writes the sheets in
    /// memory as one undo group; nothing is written to disk. Boxed like
    /// `new_project`.
    pub back_annotate: Option<Box<crate::app::BackAnnotateState>>,
    /// Compare Board with Schematic (#2462), while open. Boxed like
    /// `back_annotate`.
    pub compare_board: Option<Box<crate::app::CompareBoardState>>,
    /// The Find Similar Objects dialog, while open (#1257); boxed so the
    /// closed dialog costs one pointer (#2412).
    pub find_similar: Option<Box<crate::find_similar::FindSimilarState>>,
    /// Token of the newest Find Similar project search. Lives outside the
    /// dialog state so a reopened dialog never reuses an old token.
    pub find_similar_generation: u64,
    /// The Tools ▸ Assign Footprints dialog, while open (#2248). Apply
    /// changes the open sheets in memory; the user saves. Boxed: a closed
    /// dialog costs one pointer (#2412).
    pub assign_footprints: Option<Box<crate::app::AssignFootprintsState>>,
    /// Generation of the newest Assign Footprints read. Outside the dialog's
    /// state so a reopened dialog never takes an older read.
    pub assign_footprints_reads: u64,
    /// The Net Inspector panel's mode, filter and expanded rows (#1269);
    /// boxed so its growth stays off `UiState` (#2412).
    pub net_inspector: Box<crate::panels::NetInspectorState>,
    /// The Object List panel's picks and rows (#1259); boxed as above.
    pub object_list: Box<crate::panels::ObjectListState>,
    /// The Compiled Design panel, channel tabs and Repeat rows (#1279, #1308).
    /// Boxed: the `UiState` size ceiling.
    pub compiled_design: Box<crate::app::compiled_design::CompiledDesignUi>,
    /// Named unions: hidden per sheet, the panel and the popover (mockup row 158).
    /// Boxed: the `UiState` size ceiling.
    pub unions: Box<crate::app::unions::UnionsState>,
    /// The open Smart Paste dialog (mockup row 155).
    pub smart_paste: Option<Box<crate::smart_paste::SmartPasteState>>,
    /// The open Alternate part picker or Edit value popover of the canvas's
    /// In variant flyout (mockup rows 208, 209). Boxed: one pointer closed.
    pub variant_part_edit: Option<Box<crate::app::variant_part_edit::VariantPartEdit>>,
    /// The shell's toasts (#3350). Boxed: the `UiState` size ceiling.
    pub toasts: Box<crate::app::toast::Toasts>,
    /// The Annotations panel's filters, expanded row and last scan (mockup row 165).
    /// Boxed: a pointer of the size budget (#2412).
    pub annotations: Box<crate::panels::AnnotationsState>,
    /// The Snippets panel's listing, search and card drag (#3141). Boxed:
    /// the `UiState` size ceiling.
    pub snippets: Box<crate::app::snippets_panel::SnippetsPanelState>,
    /// The frame templates of the open libraries and the project, read off
    /// the update thread (#3510). Boxed: the `UiState` size ceiling.
    pub sheet_templates: Box<crate::app::sheet_templates::SheetTemplates>,
    /// The To-Do panel's drafts, folds and waiting board link (#3505).
    /// Boxed: the `UiState` size ceiling.
    pub todo: Box<crate::app::todo_panel::TodoPanelState>,
    /// The open Paste Array dialog (#1264); boxed as `find_similar`.
    pub paste_array: Option<Box<crate::paste_array::PasteArrayState>>,
    /// How many Paste Array dialogs were opened: tags each one so a numbers
    /// read answers only the dialog that asked for it.
    pub paste_array_opens: u64,
    /// In-place text editors opened this session; the key hint above the
    /// editor shows for the first few. Not persisted: no preference stores
    /// such counters.
    pub text_edit_opens: u32,
    /// Rich text notes (#1114, mockup row 203): the compiles by key, the
    /// drawings the canvas shows and the in-place editor. Boxed: the
    /// `UiState` size ceiling.
    pub rich_notes: Box<crate::app::rich_note::RichNotes>,
    /// Timing diagrams on a sheet (#3522): the drawings by key and what the
    /// canvas shows. Boxed: the `UiState` size ceiling.
    pub timing: Box<crate::app::timing::TimingDiagrams>,
    /// v0.18.14.1 — Custom Selection Filter modal draft. `Some`
    /// while the dialog is visible; the eight-bool draft mirror
    /// commits on Apply, discards on Cancel. Boxed as `find_similar`.
    pub selection_filter_custom: Option<Box<crate::app::SelectionFilterCustomState>>,
    /// ERC results for the currently-visible sheet. Driven by the
    /// per-sheet cache below — switching tabs repoints this at the
    /// cached violations for that sheet, so markers and the Messages
    /// panel always match what's on the canvas.
    pub erc_violations: Vec<signex_erc::Violation>,
    /// Per-sheet ERC violation cache, keyed by the sheet's on-disk
    /// file path. Run ERC populates this for every sheet in the
    /// project; tab switches point `erc_violations` at the matching
    /// entry without rerunning the analysis.
    pub erc_violations_by_path:
        std::collections::HashMap<std::path::PathBuf, Vec<signex_erc::Violation>>,
    /// Findings each waived (rule id, net) pair hid in the newest run
    /// (#1581); 0 hidden means the waiver matched nothing (e.g. renamed net).
    pub erc_waived_hidden: std::collections::BTreeMap<(String, String), usize>,
    /// Findings a per-finding waiver hid in the newest run (#1285).
    pub erc_waived_findings: Vec<crate::app::core::checks::erc::WaivedFinding>,
    /// (rule id, objects) of waivers that lapsed in the newest run.
    pub erc_lapsed_waivers: std::collections::BTreeSet<(String, Vec<String>)>,
    /// The page frame of each sheet the newest run checked (#2034).
    pub erc_page_frames: crate::app::core::checks::erc::PageFrames,
    /// The waiver being written in the ERC panel, if any (#1285).
    pub erc_waive_draft: Option<crate::panels::ErcWaiveDraft>,
    /// What the ERC and Messages panels show, the cached user identity and
    /// what the newest ERC run checked (#85, #86, AV-13); boxed so its
    /// growth stays off `UiState` (#2412).
    pub validation_panels: Box<crate::panels::ValidationPanels>,
    /// The selected ERC finding: its index into the flattened list spanning
    /// all sheets in `erc_violations_by_path`.
    pub erc_focus_global_index: Option<usize>,
    /// Token of the newest ERC run; a finished run applies only if it still
    /// matches (#111).
    pub erc_run_generation: u64,
    /// An ERC run is in flight; the ERC panel shows "Running…".
    pub erc_running: bool,
    /// Live ERC (#1288): the preference, the wait after an edit and the
    /// sheets the last live check read. Boxed: its maps stay off `UiState`.
    pub(crate) live_erc: Box<crate::app::handlers::erc::LiveErc>,
    /// `DocumentState::sheet_edit_epoch` when the sheets behind the cached ERC
    /// results were read; the results are stale once the document is past it.
    pub erc_epoch: u64,
    /// The epoch the newest run read the sheets at, adopted by `erc_epoch` when
    /// that run's results are applied (#1768).
    pub erc_run_epoch: u64,
    /// The rule set the newest ERC run used, for the report header (#1085).
    pub erc_run_rule_set: Option<signex_output::ErcReportRuleSet>,
    /// An "Update from profile" waiting for the user's confirmation, with the
    /// diff it would apply (#1085). Nothing is changed until confirmed.
    /// Boxed like `new_project`.
    pub pending_profile_update: Option<Box<crate::app::state::PendingProfileUpdate>>,
    /// The machine's rule set, as the `User Default` profile holds it (#1608):
    /// per-rule severity overrides, used by a project that stores no rules of
    /// its own. If empty, each rule's default is used. Loaded from the profile
    /// at launch and written back to it on every edit.
    pub erc_severity_override:
        std::collections::HashMap<signex_erc::RuleKind, signex_erc::Severity>,
    /// The `drc` section of the `User Default` profile (#2307): the DRC
    /// profile layer of a project that stores no rules of its own.
    pub machine_drc_rules: signex_types::project::DrcRuleSet,
    /// Net-color overrides keyed by net-label text. Drives the Active-Bar
    /// net-colour menu state and the net-color modal; the canvas paints
    /// from each sheet's own net colours (`SchematicSheet::net_colors`).
    pub net_colors: std::collections::HashMap<String, signex_types::theme::Color>,
    /// AutoFocus mode — when true, non-selected items dim on the canvas.
    pub auto_focus: bool,
    /// Annotate dialog open flag. When true, the Annotate-Schematics modal
    /// covers the canvas with its preview + confirm-apply UI.
    pub annotate_dialog_open: bool,
    /// Annotate dialog: order-of-processing choice. Controls the iteration
    /// order used to assign sequential numbers.
    pub annotate_order: AnnotateOrder,
    /// ERC dialog open flag — opens the full severity-matrix + pin-matrix UI.
    pub erc_dialog_open: bool,
    /// The ERC dialog's "Profile" menu is open (#2413). Cleared when the
    /// dialog opens or closes and when a row is chosen.
    pub erc_profile_menu_open: bool,
    /// Reset-and-renumber confirmation modal. When true, the Design →
    /// Reset menu item shows a confirm before discarding every number.
    pub annotate_reset_confirm: bool,
    /// The Annotate dialog's session: change-list view and filter, sheet
    /// ticks, the Fixed options fold and which reset the confirm runs.
    /// Boxed: a closed dialog costs one pointer (#2412).
    pub annotate_session: Box<crate::app::handlers::erc::AnnotateSession>,
    /// Per-modal offset in window pixels from the centered position.
    /// Updated when the user drags the title bar. Persists until the app
    /// closes so reopening a dialog lands where it was last placed.
    pub modal_offsets: std::collections::HashMap<ModalId, (f32, f32)>,
    /// Active modal drag: which modal is being dragged + the last mouse
    /// position so the delta can be computed from the next DragMove event.
    pub modal_dragging: Option<(ModalId, f32, f32)>,
    /// Active tab drag: which document tab is being dragged + the last
    /// mouse position. Used by auto-detach — when the cursor crosses the
    /// main window edge the tab undocks into its own OS window.
    pub tab_dragging: Option<(usize, f32, f32)>,
    /// Move-Selection dialog state (Altium's numeric ΔX / ΔY move).
    pub move_selection: MoveSelectionState,
    /// F5 Net Color palette state — open flag and transient edit buffer.
    pub net_color_palette_open: bool,
    /// F5 Net Color palette: filter text and the open row chooser; boxed so
    /// its growth stays off `UiState` (#2412).
    pub net_color_palette: Box<crate::app::state::NetColorPaletteState>,
    /// Parameter Manager dialog state.
    pub parameter_manager_open: bool,
    /// Parameter Manager table: the new-column name, the row filter and the
    /// sheet of the last cell edit. Cell text itself is never held here.
    /// Boxed: a closed table costs one pointer (#2412).
    pub parameter_table: Box<crate::app::state::ParameterTableState>,
    /// The Import Parameters preview (#1295): the file read and the sheet it
    /// goes into; `None` while closed.
    pub parameter_import: Option<Box<crate::app::parameter_io::ParameterImportState>>,
    /// Active "pick a reference item" mode for z-order operations
    /// (BringToFrontOf / SendToBackOf). When Some, the next canvas click
    /// resolves the reference uuid and submits the Reorder command.
    pub reorder_picker: Option<ReorderPicker>,
    /// Armed click-click Move / Move Selection (#271). The canvas mirrors it
    /// in `CanvasSlot::move_pick`; the picking press consumes it.
    pub move_pick: Option<crate::canvas::MovePick>,
    /// Pin-connection matrix overrides — sparse map keyed by (row, col)
    /// pin-type index. Any entry present replaces the default severity
    /// for that pair; missing entries fall back to the hard-coded
    /// baseline in `pin_matrix_view`. Persisted alongside the ERC
    /// severity map.
    pub pin_matrix_overrides: std::collections::HashMap<(u8, u8), signex_erc::Severity>,
    /// The ERC dialog rule editor's list filter (#1289).
    pub erc_rule_list: Box<crate::preferences::RuleListFilter>,
    /// Symbols whose designator the user locked against reannotation.
    /// Exposed as per-row checkboxes in the Annotate dialog; the engine
    /// skips these uuids in `annotate_with_seed_and_locks`.
    pub annotate_locked: std::collections::HashSet<uuid::Uuid>,
    /// Cached Annotate-dialog preview; loaded off-thread and re-derived in
    /// `update`, never in `view` (#111).
    pub annotate_preview: crate::app::handlers::erc::AnnotatePreviewCache,
    /// The Annotate or Reset Duplicate Designators run in flight, if any (#859).
    pub annotate_runs: crate::app::handlers::erc::AnnotateRuns,
    /// The Place Sheet commit waiting for the folder listing (#859).
    pub sheet_place: crate::app::handlers::canvas::SheetPlaceJobs,
    /// Sheet opens whose file is being read, by the path read (#859).
    pub pending_sheet_opens: std::collections::HashMap<
        std::path::PathBuf,
        crate::app::handlers::canvas::PendingSheetOpen,
    >,
    /// Counts sheet-open requests; the newest one is the navigation the user
    /// asked for last, and an older read that lands after it must not take
    /// the view (#1977).
    pub sheet_open_seq: u64,
    /// Token of the newest Re-prefix to standard library lookup (#1315); a
    /// result carrying an older one is dropped.
    pub reprefix_generation: u64,
    /// The Re-prefix to standard confirm: the planned changes, awaiting a
    /// Confirm. `None` when no confirm is open.
    pub reprefix_confirm: Option<crate::app::handlers::erc::ReprefixConfirm>,
    /// A confirm was dropped while its detached window was open: the next
    /// `finish_update` closes that window.
    pub reprefix_window_close_pending: bool,
    /// Altium-style rubber-band selection mode. Drives how the box
    /// drag classifies hits (Inside / Outside / TouchingLine).
    pub selection_mode: crate::schematic_runtime::hit_test::SelectionMode,
    /// Net-color override armed from the Active Bar palette. When Some,
    /// the cursor turns into a paint-bucket over the canvas and the
    /// next click on a wire floods that color across every connected
    /// wire. Cleared after the click applies, or by Escape. The colours are
    /// then an undoable edit of the sheet and are saved with it.
    pub pending_net_color: Option<signex_types::theme::Color>,
    /// Net-class style of every wire and junction, resolved from the class
    /// table and the sheets' netlists after each update (`finish_update`).
    /// The canvas reads it instead of the project. Not serialised.
    pub net_class_styles: crate::app::state::net_class_styles::NetClassStyleCache,
    /// Altium-style lasso in flight. `Some(points)` means the user
    /// started a lasso — each canvas click appends a vertex; a
    /// double-click or a click on the first vertex closes the polygon
    /// and commits the selection. Escape or right-click cancels.
    pub lasso_polygon: Option<Vec<signex_types::schematic::Point>>,
    /// Custom net-color picker state. When `show = true`, a floating
    /// iced_aw ColorPicker appears anchored to the Active Bar button;
    /// `draft` is the user's pending pick — committed on OK.
    pub net_color_custom: NetColorCustomState,
    /// Id of the primary app window — set once `iced::window::open` for
    /// the main window resolves. Every `view(id)` call checks this to
    /// decide whether it's rendering the main shell or a secondary
    /// (detached modal / undocked tab) window.
    pub main_window_id: Option<iced::window::Id>,
    /// Settled geometry of every window, and the remembered main-window
    /// geometry (`remember_window_geometry`).
    pub window_geometry: crate::app::handlers::window_geometry_events::GeometryTracker,
    /// Every non-main window Signex owns, keyed by its iced id. Lets
    /// `view(id)` dispatch between the main shell, detached modals, and
    /// (later) undocked tabs. `SecondaryWindowClosed` removes entries so
    /// the detached content reattaches to the main window.
    pub windows: std::collections::HashMap<iced::window::Id, WindowKind>,
    /// View ▸ Window ▸ Tile: the main window shows its documents in panes in this
    /// layout (#2249); `None` shows the active document alone.
    pub document_tiling: Option<crate::app::TileLayout>,
    /// Calculator state, owned here so the modal view stays a pure
    /// function of the model (ADR-0001 A1).
    pub passive_calculator: signex_widgets::passive_calculator::CalculatorControl,
    /// Whether the Tools > Passive Network Calculator modal is open.
    pub passive_calculator_open: bool,
    /// Command palette state — query / dropdown open flag / selected
    /// row. The chrome-strip search bar is the always-rendered input;
    /// `open` gates the dropdown overlay only.
    pub command_palette: super::super::command_palette::CommandPaletteState,
    /// The Start screen's page and its filters, back to Home once the
    /// screen goes away. Boxed: a pointer of the size budget (#2412).
    pub start_screen: Box<crate::start_screen::StartScreenState>,
    /// The tab strip's "+N" overflow menu is open (mockup row 5); it lists the tabs
    /// the main window's strip has no room for.
    pub tab_overflow_menu_open: bool,
    /// The Find a tab field of the main window's strip (mockup row 5).
    /// Boxed: a pointer of the size budget (#2412).
    pub tab_find: Box<crate::tab_bar::find::TabFindState>,
    /// The Command Log (#2458): every command this session ran and what its
    /// panel shows. Session only; boxed, a pointer of the size budget (#2412).
    pub command_log: Box<crate::panels::CommandLogState>,
    /// What each Command Log row took, for Replay. Beside the log, not in
    /// the copy the panel holds. Boxed: the size budget (#2412).
    pub(crate) command_replay: Box<crate::app::handlers::command_log::ReplayBook>,
    /// Workspace layouts (mockup row 166): the list, its store, and the Save Layout
    /// and Manage Layouts dialogs while open. Boxed: the size budget (#2412).
    pub workspace_layouts: Box<crate::workspace_layouts::WorkspaceLayoutsState>,
    /// The full-window extension surface on screen and the workspace to put
    /// back when it is left (#3070). Boxed: the size budget (#2412).
    pub full_window: Option<Box<crate::app::full_window::ActiveFullWindow>>,
    /// The pictures of placed images the canvas draws (#1116). Boxed: the
    /// size budget (#2412).
    pub(crate) image_cache: Box<crate::app::images::ImageCache>,
}

impl UiState {
    /// The one answer to "is the main window fullscreen" the strip and the
    /// search-bar geometry share.
    pub fn main_window_is_fullscreen(&self) -> bool {
        crate::chrome::controls::is_effectively_fullscreen(
            self.main_window_mode,
            self.window_size,
            self.main_window_monitor_size,
        )
    }

    /// Replace the loaded profile set and rebuild the shortcuts-modal
    /// cache from it, so the cache can never outlive the profiles it was
    /// built from. (Callers recompile `active_keymap` themselves.)
    pub fn set_keymap_profiles(&mut self, profiles: crate::keymap::ShortcutProfileSet) {
        self.keymap_profiles = profiles;
        self.refresh_shortcut_sections();
    }

    /// Rebuild the shortcuts-modal cache: built while the modal is open,
    /// dropped otherwise (the next open rebuilds it).
    pub fn refresh_shortcut_sections(&mut self) {
        self.shortcut_sections = self.keyboard_shortcuts_open.then(|| {
            crate::keyboard_shortcuts_modal::build_sections_with(
                &self.i18n,
                &self.keymap_profiles,
                &self.extension_commands,
            )
        });
    }

    /// Per-wheel-notch zoom factor every canvas uses. Reads the DRAFT, like
    /// `grid_style`: it carries the live preview while Preferences is open
    /// and equals the saved value otherwise (Discard re-seeds the draft).
    pub fn effective_zoom_step(&self) -> f32 {
        crate::canvas::Camera::zoom_step_factor(self.preferences_draft_zoom_step_percent)
    }

    // The Preferences dirty predicate (`preferences_draft_differs`, per page
    // `preferences_page_differs`) lives with the draft handlers in
    // `app/handlers/preferences/drafts.rs`.

    /// The theme every surface paints with: the Preferences draft while
    /// the dialog is open (the live preview), the saved theme otherwise.
    /// Every theme-derived value (iced palette, panel tokens, icon tint)
    /// reads this one answer so a preview never shows a mixed palette.
    pub fn effective_theme_id(&self) -> signex_types::theme::ThemeId {
        if self.preferences_open {
            self.preferences_draft_theme
        } else {
            self.theme_id
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_bottom_dock_opens_tall_enough_for_several_finding_rows() {
        const { assert!(super::DEFAULT_BOTTOM_PANEL_HEIGHT >= 200.0) };
    }

    fn field_size<T>(_: fn(&super::UiState) -> &T) -> usize {
        std::mem::size_of::<T>()
    }

    /// #2412: a closed large dialog costs one pointer in every `Signex`.
    #[test]
    fn a_closed_large_dialog_costs_one_pointer() {
        let pointer = std::mem::size_of::<usize>();
        let sizes = [
            ("document_setup", field_size(|ui| &ui.document_setup)),
            ("new_project", field_size(|ui| &ui.new_project)),
            ("save_project_as", field_size(|ui| &ui.save_project_as)),
            (
                "project_close_confirm",
                field_size(|ui| &ui.project_close_confirm),
            ),
            ("update_pcb", field_size(|ui| &ui.update_pcb)),
            ("back_annotate", field_size(|ui| &ui.back_annotate)),
            ("compare_board", field_size(|ui| &ui.compare_board)),
            ("rooms.create", field_size(|ui| &ui.rooms.create)),
            (
                "pending_profile_update",
                field_size(|ui| &ui.pending_profile_update),
            ),
            ("fab_outputs", field_size(|ui| &ui.fab_outputs)),
            ("find_similar", field_size(|ui| &ui.find_similar)),
            ("paste_array", field_size(|ui| &ui.paste_array)),
            ("variant_part_edit", field_size(|ui| &ui.variant_part_edit)),
            (
                "selection_filter_custom",
                field_size(|ui| &ui.selection_filter_custom),
            ),
            ("assign_footprints", field_size(|ui| &ui.assign_footprints)),
            ("annotate_session", field_size(|ui| &ui.annotate_session)),
            ("validation_panels", field_size(|ui| &ui.validation_panels)),
            ("sheet_sync", field_size(|ui| &ui.sheet_sync)),
            ("device_sheet", field_size(|ui| &ui.device_sheet)),
            ("profile_manager", field_size(|ui| &ui.profile_manager)),
            ("erc_rule_list", field_size(|ui| &ui.erc_rule_list)),
            ("parameter_table", field_size(|ui| &ui.parameter_table)),
            ("parameter_import", field_size(|ui| &ui.parameter_import)),
            (
                "save_profile_dialog",
                field_size(|ui| &ui.save_profile_dialog),
            ),
            ("live_erc", field_size(|ui| &ui.live_erc)),
            (
                "board_output.dialog",
                field_size(|ui| &ui.board_output.dialog),
            ),
            ("notebook_pdf", field_size(|ui| &ui.notebook_pdf)),
            (
                "preferences_pcb_defaults",
                field_size(|ui| &ui.preferences_pcb_defaults),
            ),
            (
                "preferences_keymap_status",
                field_size(|ui| &ui.preferences_keymap_status),
            ),
        ];
        for (name, size) in sizes {
            assert_eq!(size, pointer, "{name} is {size} B");
        }
    }

    /// #2412: a new inline dialog draft trips this; box it, or raise the
    /// bound in the same PR with the measured size rounded up to 256 B.
    /// Windows gets 512 B more: its `PathBuf`/`OsString` are 8 B larger.
    /// 7680: #3573 tied the board Properties drafts to their board
    /// (`drafts_board`), 7448 B measured.
    #[test]
    fn ui_state_stays_under_its_size_ceiling() {
        const CEILING: usize = if cfg!(windows) { 8192 } else { 7680 };
        let size = std::mem::size_of::<super::UiState>();
        assert!(size <= CEILING, "UiState is {size} B, over {CEILING} B");
    }
}
