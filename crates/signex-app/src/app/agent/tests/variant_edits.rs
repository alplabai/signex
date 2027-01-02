//! A part edit of the Variant Manager that waits for a closed sheet, over the
//! socket: it meets `if_revision` again when it runs, and one request is one
//! reply and one journal line.

use serde_json::{Value, json};
use signex_types::schematic::{Point, SchematicSheet, Symbol};

use super::{Pending, app_in, call_pending, settle_pending};

use crate::app::agent::journal::tests_support::{journals_on, sink_read};
use crate::app::agent::journal::{EditEntry, Journal, Report};
use crate::app::agent::{AgentCall, AgentMsg, AgentReply, Input};
use crate::app::diff_pair_classes::list::tests::save;
use crate::app::{Message, Signex};

const FIT: &str = "project_set_variant_fit";

/// The fixture with the variant Lite and R5 on `power.snxsch`, which its
/// sheets place and which is not open.
fn app_with_closed_part(dir: &std::path::Path) -> Signex {
    let mut app = app_in(dir);
    app.document_state.projects[0].data.variant_definitions = vec!["Lite".to_string()];
    let part = Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "Device:R".into(),
        reference: "R5".into(),
        value: "1k".into(),
        unit: 1,
        ..Symbol::default()
    };
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".into(),
        symbols: vec![part],
        ..SchematicSheet::default()
    };
    save(dir, "power.snxsch", sheet);
    journals_on(&mut app);
    app
}

/// The fit of `designator` set by its sheet `b.snxsch`.
fn fit_args(dir: &std::path::Path, designator: &str) -> Value {
    json!({
        "document": dir.join("b.snxsch").display().to_string(),
        "variant": "Lite",
        "designator": designator,
        "fitted": false,
    })
}

/// [`FIT`] of R5 at the revision `if_revision` of `b.snxsch`.
fn fit_at(app: &mut Signex, dir: &std::path::Path, if_revision: u64) -> Pending {
    let token = app.agent.token().expect("a token").as_str().to_string();
    let args = fit_args(dir, "R5");
    let line = json!({"token": token, "id": FIT, "args": args, "if_revision": if_revision});
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4242),
        input: Input::Line(line.to_string()),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    Pending { task, answer }
}

fn assert_waits(pending: &mut Pending) {
    assert_eq!(pending.answer.try_recv().expect("kept"), None, "it waits");
}

fn journal(dir: &std::path::Path) -> Vec<EditEntry> {
    let path = dir.join(".signex").join(Journal::Edits.file_name());
    let report: Report<EditEntry> = sink_read(&path).expect("the edit journal");
    report.entries
}

#[test]
fn a_part_edit_that_waited_is_one_reply_and_one_journal_line() {
    for (designator, outcome) in [("R5", "ran"), ("R9", "refused")] {
        let dir = tempfile::tempdir().expect("a folder");
        let mut app = app_with_closed_part(dir.path());

        let mut pending = call_pending(&mut app, FIT, fit_args(dir.path(), designator));
        assert_waits(&mut pending);
        assert!(journal(dir.path()).is_empty(), "nothing ran yet");
        let reply = settle_pending(&mut app, pending);

        assert_eq!(
            reply["status"] == "refused",
            outcome == "refused",
            "{reply}"
        );
        assert!(app.agent.waiting.is_empty() && app.agent.readings.is_empty());
        let lines = journal(dir.path());
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].command, FIT);
        assert_eq!(lines[0].outcome, outcome);
    }
}

#[test]
fn a_part_edit_that_waited_meets_its_revision_again() {
    for is_edited in [false, true] {
        let dir = tempfile::tempdir().expect("a folder");
        let mut app = app_with_closed_part(dir.path());
        let b = dir.path().join("b.snxsch");
        let started = app.document_state.engines[&b].revision();

        let mut pending = fit_at(&mut app, dir.path(), started);
        assert_waits(&mut pending);
        if is_edited {
            let junction = signex_types::schematic::Junction {
                uuid: uuid::Uuid::now_v7(),
                position: Point::new(1.0, 1.0),
                ..Default::default()
            };
            let engine = app.document_state.engines.get_mut(&b).expect("open");
            (engine.execute(signex_engine::Command::PlaceJunction { junction }))
                .expect("an edit meanwhile");
        }
        let reply = settle_pending(&mut app, pending);

        let settings = &app.document_state.projects[0].data.variant_settings;
        assert_eq!(settings.is_empty(), is_edited, "{reply}");
        assert_eq!(reply["status"] == "refused", is_edited, "{reply}");
        if is_edited {
            let why = reply["reason"].as_str().unwrap_or_default();
            let changed = format!("changed since revision {started}");
            assert!(why.contains(&changed), "{why}");
        }
    }
}
