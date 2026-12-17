//! Components Panel handlers (Stage 9) — library collapse, add-library
//! from the header menu, promote-to-global, and
//! place-into-schematic.
//!
//! Split out of the library dispatcher (`dispatch/library`).

use super::*;

impl Signex {
    /// Expand or collapse the library mounted at `root`.
    pub(super) fn handle_components_panel_toggle_library(
        &mut self,
        root: std::path::PathBuf,
    ) -> Task<Message> {
        let collapsed = &mut self.library.components_panel.collapsed_libraries;
        if !collapsed.remove(&root) {
            collapsed.insert(root);
        }
        Task::none()
    }

    /// Select `key` and start reading its details off-thread. Selecting the
    /// row already shown keeps what is there.
    pub(super) fn select_components_panel_row(
        &mut self,
        key: crate::library::state::ComponentsPanelRowKey,
    ) -> Task<Message> {
        let panel = &mut self.library.components_panel;
        // The part takes the highlight back from a group line.
        panel.table.cursor = None;
        if panel
            .footprint_pick
            .as_ref()
            .is_some_and(|(k, _)| *k != key)
        {
            panel.footprint_pick = None;
        }
        // Another part opens fitted.
        if panel.selected.as_ref() != Some(&key) {
            panel.preview_views = Default::default();
        }
        panel.selected = Some(key.clone());
        // The row already shown is read again only when it was saved since
        // or its last read failed, and not while a read is running.
        let stamp = self.components_row_stamp(&key);
        let details = &self.library.components_panel.details;
        if details.key.as_ref() == Some(&key)
            && (details.in_flight() || details.is_fresh(&key, stamp))
        {
            return Task::none();
        }
        self.start_components_details_load(key)
    }

    /// A footprint was picked in the details view: remember it for the
    /// selected row. A pick the row does not offer is refused, and the
    /// default's pick is stored as no pick.
    pub(super) fn handle_components_panel_footprint_picked(
        &mut self,
        reference: signex_library::primitive::PrimitiveRef,
    ) -> Task<Message> {
        let Some(key) = self.library.components_panel.selected.clone() else {
            return Task::none();
        };
        let Some(row) = self.components_row(&key) else {
            return Task::none();
        };
        if !row.binds_footprint(&reference) {
            crate::diagnostics::log_warning(format!(
                "{} does not offer that footprint any more; pick again.",
                row.internal_pn
            ));
            return Task::none();
        }
        let is_default = row.footprint_ref == Some(reference);
        let panel = &mut self.library.components_panel;
        panel.footprint_pick = (!is_default).then_some((key, reference));
        // The newly shown footprint opens fitted.
        panel.preview_views.footprint = Default::default();
        Task::none()
    }

    /// The alternate footprint the Components panel picked for the row, when
    /// the row is still the selected one and still offers it (#1234); `None`
    /// places the row's default. Only the Components panel's own place paths
    /// ask; the library picker always places the default.
    pub(crate) fn picked_footprint_for(
        &self,
        key: &crate::library::state::ComponentsPanelRowKey,
    ) -> Option<signex_library::primitive::PrimitiveRef> {
        let panel = &self.library.components_panel;
        let (picked_for, reference) = panel.footprint_pick.as_ref()?;
        (picked_for == key
            && panel.selected.as_ref() == Some(key)
            && self.components_row(key)?.binds_footprint(reference))
        .then_some(*reference)
    }

    /// The in-memory row `key` names.
    fn components_row(
        &self,
        key: &crate::library::state::ComponentsPanelRowKey,
    ) -> Option<&signex_library::ComponentRow> {
        self.library
            .library_at(&key.library_path)?
            .tables
            .get(&key.table)?
            .iter()
            .find(|r| r.row_id == key.row_id.0)
    }

    /// The saved state of the row `key` names, for the staleness check
    /// (also the Library Browser preview's, mockup row 118).
    pub(super) fn components_row_stamp(
        &self,
        key: &crate::library::state::ComponentsPanelRowKey,
    ) -> Option<crate::panels::components_panel::details::RowStamp> {
        let row = self
            .library
            .library_at(&key.library_path)?
            .tables
            .get(&key.table)?
            .iter()
            .find(|r| r.row_id == key.row_id.0)?;
        Some((row.updated, row.content_hash))
    }

    /// Read the details of `key` off-thread; the result lands keyed by it.
    fn start_components_details_load(
        &mut self,
        key: crate::library::state::ComponentsPanelRowKey,
    ) -> Task<Message> {
        let libraries = self.library.shared_adapters();
        let stamp = self.components_row_stamp(&key);
        let Some(own) = self.library.shared_adapter_at(&key.library_path) else {
            let why = format!(
                "The library {} is not open, so the component details cannot be read.",
                key.library_path.display()
            );
            let details = &mut self.library.components_panel.details;
            let generation = details.begin(key.clone(), stamp);
            details.finish(&key, generation, Err(why.clone()));
            crate::diagnostics::log_warning(why);
            return Task::none();
        };
        let generation = self
            .library
            .components_panel
            .details
            .begin(key.clone(), stamp);
        details_read_task(key, own, libraries, "details worker", move |key, result| {
            Message::Library(LibraryMessage::ComponentsPanelDetailsLoaded {
                key,
                generation,
                result,
            })
        })
    }

    /// Reload the details when the row they show was saved since they were
    /// read. Runs after every library message, so a save, a refresh or an
    /// external edit all reach the pane.
    pub(super) fn refresh_components_details_if_stale(&mut self) -> Task<Message> {
        let details = &self.library.components_panel.details;
        let Some(key) = details.key.clone() else {
            return Task::none();
        };
        if details.in_flight() || details.stamp == self.components_row_stamp(&key) {
            return Task::none();
        }
        self.start_components_details_load(key)
    }

    /// The pointer went down on a row: select it and arm a drag. A click
    /// only selects; nothing is placed or opened from the row itself.
    pub(super) fn handle_components_panel_row_pressed(
        &mut self,
        key: crate::library::state::ComponentsPanelRowKey,
    ) -> Task<Message> {
        let panel = &mut self.library.components_panel;
        panel.row_menu = None;
        panel.drag = Some(crate::library::state::ComponentsRowDrag {
            key: key.clone(),
            start: self.interaction_state.last_mouse_pos,
            started: false,
            window: None,
            armed: false,
        });
        self.select_components_panel_row(key)
    }

    /// Right-click on a row: select it and open its menu at the pointer.
    pub(super) fn handle_components_panel_row_right_clicked(
        &mut self,
        key: crate::library::state::ComponentsPanelRowKey,
    ) -> Task<Message> {
        let (x, y) = self.interaction_state.last_mouse_pos;
        self.close_all_context_menus();
        let panel = &mut self.library.components_panel;
        panel.drag = None;
        panel.row_menu = Some(crate::library::state::ComponentsRowMenu {
            key: key.clone(),
            x,
            y,
            window: None,
        });
        self.select_components_panel_row(key)
    }

    /// A row menu item was picked: close the menu, then run the action.
    pub(super) fn handle_components_panel_row_menu_picked(
        &mut self,
        action: crate::library::state::ComponentsRowAction,
    ) -> Task<Message> {
        use crate::library::state::ComponentsRowAction;
        let Some(menu) = self.library.components_panel.row_menu.take() else {
            return Task::none();
        };
        let k = menu.key;
        match action {
            ComponentsRowAction::Place => {
                self.handle_components_panel_place(k.library_path, k.table, k.row_id)
            }
            ComponentsRowAction::Open => {
                Task::done(Message::Library(LibraryMessage::OpenComponentRow {
                    library_path: k.library_path,
                    table: k.table,
                    row_id: k.row_id,
                }))
            }
            ComponentsRowAction::SwapSelectedPart => self.swap_selected_part_with(k.row_id.0),
            ComponentsRowAction::CopyPartNumber => match self.components_row_part_number(&k) {
                Some(part_number) => iced::clipboard::write(part_number).discard(),
                None => Task::none(),
            },
        }
    }

    /// The internal part number of the row `key` names, while it is listed.
    fn components_row_part_number(
        &self,
        key: &crate::library::state::ComponentsPanelRowKey,
    ) -> Option<String> {
        self.library
            .library_at(&key.library_path)?
            .tables
            .get(&key.table)?
            .iter()
            .find(|row| row.row_id == key.row_id.0)
            .map(|row| row.internal_pn.to_string())
    }

    /// The pointer moved while a row is pressed: past the threshold the
    /// press becomes a drag.
    pub(crate) fn components_row_drag_moved(&mut self, x: f32, y: f32) {
        let Some(drag) = self.library.components_panel.drag.as_mut() else {
            return;
        };
        let (dx, dy) = (x - drag.start.0, y - drag.start.1);
        if dx.hypot(dy) > crate::panels::components_panel::DRAG_THRESHOLD {
            drag.started = true;
        }
    }

    /// Whether a Components row dropped here would place: the pointer is on
    /// the canvas of a schematic or board tab (#2364).
    fn pointer_over_document_canvas(&self) -> bool {
        self.pointer_over_document_canvas_of(self.interaction_state.acting_window)
    }

    /// [`Self::pointer_over_document_canvas`] for the canvas of `window`
    /// (`None`: the main window's), without running inside its swap.
    fn pointer_over_document_canvas_of(&self, window: Option<iced::window::Id>) -> bool {
        let (x, y) = self.interaction_state.last_mouse_pos;
        let shown_tab = match window.and_then(|w| self.ui_state.windows.get(&w)) {
            Some(crate::app::state::WindowKind::UndockedTab { path, .. }) => self
                .document_state
                .tabs
                .iter()
                .find(|tab| tab.path == *path),
            _ => self.document_state.tabs.get(self.document_state.active_tab),
        };
        let places = shown_tab.is_some_and(|tab| {
            matches!(
                tab.kind,
                crate::app::TabKind::Schematic | crate::app::TabKind::Pcb
            )
        });
        places
            && self
                .canvas_bounds_in(window)
                .contains(iced::Point::new(x, y))
    }

    /// A dragged row whose pointer first reaches the schematic canvas reads
    /// its part and attaches it to the cursor, so the symbol shows at the
    /// grid point the drop would use, like Place Component. Runs after every
    /// pointer move.
    pub(crate) fn arm_components_row_drag(&mut self) -> Task<Message> {
        let Some(drag) = self.library.components_panel.drag.as_ref() else {
            return Task::none();
        };
        if !drag.started || drag.armed {
            return Task::none();
        }
        let started_in = drag.window;
        // The pointer position is in the coordinates of the window it is in:
        // the ghost follows it only inside the window the row was pressed in.
        let pointer_in_start_window = self
            .interaction_state
            .pointer_window
            .is_none_or(|w| self.overlay_owner(w) == started_in);
        if !pointer_in_start_window {
            return Task::none();
        }
        // A row dragged in an undocked window arms on that window's sheet,
        // the one its canvas shows (#2037).
        match started_in {
            None => self.arm_components_row_drag_here(),
            // Cheap test first: the swap runs only once the pointer is over
            // the window's schematic canvas.
            Some(window)
                if self.is_document_window(window)
                    && self.pointer_over_document_canvas_of(Some(window)) =>
            {
                self.run_in_window_document(window, |app| app.arm_components_row_drag_here())
            }
            Some(_) => Task::none(),
        }
    }

    /// The ghost, against the active document of the window this runs in.
    fn arm_components_row_drag_here(&mut self) -> Task<Message> {
        let Some(drag) = self.library.components_panel.drag.as_ref() else {
            return Task::none();
        };
        if !self.pointer_over_document_canvas() {
            return Task::none();
        }
        let k = drag.key.clone();
        if let Some(drag) = self.library.components_panel.drag.as_mut() {
            drag.armed = true;
        }
        // A session already open (Place Component, a paste) is not this
        // drag's: end it so a release before the read lands cannot commit it.
        self.cancel_placement_session();
        let footprint = self.picked_footprint_for(&k);
        self.handle_place_library_component_with(k.library_path, k.table, k.row_id, footprint)
    }

    /// The button went up. A row dragged past the threshold and released
    /// over the schematic canvas places its part at the ghost; released
    /// anywhere else (or over a tab that is not a schematic), or never
    /// dragged, it places nothing and the ghost goes.
    pub(crate) fn finish_components_row_drag(
        &mut self,
        released_in: iced::window::Id,
    ) -> Task<Message> {
        let Some(drag) = self.library.components_panel.drag.as_ref() else {
            return Task::none();
        };
        let started_in = drag.window;
        // The pointer position is in the coordinates of the window it is in,
        // so a drop counts only in the window the row was pressed in.
        if self.overlay_owner(released_in) != started_in {
            let armed = drag.armed;
            self.library.components_panel.drag = None;
            if armed {
                self.cancel_placement_session();
            }
            crate::diagnostics::log_info(
                "A Components drag was released in another window than it started in; nothing was placed.",
            );
            return Task::none();
        }
        let Some(window) = started_in else {
            return self.finish_components_row_drag_here();
        };
        if self.is_document_window(window) {
            return self
                .run_in_window_document(window, |app| app.finish_components_row_drag_here());
        }
        // The window the row was pressed in has closed: nothing to drop on.
        self.library.components_panel.drag = None;
        Task::none()
    }

    /// The drop, against the active document of the window this runs in.
    fn finish_components_row_drag_here(&mut self) -> Task<Message> {
        let Some(drag) = self.library.components_panel.drag.take() else {
            return Task::none();
        };
        let over_canvas = self.pointer_over_document_canvas();
        if !drag.started || !over_canvas {
            if drag.armed {
                self.cancel_placement_session();
                if self.has_pcb_part_in_hand() {
                    self.end_pcb_carry();
                }
            }
            return Task::none();
        }
        self.record_components_placement(drag.key.clone());
        if self.has_active_pcb() {
            // The footprint on the cursor lands where it shows (#2364).
            if drag.armed {
                self.drop_pcb_part();
                return Task::none();
            }
            let k = drag.key;
            let footprint = self.picked_footprint_for(&k);
            return self.handle_place_library_component_with(
                k.library_path,
                k.table,
                k.row_id,
                footprint,
            );
        }
        // Release point in world mm, through the live camera and the canvas
        // rectangle; the snap happens when the part is placed.
        let (x, y) = self.interaction_state.last_mouse_pos;
        let bounds = self.canvas_bounds_in(self.interaction_state.acting_window);
        let at = self
            .interaction_state
            .active_canvas()
            .screen_to_world(iced::Point::new(x - bounds.x, y - bounds.y));
        let world = (f64::from(at.x), f64::from(at.y));
        let k = drag.key;
        if drag.armed {
            // The ghost is on the cursor or its read is still running: the
            // drop commits when both the part and the sheet numbers are in.
            let epoch = self.interaction_state.placement_epoch;
            self.library.components_panel.pending_drop = Some((epoch, world));
            let ready = self
                .interaction_state
                .placement
                .as_ref()
                .is_some_and(|s| self.designators_current(&s.target_sheet));
            return if ready {
                self.commit_pending_drop()
            } else {
                Task::none()
            };
        }
        // Only a read that starts carries the drop: the same checks
        // `handle_place_library_component` refuses a pick with.
        let starts = self.document_state.active_path.is_some()
            && self.library.library_at(&k.library_path).is_some();
        let footprint = self.picked_footprint_for(&k);
        let task =
            self.handle_place_library_component_with(k.library_path, k.table, k.row_id, footprint);
        if starts {
            let epoch = self.interaction_state.placement_epoch;
            self.library.components_panel.pending_drop = Some((epoch, world));
        }
        task
    }

    /// "+ Add Library…" — opens the `*.snxlib` directory picker,
    /// tagging the result with the section it was opened against.
    pub(super) fn handle_components_panel_add_library(
        &mut self,
        source: crate::library::state::ComponentsMountSource,
    ) -> Task<Message> {
        self.library.components_panel.add_menu_open = false;
        if source == crate::library::state::ComponentsMountSource::Project {
            return self.reject_project_add_library();
        }
        // Open `*.snxlib` directory picker — landing message is
        // `ComponentsPanelAddLibraryAt` so the dispatcher knows
        // which source bucket the result belongs to.
        let dialog = self.ui_state.io.picker.dialog().title_in(
            &self.ui_state.i18n,
            signex_i18n::ids::FILE_DIALOG_ADD_LIBRARY,
        );
        Task::perform(async move { dialog.pick_folder().await }, move |path| {
            Message::Library(LibraryMessage::ComponentsPanelAddLibraryAt { source, path })
        })
    }

    /// Result of the Add Library file dialog — mount and record it in
    /// the matching source bucket.
    pub(super) fn handle_components_panel_add_library_at(
        &mut self,
        source: crate::library::state::ComponentsMountSource,
        path: Option<std::path::PathBuf>,
    ) -> Task<Message> {
        use crate::library::state::ComponentsMountSource;
        if source == ComponentsMountSource::Project {
            return self.reject_project_add_library();
        }
        let Some(path) = path else {
            return Task::none();
        };
        // Mount the library — same idempotent path the legacy
        // File ▸ Library ▸ Open Library… flow uses.
        if let Err(e) = commands::open_library_with_drafts(
            &mut self.library,
            path.clone(),
            &mut self.document_state.row_drafts,
        ) {
            tracing::warn!(
                target: "signex::library",
                error = %e,
                path = %path.display(),
                "components-panel add-library failed"
            );
            // Recoverable failures open their recovery dialog; anything
            // else must still reach the user, so raise the error card.
            if !route_open_error(&mut self.library, &path, &e) {
                self.document_view.error_notice = Some(open_error_notice(
                    &self.library,
                    &path,
                    signex_i18n::ids::NOTICE_LIBRARY_CANNOT_ADD,
                    &e,
                ));
            }
            return Task::none();
        }
        match source {
            ComponentsMountSource::Installed => {
                if !self.library.installed_libraries.contains(&path) {
                    self.library.installed_libraries.push(path);
                }
            }
            ComponentsMountSource::Global => {
                let fold = self.listed_path_fold(&path);
                match crate::panels::components_panel::global_prefs::add_path(path.clone(), fold) {
                    Ok(updated) => {
                        self.library.global_libraries = updated;
                    }
                    Err(e) => self.report_global_libraries_save_failure("add library", &e),
                }
            }
            // Neither section has an add button; nothing to record.
            ComponentsMountSource::Project | ComponentsMountSource::Stock => {}
        }
        Task::none()
    }

    /// Adding a library to the active project from the Components Panel
    /// has no backing flow yet (project libraries come from `.snxprj`),
    /// so say so instead of silently dropping the request.
    fn reject_project_add_library(&mut self) -> Task<Message> {
        self.document_view.error_notice = Some(crate::app::state::ErrorNotice::unavailable(
            signex_i18n::ids::NOTICE_PROJECT_ADD_LIBRARY_UNAVAILABLE,
        ));
        Task::none()
    }

    /// `global_libraries.toml` could not be written, so the change did not
    /// stick. The caller leaves the in-memory library lists as they were,
    /// and the user has to be told.
    pub(super) fn report_global_libraries_save_failure(
        &mut self,
        action: &str,
        err: &dyn std::fmt::Display,
    ) {
        tracing::warn!(
            target: "signex::library",
            error = %err,
            "global_libraries.toml save failed ({action})"
        );
        let detail =
            signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_GLOBAL_LIBRARIES_NOT_SAVED)
                .arg("action", action)
                .arg("error", err.to_string());
        self.document_view.error_notice = Some(
            crate::app::state::ErrorNotice::save_with_no_open_edits(detail),
        );
    }

    /// Promote an Installed library to Global.
    pub(super) fn handle_components_panel_promote_to_global(
        &mut self,
        path: std::path::PathBuf,
    ) -> Task<Message> {
        let Some(idx) = self
            .library
            .installed_libraries
            .iter()
            .position(|p| p == &path)
        else {
            return Task::none();
        };
        // Persist first: the library leaves the Installed list only once
        // it is safely recorded as Global, otherwise a failed write would
        // leave it in neither list and gone from the panel.
        let fold = self.listed_path_fold(&path);
        match crate::panels::components_panel::global_prefs::add_path(path, fold) {
            Ok(updated) => {
                self.library.installed_libraries.remove(idx);
                self.library.global_libraries = updated;
            }
            Err(e) => self.report_global_libraries_save_failure("promote to global", &e),
        }
        Task::none()
    }

    /// "Place into Schematic" on a Components Panel row — the existing place
    /// handler, run here so a pick from an undocked window's row menu arms on
    /// that window's sheet (it runs in the window's swap).
    pub(super) fn handle_components_panel_place(
        &mut self,
        library_path: std::path::PathBuf,
        table: String,
        row_id: RowId,
    ) -> Task<Message> {
        // Same flow as the picker: the part attaches to the cursor.
        self.library.components_panel.row_menu = None;
        let key = crate::library::state::ComponentsPanelRowKey {
            library_path: library_path.clone(),
            table: table.clone(),
            row_id,
        };
        let footprint = self.picked_footprint_for(&key);
        // Only a place that started counts as a use of Recently placed: a
        // refusal (no sheet, library closed) has already said why.
        let Some(task) =
            self.try_place_library_component_from(library_path, table, row_id, footprint, true)
        else {
            return Task::none();
        };
        self.record_components_placement(key);
        task
    }
}

/// Read `key`'s details on a worker (the Components panel's and the
/// component picker's preview read); the result lands as `wrap(key,
/// result)`. `worker` names the read when the worker itself fails.
pub(super) fn details_read_task(
    key: crate::library::state::ComponentsPanelRowKey,
    own: std::sync::Arc<dyn signex_library::LibraryAdapter>,
    libraries: crate::library::details_read::MountedAdapters,
    worker: &'static str,
    wrap: impl Fn(
        crate::library::state::ComponentsPanelRowKey,
        Result<Box<crate::panels::components_panel::details::ComponentDetails>, String>,
    ) -> Message
    + Send
    + 'static,
) -> Task<Message> {
    let read_key = key.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                crate::library::details_read::load_details(&read_key, own.as_ref(), &libraries)
                    .map_err(|e| e.to_string())
            })
            .await
            .unwrap_or_else(|e| Err(format!("{worker} failed: {e}")))
        },
        move |result| wrap(key.clone(), result.map(Box::new)),
    )
}

#[cfg(test)]
#[path = "components_panel_copy_tests.rs"]
mod copy_tests;

#[cfg(test)]
mod tests {
    use crate::app::{Message, Signex};
    use crate::library::messages::LibraryMessage;
    use crate::library::state::ComponentsPanelRowKey;

    #[test]
    fn closing_a_library_forgets_a_footprint_pick_made_in_it() {
        let (mut app, _boot) = Signex::new();
        let key = ComponentsPanelRowKey {
            library_path: std::path::PathBuf::from("gone.snxlib"),
            table: "parts".into(),
            row_id: signex_library::RowId::new(),
        };
        let panel = &mut app.library.components_panel;
        panel.selected = Some(key.clone());
        panel.footprint_pick = Some((
            key.clone(),
            signex_library::primitive::PrimitiveRef::new(uuid::Uuid::nil(), uuid::Uuid::nil()),
        ));
        app.library.forget_panel_state_of(&key.library_path);
        assert!(app.library.components_panel.footprint_pick.is_none());
    }

    fn place(app: &mut Signex, key: &ComponentsPanelRowKey) {
        let _ = app.update(Message::Library(LibraryMessage::ComponentsPanelPlace {
            library_path: key.library_path.clone(),
            table: key.table.clone(),
            row_id: key.row_id,
        }));
    }

    fn panel_key() -> ComponentsPanelRowKey {
        ComponentsPanelRowKey {
            library_path: std::path::PathBuf::from("placed.snxlib"),
            table: "parts".into(),
            row_id: signex_library::RowId::from_uuid(uuid::Uuid::from_u128(7)),
        }
    }

    /// A refused Place (Start screen: no sheet; or the library closed)
    /// adds nothing to Recently placed (#2631; old: every click counted).
    #[test]
    fn a_refused_place_is_not_recently_placed() {
        let (mut app, _boot) = Signex::new();
        let key = panel_key();
        place(&mut app, &key);
        place(&mut app, &key);
        assert!(app.library.components_panel.recent.parts().is_empty());
        assert!(
            app.document_view.error_notice.is_some(),
            "the refusal says why"
        );

        app.document_state.active_path = Some(std::path::PathBuf::from("sheet.snxsch"));
        place(&mut app, &key);
        assert!(
            app.library.components_panel.recent.parts().is_empty(),
            "the library is not open"
        );
    }

    /// A Place that starts heads Recently placed, once per Place.
    #[test]
    fn a_place_that_starts_is_recently_placed() {
        let (mut app, _boot) = Signex::new();
        let key = panel_key();
        app.document_state.active_path = Some(std::path::PathBuf::from("sheet.snxsch"));
        app.library
            .open_libraries
            .push(crate::library::state::OpenLibrary {
                root: key.library_path.clone(),
                display_name: "placed".into(),
                library_id: uuid::Uuid::from_u128(9),
                tables: std::collections::HashMap::new(),
                cached_components: Vec::new(),
                cached_symbols: Vec::new(),
                cached_footprints: Vec::new(),
                cached_sims: Vec::new(),
                cached_classes: Vec::new(),
                observed_stamp: None,
                own_edit_stamp: None,
                display: crate::library::state::LibraryDisplaySettings::default(),
                dangling: Default::default(),
                pricing: Default::default(),
                alternate_supply: Default::default(),
                provenance: Default::default(),
            });
        place(&mut app, &key);
        place(&mut app, &key);
        let recent = app.library.components_panel.recent.parts();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].key, key);
        assert_eq!(recent[0].uses, 2);
    }

    #[test]
    fn a_row_of_a_library_that_is_not_open_shows_an_error() {
        let (mut app, _boot) = Signex::new();
        let key = ComponentsPanelRowKey {
            library_path: std::path::PathBuf::from("gone.snxlib"),
            table: "parts".into(),
            row_id: signex_library::RowId::new(),
        };
        let _ = app.update(Message::Library(LibraryMessage::ComponentsPanelRowPressed(
            key,
        )));
        let details = &app.library.components_panel.details;
        assert!(details.error.is_some(), "no silent empty pane");
        assert!(!details.in_flight());
    }

    /// An open library at the key's path whose row has a dangling
    /// footprint, with a sheet open so a place can start.
    fn app_with_a_dangling_row(key: &ComponentsPanelRowKey) -> Signex {
        let (mut app, _boot) = Signex::new();
        app.document_state.active_path = Some(std::path::PathBuf::from("sheet.snxsch"));
        let library_id = uuid::Uuid::from_u128(9);
        app.library
            .open_libraries
            .push(crate::library::state::OpenLibrary {
                root: key.library_path.clone(),
                display_name: "placed".into(),
                library_id,
                tables: std::collections::HashMap::new(),
                cached_components: Vec::new(),
                cached_symbols: Vec::new(),
                cached_footprints: Vec::new(),
                cached_sims: Vec::new(),
                cached_classes: Vec::new(),
                observed_stamp: None,
                own_edit_stamp: None,
                display: crate::library::state::LibraryDisplaySettings::default(),
                dangling: Default::default(),
                pricing: Default::default(),
                alternate_supply: Default::default(),
                provenance: Default::default(),
            });
        app.library
            .open_libraries
            .last_mut()
            .expect("pushed")
            .dangling
            .refs
            .push(signex_library::DanglingRef {
                table: key.table.clone(),
                row_id: key.row_id.as_uuid(),
                internal_pn: "R-0".into(),
                slot: signex_library::RefSlot::Footprint,
                target: signex_library::primitive::PrimitiveRef::new(
                    library_id,
                    uuid::Uuid::from_u128(11),
                ),
            });
        app
    }

    fn skip_broken_binding(app: &mut Signex) {
        let _ = app.update(Message::Library(LibraryMessage::RecoveryBrokenBinding(
            crate::library::recovery::BrokenBindingChoice::Cancel,
        )));
    }

    /// A panel place held behind the Broken Binding dialog is recorded when
    /// Skip for now lets it start, and not before (#3366).
    #[test]
    fn a_panel_place_held_then_skipped_is_recently_placed() {
        let key = panel_key();
        let mut app = app_with_a_dangling_row(&key);

        place(&mut app, &key);
        assert!(app.library.recovery.is_some(), "the place is held");
        assert!(app.library.components_panel.recent.parts().is_empty());

        skip_broken_binding(&mut app);
        let recent = app.library.components_panel.recent.parts();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].key, key);
        assert_eq!(recent[0].uses, 1);
    }

    /// The place picker never records Recently placed, held or not.
    #[test]
    fn a_picker_place_held_then_skipped_is_not_recently_placed() {
        let key = panel_key();
        let mut app = app_with_a_dangling_row(&key);

        let _ = app.update(Message::Library(LibraryMessage::PlaceLibraryComponent {
            library_path: key.library_path.clone(),
            table: key.table.clone(),
            row_id: key.row_id,
        }));
        assert!(app.library.recovery.is_some(), "the place is held");

        skip_broken_binding(&mut app);
        assert!(app.library.components_panel.recent.parts().is_empty());
    }
}
