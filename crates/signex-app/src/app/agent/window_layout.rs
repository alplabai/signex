//! The window-layout commands on the agent channel (#2249, #2470): Tile
//! Horizontally, Tile Vertically, Untile, Fit (`zoom_to_fit`), the dock's
//! `set_dock_panel` and the panes of mockup row 207 (Tile Grid, Split Right,
//! Split Down, Open Second View, Move Tab to Other Pane, Close Pane, Sync
//! Zoom with Other Pane, Equal Pane Sizes), open to agents by the
//! maintainer's rule that everything is AI-controllable. They name no
//! document, run the same handler as the menu row (the operand handler for
//! the dock) and answer with what they left. `view_rotate` (#2550) names the
//! board whose view turns, in the window that shows it, and answers its
//! angle. See `docs/AGENT_SOCKET.md`, "Allowlist".

use iced::Task;
use serde_json::{Value, json};

use crate::app::command::enablement::disabled_reason;
use crate::app::command::{CommandArgs, CommandOutcome, run_operands};
use crate::app::core::ports::admission::RunRight;
use crate::app::handlers::document_panes::refusal_line;
use crate::app::{DocumentKey, Message, Signex, TileLayout};
use crate::document_panes::{DropEdge, SplitRefusal};
use crate::keymap::AppCommandId;

/// The split commands: where the new pane goes and whether it is a second
/// view.
fn pane_split(command: &str) -> Option<(DropEdge, bool)> {
    match command {
        "split_pane_right" => Some((DropEdge::Right, false)),
        "split_pane_down" => Some((DropEdge::Bottom, false)),
        "open_second_view" => Some((DropEdge::Right, true)),
        _ => None,
    }
}

/// The token a reply names `layout` by.
fn layout_key(layout: TileLayout) -> &'static str {
    match layout {
        TileLayout::Stacked => "stacked",
        TileLayout::SideBySide => "side_by_side",
        TileLayout::Grid => "grid",
    }
}

impl Signex {
    /// Run the window-layout `command` as its menu row does, refused with
    /// the row's reason when it is greyed, or with the pane's reason when a
    /// pane command cannot act. The agent runner of `run_command_request`
    /// calls it (#2495, "One request path").
    pub(crate) fn run_agent_window_layout(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        right: RunRight,
    ) -> (CommandOutcome, Task<Message>) {
        run_agent_window_layout(self, command, args, right)
    }

    /// What Fit framed: the main window's active document, by id and name
    /// when it belongs to an open project, as a tiled pane is named.
    fn view_json(&self) -> Value {
        view_json(self)
    }

    /// The handler of window-layout `command`, as its menu row runs it.
    fn run_window_layout_command(&mut self, command: &str) -> Result<Task<Message>, SplitRefusal> {
        run_window_layout_command(self, command)
    }

    /// The main window's layout: `tiled`, the `layout` (`stacked`,
    /// `side_by_side`, `grid` or null), while tiled the pane sizes after a
    /// splitter drag (`shares`, null when equal), and the panes in order. A pane names its
    /// document by id and name when it belongs to an open project, as the
    /// queries do; another pane says only whether it is focused. Each pane
    /// lists the names of its tabs and its zoom in percent (null for a pane
    /// that shows no sheet or board). A second view names its document in
    /// both panes; one of them is focused.
    fn window_layout_json(&self) -> Value {
        window_layout_json(self)
    }
}

fn run_agent_window_layout(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    right: RunRight,
) -> (CommandOutcome, Task<Message>) {
    // A greyed row's refusal is the command's own, not an access event.
    app.agent.reached_handler = true;
    // It names its board (#2550): the window that shows it turns, whatever
    // the main window shows, so the main window's greyed row is not its
    // gate.
    if super::allow::names_its_view(command) {
        return run_operands(app, right, command, args);
    }
    let context = app.command_context(None);
    if let Some(reason) = disabled_reason(app.commands.catalog(), command, &context) {
        let outcome = CommandOutcome::Disabled {
            reason: reason.into(),
        };
        return (outcome, Task::none());
    }
    let task = match command.as_str() {
        "set_dock_panel" => {
            return crate::app::handlers::dock::panel_command::set_dock_panel(app, args);
        }
        "zoom_to_fit" => app.update(Message::CanvasEvent(crate::canvas::CanvasEvent::FitAll)),
        other => match app.run_window_layout_command(other) {
            Ok(task) => task,
            Err(why) => {
                let outcome = CommandOutcome::Disabled {
                    reason: refusal_line(why).into(),
                };
                return (outcome, Task::none());
            }
        },
    };
    app.agent.serving = true;
    let answer = if command.as_str() == "zoom_to_fit" {
        app.view_json()
    } else {
        app.window_layout_json()
    };
    app.agent.serving = false;
    (CommandOutcome::Answered(answer), task)
}

fn view_json(app: &Signex) -> Value {
    let key = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .and_then(DocumentKey::of);
    let entries = app.document_entries();
    let entry = entries
        .iter()
        .find(|entry| key.is_some() && entry.key == key);
    json!({
        "fitted": {
            "document": entry.and_then(|e| e.id).map(|id| id.to_string()),
            "name": entry.map(|e| e.name.clone()),
        }
    })
}

fn run_window_layout_command(
    app: &mut Signex,
    command: &str,
) -> Result<Task<Message>, SplitRefusal> {
    if let Some((edge, second_view)) = pane_split(command) {
        let tab = app.document_state.active_tab;
        return app.split_and_keep(tab, edge, second_view);
    }
    match command {
        "tile_windows_horizontally" => Ok(app.tile(TileLayout::Stacked)),
        "tile_windows_vertically" => Ok(app.tile(TileLayout::SideBySide)),
        "tile_windows_grid" => Ok(app.tile(TileLayout::Grid)),
        "move_tab_to_other_pane" => app.move_tab_to_other_pane(),
        "close_pane" => app.close_focused_pane(),
        "sync_pane_zoom" => app.sync_pane_zoom(),
        "equalize_panes" => app.equalize_panes(),
        _ => Ok(app.untile_documents()),
    }
}

fn window_layout_json(app: &Signex) -> Value {
    let Some(view) = app.tiled_pane_view() else {
        return json!({ "tiled": false, "layout": null, "panes": [] });
    };
    let entries = app.document_entries();
    let name_of = |index: usize| {
        let key = app.document_state.tabs.get(index).and_then(DocumentKey::of);
        entries
            .iter()
            .find(|entry| key.is_some() && entry.key == key)
    };
    let lists = app.pane_tab_lists();
    let panes: Vec<Value> = view
        .tabs
        .iter()
        .enumerate()
        .map(|(n, &index)| {
            let entry = name_of(index);
            let tabs: Vec<Value> = lists
                .get(n)
                .map(|tabs| {
                    tabs.iter()
                        .map(|&tab| json!(name_of(tab).map(|e| e.name.clone())))
                        .collect()
                })
                .unwrap_or_default();
            json!({
                "focused": n == view.focused,
                "document": entry.and_then(|e| e.id).map(|id| id.to_string()),
                "name": entry.map(|e| e.name.clone()),
                "tabs": tabs,
                "zoom": app.pane_zoom_percent(&view, n),
            })
        })
        .collect();
    let shares = app.pane_shares_for(&view);
    json!({
        "tiled": true,
        "layout": layout_key(view.layout),
        "shares": (!shares.is_empty()).then(|| shares.to_vec()),
        "panes": panes,
    })
}
