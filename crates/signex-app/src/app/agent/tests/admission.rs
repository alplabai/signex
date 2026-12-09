//! ADR-0008 D6 (SS-0b part 1, #3720): on the agent socket too, a core with no
//! ceiling refuses a request with `no-ceiling` and nothing runs; the fixture,
//! booted with `unrestricted()`, runs the same request.

use serde_json::{Value, json};

use super::{app_at_work, call, path, revision};

fn color_b() -> Value {
    json!({"document": path("b.snxsch").display().to_string(), "at": [5, 0], "color": "#336699"})
}

#[test]
fn an_agent_request_to_a_core_with_no_ceiling_is_refused_with_no_ceiling() {
    let mut app = app_at_work();
    app.document_state.admission.forget_membership();
    let before = revision(&app, "b.snxsch");
    let refused = call(&mut app, "color_net", color_b());
    assert_eq!(refused["status"], "refused", "{refused}");
    let reason = refused["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("no-ceiling"), "{reason}");
    assert_eq!(refused["changed"], json!([]), "nothing ran");
    assert_eq!(revision(&app, "b.snxsch"), before);
}

#[test]
fn the_same_request_runs_on_a_core_booted_with_the_unrestricted_ceiling() {
    let mut app = app_at_work();
    let ran = call(&mut app, "color_net", color_b());
    assert_eq!(ran["status"], "ran", "{ran}");
}
