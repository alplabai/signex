//! ADR-0008 D7 (SS-0b part 5, #3720): admission's decisions in the
//! project's admission journal. Every decision for an agent is a line, an
//! Allow too; a decision that does not allow is a line for any subject; the
//! person's Allow is not, its rule goes on the undo step instead.

use serde_json::{Value, json};

use super::{Input, app_in, ask_with_task, line};
use crate::app::Signex;
use crate::app::agent::journal::{AdmissionEntry, Journal, Report, read_journal};
use crate::app::command::{CommandArgs, CommandRequest, RequestOutcome, RequestSurface};
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;

struct Fixture {
    dir: tempfile::TempDir,
    app: Signex,
    driver: TaskDriver,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    app.agent.journals_on = true;
    Fixture {
        dir,
        app,
        driver: TaskDriver::new(),
    }
}

impl Fixture {
    fn doc(&self, file: &str) -> String {
        self.dir.path().join(file).display().to_string()
    }

    /// Run a socket request from process 4242 and drive what it left.
    fn ask(&mut self, id: &str, args: Value) -> Value {
        let text = line(&self.app, id, args);
        let (reply, task) = ask_with_task(&mut self.app, Input::Line(text));
        self.driver.settle(&mut self.app, task).unwrap();
        reply
    }

    /// Run `id` on the request path from `surface` for `subject`, and drive
    /// what it left.
    fn request(&mut self, surface: RequestSurface, id: &str, operands: &[&str]) -> RequestOutcome {
        let command = AppCommandId::new(id).expect("a valid id");
        let args = CommandArgs::parse_operands(&command, operands).expect("operands");
        let subject = match surface {
            RequestSurface::Gui { .. } => self.app.window_subject(),
            _ => self.app.agent_subject(),
        };
        let request = CommandRequest::new(command, args);
        let (outcome, task) = self.app.run_command_request(surface, subject, request);
        self.driver.settle(&mut self.app, task).unwrap();
        outcome
    }

    fn admission(&self) -> Report<AdmissionEntry> {
        let path = self
            .dir
            .path()
            .join(".signex")
            .join(Journal::Admission.file_name());
        read_journal(&path).unwrap()
    }

    /// Each line's command, verdict and rule.
    fn decisions(&self) -> Vec<(String, String, String)> {
        (self.admission().entries.into_iter())
            .map(|entry| (entry.command, entry.verdict, entry.rule))
            .collect()
    }
}

fn decision(command: &str, verdict: &str, rule: &str) -> (String, String, String) {
    (command.to_string(), verdict.to_string(), rule.to_string())
}

/// A socket read is decided at its gate, which meets the mode, and again on
/// the request path: two Allows, both journaled with the agent's process.
#[test]
fn an_agents_read_is_journaled_at_its_gate_and_on_the_request_path() {
    let mut f = fixture();
    let doc = f.doc("b.snxsch");

    let reply = f.ask("read_document", json!({"document": doc}));

    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(
        f.decisions(),
        [
            decision("read_document", "allow", "mode-allows"),
            decision("read_document", "allow", "ceiling-holds"),
        ]
    );
    let entries = f.admission().entries;
    assert!(entries.iter().all(|entry| entry.subject == "agent"));
    assert!(entries.iter().all(|entry| entry.pid == Some(4242)));
    assert!(entries.iter().all(|entry| entry.v == 1));
}

/// Each edit of a list is decided on its own, and each decision is a line.
#[test]
fn each_edit_of_a_list_is_a_line_of_its_own() {
    let mut f = fixture();
    let doc = f.doc("b.snxsch");
    let revision = f.app.document_state.engines[&f.dir.path().join("b.snxsch")].revision();

    let reply = f.ask(
        "apply_edits",
        json!({"document": doc, "expect_revision": revision.to_string(), "edits": [
            {"id": "place_junction", "args": {"at": [20, 20]}},
            {"id": "place_junction", "args": {"at": [30, 30]}},
        ]}),
    );

    assert_eq!(reply["status"], "answered", "{reply}");
    let edits: Vec<_> = (f.decisions().into_iter())
        .filter(|(command, ..)| command == "place_junction")
        .collect();
    assert_eq!(
        edits,
        [
            decision("place_junction", "allow", "ceiling-holds"),
            decision("place_junction", "allow", "ceiling-holds"),
        ]
    );
}

/// A refusal is journaled with the rule that refused, and nothing runs.
#[test]
fn an_agents_refused_request_is_a_deny_line_with_its_rule() {
    let mut f = fixture();
    f.app.document_state.admission.forget_membership();
    let doc = f.doc("b.snxsch");

    let reply = f.ask("read_document", json!({"document": doc}));

    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(
        f.decisions(),
        [decision("read_document", "deny", "no-ceiling")]
    );
}

/// The person's Allow writes nothing (its rule is on the undo step); the
/// person's refusal is a line.
#[test]
fn the_persons_allow_is_not_journaled_and_the_persons_refusal_is() {
    let mut f = fixture();
    let window = RequestSurface::Gui { window: None };

    assert_eq!(f.request(window, "select_all", &[]), RequestOutcome::ran());
    assert!(
        !f.dir.path().join(".signex").exists(),
        "the person's Allow wrote a journal"
    );

    f.app.document_state.admission.forget_membership();
    let refused = f.request(window, "select_all", &[]);
    assert!(
        matches!(refused, RequestOutcome::Refused { .. }),
        "{refused:?}"
    );
    let entries = f.admission().entries;
    assert_eq!(
        f.decisions(),
        [decision("select_all", "deny", "no-ceiling")]
    );
    assert_eq!(entries[0].subject, "person");
    assert_eq!((entries[0].pid, entries[0].client.as_deref()), (None, None));
}

/// A headless run's request is journaled with this process and the run's
/// name, once the request's own task runs.
#[test]
fn a_headless_request_is_journaled_with_this_process_and_the_runs_name() {
    let mut f = fixture();
    f.app.agent.run_client = Some("signex-cli".to_string());

    f.request(RequestSurface::Headless, "select_all", &[]);

    let entries = f.admission().entries;
    assert_eq!(
        f.decisions(),
        [decision("select_all", "allow", "ceiling-holds")]
    );
    assert_eq!(entries[0].pid, Some(std::process::id()));
    assert_eq!(entries[0].client.as_deref(), Some("signex-cli"));
    assert_eq!(f.app.agent.admission_journal.outstanding(), 0);
}

/// Journaling off (a headless run without `--save`): nothing is written.
#[test]
fn with_journaling_off_no_decision_is_written() {
    let mut f = fixture();
    f.app.agent.journals_on = false;
    let doc = f.doc("b.snxsch");

    f.ask("read_document", json!({"document": doc}));

    assert!(!f.dir.path().join(".signex").exists());
}
