//! `Signex::subscription` — keyboard / window / tick event wiring.

use super::super::window_subscriptions;
use super::*;
use iced::Subscription;

impl Signex {
    pub fn subscription(&self) -> Subscription<Message> {
        // The app is modal while a branch switch's checkout runs (#3076).
        if self.interaction_state.branch_checkout.is_some() {
            return window_subscriptions::during_checkout(self.agent_listener_subscription());
        }
        // A pure transport, nothing more (#557 phase 1). It filters and
        // forwards; which app-level consumer owns the key is decided in
        // `app/dispatch/input.rs` against live state.
        //
        // `keyboard::listen()` cannot be the source: it drops the window
        // id, because its filter matches `subscription::Event::Interaction
        // { .. }` and the `..` swallows `window`
        // (`iced_futures-0.14.0/src/keyboard.rs`). `event::listen_with`
        // hands the id to its filter (`iced_futures-0.14.0/src/event.rs:26`);
        // the predicate here is otherwise the one `keyboard::listen()`
        // applies — keyboard events, `Status::Ignored`.
        //
        // No `.with(...)` and no `.map(...)`: the message is built in the
        // filter itself. That matters twice over. `listen_with` takes a
        // plain `fn`, and this closure captures nothing, so it coerces.
        // And `Subscription::with` folds its value into the subscription's
        // IDENTITY hash — the old `KeyContext` meant every command-palette
        // / recorder / shortcuts open-close tore down and respawned the
        // keyboard stream. This subscription's identity is now constant
        // for the process lifetime.
        let kbd = iced::event::listen_with(|event, status, window| {
            crate::app::dispatch::input::forwarded_key(event, status, window)
        });

        // Mouse events for drag-to-resize/floating-drag.
        // Dragging subscribes to cursor moves directly; the idle branch
        // below still forwards CursorMoved (to keep `last_mouse_pos`
        // fresh) but drops everything else it does not need.
        let drag_active = self.is_pointer_drag_active();
        let modal_drag_active = self.ui_state.modal_dragging.is_some();
        let mouse_sub = if modal_drag_active {
            // Modal drag takes priority — release ends the modal drag
            // specifically (not the generic DragEnd).
            iced::event::listen_with(modal_drag_mouse)
        } else if self.ui_state.tab_dragging.is_some() {
            // A document tab over the canvas, which takes the moves and the
            // release (mockup row 207): `drag_events::tab_drag_events`.
            iced::event::listen_with(super::super::drag_events::tab_drag_events)
        } else if drag_active {
            iced::event::listen_with(super::super::drag_events::drag_events)
        } else {
            // Always track the cursor so `last_mouse_pos` is fresh when the
            // user starts a modal drag — otherwise the first delta is huge
            // and the dialog jumps. DragMove is a no-op when no drag is
            // active (it just updates last_mouse_pos).
            iced::event::listen_with(idle_mouse)
        };
        // Window-close events from winit: routed so Phase 2/3 can drop
        // detached-modal / undocked-tab entries from ui_state.windows.
        let window_close = iced::window::close_events()
            .map(|id| Message::Window(WindowMsg::SecondaryWindowClosed(id)));
        // OS close requests (native close button, Alt+F4, taskbar close).
        // These only reach the app because every window is opened with
        // `exit_on_close_request: false`; otherwise winit closes the window
        // itself. The main window goes through the unsaved-changes guard,
        // any other window closes.
        let window_close_request = iced::window::close_requests()
            .map(|id| Message::Window(WindowMsg::WindowCloseRequested(id)));
        // Window-resize subscription. `iced::event::listen()`'s
        // Window::Resized event doesn't fire on the very first frame —
        // subscribing to `window::resize_events()` directly gets the
        // initial physical size so dropdowns position correctly without
        // a manual resize.
        // Fire a WindowResizedFor for every OS resize event, carrying
        // the window id so the dispatcher can ignore resizes of
        // detached modal / undocked-tab windows. A plain WindowResized
        // without the id would clobber `ui_state.window_size` with
        // e.g. the 420x240 size of the Move dialog, which then shifts
        // the Active-Bar dropdowns on the main window.
        let window_resize = iced::window::resize_events().map(|(id, size)| {
            Message::Window(WindowMsg::WindowResizedFor(id, size.width, size.height))
        });

        // A window's OS scale changed (moved to another screen, or the
        // system setting changed): every window, with its id (#1887).
        let window_rescale = iced::window::events().filter_map(|(id, event)| match event {
            iced::window::Event::Moved(_) => Some(Message::Window(WindowMsg::WindowMoved(id))),
            iced::window::Event::Rescaled(scale) => {
                Some(Message::Window(WindowMsg::WindowScaleChanged(id, scale)))
            }
            _ => None,
        });

        // Hover-open timer for the right-click context-menu submenus.
        // Active while ANY menu that owns submenus is open — canvas
        // right-click, project-tree right-click, document-tab
        // right-click, or a layout panel row's (#3705). The dispatcher
        // checks `pending_submenu`'s elapsed time on each tick.
        let any_menu_open = self.interaction_state.context_menu.is_some()
            || self.interaction_state.project_tree_context_menu.is_some()
            || self.interaction_state.tab_context_menu.is_some()
            || self.ui_state.schematic_layout.row_menu.is_some();
        let hover_tick = window_subscriptions::submenu_hover_tick(any_menu_open);

        // Hover-tooltip wake tick. The tooltip overlay only shows
        // after the cursor has dwelled on a placed symbol for 250 ms
        // — without a periodic re-render, the view layer would never
        // notice the threshold crossing once the cursor stopped
        // moving (no mouse events → no redraw). This fires until the
        // user moves off the symbol; once the tooltip is up, normal
        // CursorMoved events keep it tracking the cursor.
        let symbol_hover_active = self.interaction_state.hover_symbol_uuid.is_some()
            && self
                .interaction_state
                .hover_started_at
                .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(900));
        let hover_tooltip_tick = if symbol_hover_active {
            iced::time::every(std::time::Duration::from_millis(80)).map(|_| Message::noop())
        } else {
            Subscription::none()
        };

        // Net hover dwell (#1270): ticks only while a candidate waits for its
        // dwell to pass, so an idle or hover-off session costs nothing.
        let net_hover_tick = if self.document_view.net_nav.hover.needs_ticks() {
            iced::time::every(std::time::Duration::from_millis(100))
                .map(|_| Message::Ui(UiMsg::NetNav(NetNavMsg::HoverDwellTicked)))
        } else {
            Subscription::none()
        };

        // External `.snxlib` edits (#531): a slow timer whose handler stats
        // the mounted files off-thread; `view` only reads the caches.
        let library_poll = crate::library::external_poll::subscription(
            &self.library,
            // Open documents are polled on the same tick (#1877).
            self.document_state.project_fs.is_watching() || !self.document_state.tabs.is_empty(),
        )
        .map(Message::Library);

        // Edit locks of rows open from a library server stay alive (#3425);
        // no timer while none is held.
        let row_lock_tick =
            crate::library::edit_locks::tick::subscription(&self.library).map(Message::Library);

        // Opt-in autosave timer (#104); empty while the preference is off.
        let autosave_tick = crate::autosave::subscription(
            self.ui_state.autosave_enabled,
            self.document_state.autosave.has_owed_moves(),
        )
        .map(Message::Autosave);

        // #1378 - a pending chord is abandoned by a pointer press or a focus
        // change, and a waiting one fires on timeout. Both subscriptions
        // exist only while there is something to watch, so idle costs
        // nothing; `.with(generation)` gives each wait its own timer.
        let chord_cancel = if self.ui_state.keymap_pending_sequence.is_empty() {
            Subscription::none()
        } else {
            iced::event::listen_with(|event, _status, _window| {
                crate::app::dispatch::chord::chord_cancelling_event(&event)
                    .then(|| Message::Ui(UiMsg::KeymapChordCancelled))
            })
        };
        let chord_timeout = match self.ui_state.keymap_chord_wait {
            Some(wait) => iced::time::every(crate::app::dispatch::chord::CHORD_TIMEOUT)
                .with(wait.generation)
                .map(|(generation, _)| Message::Ui(UiMsg::KeymapChordTimedOut { generation })),
            None => Subscription::none(),
        };

        // The agent listener (#1924): none while "Allow agent connections" is off.
        let agent_listener = self.agent_listener_subscription();

        Subscription::batch([
            agent_listener,
            // The agent connections confirm's answer guard (#4039).
            self.agent_connections_ask_guard_subscription(),
            window_subscriptions::window_focus(),
            window_subscriptions::native_menu_failures(),
            window_subscriptions::quit_requests(),
            window_subscriptions::file_drops(),
            window_subscriptions::net_color_chooser_presses(
                self.ui_state.net_color_palette.chooser.is_some(),
            ),
            window_subscriptions::held_escape_end(
                self.interaction_state.annotation_tool.is_resume_esc_held,
            ),
            window_subscriptions::column_resize_end(
                self.library.components_panel.table.resize.is_some(),
            ),
            window_subscriptions::table_drag_end(
                self.library.components_panel.table.drag.is_some(),
            ),
            chord_cancel,
            chord_timeout,
            // The Start screen's minute clock; none while it is off screen.
            crate::start_screen::clock_subscription(self.start_screen_shown()),
            // The board DRC counter's age (#2460); none unless a board with a
            // finished run is shown.
            self.board_clock_subscription(),
            // Step 3 of the Import Library dialog's elapsed time; none unless
            // an import is running.
            self.import_elapsed_subscription(),
            kbd,
            mouse_sub,
            window_close,
            window_close_request,
            window_resize,
            window_rescale,
            hover_tick,
            hover_tooltip_tick,
            net_hover_tick,
            // Live ERC's wait after an edit (#1288); none while nothing is owed.
            self.live_erc_subscription(),
            // A notebook block's two-second ring (#3092); none while unrung.
            self.notebook_ring_subscription(),
            // The disk poll of the closed sheets a lane scope read (#3626).
            self.timing_closed_nets_subscription(),
            library_poll,
            row_lock_tick,
            autosave_tick,
            self.edge_pan_subscription(),
            // The pointer anywhere in the main window, only while a tool is
            // armed or a drag is live (#3496).
            self.edge_pan_pointer_subscription(),
            // Frames only while the 3D view's flip turns or a screenshot waits.
            self.board_3d_subscription(),
            // None unless started with SIGNEX_BENCH_PAN_ZOOM (#2472).
            self.pan_zoom_bench_subscription(),
            // None unless started with SIGNEX_BENCH_INPUT (#3946).
            #[cfg(feature = "input-bench")]
            self.input_bench_subscription(),
            // One frame while an extension context change is owed (#3085).
            self.extension_context_subscription(),
        ])
    }
}

/// The mouse while a modal is dragged: its moves, and the release that ends
/// the drag. Like `iced::event::listen`, only events no widget captured.
/// Any other event makes no message: a message that does nothing still
/// costs an update, a view and a frame (#3968).
fn modal_drag_mouse(
    event: iced::Event,
    status: iced::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    if status == iced::event::Status::Captured {
        return None;
    }
    match event {
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Message::Ui(UiMsg::DragMove(position.x, position.y)))
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
            Some(Message::Overlay(OverlayMsg::ModalDragEnd))
        }
        // Window::Resized intentionally omitted: `window::resize_events()`
        // carries the window id, so a detached modal's resize does not
        // clobber the main window's size.
        _ => None,
    }
}

/// The mouse when nothing is dragged: its moves keep `last_mouse_pos` fresh
/// for a modal drag about to start, and a left press closes a context menu.
/// Like `iced::event::listen`, only events no widget captured. Any other
/// event makes no message (#3968).
fn idle_mouse(
    event: iced::Event,
    status: iced::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    if status == iced::event::Status::Captured {
        return None;
    }
    match event {
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Message::Ui(UiMsg::DragMove(position.x, position.y)))
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => {
            Some(Message::ContextMenu(ContextMenuMsg::Close))
        }
        // Window::Resized intentionally omitted, as in `modal_drag_mouse`.
        _ => None,
    }
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod tests;
