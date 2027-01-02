//! A Snippets card dragged onto a sheet, or double-clicked onto the cursor
//! (#3141). The card's file is read off the update thread as Place
//! Snippet's pick is (`placement_extras::design_block`), its content
//! follows the cursor, and the drop places it as one undo step, numbered as
//! a paste is. A drag places in the main window only.

use std::path::PathBuf;

use iced::Task;
use signex_i18n::{ids, t};

use super::SnippetDrag;
use crate::app::{Message, Signex};

/// How far the pointer moves from the press before a press is a drag.
const DRAG_THRESHOLD_PX: f32 = 4.0;

impl Signex {
    /// The pointer went down on a card: arm a drag.
    pub(super) fn snippet_card_pressed(&mut self, file: PathBuf) {
        let state = &mut self.ui_state.snippets;
        state.pending_drop = None;
        state.drag = Some(SnippetDrag {
            file,
            start: self.interaction_state.last_mouse_pos,
            started: false,
            window: self.interaction_state.acting_window,
            armed: false,
        });
    }

    /// A double click on a card puts its snippet on the cursor; the next
    /// click on the sheet places it.
    pub(super) fn snippet_card_double_clicked(&mut self, file: PathBuf) -> Task<Message> {
        self.ui_state.snippets.drag = None;
        self.ui_state.snippets.pending_drop = None;
        self.cancel_placement_session();
        self.read_snippet_for_cursor(file)
            .map_or_else(Task::none, |(_, task)| task)
    }

    /// The pointer moved while a card is pressed: past the threshold the
    /// press becomes a drag.
    pub(crate) fn snippet_drag_moved(&mut self, x: f32, y: f32) {
        let Some(drag) = self.ui_state.snippets.drag.as_mut() else {
            return;
        };
        if !drag.started && (x - drag.start.0).hypot(y - drag.start.1) > DRAG_THRESHOLD_PX {
            drag.started = true;
            self.refresh_snippets_view();
        }
    }

    /// A dragged card whose pointer first reaches the sheet reads its
    /// snippet onto the cursor, so it shows where the drop would put it.
    /// Runs after every pointer move.
    pub(crate) fn arm_snippet_drag(&mut self) -> Task<Message> {
        let ready = self
            .ui_state
            .snippets
            .drag
            .as_ref()
            .is_some_and(|drag| drag.started && !drag.armed && drag.window.is_none());
        if !ready || !self.pointer_over_main_schematic() {
            return Task::none();
        }
        let Some(drag) = self.ui_state.snippets.drag.as_mut() else {
            return Task::none();
        };
        drag.armed = true;
        let file = drag.file.clone();
        // A session already open (a part, a paste) is not this drag's.
        self.cancel_placement_session();
        self.read_snippet_for_cursor(file)
            .map_or_else(Task::none, |(_, task)| task)
    }

    /// The button went up. A card dragged and released over the sheet
    /// places its snippet there; released anywhere else, or never dragged,
    /// it places nothing and the ghost goes.
    pub(crate) fn finish_snippet_drag(&mut self, released_in: iced::window::Id) -> Task<Message> {
        let Some(drag) = self.ui_state.snippets.drag.take() else {
            return Task::none();
        };
        self.refresh_snippets_view();
        let in_main = self.overlay_owner(released_in).is_none() && drag.window.is_none();
        if !drag.started {
            return Task::none();
        }
        if !in_main || !self.pointer_over_main_schematic() {
            if drag.armed {
                self.cancel_placement_session();
            }
            let line = t!(self.ui_state.i18n, ids::PANELS_SNIPPETS_DROPPED_ELSEWHERE);
            crate::diagnostics::log_info(line.into_string());
            return Task::none();
        }
        let world = self.pointer_world_mm();
        if !drag.armed {
            // Released before a move over the sheet armed it: read it now and
            // place it when it lands.
            self.cancel_placement_session();
            // Noted first: a read refused at once takes the drop back.
            let epoch = self.interaction_state.placement_epoch;
            self.ui_state.snippets.pending_drop = Some((epoch, world));
            let Some((_, task)) = self.read_snippet_for_cursor(drag.file) else {
                self.ui_state.snippets.pending_drop = None;
                return Task::none();
            };
            return task;
        }
        // Arming cleared any other session, so one on the cursor is this
        // snippet. Without one the read is still running, under the epoch
        // it was issued at: place it when it lands.
        if self.interaction_state.placement.is_some() {
            return self.place_snippet_ghost_at(world);
        }
        let epoch = self.interaction_state.placement_epoch;
        self.ui_state.snippets.pending_drop = Some((epoch, world));
        Task::none()
    }

    /// A design block read for `epoch` landed (and, when still current, is
    /// on the cursor): a card dropped while it was read is placed now.
    pub(crate) fn place_dropped_snippet(&mut self, epoch: u64) -> Task<Message> {
        let Some((wanted, world)) = self.ui_state.snippets.pending_drop else {
            return Task::none();
        };
        if wanted != epoch {
            return Task::none();
        }
        self.ui_state.snippets.pending_drop = None;
        let armed_now = self.interaction_state.placement_epoch == epoch + 1
            && self.interaction_state.placement.is_some();
        if !armed_now {
            return Task::none();
        }
        self.place_snippet_ghost_at(world)
    }

    /// Esc mid-drag drops nothing. Whether a drag was in flight.
    pub(crate) fn cancel_snippet_drag(&mut self) -> bool {
        let Some(drag) = self.ui_state.snippets.drag.take() else {
            return false;
        };
        self.ui_state.snippets.pending_drop = None;
        if drag.armed {
            self.cancel_placement_session();
        }
        self.refresh_snippets_view();
        true
    }

    /// The content on the cursor placed with its anchor at `world` (snapped)
    /// as one undo step; the tool ends.
    fn place_snippet_ghost_at(&mut self, (x, y): (f64, f64)) -> Task<Message> {
        let (x, y) = self.snap_to_grid(x, y);
        let task = self.handle_placement_click(x, y);
        self.cancel_placement_session();
        task
    }

    /// Whether the pointer is on the main window's canvas and that canvas
    /// shows a schematic sheet.
    fn pointer_over_main_schematic(&self) -> bool {
        let in_main = self
            .interaction_state
            .pointer_window
            .is_none_or(|window| self.overlay_owner(window).is_none());
        let (x, y) = self.interaction_state.last_mouse_pos;
        in_main
            && self.has_active_schematic()
            && self.canvas_bounds().contains(iced::Point::new(x, y))
    }

    /// The pointer in world mm, through the live camera.
    fn pointer_world_mm(&self) -> (f64, f64) {
        let (x, y) = self.interaction_state.last_mouse_pos;
        let bounds = self.canvas_bounds();
        let at = self
            .interaction_state
            .active_canvas()
            .screen_to_world(iced::Point::new(x - bounds.x, y - bounds.y));
        (f64::from(at.x), f64::from(at.y))
    }
}
