//! `Signex::new`: the initial application state and its boot Task.

use super::super::*;

use crate::canvas::CanvasSlot;

use super::main_window::main_window_settings;

impl Signex {
    /// [`Signex::new`] plus one `FileMsg::Opened` per command-line
    /// document (#317), so a file association opens its file through the
    /// same flow as File > Open — including its error notice.
    pub fn boot(startup_paths: Vec<std::path::PathBuf>) -> (Self, Task<Message>) {
        let (app, task) = Self::boot_boxed(startup_paths);
        (*app, task)
    }

    /// [`Self::boot`] built in its box and kept there. The window's boot
    /// (`launch::boot_window`) hands iced the box, so no frame on the main
    /// stack, 1 MB on Windows, holds the app (#3797).
    #[inline(never)]
    pub(crate) fn boot_boxed(startup_paths: Vec<std::path::PathBuf>) -> (Box<Self>, Task<Message>) {
        let (mut app, boot_task) = Self::new_boxed();
        // The window the person works in lists its open projects for the agent
        // registry (#1924); an app made any other way (a test, a headless run)
        // does not.
        app.agent.lists_projects = true;
        // And journals what agents do in its projects (#2253).
        app.agent.journals_on = true;
        app.agent.use_window_lease();
        let task = Self::boot_from(&mut app, boot_task, startup_paths);
        (app, task)
    }

    /// Everything [`Signex::boot`] does after `new`, on the app in place,
    /// split out so a test can give the app a recovery folder of its own.
    pub(super) fn boot_from(
        app: &mut Self,
        boot_task: Task<Message>,
        startup_paths: Vec<std::path::PathBuf>,
    ) -> Task<Message> {
        Self::boot_from_on(
            app,
            boot_task,
            startup_paths,
            crate::keymap::Platform::current(),
        )
    }

    /// [`Self::boot_from`] for an explicit OS, so a test can see what a Mac
    /// launch adds without a Mac.
    pub(in crate::app) fn boot_from_on(
        app: &mut Self,
        boot_task: Task<Message>,
        startup_paths: Vec<std::path::PathBuf>,
        platform: crate::keymap::Platform,
    ) -> Task<Message> {
        let opens = Self::startup_open_messages(startup_paths)
            .into_iter()
            .map(Task::done);
        // Recovery copies are reconciled per document as it opens (#1164);
        // this clears what a crashed write stranded beside them. Here, not
        // in `new`, so a test app never touches the real recovery folder.
        let recovery_sweep = app.autosave_startup_sweep();
        // Before any document opens, so no open races a half-finished move.
        // Synchronous on purpose: boot runs before the event loop, so no open
        // message can be handled until it returns, which a Task could not
        // promise. The work is bounded (`pending_move::MAX_ENTRIES_PER_PASS`)
        // and touches only the recovery folder and the two document paths of
        // each entry (pure key arithmetic plus a `stat`); it never probes a
        // document's folder for its case rule. A recovery folder on a slow
        // network home directory can still delay the first frame.
        app.autosave_finish_pending_moves();
        // The installed-font probe walks the system font directories, so it
        // runs off the update thread; until it lands, named families render
        // in the bundled default (#510).
        let font_scan = Task::perform(crate::fonts::catalog::scan_in_background(), |()| {
            Message::Ui(UiMsg::InstalledFontsScanned)
        });
        // The old prefs.json rules become the user's default profile; here,
        // not in `new`, so a test app never writes a profile library.
        let has_profiles_dir = crate::rule_profiles::profiles_dir().is_some();
        app.document_state
            .expect_machine_rules_load(has_profiles_dir);
        if !has_profiles_dir {
            // A check report says why the built-in defaults run (#3625).
            app.document_state.set_machine_rules_origin(
                crate::app::core::checks::machine_rules::MachineRulesOrigin::NoConfigFolder,
            );
        }
        let profile_migration = Self::migrate_default_profile_task();
        let controls_probe = Self::detect_window_controls_task();
        // The one-time macOS shortcut question opens a native dialog and
        // persists a flag, so only the window the person works in asks it:
        // not `new` (a headless run boots from it).
        let keymap_prompt = crate::app::handlers::keymap_mod_prompt::keymap_mod_prompt_boot(
            &app.ui_state.keymap_profiles,
            crate::fonts::load_prefs_json().as_ref(),
            platform,
        );
        Task::batch(
            [
                boot_task,
                font_scan,
                recovery_sweep,
                profile_migration,
                controls_probe,
                keymap_prompt,
            ]
            .into_iter()
            .chain(opens),
        )
    }

    /// The open messages a launch with `paths` dispatches, in argv order.
    pub fn startup_open_messages(paths: Vec<std::path::PathBuf>) -> Vec<Message> {
        paths
            .into_iter()
            .map(|path| Message::File(FileMsg::Opened(Some(path))))
            .collect()
    }

    pub fn new() -> (Self, Task<Message>) {
        let (app, boot) = Self::new_boxed();
        (*app, boot)
    }

    /// [`Self::new`] built straight into a `Box`: the headless boot holds
    /// only the box, never a copy of the app (#2325). Its own frame, so the
    /// caller's frame stays small.
    #[inline(never)]
    pub(crate) fn new_boxed() -> (Box<Self>, Task<Message>) {
        // One parse of `prefs.json` feeds every startup reader; a missing or
        // malformed file reads as `None`, i.e. every default.
        Self::new_boxed_from(crate::fonts::load_prefs_json().as_ref())
    }

    /// [`Self::new_boxed`] with `prefs` as the parsed `prefs.json`, so a
    /// test can boot from saved preferences without writing the shared file.
    #[inline(never)]
    pub(crate) fn new_boxed_from(prefs: Option<&serde_json::Value>) -> (Box<Self>, Task<Message>) {
        let (first_run_tour_open, tour_boot) = first_run_tour_boot(prefs);
        // Default panel layout — restored from disk if a previous session
        // persisted one, otherwise the Graphite first-run layout: the short
        // Messages dock. A saved layout is never replaced.
        let saved_dock = crate::fonts::read_dock_layout_from(prefs);
        let graphite_first_run = saved_dock.is_none();
        let dock = match saved_dock {
            Some(saved) => saved,
            None => crate::dock::graphite_first_run(),
        };
        // The shown side-dock widths start at the preferred ones; the first
        // window size fits them (#2395).
        let preferred_left_width = dock.preferred_width(crate::dock::PanelPosition::Left);
        let preferred_right_width = dock.preferred_width(crate::dock::PanelPosition::Right);
        let dock_layout_sync = crate::dock::DockLayoutSync::new(
            std::sync::Arc::new(crate::fonts::PrefsDockLayoutStore::user_prefs()),
            crate::dock::DockLayoutSnapshot::capture(&dock),
        );

        let search_prefs = crate::persist::SearchPrefsSync::new(std::sync::Arc::new(
            crate::fonts::PrefsSearchStore::user_prefs(),
        ));
        // Workspace layouts (mockup row 166): a skipped entry is said in Messages once
        // the language is known.
        let (workspace_layouts, layout_problems) =
            crate::workspace_layouts::WorkspaceLayoutsState::boot(
                prefs,
                std::sync::Arc::new(
                    crate::workspace_layouts::PrefsWorkspaceLayoutsStore::user_prefs(),
                ),
            );

        let sch_canvas = CanvasSlot::new();
        let mut pcb_canvas = crate::pcb_canvas::PcbCanvas::new();
        // Read the persisted GPU-render preference ONCE — each read is a full
        // `prefs.json` parse and three consumers need the same value: the
        // widget's effective flag (so the very first PCB frame honours the
        // saved toggle before the user opens Preferences) plus the
        // `ui_state.pcb_gpu_render` saved mirror and its Preferences draft.
        let pcb_gpu_render = crate::fonts::read_pcb_gpu_render_pref_from(prefs);
        let antialiasing = crate::fonts::read_antialiasing_pref_from(prefs);
        pcb_canvas.gpu_render = pcb_gpu_render;
        // #629 — same shape for the three Symbol Editor settings: one read
        // each, feeding both the committed field and its Preferences draft.
        // Reading twice would be harmless today but invites the two to be
        // seeded from different parses of a file edited mid-launch.
        let symbol_grid_size_mm = crate::fonts::read_symbol_grid_size_mm_pref_from(prefs);
        let fast_grids_mm = crate::fonts::read_fast_grids_mm_pref_from(prefs);
        let component_classes = crate::fonts::read_component_classes_pref_from(prefs);
        let symbol_grid_style = crate::fonts::read_symbol_grid_style_pref_from(prefs);
        let symbol_pin_selection = crate::fonts::read_symbol_pin_selection_pref_from(prefs);
        let zoom_step_percent = crate::fonts::read_zoom_step_percent_pref_from(prefs);
        let pcb_dim_others_percent = crate::fonts::read_pcb_dim_others_pref_from(prefs);
        let pcb_ratsnest_tenth_px = crate::fonts::read_pcb_ratsnest_width_pref_from(prefs);
        let ui_scale =
            crate::fonts::read_ui_scale_pref_from(prefs, &crate::fonts::prefs_file_path());
        let text_size_px =
            crate::fonts::read_text_size_pref_from(prefs, &crate::fonts::prefs_file_path());
        let undo_depth =
            crate::undo_depth::read_undo_depth_pref_from(prefs, &crate::fonts::prefs_file_path());
        let annotate_undo = crate::fonts::read_annotate_undo_pref_from(prefs);
        let move_keeps_wires = crate::fonts::read_move_keeps_wires_pref_from(prefs);
        let net_hover_enabled = crate::fonts::read_net_hover_pref_from(prefs);
        let edge_pan = crate::fonts::read_edge_pan_pref_from(prefs);
        let symbol_body_fill = crate::symbol_fill_prefs::SymbolBodyFill::from_prefs(prefs);
        let cross_out_not_fitted = crate::fonts::read_cross_out_not_fitted_pref_from(prefs);
        let pcb_dimension_defaults = crate::pcb_defaults_prefs::from_prefs(prefs);
        let trackpad_pan = crate::fonts::read_trackpad_pan_pref_from(prefs);
        let wheel_mode = crate::fonts::read_wheel_mode_pref_from(prefs);
        let layer_switcher = crate::fonts::read_layer_switcher_pref_from(prefs);
        let selected_segment = crate::fonts::read_selected_segment_pref_from(prefs);
        let active_bar_size = crate::fonts::read_active_bar_size_pref_from(prefs);
        let i18n = std::sync::Arc::new(signex_i18n::I18n::new(
            &crate::fonts::read_language_pref_from(prefs),
        ));
        crate::app::handlers::preferences::language::log_dropped_language(&i18n);
        for problem in &layout_problems {
            crate::diagnostics::log_warning(crate::workspace_layouts::problems::problem_line(
                &i18n, problem,
            ));
        }
        let remember_window_geometry = crate::fonts::read_remember_window_geometry_pref_from(prefs);
        let live_erc = crate::fonts::read_live_erc_pref_from(prefs);
        // The corner the user picked on a board, if one was saved (#3495).
        let board_corner = crate::fonts::read_board_corner_pref_from(prefs);
        // The routing page's conflict mode and switches (#3497).
        let routing = crate::fonts::read_routing_pref_from(prefs);
        let drag_direction_select = crate::fonts::read_drag_direction_select_pref_from(prefs);
        let increment_step = crate::fonts::read_increment_step_pref_from(prefs);
        let paste_designators = crate::fonts::read_paste_designators_pref_from(prefs);
        // Never rewrite prefs under a headless config root (#1926); the read
        // above already treats the old value as migrated for this session.
        if !crate::config_root::is_override_active()
            && crate::fonts::paste_designators_needs_migration(prefs)
        {
            match crate::fonts::migrate_paste_designators_pref() {
                crate::fonts::PasteDesignatorsMigration::Migrated => crate::diagnostics::log_info(
                    "Designators on paste: your saved \"Keep\" was the old default, so it is now \"Keep unless taken\" (a pasted part keeps its designator unless the project already uses it). Choose Keep in Preferences to turn this off.",
                ),
                crate::fonts::PasteDesignatorsMigration::WriteFailed => {
                    crate::diagnostics::log_warning(
                        "Designators on paste: your saved \"Keep\" was the old default and is treated as \"Keep unless taken\" this session, but the preferences file could not be updated, so this is repeated at the next start. Choose Keep in Preferences to turn this off.",
                    )
                }
                crate::fonts::PasteDesignatorsMigration::NotNeeded => {}
            }
        }
        let window_controls_placement =
            crate::fonts::read_window_controls_placement_pref_from(prefs);
        let autosave_enabled = crate::fonts::read_autosave_enabled_pref_from(prefs);
        let check_cores = crate::fonts::read_check_cores_pref_from(prefs);
        crate::io_ports::cores::use_check_cores(check_cores);
        let agent_connections_enabled = crate::fonts::read_agent_connections_pref_from(prefs);
        // Default to the 50-mil Altium grid; user-set value overrides
        // through the prefs file (UX §1.5 — last-used grid persists).
        let default_rule_profile = crate::fonts::read_default_rule_profile_pref_from(prefs);
        let grid_size_mm = crate::fonts::read_grid_size_mm_pref_from(prefs)
            .unwrap_or(crate::canvas::grid::GRID_SIZES_MM[1]);
        // Keyboard shortcut profiles: prefer the user's saved set from
        // the OS config dir, else fall back to the bundled Signex Standard /
        // Classic built-ins (which must always parse). The active
        // profile is compiled once here into a fast lookup table.
        //
        // An `Err` here never means "no shortcuts file" — `load_profile_set`
        // returns `Ok` when the path does not exist. It always means a file
        // IS there and could not be honoured, so the fallback set is missing
        // custom profiles the user still has on disk. Booting with working
        // keys is right, but the reason has to survive: it raises the
        // Preferences banner and arms the backup-before-save guard that stops
        // the next Apply from writing the fallback over their file (#595).
        let (keymap_profiles, keymap_load_error) = match crate::keymap::load_profile_set() {
            Ok(set) => (set, None),
            Err(error) => (
                crate::keymap::ShortcutProfileSet::built_ins()
                    .expect("bundled keyboard shortcut profiles must parse"),
                Some(error.to_string()),
            ),
        };
        // Reported at `Error` level, once: the default filter is
        // `LevelFilter::Info` (`crate::diagnostics`), so `warn!` / `debug!`
        // would never reach the user's Messages panel — and this is one step
        // away from losing every shortcut they have customised.
        if let Some(error) = keymap_load_error.as_deref() {
            tracing::error!(
                target: "signex::keymap",
                path = %crate::keymap::config_path()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "<no config directory>".to_string()),
                error = error,
                "saved keyboard shortcuts could not be loaded; the bundled built-in \
                 profiles are in use for this session and the file on disk was left \
                 untouched — repair or delete it to load your own profiles again"
            );
        }
        // The prefs file's own health (#602). Every `read_*_pref` above
        // has just swallowed this same failure with `.ok()` and handed
        // back its default, so by this line the whole UI is already
        // showing factory settings — and `update_prefs_json` will refuse
        // every write for the rest of the session to keep the bytes
        // repairable. Neither half is visible without asking, so ask
        // once and carry the answer to the Preferences banner.
        //
        // `main.rs` installs the logger and takes the first prefs read
        // (which is what runs `migrate_legacy_prefs`) before `Signex::new`
        // is called, so this probe sees the post-migration file and its
        // log line is not emitted into a missing subscriber.
        let prefs_load_error = crate::fonts::check_prefs_file()
            .err()
            .map(|error| error.to_string());
        // `Error` level for the same reason as the keymap report above:
        // the default filter is `LevelFilter::Info` (`crate::diagnostics`),
        // so `warn!` / `debug!` would never reach the user's Messages
        // panel — and this is every preference they have, not saving.
        if let Some(error) = prefs_load_error.as_deref() {
            tracing::error!(
                target: "signex::prefs",
                path = %crate::fonts::prefs_file_path().display(),
                error = error,
                "the preferences file could not be loaded; every preference is showing \
                 its default and no change will be saved while it stays that way — the \
                 file itself was left untouched, so repair it by hand or use \
                 Preferences to start a fresh one beside it"
            );
        }
        let active_keymap = std::sync::Arc::new(keymap_profiles.compile_active_in(&i18n));
        // Working copy for the Preferences ▸ Keyboard Shortcuts pane.
        // Re-seeded from `keymap_profiles` every time the window opens,
        // so this initial clone just keeps the pane renderable before
        // the first open.
        let keymap_editor = crate::keymap::KeymapEditorModel::new(keymap_profiles.clone());

        let drafts = crate::panels::PanelDrafts::default();
        // Only a preference that is on reads the file; the record is checked
        // against the real monitors once the window exists.
        let restored_geometry = remember_window_geometry
            .then(crate::app::window_geometry::load)
            .flatten();
        // The desktop, the CLI and the test boot hold the unrestricted ceiling
        // from construction, so their person is never denied (ADR-0008 D6);
        // the person goes to the transports, which stamp it. No policy or
        // timer adapter takes the service handle yet.
        let (membership, configured_person) = signex_commands::admission::unrestricted();
        let (admission, _service) =
            crate::app::core::ports::admission::Admission::desktop(membership);
        let io = crate::io_ports::IoPorts::default();
        let boot_clock = io.clock;
        let mut app = Box::new(Self {
            ui_state: UiState {
                io,
                // Persisted user-toggleable state (UX §1.5). Reads
                // fall back to defaults when the prefs file is absent
                // or the key missing — same as a fresh install.
                theme_id: crate::fonts::read_theme_pref_from(prefs),
                unit: crate::fonts::read_schematic_unit_pref_from(prefs),
                schematic_unit: crate::fonts::read_schematic_unit_pref_from(prefs),
                board_unit: crate::fonts::read_board_unit_pref_from(prefs),
                grid_visible: crate::fonts::read_grid_visible_pref_from(prefs),
                snap_enabled: crate::fonts::read_snap_enabled_pref_from(prefs),
                cursor_x: 0.0,
                cursor_y: 0.0,
                cursor_document: None,
                grid_size_mm,
                visible_grid_mm: 1.27,
                snap_hotspots: true,
                ui_font_name: crate::fonts::read_ui_font_pref_from(prefs),
                component_classes: component_classes.clone(),
                preferences_draft_component_classes: component_classes.clone(),
                keymap_profiles,
                active_keymap,
                pcb_layer_views: Default::default(),
                saved_pcb_layer_views: Box::new(crate::board_view_prefs::read_board_views_from(
                    prefs,
                )),
                pcb_layer_view_sync: Box::new(crate::board_view_prefs::BoardViewSync::new(
                    std::sync::Arc::new(crate::fonts::PrefsBoardViewStore::user_prefs()),
                    Default::default(),
                )),
                layer_strip: crate::fonts::read_layer_strip_pref_from(prefs),
                pcb_view_angle_entry: None,
                pcb_pick_filter: Default::default(),
                pcb_filter_presets: crate::fonts::read_filter_presets_from(
                    prefs,
                    crate::fonts::BOARD_FILTER_PRESETS,
                ),
                pcb_filter_preset_editing: None,
                pcb_snap: Default::default(),
                pcb_bar_last_tools: crate::fonts::read_pcb_bar_last_tools_from(prefs),
                pcb_board_panel: Default::default(),
                keymap_pending_sequence: Vec::new(),
                keymap_pending_target: None,
                keymap_chord_wait: None,
                keymap_chord_generation: 0,
                left_width: preferred_left_width,
                right_width: preferred_right_width,
                bottom_height: if graphite_first_run {
                    crate::dock::GRAPHITE_BOTTOM_HEIGHT
                } else {
                    crate::app::state::DEFAULT_BOTTOM_PANEL_HEIGHT
                },
                window_size: (1400.0, 900.0),
                window_os_scales: std::collections::HashMap::new(),
                text_pointer: Box::default(),
                undocked_window_sizes: std::collections::HashMap::new(),
                panel_list_open: false,
                grid_snap_popover: None,
                board_status: Box::default(),
                variant_popover: None,
                preferences_open: false,
                keyboard_shortcuts_open: false,
                shortcut_sections: None,
                extension_commands: Default::default(),
                branding: Box::default(),
                shortcut_sheet: Default::default(),
                about_open: false,
                recent_projects: crate::recent_projects::RecentProjects::from_paths(
                    crate::fonts::read_recent_projects_from(prefs),
                ),
                pinned_projects: crate::pinned_projects::PinnedProjects::from_paths(
                    crate::fonts::read_pinned_projects_from(prefs),
                ),
                project_thumbnails: Box::default(),
                first_run_tour_open,
                find_replace: crate::find_replace::FindReplaceState::default(),
                preferences_nav: crate::preferences::PrefNav::Appearance,
                // #631 — seeded from the saved theme, not hardcoded. This
                // was harmless while nothing read the draft before the
                // dialog first opened (`seed_preferences_drafts_from_live`
                // fixed it there); the canvas now renders from it, so a
                // user whose saved theme is not Signex would have opened
                // to the wrong canvas colours.
                preferences_draft_theme: crate::fonts::read_theme_pref_from(prefs),
                preferences_draft_font: String::new(),
                grid_style: crate::fonts::read_grid_style_pref_from(prefs),
                preferences_draft_grid_style: crate::fonts::read_grid_style_pref_from(prefs),
                pcb_gpu_render,
                preferences_draft_pcb_gpu_render: pcb_gpu_render,
                schematic_gpu: crate::schematic_gpu::SchematicGpu::new(
                    crate::fonts::read_hardware_acceleration_pref_from(prefs),
                ),
                antialiasing,
                preferences_draft_antialiasing: antialiasing,
                ui_scale,
                preferences_draft_ui_scale_percent: crate::ui_scale::scale_to_percent(ui_scale),
                text_size_px,
                preferences_draft_text_size_px: text_size_px,
                text_scale: crate::text_size::scale_for_px(text_size_px),
                zoom_step_percent,
                preferences_draft_zoom_step_percent: zoom_step_percent,
                pcb_dim_others_percent,
                preferences_draft_pcb_dim_others_percent: pcb_dim_others_percent,
                pcb_ratsnest_tenth_px,
                preferences_draft_pcb_ratsnest_tenth_px: pcb_ratsnest_tenth_px,
                preferences_draft_annotate_undo: annotate_undo,
                move_keeps_wires,
                preferences_draft_move_keeps_wires: move_keeps_wires,
                net_hover_enabled,
                preferences_draft_net_hover_enabled: net_hover_enabled,
                edge_pan,
                preferences_draft_edge_pan: edge_pan,
                symbol_body_fill,
                preferences_draft_symbol_body_fill: symbol_body_fill,
                preferences_draft_cross_out_not_fitted: cross_out_not_fitted,
                preferences_pcb_defaults: Box::new(
                    crate::pcb_defaults_prefs::PcbDefaultsDraft::of(&pcb_dimension_defaults),
                ),
                preferences_body_fill_palette_open: false,
                preferences_body_fill_picker_open: false,
                trackpad_pan,
                preferences_draft_trackpad_pan: trackpad_pan,
                wheel_mode,
                preferences_draft_wheel_mode: wheel_mode,
                layer_switcher,
                preferences_draft_layer_switcher: layer_switcher,
                selected_segment,
                preferences_draft_selected_segment: selected_segment,
                active_bar_size,
                preferences_draft_active_bar_size: active_bar_size,
                i18n: std::sync::Arc::clone(&i18n),
                project_preview: Default::default(),
                project_git: Default::default(),
                // Mockup row 144a — seeded again (with its preview and the system
                // language name) each time Preferences opens.
                preferences_pages: Box::new(crate::preferences::PreferencesPagesState::new(
                    i18n.pref().clone(),
                    check_cores,
                )),
                remember_window_geometry,
                preferences_draft_remember_window_geometry: remember_window_geometry,
                drag_direction_select,
                preferences_draft_drag_direction_select: drag_direction_select,
                increment_step,
                preferences_draft_increment_step: increment_step,
                preferences_draft_paste_designators: paste_designators,
                window_controls_placement,
                preferences_draft_window_controls_placement: window_controls_placement,
                window_controls_placement_at_boot: window_controls_placement,
                desktop_button_layout: None,
                main_window_fullscreen: false,
                focused_window: None,
                main_window_opened: false,
                menu_row_width: None,
                lock_unfocused: false,
                modal_window_sizes: Default::default(),
                quit_confirm_refreshed: false,
                edit_row_window_vanished: Default::default(),
                recovery_window_vanished: 0,
                library_modal_owners: Default::default(),
                borderless_dialog_windows: Default::default(),
                main_window_monitor_size: None,
                autosave_enabled,
                preferences_draft_autosave_enabled: autosave_enabled,
                agent_connections_enabled,
                preferences_draft_agent_connections_enabled: agent_connections_enabled,
                symbol_grid_size_mm,
                preferences_draft_symbol_grid_size_mm: symbol_grid_size_mm,
                fast_grids_mm,
                preferences_draft_fast_grids: fast_grids_mm
                    .map(crate::canvas::grid::fast_grid_field_text),
                preferences_fast_grid_status: String::new(),
                symbol_grid_style,
                preferences_draft_symbol_grid_style: symbol_grid_style,
                symbol_pin_selection,
                preferences_draft_symbol_pin_selection: symbol_pin_selection,
                preferences_keymap_editor: keymap_editor,
                preferences_keymap_status: crate::app::KeymapStatus::default(),
                keymap_load_error,
                // #603 — probed independently of `keymap_load_error`,
                // because the backup outlives the failure that produced
                // it and must stay reachable after a successful save
                // clears the banner.
                keymap_backup: crate::keymap::existing_backup_profiles_path()
                    .map(|bak| bak.display().to_string()),
                prefs_load_error,
                preferences_prefs_status: String::new(),
                preferences_keymap_search: String::new(),
                preferences_nav_search: String::new(),
                preferences_keymap_recorder: None,
                preferences_keymap_writing: None,
                quit_wait_unsaved: None,
                running_exports: Default::default(),
                quit_prompt_unsaved: None,
                preferences_dirty: false,
                rename_dialog: None,
                remove_dialog: None,
                exclude_saves: Box::default(),
                project_close_confirm: None,
                create_child_sheet_confirm: None,
                pending_create_sheet: None,
                pending_tree_history: None,
                app_quit_confirm: None,
                enable_version_control: None,
                grid_properties: None,
                new_project: None,
                save_project_as: None,
                document_setup: None,
                update_pcb: None,
                sheet_numbering: None,
                sheet_numbering_reads: 0,
                sheet_sync: None,
                sheet_sync_reads: 0,
                device_sheet: Default::default(),
                board_reannotate: None,
                board_reannotate_options: Default::default(),
                pad_shapes: None,
                rooms: Default::default(),
                fab_outputs: None,
                diff_pair_classes: None,
                notebook_generate: Default::default(),
                fab_outputs_writes: 0,
                output_jobs: Default::default(),
                waiting_file_writes: Vec::new(),
                board_output: Default::default(),
                notebook_pdf: Default::default(),
                notebook_tabs: Box::new(crate::app::notebook_tab::NotebookTabs::with_cell_prefs(
                    crate::app::notebook_cells::prefs_from_json(prefs),
                )),
                back_annotate: None,
                compare_board: None,
                find_similar: None,
                find_similar_generation: 0,
                assign_footprints: None,
                assign_footprints_reads: 0,
                net_inspector: Default::default(),
                compiled_design: Default::default(),
                unions: Default::default(),
                schematic_layout: Default::default(),
                smart_paste: None,
                variant_part_edit: None,
                toasts: Default::default(),
                object_list: Default::default(),
                annotations: Default::default(),
                snippets: Default::default(),
                sheet_templates: Default::default(),
                todo: Default::default(),
                paste_array: None,
                paste_array_opens: 0,
                text_edit_opens: 0,
                rich_notes: Default::default(),
                timing: Default::default(),
                selection_filter_custom: None,
                erc_waive_draft: None,
                validation_panels: Default::default(),
                erc_focus_global_index: None,
                pending_profile_update: None,
                live_erc: Box::new(crate::app::handlers::erc::LiveErc::new(live_erc)),
                profile_manager: Default::default(),
                machine_rules_problem: None,
                save_profile_dialog: None,
                net_colors: std::collections::HashMap::new(),
                auto_focus: false,
                annotate_dialog_open: false,
                annotate_order: crate::app::state::AnnotateOrder::default(),
                erc_dialog_open: false,
                erc_profile_menu_open: false,
                annotate_reset_confirm: false,
                annotate_session: Box::default(),
                modal_offsets: std::collections::HashMap::new(),
                modal_dragging: None,
                tab_dragging: None,
                main_window_id: None,
                window_geometry:
                    crate::app::handlers::window_geometry_events::GeometryTracker::with_restore(
                        restored_geometry.clone(),
                    ),
                windows: std::collections::HashMap::new(),
                document_tiling: None,
                passive_calculator: signex_widgets::passive_calculator::CalculatorControl::default(
                ),
                passive_calculator_open: false,
                move_selection: crate::app::state::MoveSelectionState::default(),
                net_color_palette_open: false,
                net_color_palette: Default::default(),
                parameter_manager_open: false,
                parameter_table: Box::default(),
                parameter_import: None,
                pin_import: None,
                reorder_picker: None,
                move_pick: None,
                erc_rule_list: Default::default(),
                annotate_locked: std::collections::HashSet::new(),
                annotate_preview: Default::default(),
                annotate_runs: Default::default(),
                sheet_place: Default::default(),
                pending_sheet_opens: Default::default(),
                sheet_open_seq: 0,
                reprefix_generation: 0,
                reprefix_confirm: None,
                reprefix_window_close_pending: false,
                selection_mode: crate::schematic_runtime::hit_test::SelectionMode::default(),
                pending_net_color: None,
                net_class_styles: Default::default(),
                lasso_polygon: None,
                net_color_custom: crate::app::state::NetColorCustomState::default(),
                command_palette: crate::app::command_palette::CommandPaletteState::default(),
                start_screen: Box::new(crate::start_screen::StartScreenState::at_boot_on(
                    &boot_clock,
                )),
                tab_overflow_menu_open: false,
                tab_find: Box::default(),
                command_log: Default::default(),
                command_replay: Default::default(),
                workspace_layouts: Box::new(workspace_layouts),
                full_window: None,
                image_cache: Default::default(),
                document_memos: Default::default(),
            },
            document_state: DocumentState {
                admission,
                consents: crate::app::core::ports::admission::ConsentTickets::new(),
                document_saves: crate::persist::DocumentSaves::default(),
                parked_save_all_settles: Default::default(),
                document_ids: Default::default(),
                autosave: crate::autosave::AutosaveState::new(
                    crate::autosave::default_recovery_dir(),
                ),
                project_fs: Default::default(),
                disk_poll: Default::default(),
                ownership: Default::default(),
                open_library_files: Vec::new(),
                erc_fallback_noted: Default::default(),
                profile_drift_noted: Default::default(),
                read_only_refusal_noted: Default::default(),
                rules_history: Default::default(),
                general_history: Default::default(),
                tabs: vec![],
                active_tab: 0,
                engines: std::collections::HashMap::new(),
                times: crate::app::state::DocumentTimes::at(crate::io_ports::Clock::System.now()),
                symbol_editors: std::collections::HashMap::new(),
                footprint_editors: std::collections::HashMap::new(),
                row_drafts: std::collections::HashMap::new(),
                active_path: None,
                projects: Vec::new(),
                active_project: None,
                instance_note_scopes: std::collections::HashSet::new(),
                instance_note_due: false,
                recovery_check_due: Vec::new(),
                person_loose_documents: Default::default(),
                sheet_edit_epoch: 0,
                sheet_content_epoch: 0,
                symbol_editors_opened: 0,
                settings: crate::app::core::settings::CoreSettings {
                    undo_depth,
                    // No preference yet (#4202): today's fixed timings.
                    live_erc_debounce: crate::app::core::settings::DEFAULT_LIVE_ERC_DEBOUNCE,
                    autosave_interval: crate::app::core::settings::DEFAULT_AUTOSAVE_INTERVAL,
                    default_rule_profile,
                    annotate_undo,
                    cross_out_not_fitted,
                    pcb_dimension_defaults,
                    paste_designators,
                },
                dirty_docs: Default::default(),
                net_class_history: std::collections::HashMap::new(),
                next_project_id: 0,
                next_undo_group: 0,
                documents_epoch: 0,
                designator_cache: Default::default(),
                next_pcb_revision: 0,
                pcb_revisions: std::collections::HashMap::new(),
                boards: std::collections::HashMap::new(),
                parked_pcb_boards: std::collections::HashMap::new(),
                undo_groups: std::collections::HashMap::new(),
                rail_rename: Default::default(),
                agent_edits: Default::default(),
                check_runs: Default::default(),
                erc: Default::default(),
                // The machine's rules live in the `User Default` profile; the
                // boot task loads them (`ErcMsg::UserDefaultLoaded`).
                machine_rules: Default::default(),
                pcb_drc: Default::default(),
                edit_checks: Default::default(),
                profile_writes: Default::default(),
                reuse_blocks: Default::default(),
                compiled_design: Default::default(),
                version_queue: Default::default(),
                lane_nets: Default::default(),
                pending_opens: Default::default(),
                pending_restores: Default::default(),
                branch_switch: None,
                projects_behind_disk: std::collections::HashSet::new(),
                pending_path_ops: crate::app::path_ops::PendingPathOps::default(),
                new_project_writes: std::collections::HashSet::new(),
                command_refusal: Default::default(),
                save_all_probes: 0,
                dir_case: Default::default(),
                setup_profiles: crate::fonts::read_setup_profiles_from(prefs),
                removed_profile_names: Default::default(),
                missing_profiles_warned: Default::default(),
                altium_import_running: None,
                project_folder_renames: std::collections::HashSet::new(),
                project_writes: Vec::new(),
                moved_project_dirs: Vec::new(),
                block_diagrams: Default::default(),
                notebooks: std::collections::HashMap::new(),
                generated_reports: std::collections::HashMap::new(),
                output_jobs: Default::default(),
                image_copies: Vec::new(),
                save_as_landed_copies: Vec::new(),
            },
            document_view: DocumentViewState {
                drafts: drafts.clone(),
                live_drawing_edit: None,
                line_width_draft_selection: None,
                dock,
                dock_layout_sync,
                search_prefs,
                navigator_job: Default::default(),
                window_hierarchies: Default::default(),
                missing_fonts: Default::default(),
                font_replaces: Default::default(),
                installed_font_picker: None,
                pad_clipboard: None,
                project_tabs: std::collections::HashMap::new(),
                bom_studio_tabs: std::collections::HashMap::new(),
                window_panel_ctx: std::collections::HashMap::new(),
                window_panel_ctx_keys: std::collections::HashMap::new(),
                panel_ctx: crate::panels::PanelContext {
                    projects: Vec::new(),
                    sym_count: 0,
                    wire_count: 0,
                    label_count: 0,
                    junction_count: 0,
                    has_schematic: false,
                    has_pcb: false,
                    front_tab: crate::panels::FrontTab::Other,
                    paper_size: "A4".to_string(),
                    lib_symbol_count: 0,
                    lib_symbol_names: vec![],
                    placed_symbols: vec![],
                    symbol_lists_key: None,
                    tokens: signex_types::theme::theme_tokens(ThemeId::DEFAULT),
                    theme_id: ThemeId::DEFAULT,
                    i18n,
                    canvas_colors: signex_types::theme::canvas_colors(ThemeId::DEFAULT),
                    device_px_per_logical_px:
                        signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
                    unit: Unit::Mm,
                    grid_visible: true,
                    snap_enabled: true,
                    grid_size_mm: 1.27,
                    visible_grid_mm: 1.27,
                    // Overwritten from `ui_state.symbol_grid_style` once
                    // the app value is assembled, below.
                    symbol_grid_style: crate::render_config::GridStyle::Dots,
                    snap_hotspots: true,
                    text_scale: crate::text_size::scale_for_px(text_size_px),
                    ui_font_name: crate::fonts::read_ui_font_pref_from(prefs),
                    component_classes: crate::fonts::read_component_classes_pref_from(prefs),

                    properties_tab: 0,
                    document_options: Default::default(),
                    projects_view: Default::default(),
                    // Filled from `ui_state` by every `finish_update`.
                    recent_projects: Vec::new(),
                    net_classes: Default::default(),
                    pcb_layers: Default::default(),
                    pcb_layers_ui: Default::default(),
                    project_tree: vec![],
                    project_tree_builds: 0,
                    project_tree_selected: None,
                    navigator: crate::panels::NavigatorModel::default(),
                    library_row_detail: None,
                    component_sheet: None,
                    pcb_nets: None,
                    pcb_panel: Default::default(),
                    net_inspector: Default::default(),
                    compiled_design: Default::default(),
                    unions: Default::default(),
                    modules: Default::default(),
                    variants: Default::default(),
                    object_list: Default::default(),
                    command_log: Default::default(),
                    annotations: Default::default(),
                    snippets: Default::default(),
                    todo: Default::default(),
                    notebook_badges: Default::default(),
                    pcb_board: None,
                    pcb_frame_text: None,
                    layer_stack: None,
                    polygons: None,
                    polygons_updating: false,
                    length_matching: None,
                    length_matching_ui: Default::default(),
                    selection_count: 0,
                    selected_uuid: None,
                    selected_kind: None,
                    selection_info: vec![],
                    multi_groups: Default::default(),
                    placed: Default::default(),
                    multi_draft: None,
                    multi_footprint_choices: vec![],
                    visible_grid_draft: None,
                    snap_grid_draft: None,
                    symbol_choices: vec![],
                    footprint_choices: vec![],
                    part_supply: None,
                    footprint_card: None,
                    drawing_edit_buf: std::collections::HashMap::new(),
                    drawing_edit_buf_for: None,
                    drawing_edit_buf_page: None,
                    selected_drawing: None,
                    selected_drawing_placement: Default::default(),
                    annotation: Default::default(),
                    selected_child_sheet: None,
                    selected_child_sheet_file: None,
                    selected_device_sheet: None,
                    directive_panel: None,
                    port_net_params: None,
                    orphan_net_parameters: Vec::new(),
                    child_sheet_border_picker_open: false,
                    wire_color_picker: Default::default(),
                    harness: Default::default(),
                    selected_wire_style: None,
                    child_sheet_fill_picker_open: false,
                    child_sheet_border_advanced_open: false,
                    child_sheet_fill_advanced_open: false,
                    child_sheet_stroke_width_buf: None,
                    child_sheet_name_buf: None,
                    child_sheet_file_buf: None,
                    title_block: std::collections::BTreeMap::new(),
                    project_parameters: std::collections::BTreeMap::new(),
                    sheet_variables: std::collections::BTreeMap::new(),
                    builtin_parameters: Vec::new(),
                    drafts: drafts.clone(),
                    numeric_draft: None,
                    color_hex_draft: None,
                    title_block_sheet: None,
                    collapsed_sections: std::collections::HashSet::new(),
                    part_panel: Default::default(),
                    pre_placement: None,
                    erc_diagnostics: Vec::new(),
                    erc_waivers: Vec::new(),
                    erc_violation_waivers: Vec::new(),
                    erc_waive_draft: None,
                    erc_focus_index: None,
                    erc_running: false,
                    erc_results_stale: false,
                    erc_ran: false,
                    validation: Default::default(),
                    diagnostics_level: crate::diagnostics::configured_level_label().to_string(),
                    diagnostics: crate::diagnostics::recent_entries(),
                    pcb_drc: None,
                    selection_filters: crate::active_bar::SelectionFilter::ALL
                        .iter()
                        .copied()
                        .collect(),
                    custom_filter_presets: crate::fonts::read_custom_filter_presets_from(prefs),
                    active_custom_filter_tab: 0,
                    footprint_filter_presets: crate::fonts::read_footprint_filter_presets_from(
                        prefs,
                    ),
                    page_format_mode: crate::panels::PageFormatMode::default(),
                    page_templates: Default::default(),
                    sheet_frame: Default::default(),
                    page_origin: crate::panels::PageOrigin::default(),
                    sheet_color: Default::default(),
                    symbol_editor: None,
                    footprint_editor: None,
                    history: crate::panels::history::HistoryPanelState::default(),
                    illustration_hover: Default::default(),
                    document_font_family: None,
                    selection_filter: Default::default(),
                    selection_form: Default::default(),
                },
                history: crate::panels::history::HistoryPanelState::default(),
                window_history: std::collections::HashMap::new(),
                preview: None,
                page_setup_memory: Default::default(),
                tab_placements: Default::default(),
                net_nav: Default::default(),
                off_sheet: Default::default(),
                stand_in_texts: Default::default(),
                raster_queue: Default::default(),
                error_notice: None,
                queued_notices: Default::default(),
                disk_card_recheck: None,
                netlist_incomplete_prompt: None,
                bom_preview: None,
                gerber_viewer: Default::default(),
                block_diagrams: Default::default(),
                block_diagram_checks: 0,
            },
            interaction_state: InteractionState {
                current_tool: Tool::Select,
                canvas: sch_canvas,
                canvases: std::collections::HashMap::new(),
                pcb_canvas,
                symbol_edge_pan: Default::default(),
                edge_pan_text_focused: false,
                pcb_canvases: std::collections::HashMap::new(),
                tile_panes: Default::default(),
                pcb_selection: Default::default(),
                pcb_selections: std::collections::HashMap::new(),
                pcb_carry: None,
                pcb_tool: None,
                pcb_tool_defaults: Default::default(),
                pcb_guide_place: None,
                pcb_origin_place: None,
                pcb_query: Default::default(),
                pcb_arrange_box: None,
                pcb_room_corner_drag: None,
                pcb_ratsnest: Default::default(),
                board_fits: Default::default(),
                pcb_drc_filter: Default::default(),
                pcb_drc_waive_draft: None,
                board_net_classes: Default::default(),
                cross_select: Default::default(),
                board_sketch: None,
                board_sketch_hint_said: false,
                boards_awaiting_fit: std::collections::HashSet::new(),
                footprint_dxf_dialogs: std::collections::HashMap::new(),
                board_3d: None,
                pcb_footprint_draft: None,
                pcb_component: Default::default(),
                pcb_primitive: Default::default(),
                route_page: crate::app::handlers::pcb_tool::RoutePageState::booted(routing),
                pcb_layer_stack: Default::default(),
                dragging: None,
                drag_start_pos: None,
                drag_start_size: 0.0,
                tab_drag_origin: None,
                wire_points: Vec::new(),
                wire_drawing: false,
                wire_window: None,
                wire_start_style: None,
                arc_points: Vec::new(),
                polyline_points: Vec::new(),
                annotation_tool: Default::default(),
                shape_anchor: None,
                clipboard: None,
                clipboard_text: None,
                pcb_clipboard: None,
                corner_rule: Default::default(),
                board_corner,
                board_corner_saved: board_corner,
                board_corner_store: crate::fonts::BoardCornerStore::for_boot(),
                drag_wiring: Default::default(),
                route_mode: routing.conflict_mode,
                editing_text: None,
                context_menu: None,
                project_tree_context_menu: None,
                grid_picker: None,
                zoom_presets_open: false,
                branch_checkout: None,
                tab_context_menu: None,
                start_row_menu: None,
                context_submenu: None,
                pending_submenu: None,
                submenu_launcher_hovered: None,
                submenu_panel_hovered: false,
                submenu_unhovered_since: None,
                last_mouse_pos: (0.0, 0.0),
                last_tree_click: Default::default(),
                last_variants_panel_click: Default::default(),
                active_bar_menu: None,
                active_bar_menu_window: None,
                swallow_right_release: false,
                pcb_bar_menu: None,
                pcb_layer_tab_menu: None,
                pcb_layer_set_menu: None,
                acting_window: None,
                main_window_project: None,
                pointer_window: None,
                selection_filters: crate::active_bar::SelectionFilter::ALL
                    .iter()
                    .copied()
                    .collect(),
                custom_filter_presets: crate::fonts::read_custom_filter_presets_from(prefs),
                active_custom_filter_tab: 0,
                filter_preset_rename: None,
                editing_custom_filter: None,
                footprint_filter_presets: crate::fonts::read_footprint_filter_presets_from(prefs),
                selection_slots: std::array::from_fn(|_| Vec::new()),
                last_tool: std::collections::HashMap::new(),
                pending_power: None,
                placement: None,
                placement_pause: None,
                last_placement: None,
                paste_counters: None,
                paste_unread_sheets: None,
                paste_designators_override: None,
                placement_epoch: 0,
                pending_port: None,
                bus_entry_size: signex_types::schematic::SCHEMATIC_BUS_ENTRY_DEFAULT_SIZE,
                last_harness_type: None,
                hover_symbol_uuid: None,
                clicked_pin: None,
                hover_started_at: None,
                hover_screen_pos: None,
                hover_font_family: None,
            },
            library: crate::library::LibraryState {
                // The values parsed above, not a second read of `prefs.json`.
                new_library_defaults: crate::library::NewLibraryDefaults {
                    grid_size_mm: symbol_grid_size_mm,
                    pin_selection: symbol_pin_selection,
                    component_classes,
                },
                stock_copy_target: crate::fonts::read_stock_copy_target_pref_from(prefs),
                components_panel: crate::library::state::ComponentsPanelState {
                    row_style: crate::fonts::read_components_row_style_pref_from(prefs),
                    table: crate::panels::components_panel::table::ComponentsTable::from_prefs(
                        crate::fonts::read_components_views_from(prefs),
                    ),
                    favorites: crate::panels::favorites::Favorites::from_saved(
                        crate::fonts::read_favorites_from(prefs),
                    ),
                    ..Default::default()
                },
                ..Default::default()
            },
            native_menu: Default::default(),
            // The person's agent permission mode and grants per project
            // (#2274, #3686).
            agent: crate::app::agent::AgentState::with_person_grants(prefs),
            benches: Default::default(),
            extensions: Default::default(),
            configured_person,
            effect_ports: None,
            creations_waiting: Vec::new(),
            held_path_ops: Vec::new(),
            profile_write_gate: Default::default(),
            commands: crate::app::command::built_in_commands()
                .expect("no built-in command is registered twice"),
        });
        // The PCB canvas starts from the loaded grid state, not its own
        // defaults, so the first frame honours a saved "grid off" (#682).
        app.interaction_state.pcb_canvas.set_grid(
            app.ui_state.grid_visible,
            app.ui_state.visible_grid_mm as f64,
        );
        // Read once here, not in `DistributorSettings::default` or a view.
        app.library.settings.set_start_environment(
            crate::configure::native::digikey_client_configured(),
            crate::library::settings::persistence::config_path().as_deref(),
        );
        // v0.9 Stage 9: the globally-configured libraries and the bundled
        // stock library (#328) are mounted off the UI thread (#1470): the
        // config list and the stock path probe are cheap, but every manifest
        // and table read runs in a Task, so the first frame is not blocked.
        // Each lands as `LibraryMessage::MountFinished`; a missing library
        // warns and stays empty; a list that cannot be read is said in Messages.
        app.library.global_libraries =
            crate::panels::components_panel::global_prefs::load_reported(&app.ui_state.i18n);
        let configured: Vec<std::path::PathBuf> = app
            .library
            .global_libraries
            .iter()
            .map(|entry| entry.path.clone())
            .collect();
        // The stock library registers first, so a global entry or project
        // library naming the same file finds it already pending and read-only.
        let stock_path = crate::panels::components_panel::stock::register_stock(&mut app.library);
        let global_paths: Vec<std::path::PathBuf> = configured
            .into_iter()
            .filter(|path| {
                app.library
                    .request_mount(path, crate::library::mount::MountIntent::Silent)
                    == crate::library::mount::MountRequest::Spawn
            })
            .collect();
        let mount_task = iced::Task::batch([crate::library::mount::spawn_pending_mounts(
            stock_path.into_iter().chain(global_paths).collect(),
        )]);
        // #630 — seed the two render surfaces that consume a grid style
        // from the saved preferences. Everything else the old
        // `render_config` global carried (canvas font/size/style) had no
        // reader in any draw path, so there is nothing left to seed.
        app.document_view.panel_ctx.symbol_grid_style = app.ui_state.symbol_grid_style;

        // Multi-window (Phase 1): open the main OS window here. Phase 2
        // will open additional windows on demand when the user drags a
        // modal off the main window, and Phase 3 will do the same for
        // undocked tabs. The returned Task produces the settled Id once
        // winit confirms the window is mapped.
        let mut main_settings = main_window_settings(
            crate::chrome::controls::resolve(
                crate::chrome::controls::ChromePlatform::current(),
                window_controls_placement,
                None,
            )
            .is_native(),
        );
        if let Some(saved) = &restored_geometry {
            crate::app::window_geometry::apply_to_settings(&mut main_settings, saved);
        }
        let (main_id, open_task) = iced::window::open(main_settings);
        app.ui_state.main_window_id = Some(main_id);
        app.note_unusable_setup_profiles(crate::fonts::unusable_setup_profiles(prefs));
        app.ui_state
            .recent_projects
            .restore_opened(crate::fonts::read_recent_opened_from(prefs));
        let boot_task = iced::Task::batch([
            open_task.map(|id| Message::Window(WindowMsg::MainWindowOpened(id))),
            mount_task,
            tour_boot,
            app.check_pinned_projects(),
            app.check_recent_projects(),
            app.load_project_thumbnails(),
            app.refresh_project_thumbnails(),
            app.prune_project_thumbnails(),
            crate::chrome::text_pointer::read_source()
                .map(|msg| Message::Window(WindowMsg::TextPointer(msg))),
        ]);
        // The panel context above was seeded with Signex tokens; point it at the
        // saved theme before the first frame, so a Graphite first launch does not
        // draw one frame (and every dialog window) in the old palette.
        app.sync_theme();
        (app, boot_task)
    }
}

/// The membership a standalone journal read is admitted under, and the
/// local user its agent acts for: the same unrestricted ceiling every boot
/// here holds (ADR-0008 D6).
pub(super) fn standalone_member() -> (signex_commands::admission::Membership, signex_io::ActorId) {
    signex_commands::admission::unrestricted()
}

/// Whether this launch shows the first-run tour card, and the write that
/// makes it the only launch that does: the card is shown once, so the pref is
/// set as soon as it opens, even if the user never closes it (#1994).
pub(in crate::app) fn first_run_tour_boot(
    prefs: Option<&serde_json::Value>,
) -> (bool, iced::Task<Message>) {
    if crate::fonts::read_first_run_tour_dismissed_from(prefs) {
        return (false, iced::Task::none());
    }
    // Built when the runtime runs the task, not here: the write takes a slot
    // of the in-flight preference-write count when it is made, and a boot that
    // only builds the app must not leave that count raised.
    (
        true,
        // `Task::done` reports zero units in the fork; `future` reports one.
        iced::Task::future(std::future::ready(()))
            .then(|()| crate::app::dispatch::dismiss_first_run_tour_task()),
    )
}

#[cfg(test)]
mod tests {
    use super::main_window_settings;
    use crate::app::Signex;

    #[test]
    fn the_main_window_routes_close_requests_through_the_app() {
        for native in [true, false] {
            let s = main_window_settings(native);
            assert!(!s.exit_on_close_request, "native={native}");
            assert_eq!(s.decorations, native);
            #[cfg(target_os = "linux")]
            assert_eq!(
                s.platform_specific.application_id,
                super::super::LINUX_APP_ID
            );
        }
    }

    /// The first frame draws with the saved theme's tokens, not the seed's.
    #[test]
    fn the_first_frame_uses_the_saved_themes_tokens() {
        let (app, _boot) = Signex::new();
        let saved = app.ui_state.theme_id;
        assert_eq!(app.document_view.panel_ctx.theme_id, saved);
        assert_eq!(
            app.document_view.panel_ctx.tokens,
            signex_types::theme::theme_tokens(saved),
        );
    }

    /// Picking a theme in Preferences previews it live through the real
    /// message path (no `theme_id` poke): the panel tokens follow the draft
    /// and fall back when Preferences closes without saving.
    #[test]
    fn a_draft_theme_previews_through_the_preferences_messages() {
        use crate::app::{Message, PreferencesMsg};
        use crate::preferences::PrefMsg;
        let (mut app, _boot) = Signex::new();
        let saved = app.ui_state.theme_id;
        let _ = app.update(Message::Preferences(PreferencesMsg::Open));
        for draft in [
            saved.light_dark_counterpart(),
            saved,
            saved.light_dark_counterpart(),
        ] {
            let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
                PrefMsg::DraftTheme(draft),
            )));
            assert_eq!(app.document_view.panel_ctx.theme_id, draft);
            assert_eq!(
                app.document_view.panel_ctx.tokens,
                signex_types::theme::theme_tokens(draft),
                "{draft:?}"
            );
        }
        assert_eq!(app.ui_state.theme_id, saved, "the saved theme is untouched");
    }

    /// #1470 — startup mounts nothing before the first frame: the stock and
    /// global libraries come in as Tasks, so `new()` returns with every
    /// library still unmounted (and no install-directory probe ran).
    #[test]
    fn bootstrap_returns_before_any_library_is_mounted() {
        let (app, _boot) = Signex::new();
        assert!(app.library.open_libraries.is_empty());
        assert!(app.library.stock_library.is_none());
    }
}
