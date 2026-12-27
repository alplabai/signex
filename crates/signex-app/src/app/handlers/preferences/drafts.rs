//! The Preferences drafts: which page each draft belongs to (the one answer
//! to "is there unsaved work, and where"), and the `PrefMsg::Draft*` and
//! component-class arms that edit them. Split out of `mod.rs`.

use iced::Task;

use super::super::super::*;
use crate::app::core::settings::CoreSettings;
use crate::app::state::UiState;
use crate::preferences::{PrefMsg, PrefNav};

impl UiState {
    /// Whether `page` holds a draft that differs from its saved value. Every
    /// draft belongs to exactly one page (mockup row 143); a new draft must be added
    /// here or the dialog will not count it as unsaved.
    ///
    /// The three Symbol Editor terms joined in #629; before that they wrote
    /// themselves to `prefs.json` on change. The saved values `CoreSettings`
    /// holds are read from `core` (#4201).
    pub fn preferences_page_differs(&self, page: PrefNav, core: &CoreSettings) -> bool {
        match page {
            PrefNav::Appearance => {
                self.preferences_draft_theme != self.theme_id
                    || self.preferences_draft_font != self.ui_font_name
                    || self.preferences_draft_grid_style != self.grid_style
                    || self.preferences_draft_symbol_grid_style != self.symbol_grid_style
                    // Exact `!=` on the f32 is deliberate: the picker assigns
                    // from `canvas::grid::GRID_SIZES_MM`, so draft and
                    // committed are the same constant unless the user moved
                    // it. A tolerance would let a real change read as clean.
                    || self.preferences_draft_symbol_grid_size_mm != self.symbol_grid_size_mm
                    || self.preferences_draft_symbol_pin_selection != self.symbol_pin_selection
                    || self.preferences_draft_pcb_gpu_render != self.pcb_gpu_render
                    || self.schematic_gpu.draft != self.schematic_gpu.saved
                    || self.preferences_draft_antialiasing != self.antialiasing
                    || self.preferences_draft_ui_scale_percent
                        != crate::ui_scale::scale_to_percent(self.ui_scale)
                    || self.preferences_draft_text_size_px != self.text_size_px
                    || self.preferences_draft_wheel_mode != self.wheel_mode
                    || self.preferences_draft_layer_switcher != self.layer_switcher
                    || self.preferences_draft_selected_segment != self.selected_segment
                    || self.preferences_draft_active_bar_size != self.active_bar_size
                    || self.preferences_draft_trackpad_pan != self.trackpad_pan
                    || self.preferences_draft_zoom_step_percent != self.zoom_step_percent
                    || self.preferences_draft_window_controls_placement
                        != self.window_controls_placement
                    || self.preferences_draft_remember_window_geometry
                        != self.remember_window_geometry
            }
            PrefNav::Language => self.preferences_pages.draft_language != *self.i18n.pref(),
            // While a save's write runs the page is saving, not unsaved
            // (#2969): its result settles it.
            PrefNav::Keyboard => {
                self.preferences_keymap_writing.is_none()
                    && self
                        .preferences_keymap_editor
                        .differs_from(&self.keymap_profiles)
            }
            PrefNav::General => {
                let check_cores = self.preferences_pages.check_cores;
                self.preferences_draft_autosave_enabled != self.autosave_enabled
                    || check_cores.draft != check_cores.saved
                    || self.preferences_draft_agent_connections_enabled
                        != self.agent_connections_enabled
                    || self
                        .preferences_pages
                        .agent_mode
                        .as_ref()
                        .is_some_and(|mode| mode.draft != mode.saved)
            }
            PrefNav::Annotation => self.preferences_draft_annotate_undo != core.annotate_undo,
            PrefNav::Editing => {
                self.preferences_draft_move_keeps_wires != self.move_keeps_wires
                    || self.preferences_draft_drag_direction_select != self.drag_direction_select
                    || self.preferences_draft_net_hover_enabled != self.net_hover_enabled
                    || self.preferences_draft_edge_pan != self.edge_pan
                    || self.preferences_draft_increment_step != self.increment_step
                    || self.preferences_draft_paste_designators != core.paste_designators
                    || self.fast_grid_drafts_differ()
            }
            PrefNav::SchematicDisplay => {
                self.preferences_draft_symbol_body_fill != self.symbol_body_fill
                    || self.preferences_draft_cross_out_not_fitted != core.cross_out_not_fitted
            }
            PrefNav::PcbDisplay => {
                self.preferences_draft_pcb_dim_others_percent != self.pcb_dim_others_percent
                    || self.preferences_draft_pcb_ratsnest_tenth_px != self.pcb_ratsnest_tenth_px
            }
            PrefNav::PcbDefaults => self
                .preferences_pcb_defaults
                .differs_from(&core.pcb_dimension_defaults),
            // Rule profiles save to their files at once, and distributor
            // settings live in the library state: neither has drafts.
            // An extension's page shows its values and holds no draft.
            PrefNav::RuleProfiles | PrefNav::LibraryDistributors | PrefNav::Extension(_) => false,
            PrefNav::ComponentClasses => {
                self.preferences_draft_component_classes != self.component_classes
            }
            PrefNav::Notebook => {
                let cells = &self.notebook_tabs.cells;
                cells.draft.differs_from(&cells.prefs)
            }
        }
    }

    /// The pages with unsaved drafts, in nav order (the nav's dots).
    pub fn preferences_unsaved_pages(&self, core: &CoreSettings) -> Vec<PrefNav> {
        PrefNav::ALL
            .iter()
            .copied()
            .filter(|&page| self.preferences_page_differs(page, core))
            .collect()
    }

    /// True when any Preferences draft differs from its saved live value:
    /// the single predicate behind every `PrefMsg::Draft*` handler, the
    /// footer and every dirty-close guard, so an appearance recompute cannot
    /// report "clean" while a pending rebind or class edit would be lost.
    pub fn preferences_draft_differs(&self, core: &CoreSettings) -> bool {
        PrefNav::ALL
            .iter()
            .any(|&page| self.preferences_page_differs(page, core))
    }

    /// True when closing Preferences without Save would lose work — drives
    /// the Save/Discard footer + every dirty-close guard.
    pub fn preferences_has_unsaved_changes(&self, core: &CoreSettings) -> bool {
        self.preferences_draft_differs(core)
    }

    /// Point [`Self::text_scale`] at the drafted text size while
    /// Preferences is open (the live preview), else at the committed one
    /// (#4084). Every path that changes either size calls this.
    pub(crate) fn sync_text_scale(&mut self) {
        let px = if self.preferences_open {
            self.preferences_draft_text_size_px
        } else {
            self.text_size_px
        };
        self.text_scale = crate::text_size::scale_for_px(px);
    }
}

impl Signex {
    /// Recompute the cached dirty flag and the pages it comes from. Every
    /// Preferences draft mutation routes through this — never assign
    /// `preferences_dirty` from an ad-hoc comparison; that drift class is
    /// exactly what let imperative edits be clobbered back to "clean"
    /// (review #308 finding 1).
    pub(crate) fn recompute_preferences_dirty(&mut self) {
        recompute_preferences_dirty(self)
    }

    /// Handle a `PrefMsg::Draft*` or component-class message.
    ///
    /// Only reachable for the variants the caller lists, so the fall-through
    /// arm is dead by construction; it reports rather than panicking, like
    /// the keymap handler.
    pub(super) fn handle_preferences_draft(&mut self, msg: PrefMsg) -> Task<Message> {
        handle_preferences_draft(self, msg)
    }
}

fn recompute_preferences_dirty(app: &mut Signex) {
    app.ui_state.preferences_pages.dirty_pages = app
        .ui_state
        .preferences_unsaved_pages(&app.document_state.settings);
    app.ui_state.preferences_dirty = !app.ui_state.preferences_pages.dirty_pages.is_empty();
}

fn handle_preferences_draft(app: &mut Signex, msg: PrefMsg) -> Task<Message> {
    match msg {
        PrefMsg::DraftTheme(id) => {
            app.ui_state.preferences_draft_theme = id;
            // Schematic canvas colours are derived from
            // `preferences_draft_theme` every frame (#631), but the PCB
            // canvases hold pushed colours and every canvas caches its
            // paper, grid and content. `sync_theme` recolours the PCB
            // canvases and drops the caches on every open canvas,
            // docked or undocked (#1749).
            app.sync_theme();
        }
        PrefMsg::DraftFont(name) => app.ui_state.preferences_draft_font = name,
        PrefMsg::DraftGridStyle(style) => {
            app.ui_state.preferences_draft_grid_style = style;
            // Live preview: the grid sits in the camera-keyed bg layer,
            // so drop that cache on every schematic canvas.
            for canvas in app.interaction_state.all_schematic_canvases_mut() {
                canvas.clear_bg_cache();
            }
        }
        PrefMsg::DraftAnnotateUndo(scope) => {
            app.ui_state.preferences_draft_annotate_undo = scope;
        }
        PrefMsg::DraftAutosaveEnabled(enabled) => {
            app.ui_state.preferences_draft_autosave_enabled = enabled;
        }
        PrefMsg::DraftCheckCores(cores) => {
            app.ui_state.preferences_pages.check_cores.draft = cores;
        }
        PrefMsg::DraftAgentConnectionsEnabled(enabled) => {
            app.ui_state.preferences_draft_agent_connections_enabled = enabled;
        }
        PrefMsg::DraftAgentPermissionMode(mode) => {
            if let Some(draft) = app.ui_state.preferences_pages.agent_mode.as_mut() {
                draft.draft = mode;
            }
        }
        PrefMsg::DraftDragDirectionSelect(enabled) => {
            app.ui_state.preferences_draft_drag_direction_select = enabled;
        }
        PrefMsg::DraftNetHoverEnabled(enabled) => {
            app.ui_state.preferences_draft_net_hover_enabled = enabled;
        }
        PrefMsg::DraftEdgePanEnabled(enabled) => {
            app.ui_state.preferences_draft_edge_pan.enabled = enabled;
        }
        PrefMsg::DraftEdgePanSpeed(speed) => {
            app.ui_state.preferences_draft_edge_pan.speed = speed;
        }
        PrefMsg::SymbolBodyFill(msg) => app.ui_state.apply_body_fill_message(msg),
        PrefMsg::DraftCrossOutNotFitted(enabled) => {
            app.ui_state.preferences_draft_cross_out_not_fitted = enabled;
        }
        PrefMsg::DraftTrackpadPan(enabled) => {
            app.ui_state.preferences_draft_trackpad_pan = enabled;
        }
        PrefMsg::DraftWheelMode(mode) => app.ui_state.preferences_draft_wheel_mode = mode,
        PrefMsg::DraftLayerSwitcher(switcher) => {
            app.ui_state.preferences_draft_layer_switcher = switcher;
        }
        PrefMsg::DraftSelectedSegment(look) => {
            app.ui_state.preferences_draft_selected_segment = look;
        }
        PrefMsg::DraftActiveBarSize(size) => {
            app.ui_state.preferences_draft_active_bar_size = size;
        }
        PrefMsg::DraftRememberWindowGeometry(enabled) => {
            app.ui_state.preferences_draft_remember_window_geometry = enabled;
        }
        PrefMsg::DraftIncrementStep(step) => {
            // Zero would stamp one text forever: it keeps the direction
            // the slider came from instead of landing on it.
            let previous = app.ui_state.preferences_draft_increment_step;
            app.ui_state.preferences_draft_increment_step = match step {
                0 if previous < 0 => -1,
                step => signex_types::text_increment::clamp_step(i64::from(step)),
            };
        }
        PrefMsg::DraftPasteDesignators(mode) => {
            app.ui_state.preferences_draft_paste_designators = mode;
        }
        PrefMsg::DraftMoveKeepsWires(enabled) => {
            app.ui_state.preferences_draft_move_keeps_wires = enabled;
        }
        PrefMsg::DraftWindowControlsPlacement(placement) => {
            app.ui_state.preferences_draft_window_controls_placement = placement;
        }
        PrefMsg::DraftAntialiasing(enabled) => {
            // No live preview: iced fixes it at start. Saved on Save,
            // read at the next launch.
            app.ui_state.preferences_draft_antialiasing = enabled;
        }
        PrefMsg::DraftHardwareAcceleration(enabled) => {
            // Live preview: sheets draw from the draft. Persisted only on
            // Save; reverted on Discard.
            app.ui_state.schematic_gpu.draft = enabled;
            app.repaint_schematic_canvases();
        }
        PrefMsg::DraftPcbGpuRender(enabled) => {
            app.ui_state.preferences_draft_pcb_gpu_render = enabled;
            // Live preview: push the draft into the widget's effective
            // flag and repaint the PCB canvas so the toggle shows
            // immediately. Persisted only on Save; reverted on Discard.
            for canvas in app.interaction_state.all_pcb_canvases_mut() {
                canvas.gpu_render = enabled;
                canvas.clear_content_cache();
                canvas.clear_bg_cache();
            }
            // The GPU path waits until its renderer is known (#3698).
            app.say_pcb_fallback_once();
            app.recompute_preferences_dirty();
            return app.probe_graphics();
        }
        // #629 — these three used to write `prefs.json` here, before the
        // user reached the footer. They are drafts like the rest now.
        PrefMsg::DraftSymbolGridSize(size) => {
            app.ui_state.preferences_draft_symbol_grid_size_mm = size;
        }
        PrefMsg::DraftFastGrid(index, text) => {
            if let Some(field) = app.ui_state.preferences_draft_fast_grids.get_mut(index) {
                *field = text;
            }
        }
        PrefMsg::DraftSymbolGridStyle(style) => {
            app.ui_state.preferences_draft_symbol_grid_style = style;
            // Live preview only — `revert_preferences_drafts` pushes
            // the committed style back if the user discards.
            app.document_view.panel_ctx.symbol_grid_style = style;
        }
        PrefMsg::DraftZoomStepPercent(percent) => {
            // Out-of-range input is clamped, never stored raw.
            app.ui_state.preferences_draft_zoom_step_percent =
                crate::canvas::Camera::clamp_zoom_step_percent(percent as i64);
        }
        PrefMsg::DraftPcbDimOthersPercent(percent) => {
            // No live preview: the board redraws with it on Save.
            app.ui_state.preferences_draft_pcb_dim_others_percent = percent.min(100);
        }
        PrefMsg::DraftPcbRatsnestWidth(tenth_px) => {
            // Live preview (#3983): the board draws with the draft.
            let range = signex_renderer::pcb::RATSNEST_TENTH_PX_RANGE;
            let tenth_px = tenth_px.clamp(*range.start(), *range.end());
            app.ui_state.preferences_draft_pcb_ratsnest_tenth_px = tenth_px;
            app.sync_pcb_canvas_from_visible_board();
        }
        PrefMsg::DraftUiScalePercent(percent) => {
            // Snapped to the 10 % steps and clamped, never stored raw.
            app.ui_state.preferences_draft_ui_scale_percent =
                crate::ui_scale::snap_percent(percent);
        }
        PrefMsg::DraftTextSizePx(px) => {
            // Clamped, never stored raw; previewed live (#4084).
            app.ui_state.preferences_draft_text_size_px = crate::text_size::clamp_px(px);
            app.ui_state.sync_text_scale();
        }
        PrefMsg::DraftSymbolPinSelection(mode) => {
            app.ui_state.preferences_draft_symbol_pin_selection = mode;
        }
        PrefMsg::DraftLanguage(pref) => {
            // A draft (mockup row 144a): only the preview catalog changes now; Save
            // switches the UI through `set_language`.
            app.ui_state.preferences_pages.draft_language = pref;
            app.refresh_language_preview();
        }
        PrefMsg::ComponentClassEditKey { index, key } => {
            let Some(entry) = app
                .ui_state
                .preferences_draft_component_classes
                .get_mut(index)
            else {
                return Task::none();
            };
            entry.key = key;
        }
        PrefMsg::ComponentClassEditLabel { index, label } => {
            let Some(entry) = app
                .ui_state
                .preferences_draft_component_classes
                .get_mut(index)
            else {
                return Task::none();
            };
            entry.label = label;
        }
        PrefMsg::ComponentClassAdd => {
            app.ui_state.preferences_draft_component_classes.push(
                crate::fonts::ComponentClassEntry {
                    key: String::new(),
                    label: String::new(),
                },
            );
        }
        PrefMsg::ComponentClassRemove { index } => {
            if index >= app.ui_state.preferences_draft_component_classes.len() {
                return Task::none();
            }
            app.ui_state
                .preferences_draft_component_classes
                .remove(index);
        }
        PrefMsg::ComponentClassResetDefaults => {
            app.ui_state.preferences_draft_component_classes =
                crate::fonts::default_component_classes();
        }
        other => {
            tracing::error!(
                target: "signex::prefs",
                "a non-draft Preferences message reached the draft handler: {other:?}"
            );
            return Task::none();
        }
    }
    app.recompute_preferences_dirty();
    Task::none()
}

#[cfg(test)]
mod tests {
    use crate::app::{Message, PreferencesMsg, Signex};
    use crate::preferences::{PrefMsg, PrefNav};

    fn send(app: &mut Signex, msg: PrefMsg) {
        let _ = app.update(Message::Preferences(PreferencesMsg::Inner(msg)));
    }

    /// Mockup row 147: the autosave and agent drafts belong to System ›
    /// General, so their dot is on General and not on Editing.
    #[test]
    fn the_autosave_and_agent_drafts_dot_the_general_page() {
        let (mut app, _boot) = Signex::new();
        let _ = app.update(Message::Preferences(PreferencesMsg::Open));
        let autosave = app.ui_state.autosave_enabled;
        let agents = app.ui_state.agent_connections_enabled;

        send(&mut app, PrefMsg::DraftAutosaveEnabled(!autosave));
        assert_eq!(
            app.ui_state.preferences_pages.dirty_pages,
            [PrefNav::General]
        );
        send(&mut app, PrefMsg::DraftAutosaveEnabled(autosave));
        assert!(app.ui_state.preferences_pages.dirty_pages.is_empty());

        send(&mut app, PrefMsg::DraftAgentConnectionsEnabled(!agents));
        assert_eq!(
            app.ui_state.preferences_pages.dirty_pages,
            [PrefNav::General]
        );
        assert!(app.ui_state.preferences_dirty);
    }

    /// #4138: no restart, and nothing changes before Save.
    #[test]
    fn the_chosen_check_cores_are_used_once_saved() {
        use crate::io_ports::cores::{checks, machine};
        let (mut app, _boot) = Signex::new();
        let _ = app.update(Message::Preferences(PreferencesMsg::Open));
        // One core stays free and one is the asking thread's.
        let automatic = machine().saturating_sub(2);
        send(&mut app, PrefMsg::DraftCheckCores(None));
        send(&mut app, PrefMsg::Save);
        assert_eq!(checks().helpers(), automatic);

        send(&mut app, PrefMsg::DraftCheckCores(Some(1)));
        assert_eq!(
            app.ui_state.preferences_pages.dirty_pages,
            [PrefNav::General]
        );
        assert_eq!(checks().helpers(), automatic, "only a draft");

        send(&mut app, PrefMsg::Save);
        assert_eq!(checks().helpers(), 0);
        assert!(app.ui_state.preferences_pages.dirty_pages.is_empty());
    }

    /// #2514: the dim amount is a draft of PCB ▸ Display, clamped to
    /// 100 %; Discard restores the saved amount.
    #[test]
    fn the_dim_amount_dots_pcb_display_and_discard_restores_it() {
        let (mut app, _boot) = Signex::new();
        let _ = app.update(Message::Preferences(PreferencesMsg::Open));
        let saved = app.ui_state.pcb_dim_others_percent;
        let other = if saved == 100 { 0 } else { 100 };

        send(&mut app, PrefMsg::DraftPcbDimOthersPercent(other));
        assert_eq!(
            app.ui_state.preferences_pages.dirty_pages,
            [PrefNav::PcbDisplay]
        );
        send(&mut app, PrefMsg::DraftPcbDimOthersPercent(250));
        assert_eq!(app.ui_state.preferences_draft_pcb_dim_others_percent, 100);

        send(&mut app, PrefMsg::DiscardAndClose);
        assert_eq!(app.ui_state.preferences_draft_pcb_dim_others_percent, saved);
        assert_eq!(app.ui_state.pcb_dim_others_percent, saved);
        assert!(!app.ui_state.preferences_dirty);
    }
}
