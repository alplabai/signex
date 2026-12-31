use iced::Task;

#[cfg(test)]
mod active_bar_size_tests;
mod agent_ask;
#[cfg(test)]
mod agent_ask_tests;
mod body_fill;
mod committed_writes;
mod component_classes;
mod defaults;
#[cfg(test)]
mod defaults_tests;
mod drafts;
mod keymap;
mod keymap_kept_draft;
#[cfg(test)]
mod keymap_kept_draft_quit_tests;
#[cfg(test)]
mod keymap_kept_draft_tests;
#[cfg(test)]
mod keymap_quit_keep_tests;
#[cfg(test)]
mod keymap_quit_recheck_tests;
mod keymap_reload;
#[cfg(test)]
mod keymap_reload_tests;
mod keymap_save;
#[cfg(test)]
mod keymap_save_tests;
#[cfg(test)]
mod keymap_tests;
pub(crate) mod language;
mod pages_view;
mod pcb_defaults;
#[cfg(test)]
mod pcb_defaults_tests;
mod prefs_file;
mod profile_missing;
#[cfg(test)]
mod profile_missing_tests;
mod profile_page;
mod profiles;
#[cfg(test)]
mod profiles_default_tests;
#[cfg(test)]
mod profiles_tests;
mod save;
#[cfg(test)]
mod save_closed_tests;
mod save_guard;
#[cfg(test)]
mod selected_segment_tests;
#[cfg(test)]
mod text_size_backstop_tests;
#[cfg(test)]
mod theme_repaint_tests;

use super::super::*;

impl Signex {
    /// Rescaling changes the window's logical size without a resize event,
    /// so ask for it again: the dialog caps and the dock maths read
    /// `window_size`. Every exit of Save after the scale is committed
    /// returns this.
    fn rescale_follow_up(&self, ui_scale_changed: bool) -> Task<Message> {
        rescale_follow_up(self, ui_scale_changed)
    }

    /// What Save returns once its `prefs.json` writes are started (#1351):
    /// the writes, then, after the last one finishes, `SaveWritesFinished`
    /// so the file-health probe (#602) sees their outcome, plus the rescale
    /// re-query.
    fn save_follow_up(&self, writes: Vec<Task<Message>>, ui_scale_changed: bool) -> Task<Message> {
        save_follow_up(self, writes, ui_scale_changed)
    }

    /// Ask winit for the main window's current logical size, which feeds
    /// `ui_state.window_size` through `WindowResizedFor`.
    fn requery_main_window_size(&self) -> Task<Message> {
        requery_main_window_size(self)
    }

    pub(crate) fn handle_preferences_open_requested(&mut self) -> Task<Message> {
        handle_preferences_open_requested(self)
    }

    /// App-level close request (Esc ladder, `PreferencesMsg::Close`). Same
    /// dirty-close guard as the in-dialog X button (`PrefMsg::Close`): while
    /// unsaved changes exist the dialog stays open — the footer's
    /// "Unsaved changes" bar with Save / Discard & Close is the only way to
    /// resolve them, so no dismiss route can silently drop work. The guard
    /// also covers the detach-failed in-window fallback, where no
    /// `SecondaryWindowClosed` backstop ever fires to revert a lingering
    /// live preview (e.g. the experimental PCB GPU render toggle).
    pub(crate) fn handle_preferences_close_requested(&mut self) -> Task<Message> {
        handle_preferences_close_requested(self)
    }

    /// Seed every Preferences draft from its saved live value and reset the
    /// dialog's transient keymap state + dirty flags. Shared by open (fresh
    /// dialog) and [`Self::revert_preferences_drafts`] (discard) so a future
    /// draft field can't be added to one block and silently missed by the
    /// other — the drift class `preferences_draft_differs` exists to repair.
    fn seed_preferences_drafts_from_live(&mut self) {
        seed_preferences_drafts_from_live(self)
    }

    /// Re-check whether `keyboard_shortcuts.toml.bak` is on disk (#603).
    ///
    /// Deliberately not derived from `keymap_load_error`: the backup
    /// outlives the failure that produced it, so the Restore and Discard
    /// controls have to stay reachable long after the banner is gone.
    fn refresh_keymap_backup(&mut self) {
        refresh_keymap_backup(self)
    }

    /// Re-probe the prefs file (#602) and the shortcuts backup (#603) for
    /// a Preferences open or a draft revert (Discard & Close, the closed
    /// window backstop), off the update thread (#3736). Each lands as its
    /// own message. `keymap_load_error` is deliberately NOT re-probed (see
    /// `UiState`): it can only be trusted again once this process has
    /// written that file. The prefs check has no state behind it, so a user
    /// who repairs `prefs.json` in an editor and reopens Preferences sees
    /// the banner gone, and one who breaks it mid-session sees it appear;
    /// the backup can appear or go between two openings.
    pub(crate) fn probe_preferences_files(&self) -> Task<Message> {
        probe_preferences_files(self)
    }

    /// The backup the Preferences row currently shows: what Restore and
    /// Discard act on. They never re-scan the directory, since a newer
    /// backup (the one Apply just wrote) is a different file from the one
    /// the user is looking at. When the shown file is gone the action is
    /// refused, the row is refreshed, and the status line says so; with no
    /// backup shown it says `none_shown`.
    fn displayed_keymap_backup(
        &mut self,
        none_shown: signex_i18n::MessageId,
    ) -> Option<std::path::PathBuf> {
        displayed_keymap_backup(self, none_shown)
    }

    /// Re-read `prefs.json`'s health into the banner flag (#602), off the
    /// update thread (#3736); it lands as `PrefMsg::PrefsFileProbed`.
    ///
    /// One cheap file read, so it can run on every Preferences open and
    /// after every burst of preference writes rather than being trusted
    /// from boot. That second call site is what catches a file broken
    /// *while* the dialog is open: `handle_preferences_open_requested`
    /// early-returns when the dialog is already up, so without a probe on
    /// the Save path a user who hand-edits the file beside the running app
    /// gets every write refused with the dialog still reporting success.
    fn probe_prefs_file(&self) -> Task<Message> {
        probe_task(
            prefs_load_error,
            crate::preferences::PrefMsg::PrefsFileProbed,
        )
    }

    pub(crate) fn handle_preferences_navigation_requested(
        &mut self,
        nav: crate::preferences::PrefNav,
    ) -> Task<Message> {
        handle_preferences_navigation_requested(self, nav)
    }

    /// Revert every Preferences live-preview draft back to its saved value and
    /// repaint, so discarding — the Discard & Close button, or the backstop
    /// for a dirty window destroyed outside the guarded close paths — drops
    /// unsaved previews instead of leaving them silently active (e.g. the
    /// experimental PCB GPU render toggle would otherwise keep rendering on
    /// the GPU with the checkbox showing unchecked). Does not touch
    /// `preferences_open` or close the window; callers own that. Idempotent —
    /// safe to call more than once.
    pub(crate) fn revert_preferences_drafts(&mut self) {
        revert_preferences_drafts(self)
    }

    /// Set the effective PCB GPU-render flag on every PCB canvas (#494).
    fn set_pcb_gpu_render(&mut self, enabled: bool) {
        set_pcb_gpu_render(self, enabled)
    }

    pub(crate) fn handle_preferences_message(
        &mut self,
        msg: crate::preferences::PrefMsg,
    ) -> Task<Message> {
        handle_preferences_message(self, msg)
    }
}

fn rescale_follow_up(app: &Signex, ui_scale_changed: bool) -> Task<Message> {
    if ui_scale_changed {
        app.requery_main_window_size()
    } else {
        Task::none()
    }
}

fn save_follow_up(
    app: &Signex,
    writes: Vec<Task<Message>>,
    ui_scale_changed: bool,
) -> Task<Message> {
    let probe_after_writes = Task::batch(writes).chain(Task::done(Message::Preferences(
        PreferencesMsg::Inner(crate::preferences::PrefMsg::SaveWritesFinished),
    )));
    Task::batch([probe_after_writes, app.rescale_follow_up(ui_scale_changed)])
}

fn requery_main_window_size(app: &Signex) -> Task<Message> {
    let Some(id) = app.ui_state.main_window_id else {
        return Task::none();
    };
    iced::window::size(id)
        .map(move |size| Message::Window(WindowMsg::WindowResizedFor(id, size.width, size.height)))
}

fn handle_preferences_open_requested(app: &mut Signex) -> Task<Message> {
    // Re-invoking Preferences while it's already open must NOT reseed:
    // `handle_detach_modal` no-ops on an already-detached modal, so a
    // reseed here would wipe the dirty flag + drafts while the live
    // previews (`pcb_canvas.gpu_render`, the `render_config` globals,
    // `panel_ctx.tokens`) keep the draft values — silently reinstating
    // the lingering-preview divergence the dirty-close guards exist to
    // prevent. Keep the session exactly as the user left it (the detach
    // call below retries the in-window fallback's detach, else no-ops).
    if app.ui_state.preferences_open {
        return app.handle_detach_modal(super::super::state::ModalId::Preferences);
    }
    app.ui_state.preferences_open = true;
    let kept = app.ui_state.preferences_pages.keymap_draft_kept;
    app.seed_preferences_drafts_from_live();
    if kept {
        // A draft kept from a failed write (#3325) is an unsaved change.
        app.recompute_preferences_dirty();
    }
    // Reopened while a save's write runs: the page shows what is being
    // written, so a Discard before the close no longer applies.
    if let Some(writing) = app.ui_state.preferences_keymap_writing.as_mut() {
        writing.discard_after = false;
    }
    app.ui_state.preferences_keymap_search.clear();
    app.ui_state.preferences_nav_search.clear();
    // The pages' view state (search, open sections, ...) is per session.
    app.ui_state.preferences_pages.pages_view = Default::default();
    app.ui_state.preferences_pages.keymap_view = Default::default();
    app.ui_state.preferences_pages.classes_view = Default::default();
    app.ui_state.panel_list_open = false;
    app.interaction_state.context_menu = None;
    // Open Preferences as a separate OS window so the user can move
    // it around / drag it onto a second monitor. Same pattern as
    // Print Preview, BOM Preview, Annotate, ERC.
    let detach = app.handle_detach_modal(super::super::state::ModalId::Preferences);
    Task::batch([
        detach,
        app.profiles_pane_task(),
        app.probe_preferences_files(),
    ])
}

fn handle_preferences_close_requested(app: &mut Signex) -> Task<Message> {
    if app.ui_state.preferences_dirty {
        // The footer's "Unsaved changes" bar is already visible; the log
        // line says why a dismiss (OS close, X, Esc) did nothing, once
        // per attempt.
        crate::diagnostics::log_warning(
            "Preferences has unsaved changes; Save or Discard & Close before closing",
        );
        return Task::none();
    }
    // A keymap save is still being written: close when it lands, or stay
    // open on its error with the page's edits (#2969).
    if let Some(writing) = app.ui_state.preferences_keymap_writing.as_mut() {
        writing.close_after = true;
        return Task::none();
    }
    app.ui_state.preferences_open = false;
    app.ui_state.preferences_keymap_recorder = None;
    app.close_detached_modal(super::super::state::ModalId::Preferences)
}

fn seed_preferences_drafts_from_live(app: &mut Signex) {
    app.ui_state.preferences_draft_theme = app.ui_state.theme_id;
    app.ui_state.preferences_draft_font = app.ui_state.ui_font_name.clone();
    app.ui_state.preferences_draft_component_classes = app.ui_state.component_classes.clone();
    app.ui_state.preferences_draft_grid_style = app.ui_state.grid_style;
    app.ui_state.preferences_draft_pcb_gpu_render = app.ui_state.pcb_gpu_render;
    app.ui_state.schematic_gpu.draft = app.ui_state.schematic_gpu.saved;
    app.ui_state.preferences_draft_antialiasing = app.ui_state.antialiasing;
    app.ui_state.preferences_draft_annotate_undo = app.document_state.settings.annotate_undo;
    app.ui_state.preferences_draft_move_keeps_wires = app.ui_state.move_keeps_wires;
    app.ui_state.preferences_draft_net_hover_enabled = app.ui_state.net_hover_enabled;
    app.ui_state.preferences_draft_edge_pan = app.ui_state.edge_pan;
    app.ui_state.preferences_draft_symbol_body_fill = app.ui_state.symbol_body_fill;
    app.ui_state.preferences_draft_cross_out_not_fitted =
        app.document_state.settings.cross_out_not_fitted;
    app.ui_state.preferences_body_fill_palette_open = false;
    app.ui_state.preferences_body_fill_picker_open = false;
    *app.ui_state.preferences_pcb_defaults = crate::pcb_defaults_prefs::PcbDefaultsDraft::of(
        &app.document_state.settings.pcb_dimension_defaults,
    );
    app.ui_state.preferences_draft_trackpad_pan = app.ui_state.trackpad_pan;
    app.ui_state.preferences_draft_wheel_mode = app.ui_state.wheel_mode;
    app.ui_state.preferences_draft_layer_switcher = app.ui_state.layer_switcher;
    app.ui_state.preferences_draft_selected_segment = app.ui_state.selected_segment;
    app.ui_state.preferences_draft_active_bar_size = app.ui_state.active_bar_size;
    app.ui_state.preferences_draft_remember_window_geometry = app.ui_state.remember_window_geometry;
    app.ui_state.preferences_draft_drag_direction_select = app.ui_state.drag_direction_select;
    app.ui_state.preferences_draft_increment_step = app.ui_state.increment_step;
    app.ui_state.preferences_draft_paste_designators =
        app.document_state.settings.paste_designators;
    app.ui_state.preferences_draft_window_controls_placement =
        app.ui_state.window_controls_placement;
    app.ui_state.preferences_draft_autosave_enabled = app.ui_state.autosave_enabled;
    let check_cores = &mut app.ui_state.preferences_pages.check_cores;
    check_cores.draft = check_cores.saved;
    app.ui_state.preferences_draft_agent_connections_enabled =
        app.ui_state.agent_connections_enabled;
    // #2274: the mode of the project in view when the dialog opens.
    app.ui_state.preferences_pages.agent_mode = app.agent_mode_draft();
    // #629 — the three Symbol Editor settings. Before they had
    // committed fields there was nothing to seed them from, so a
    // Discard left them showing (and rendering) the abandoned value.
    app.ui_state.preferences_draft_symbol_grid_size_mm = app.ui_state.symbol_grid_size_mm;
    app.ui_state.seed_fast_grid_drafts();
    app.ui_state.preferences_draft_symbol_grid_style = app.ui_state.symbol_grid_style;
    app.ui_state.preferences_draft_symbol_pin_selection = app.ui_state.symbol_pin_selection;
    app.ui_state.preferences_draft_zoom_step_percent = app.ui_state.zoom_step_percent;
    app.ui_state.preferences_draft_pcb_dim_others_percent = app.ui_state.pcb_dim_others_percent;
    app.ui_state.preferences_draft_pcb_ratsnest_tenth_px = app.ui_state.pcb_ratsnest_tenth_px;
    // #2977: Notebook ▸ Python cells.
    app.seed_notebook_cells_draft();
    app.ui_state.preferences_draft_ui_scale_percent =
        crate::ui_scale::scale_to_percent(app.ui_state.ui_scale);
    // #4084: a discarded text size stops previewing.
    app.ui_state.preferences_draft_text_size_px = app.ui_state.text_size_px;
    app.ui_state.sync_text_scale();
    // Mockup row 144a — the language in force, its preview and the system name.
    app.seed_language_draft();
    // Fresh working copy of the live profile set for the Keyboard
    // Shortcuts pane; drop any stale recorder / status with it. Not while
    // a save's write runs: the live set is about to become what the page
    // holds, and its result reseeds the page (#2969). Not over a draft
    // kept from a failed write either: it reopens with its banner (#3325).
    let kept = std::mem::take(&mut app.ui_state.preferences_pages.keymap_draft_kept);
    if app.ui_state.preferences_keymap_writing.is_none() && !kept {
        app.ui_state.preferences_keymap_editor =
            crate::keymap::KeymapEditorModel::new(app.ui_state.keymap_profiles.clone());
    }
    app.ui_state.preferences_keymap_status.clear();
    app.ui_state.preferences_keymap_recorder = None;
    // A pending Reload from disk was asked on the page just reseeded;
    // a read still out lands on `Idle` and is dropped (#3325).
    app.ui_state.preferences_pages.keymap_reload = Default::default();
    if !kept {
        app.ui_state.preferences_pages.keymap_not_saved = None;
    }
    // The Rule Profiles status line is transient feedback about one
    // action, not a draft — a fresh dialog (or a Discard) must not
    // reopen showing the last session's result.
    app.ui_state.profile_manager.clear_transient();
    // Same rule for the prefs-file recovery result — one action's
    // outcome, not a draft.
    app.ui_state.preferences_prefs_status.clear();
    app.ui_state.preferences_dirty = false;
    app.ui_state.preferences_pages.dirty_pages.clear();
}

fn refresh_keymap_backup(app: &mut Signex) {
    app.ui_state.keymap_backup = keymap_backup_on_disk();
}

fn probe_preferences_files(app: &Signex) -> Task<Message> {
    use crate::preferences::PrefMsg;
    Task::batch([
        app.probe_prefs_file(),
        probe_task(keymap_backup_on_disk, PrefMsg::KeymapBackupProbed),
    ])
}

fn displayed_keymap_backup(
    app: &mut Signex,
    none_shown: signex_i18n::MessageId,
) -> Option<std::path::PathBuf> {
    let Some(shown) = app.ui_state.keymap_backup.clone() else {
        app.refresh_keymap_backup();
        app.ui_state
            .preferences_keymap_status
            .set(signex_i18n::Translatable::new(none_shown));
        return None;
    };
    let path = std::path::PathBuf::from(shown);
    match std::fs::symlink_metadata(&path) {
        Ok(_) => Some(path),
        Err(error) => {
            tracing::warn!(
                target: "signex::keymap",
                path = %path.display(),
                error = %error,
                "the keyboard-shortcuts backup shown in Preferences is no longer there; \
                 nothing was changed"
            );
            app.refresh_keymap_backup();
            app.ui_state
                .preferences_keymap_status
                .set(keymap::keymap_path_status(
                    signex_i18n::shortcut_ids::PREF_KEYMAP_STATUS_BACKUP_GONE,
                    &path,
                ));
            None
        }
    }
}

fn handle_preferences_navigation_requested(
    app: &mut Signex,
    nav: crate::preferences::PrefNav,
) -> Task<Message> {
    app.ui_state.preferences_nav = nav;
    app.profiles_pane_task()
}

fn revert_preferences_drafts(app: &mut Signex) {
    // The keyboard page is held while a save's write runs (#2969); only
    // Discard & Close asks its result to reseed it (#3325).
    app.seed_preferences_drafts_from_live();
    // Revert the live-preview GPU flag to the saved value; the content
    // cache clear below repaints the PCB canvas so a discarded toggle
    // takes no effect.
    app.set_pcb_gpu_render(app.ui_state.pcb_gpu_render);
    // #3983: the ratsnest width previewed live goes back to the saved one.
    app.sync_pcb_canvas_from_visible_board();
    // #630 — the schematic grid style previewed live, so push the
    // committed value back to every window's canvas.
    // #629 — the symbol grid style is the only one of the three
    // Symbol Editor settings with a live preview, so it is the only
    // one to push back. Grid size and pin selection reach the editor
    // through `LibraryDisplaySettings` when a library is opened, so
    // restoring their draft fields above is enough.
    app.document_view.panel_ctx.symbol_grid_style = app.ui_state.symbol_grid_style;
    // `sync_theme` re-derives the canvas colours from the saved
    // theme, clears BOTH content caches (schematic + PCB) and every
    // schematic and PCB bg cache — don't clear them again here.
    app.sync_theme();
}

fn set_pcb_gpu_render(app: &mut Signex, enabled: bool) {
    for canvas in app.interaction_state.all_pcb_canvases_mut() {
        canvas.gpu_render = enabled;
    }
}

fn handle_preferences_message(app: &mut Signex, msg: crate::preferences::PrefMsg) -> Task<Message> {
    use crate::preferences::PrefMsg;

    match msg {
        PrefMsg::Noop => {}
        PrefMsg::SaveWritesFinished => return app.probe_prefs_file(),
        PrefMsg::PrefsFileProbed(error) => app.ui_state.prefs_load_error = error,
        PrefMsg::KeymapBackupProbed(backup) => app.ui_state.keymap_backup = backup,
        PrefMsg::NavSearchChanged(query) => {
            app.ui_state.preferences_nav_search = query;
        }
        PrefMsg::Nav(nav) => {
            app.ui_state.preferences_nav = nav;
            return app.profiles_pane_task();
        }
        PrefMsg::Close => {
            // One close path for every dismiss route (X button here,
            // Esc / app-level requests via `PreferencesMsg::Close`) —
            // all share the same dirty-close guard.
            return app.handle_preferences_close_requested();
        }
        PrefMsg::DiscardAndClose => {
            // A draft a quit kept while Preferences was open is dropped
            // with the page, which the revert reseeds (#3325).
            app.ui_state.preferences_pages.keymap_draft_kept = false;
            app.revert_preferences_drafts();
            // The keyboard page is held while a save's write runs; its
            // result reseeds it from the live set (#2969). A window
            // destroyed instead keeps a draft that fails (#3325).
            if let Some(writing) = app.ui_state.preferences_keymap_writing.as_mut() {
                writing.discard_after = true;
            }
            app.ui_state.preferences_open = false;
            return Task::batch([
                app.probe_preferences_files(),
                app.close_detached_modal(super::super::state::ModalId::Preferences),
            ]);
        }
        // Only the open dialog's Save commits (#4039): a Save from
        // anywhere else would commit drafts nobody sees.
        PrefMsg::Save | PrefMsg::SaveAndClose if !app.ui_state.preferences_open => {
            crate::diagnostics::log_warning("Preferences Save ignored: Preferences is not open");
        }
        PrefMsg::SaveAndClose => {
            // Save as the Save button does; a refused save leaves the
            // dialog dirty, so the close guard keeps it open. A refused
            // pitch label is not a dirty draft: it keeps it open itself.
            let held = app.snap_label_holds_refused_text();
            let saved = app.handle_preferences_save();
            if held {
                return saved;
            }
            // With a keymap write running, the close waits for it.
            return Task::batch([saved, app.handle_preferences_close_requested()]);
        }
        PrefMsg::Save => return app.handle_preferences_save(),
        PrefMsg::KeymapDraftWritten(written) => {
            return app.handle_keymap_draft_written(*written);
        }
        PrefMsg::KeymapReload(msg) => return app.handle_keymap_reload(msg),
        PrefMsg::RestoreDefaults(page) => app.restore_preferences_page_defaults(page),
        // The drafts and the component-class edits live in `drafts`.
        // Listed one by one rather than caught by a `_ =>`, so this
        // match stays exhaustive over `PrefMsg`: a new variant is a
        // compile error here, not a message routed to the wrong owner.
        msg @ (PrefMsg::DraftTheme(..)
        | PrefMsg::DraftFont(..)
        | PrefMsg::DraftGridStyle(..)
        | PrefMsg::DraftPcbGpuRender(..)
        | PrefMsg::DraftHardwareAcceleration(..)
        | PrefMsg::DraftAntialiasing(..)
        | PrefMsg::DraftAnnotateUndo(..)
        | PrefMsg::DraftMoveKeepsWires(..)
        | PrefMsg::DraftDragDirectionSelect(..)
        | PrefMsg::DraftNetHoverEnabled(..)
        | PrefMsg::DraftEdgePanEnabled(..)
        | PrefMsg::DraftEdgePanSpeed(..)
        | PrefMsg::SymbolBodyFill(..)
        | PrefMsg::DraftCrossOutNotFitted(..)
        | PrefMsg::DraftTrackpadPan(..)
        | PrefMsg::DraftWheelMode(..)
        | PrefMsg::DraftLayerSwitcher(..)
        | PrefMsg::DraftSelectedSegment(..)
        | PrefMsg::DraftActiveBarSize(..)
        | PrefMsg::DraftRememberWindowGeometry(..)
        | PrefMsg::DraftIncrementStep(..)
        | PrefMsg::DraftPasteDesignators(..)
        | PrefMsg::DraftWindowControlsPlacement(..)
        | PrefMsg::DraftAutosaveEnabled(..)
        | PrefMsg::DraftCheckCores(..)
        | PrefMsg::DraftAgentConnectionsEnabled(..)
        | PrefMsg::DraftAgentPermissionMode(..)
        | PrefMsg::DraftSymbolGridSize(..)
        | PrefMsg::DraftFastGrid(..)
        | PrefMsg::DraftSymbolGridStyle(..)
        | PrefMsg::DraftZoomStepPercent(..)
        | PrefMsg::DraftPcbDimOthersPercent(..)
        | PrefMsg::DraftPcbRatsnestWidth(..)
        | PrefMsg::DraftUiScalePercent(..)
        | PrefMsg::DraftTextSizePx(..)
        | PrefMsg::DraftSymbolPinSelection(..)
        | PrefMsg::DraftLanguage(..)
        | PrefMsg::ComponentClassEditKey { .. }
        | PrefMsg::ComponentClassEditLabel { .. }
        | PrefMsg::ComponentClassAdd
        | PrefMsg::ComponentClassRemove { .. }
        | PrefMsg::ComponentClassResetDefaults) => {
            return app.handle_preferences_draft(msg);
        }
        // Picked only on the open dialog's page (#4039), like Save.
        PrefMsg::AgentConnectionModeChosen(..) if !app.ui_state.preferences_open => {
            crate::diagnostics::log_warning(
                "Agent connection mode ignored: Preferences is not open",
            );
        }
        // #2274: live, for this session only, so not a draft.
        PrefMsg::AgentConnectionModeChosen(peer, mode) => {
            return app.choose_agent_connection_mode(peer, mode);
        }
        PrefMsg::PcbDefaults(msg) => app.handle_pcb_defaults_message(msg),
        PrefMsg::Profiles(msg) => return app.handle_profiles_message(msg),
        PrefMsg::ResetPrefsFile => app.handle_prefs_file_reset(),
        PrefMsg::PrefsFolderOpenRequested => return app.open_prefs_folder(),
        PrefMsg::PagesView(msg) => return app.handle_preferences_pages_view(msg),
        PrefMsg::KeymapView(msg) => return app.handle_preferences_keymap_view(msg),
        PrefMsg::ClassesView(msg) => return app.handle_preferences_classes_view(msg),
        PrefMsg::NotebookCells(msg) => return app.handle_notebook_prefs_message(msg),
        PrefMsg::LibrarySettings(settings_msg) => {
            // Route the Distributor APIs panel's SettingsMsg back
            // through the library dispatcher so the canonical
            // state (`LibraryState.settings`) and any async tasks
            // (OAuth flow, Mouser test) live in one place.
            // Returning the dispatch task lets long-running flows
            // like the OAuth handshake settle on the iced runtime.
            return app.dispatch_library_message(
                crate::library::messages::LibraryMessage::Settings(settings_msg),
            );
        }
        // Keyboard Shortcuts pane — the arms live in the sibling
        // `keymap` module, listed one by one for the same reason as
        // the drafts above.
        msg @ (PrefMsg::KeymapSearchChanged(..)
        | PrefMsg::KeymapProfileSelected(..)
        | PrefMsg::KeymapCreateCustomProfile
        | PrefMsg::KeymapDeleteActiveProfile
        | PrefMsg::KeymapRestoreFromBackup
        | PrefMsg::KeymapDiscardBackup
        | PrefMsg::KeymapImportProfile
        | PrefMsg::KeymapProfileLoaded(..)
        | PrefMsg::KeymapProfileUnreadable(..)
        | PrefMsg::KeymapExportProfile
        | PrefMsg::KeymapExportPicked { .. }
        | PrefMsg::KeymapExportFinished(..)
        | PrefMsg::KeymapRecorderOpen { .. }
        | PrefMsg::KeymapRecorderCancel
        | PrefMsg::KeymapRecorderStart
        | PrefMsg::KeymapRecorderStop
        | PrefMsg::KeymapRecorderClear
        | PrefMsg::KeymapRecorderModifiersChanged(..)
        | PrefMsg::KeymapRecorderKeyPressed(..)
        | PrefMsg::KeymapRecorderApply) => {
            return app.handle_keymap_pref_message(msg);
        }
    }

    Task::none()
}

/// `probe` on the blocking pool, its result landed as `landed`. A worker
/// that failed lands nothing, so the row or banner keeps what it showed.
fn probe_task<T: Send + 'static>(
    probe: fn() -> T,
    landed: fn(T) -> crate::preferences::PrefMsg,
) -> Task<Message> {
    use crate::preferences::PrefMsg;
    Task::perform(crate::io_ports::worker::run_job(probe), move |result| {
        let msg = match result {
            Ok(found) => landed(found),
            Err(error) => {
                tracing::warn!(
                    target: "signex::preferences",
                    %error,
                    "a Preferences file probe failed"
                );
                PrefMsg::Noop
            }
        };
        Message::Preferences(PreferencesMsg::Inner(msg))
    })
}

/// `prefs.json`'s health (#602): the banner's text, `None` when it loads.
/// Blocking IO.
fn prefs_load_error() -> Option<String> {
    crate::fonts::check_prefs_file()
        .err()
        .map(|error| error.to_string())
}

/// The keyboard-shortcuts backup on disk (#603), as the row names it.
/// Blocking IO.
fn keymap_backup_on_disk() -> Option<String> {
    crate::keymap::existing_backup_profiles_path().map(|bak| bak.display().to_string())
}

/// The text of a file a dialog picked to import. A read failure is logged
/// and returned as the reason, for the pane's status line.
async fn read_picked(path: &std::path::Path) -> Result<String, String> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(error) => {
            let reason = format!("{} could not be read: {error}", path.display());
            crate::diagnostics::log_warning(format!("Import: {reason}"));
            Err(reason)
        }
    }
}
