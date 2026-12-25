//! ADR-0008 D7 (SS-0b part 5, #3720): admission's decisions in the
//! project's admission journal. Every decision for an agent is a line, an
//! Allow too; a decision that does not allow is a line for any subject; the
//! person's Allow is not, its rule goes on the undo step instead.

use serde_json::{Value, json};

use super::{AgentMsg, Input, app_in, ask_with_task, line};
use crate::app::agent::journal::tests_support::sink_read;
use crate::app::agent::journal::{AdmissionEntry, Journal, Report};
use crate::app::command::{CommandArgs, CommandRequest, RequestOutcome, RequestSurface};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;

pub(super) struct Fixture {
    pub(super) dir: tempfile::TempDir,
    pub(super) app: Signex,
    pub(super) driver: TaskDriver,
}

pub(super) fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    crate::app::agent::journal::tests_support::journals_on(&mut app);
    Fixture {
        dir,
        app,
        driver: TaskDriver::new(),
    }
}

impl Fixture {
    pub(super) fn doc(&self, file: &str) -> String {
        self.dir.path().join(file).display().to_string()
    }

    /// Run a socket request from process 4242 and drive what it left.
    pub(super) fn ask(&mut self, id: &str, args: Value) -> Value {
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

    pub(super) fn admission(&self) -> Report<AdmissionEntry> {
        admission_at(self.dir.path()).expect("an admission journal")
    }

    /// Each line's command, verdict and rule.
    pub(super) fn decisions(&self) -> Vec<(String, String, String)> {
        (self.admission().entries.into_iter())
            .map(|entry| (entry.command, entry.verdict, entry.rule))
            .collect()
    }
}

/// The admission journal of the project in `dir`, if it has one.
fn admission_at(dir: &std::path::Path) -> Option<Report<AdmissionEntry>> {
    let path = dir.join(".signex").join(Journal::Admission.file_name());
    path.exists().then(|| sink_read(&path).unwrap())
}

pub(super) fn decision(command: &str, verdict: &str, rule: &str) -> (String, String, String) {
    (command.to_string(), verdict.to_string(), rule.to_string())
}

/// A second project, Q, open beside the fixture's P, in a folder of its own.
fn open_project_q(f: &mut Fixture) -> tempfile::TempDir {
    let other = tempfile::tempdir().unwrap();
    let mut q = f.app.document_state.projects[0].clone();
    q.id = f.app.document_state.mint_project_id();
    q.path = other.path().join("Q.snxprj");
    q.data.name = "Q".into();
    q.data.dir = other.path().to_string_lossy().into_owned();
    q.data.document_id = Some(signex_types::document_id::DocumentId::new());
    q.data.sheets = Vec::new();
    q.data.schematic_root = None;
    f.app.document_state.projects.push(q);
    other
}

/// Item 2 of the #3809 review: every line of a request that names a document
/// goes to that document's project; another open project gets nothing.
#[test]
fn a_request_naming_a_document_of_one_project_writes_to_that_project_only() {
    let mut f = fixture();
    let q = open_project_q(&mut f);
    let doc = f.doc("b.snxsch");

    let reply = f.ask("read_document", json!({"document": doc}));

    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(f.decisions().len(), 2, "the gate's and the request path's");
    let leaked = admission_at(q.path()).map(|report| report.entries.len());
    assert_eq!(leaked, None, "project Q got lines of a read on P");
    assert!(!q.path().join(".signex").exists());
}

/// The "Agent journal:" lines Messages got since `mark` for `f`'s project.
/// The diagnostics ring is shared by every test thread (#2227): only this
/// project's folder, a temporary name of its own, counts.
fn journal_warnings(f: &Fixture, mark: Option<u64>) -> usize {
    let folder = f.dir.path().file_name().unwrap().to_string_lossy();
    (crate::diagnostics::entries_since(mark).entries.iter())
        .filter(|e| e.message.starts_with("Agent journal:") && e.message.contains(&*folder))
        .count()
}

/// Item 9 of the #3809 review: an admission journal that cannot be written
/// is said in Messages once, not at every agent request, until it writes
/// again. A read's two lines fail alike in one write: one line says it.
#[test]
fn an_unwritable_admission_journal_is_said_once_until_it_writes_again() {
    let mut f = fixture();
    let signex = f.dir.path().join(".signex");
    std::fs::write(&signex, "in the way").unwrap();
    let doc = f.doc("b.snxsch");

    let mark = crate::diagnostics::newest_entry_id();
    f.ask("read_document", json!({"document": doc}));
    assert_eq!(journal_warnings(&f, mark), 1, "the failure is said once");
    for _ in 0..4 {
        f.ask("read_document", json!({"document": doc}));
    }
    let more = journal_warnings(&f, mark);
    assert_eq!(more, 1, "four more reads said it again");

    std::fs::remove_file(&signex).unwrap();
    f.ask("read_document", json!({"document": doc}));
    assert!(f.admission().entries.len() >= 2, "it writes again");
    std::fs::remove_dir_all(&signex).unwrap();
    std::fs::write(&signex, "in the way").unwrap();
    let mark = crate::diagnostics::newest_entry_id();
    f.ask("read_document", json!({"document": doc}));
    f.ask("read_document", json!({"document": doc}));
    let again = journal_warnings(&f, mark);
    assert_eq!(again, 1, "said again, once, after it wrote");
}

/// The edit and access journals say each failed write, as before: the
/// once-per-project rule is the admission journal's alone (#3809 review).
#[test]
fn an_unwritable_access_journal_is_said_at_every_write() {
    let mut f = fixture();
    std::fs::write(f.dir.path().join(".signex"), "in the way").unwrap();

    let mark = crate::diagnostics::newest_entry_id();
    for pid in [4301, 4302] {
        let task = f.app.update(refused(pid));
        f.driver.settle(&mut f.app, task).unwrap();
    }

    assert_eq!(journal_warnings(&f, mark), 2, "two access lines, two said");
}

/// Two access lines of one write that fail alike are two Messages lines: the
/// edit and access journals do not dedup (#3809 review).
#[test]
fn an_access_journal_says_each_failed_line_of_one_write() {
    let mut f = fixture();
    std::fs::write(f.dir.path().join(".signex"), "in the way").unwrap();

    let mark = crate::diagnostics::newest_entry_id();
    // The first line's write is held, so the next two wait and go in one.
    let first = f.app.update(refused(4301));
    for pid in [4302, 4303] {
        let waits = f.app.update(refused(pid));
        f.driver.settle(&mut f.app, waits).unwrap();
    }
    f.driver.settle(&mut f.app, first).unwrap();

    let said = journal_warnings(&f, mark);
    assert_eq!(said, 3, "a write of two lines said one");
}

/// A refused peer, which writes one access line.
fn refused(pid: u32) -> Message {
    let reason = "a test".to_string();
    Message::Agent(AgentMsg::PeerRefused {
        pid: Some(pid),
        reason,
    })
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
