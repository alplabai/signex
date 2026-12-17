//! #2737 (Caner, 2026-12-06): an agent's edit of a sheet shown as a
//! channel tab is refused, as the window's own edits are (#1279), with the
//! same wording; on Editor the same edit runs. A view the sheet no longer
//! has (its Repeat removed, its parent closed) refuses nothing.

use serde_json::json;

use super::{app_at_work, call, path};
use crate::app::Signex;
use crate::app::compiled_design::channel_view_tests::{place_as_repeat, remove_repeat};

fn net_colors(app: &Signex, file: &str) -> usize {
    app.document_state.engines[&path(file)]
        .document()
        .net_colors
        .len()
}

fn color(app: &mut Signex, file: &str) -> serde_json::Value {
    let doc = path(file).display().to_string();
    call(
        app,
        "color_net",
        json!({"document": doc, "at": [5, 0], "color": "#336699"}),
    )
}

#[test]
fn an_agent_edit_of_a_channel_view_is_refused_and_runs_on_editor() {
    let mut app = app_at_work();
    place_as_repeat(&mut app, &path("b.snxsch"));
    app.set_shown_channel(path("b.snxsch"), Some(1));
    let revision = app.document_state.engines[&path("b.snxsch")].revision();

    let refused = color(&mut app, "b.snxsch");
    assert_eq!(refused["status"], "refused", "{refused}");
    let reason = refused["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("is a compiled view"), "{refused}");
    assert_eq!(net_colors(&app, "b.snxsch"), 0, "nothing ran");
    assert_eq!(
        app.document_state.engines[&path("b.snxsch")].revision(),
        revision,
        "the sheet is unchanged"
    );

    app.set_shown_channel(path("b.snxsch"), None);
    let ran = color(&mut app, "b.snxsch");
    assert_eq!(ran["status"], "ran", "{ran}");
    assert!(net_colors(&app, "b.snxsch") > 0);
}

/// The view's Repeat was removed: the sheet has no channels and no strip,
/// so the edit runs.
#[test]
fn an_agent_edit_runs_once_the_repeat_is_removed() {
    let mut app = app_at_work();
    let parent = place_as_repeat(&mut app, &path("b.snxsch"));
    app.set_shown_channel(path("b.snxsch"), Some(1));
    remove_repeat(&mut app, &parent);
    let ran = color(&mut app, "b.snxsch");
    assert_eq!(ran["status"], "ran", "{ran}");
    assert!(net_colors(&app, "b.snxsch") > 0);
}

/// The view's parent sheet was closed: no open sheet places it as a
/// Repeat, so the edit runs.
#[test]
fn an_agent_edit_runs_once_the_parent_sheet_is_closed() {
    let mut app = app_at_work();
    let parent = place_as_repeat(&mut app, &path("b.snxsch"));
    app.set_shown_channel(path("b.snxsch"), Some(2));
    app.document_state.engines.remove(&parent);
    let ran = color(&mut app, "b.snxsch");
    assert_eq!(ran["status"], "ran", "{ran}");
    assert!(net_colors(&app, "b.snxsch") > 0);
}
