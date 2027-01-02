//! #4445: a query over a whole project reads its open sheets from memory and
//! its closed ones from disk. A branch switch changes the files at once and
//! the open sheets when their reload lands, so in between the two are of
//! different branches. An answer is of one branch: a query may wait or be
//! refused then, but never answer parts of both as if they were one design.

use std::path::{Path, PathBuf};

use std::time::Duration;

use iced::Task;
use serde_json::Value;
use signex_i18n::RenderTranslatable;
use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::pcb::Point;
use signex_types::project::SetupProfile;
use signex_types::schematic::{SchematicSheet, Symbol};
use signex_vcs::change::SwitchRefusal;
use uuid::Uuid;

use super::{ParkedQuery, ReadHold, SHELL_QUERIES};
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::project_git::{ProjectGitMsg, SwitchDone};
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{Message, Signex, TabKind};
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;

mod block_diagram;
mod changes;
mod checkout;
mod copies;
mod cross_references;
mod edits;
mod exports;
mod names;
mod numbering;
mod person;
mod rails;
mod replace;
mod rooms;
mod symbol_delete;
mod variants;

const OPEN: &str = "open.snxsch";
const CLOSED: &str = "closed.snxsch";
const BOARD: &str = "board.snxpcb";
const PROJECT: &str = "ProjectA.snxprj";

/// Every query that reads its project in one go, with a document it takes.
const WHOLE_READS: [(&str, &str); 14] = [
    ("board_status", BOARD),
    ("bom_lines", OPEN),
    ("check_board_against_schematic", BOARD),
    ("check_erc", OPEN),
    ("check_requirements", PROJECT),
    ("list_annotations", PROJECT),
    ("list_image_assets", OPEN),
    ("notebook_attachments", PROJECT),
    ("notebook_measurements", PROJECT),
    ("notebook_timeline", PROJECT),
    ("query_bom", PROJECT),
    ("query_cross_references", OPEN),
    ("query_footprint_assignments", PROJECT),
    ("variant_bom", PROJECT),
];

/// The part on the open sheet and the part on the closed one.
type Parts = [&'static str; 2];

/// The parts before the switch and the parts of the other branch.
const BEFORE: Parts = ["J101", "U102"];
const AFTER: Parts = ["J201", "U202"];

/// A sheet with the one part `reference`, which has the rail field `rail`.
fn sheet(id: u128, reference: &str, rail: (&str, &str)) -> SchematicSheet {
    let part = Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:U".into(),
        reference: reference.into(),
        value: reference.into(),
        unit: 1,
        fields: [(rail.0.to_string(), rail.1.to_string())]
            .into_iter()
            .collect(),
        ..Symbol::default()
    };
    SchematicSheet {
        uuid: Uuid::from_u128(id),
        paper_size: "A4".into(),
        symbols: vec![part],
        ..SchematicSheet::default()
    }
}

/// The open sheet's part supplies a rail and the closed sheet's part loads it.
fn open_sheet(parts: Parts) -> SchematicSheet {
    sheet(0xa4445, parts[0], ("Rail Supply VIN_12V", "2A"))
}

fn closed_sheet(parts: Parts) -> SchematicSheet {
    sheet(0xb4445, parts[1], ("Rail Load VIN_12V", "250mA"))
}

/// Write both sheets as the branch with `parts` has them.
fn write_branch(folder: &Path, parts: Parts) {
    write_sheet(folder, OPEN, open_sheet(parts));
    write_sheet(folder, CLOSED, closed_sheet(parts));
}

fn write_sheet(folder: &Path, name: &str, sheet: SchematicSheet) {
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(folder.join(name), text).expect("write the sheet");
}

/// A notebook with one reading and one attachment, both taken with a part of
/// each sheet of either branch: an answer names the ones the design has now.
const NOTEBOOK: &str = "+++\nformat = \"snxnbk/1\"\n+++\n#import \"@signex/notebook:0.1.0\": *\n= Bring-up\n\n#measurement(id: \"MEAS-001\", target: net(\"+3V3\"), quantity: \"ripple\", value: 41.0, unit: \"mV\", limit: (max: 30), timestamp: \"2026-10-02\", taken-with: (\"J101\": \"1\", \"U102\": \"1\", \"J201\": \"1\", \"U202\": \"1\"))\n#attachment(\"thermal.png\", taken: \"2026-10-02\", taken-with: (\"J101\": \"1\", \"U102\": \"1\", \"J201\": \"1\", \"U202\": \"1\"))\n";

/// The project of two pages, one open in a tab and one closed.
struct Scene {
    app: Signex,
    folder: PathBuf,
    _dir: tempfile::TempDir,
}

impl Scene {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        write_branch(dir.path(), BEFORE);
        Self::of(dir, &[OPEN, CLOSED], open_sheet(BEFORE))
    }

    /// The project of `pages` in `dir`, with `OPEN` open as `sheet`.
    fn of(dir: tempfile::TempDir, pages: &[&str], sheet: SchematicSheet) -> Self {
        let folder = dir.path().to_path_buf();
        let mut app = app_workspace(&folder.to_string_lossy(), pages);
        let path = folder.join(OPEN);
        open_with(&mut app.document_state, &path, sheet);
        let mut tab = crate::test_adapter::boardless_tab(OPEN, &path, TabKind::Schematic);
        tab.project_id = Some(app.document_state.projects[0].id);
        app.document_state.tabs.push(tab);
        Self {
            app,
            folder,
            _dir: dir,
        }
    }

    /// [`Self::new`] with an open board, a variant and a notebook, which some
    /// of the queries need to answer.
    fn with_board() -> Self {
        let mut scene = Self::new();
        let data = &mut scene.app.document_state.projects[0].data;
        data.pcb_file = Some(BOARD.to_string());
        data.variant_definitions = vec!["Lite".to_string()];
        let path = scene.folder.join(BOARD);
        let mut board = SetupProfile::Standard.pcb(2).new_board();
        let corners = [(0.0, 0.0), (50.0, 0.0), (50.0, 30.0), (0.0, 30.0)];
        board.outline = corners.map(|(x, y)| Point::new(x, y)).to_vec();
        let text = SnxPcb::new(board.clone()).write_string().expect("encode");
        std::fs::write(&path, text).expect("write the board");
        let notebook = scene.folder.join("notebook");
        std::fs::create_dir_all(&notebook).expect("the notebook's folder");
        std::fs::write(notebook.join("design.snxnbk"), NOTEBOOK).expect("write the notebook");
        (scene.app).open_pcb_tab_behind(path, BOARD.to_string(), board);
        scene
    }

    /// Whether a query waits for the project to be of one state.
    fn is_waiting(&self) -> bool {
        (self.app.agent.readings.values()).any(ParkedQuery::is_waiting)
    }

    /// What `query` answers now, without the number of a check's run.
    fn answer(&mut self, query: &str, document: &str) -> Value {
        let document = self.folder.join(document);
        let asked = self.ask(query, &document);
        let outcome = self.outcome(asked, Task::none());
        without_run(answered(query, outcome))
    }

    /// Switch to the other branch: its files are on disk and the switch
    /// reported back. The task returned holds the reload of the open sheet,
    /// which has not run.
    fn switch(&mut self) -> Task<Message> {
        self.begin_switch();
        write_branch(&self.folder, AFTER);
        self.land_switch(&[OPEN, CLOSED])
    }

    /// The checkout runs: no file is written yet.
    fn begin_switch(&mut self) {
        (self.app.document_state).begin_branch_switch(self.folder.clone());
        self.app.begin_checkout("other".to_string());
    }

    /// The checkout reports that it changed the files `changed`.
    fn land_switch(&mut self, changed: &[&str]) -> Task<Message> {
        let done = SwitchDone {
            root: self.folder.clone(),
            branch: "other".to_string(),
            changed: changed.iter().map(PathBuf::from).collect(),
            reopen: Vec::new(),
            projects: Vec::new(),
        };
        self.report_switch(Ok(done))
    }

    /// The checkout reports that it failed and put every file back.
    fn refuse_switch(&mut self) -> Task<Message> {
        self.report_switch(Err(SwitchRefusal::Failed("the disk is full".into())))
    }

    fn report_switch(&mut self, result: Result<SwitchDone, SwitchRefusal>) -> Task<Message> {
        let mut projects = self.app.document_state.projects.iter();
        let switched = projects.find(|project| project.dir() == self.folder);
        let project_id = switched.expect("the project of the scene").id;
        let switched = ProjectGitMsg::BranchSwitched { project_id, result };
        self.app.update(switched.into())
    }

    /// The setup the cases rest on: the open sheet is still of the branch
    /// left, and the closed one is of the other branch and not in memory.
    fn assert_sheets_are_of_two_branches(&self) {
        let engines = &self.app.document_state.engines;
        let open = engines.get(&self.folder.join(OPEN)).expect("the sheet");
        assert_eq!(open.document().symbols[0].reference, BEFORE[0]);
        let closed = self.folder.join(CLOSED);
        assert!(!engines.contains_key(&closed), "the other sheet is closed");
        let text = std::fs::read_to_string(&closed).expect("read the sheet");
        let on_disk = SnxSchematic::parse(&text).expect("parse the sheet");
        assert_eq!(on_disk.sheet.symbols[0].reference, AFTER[1]);
    }

    fn ask(&mut self, query: &str, document: &Path) -> (CommandOutcome, Task<Message>) {
        let command = AppCommandId::new(query).expect("a catalog id");
        let document = format!("document={}", document.display());
        let mut operands = vec![document.as_str()];
        if query == "notebook_timeline" {
            operands.push("net=+3V3");
        }
        let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
        self.app.run_query(&command, &args).expect("a query")
    }

    /// Whether Messages took, after the line `mark`, a refusal that names
    /// `document` of this scene. Tests that run at the same time log there too.
    fn has_said_nothing_was_changed(&self, mark: Option<u64>, document: &str) -> bool {
        let folder = self.folder.file_name().expect("a named folder");
        let folder = folder.to_string_lossy();
        let words = ["Nothing was changed", &*folder, document];
        let lines = crate::diagnostics::entries_since(mark).entries;
        (lines.iter()).any(|line| words.iter().all(|word| line.message.contains(word)))
    }

    fn settle(&mut self, task: Task<Message>) {
        TaskDriver::new()
            .settle(&mut self.app, task)
            .expect("the task settles");
    }

    /// The outcome of the request on `ticket`, if it has one. `ticket`
    /// follows a request that ran again.
    fn finished(&mut self, ticket: &mut u64) -> Option<CommandOutcome> {
        while let Some(next) = self.app.document_state.take_moved_edit(*ticket) {
            *ticket = next;
        }
        self.app.take_finished_edit(*ticket)
    }

    /// Run `work` and report what it brought; the tasks that starts, not run
    /// yet.
    fn step(&mut self, work: Task<Message>) -> Task<Message> {
        let reported = brought_by(work);
        self.report(reported)
    }

    fn report(&mut self, reported: Vec<Message>) -> Task<Message> {
        let mut started = Vec::new();
        for message in reported {
            started.push(self.app.update(message));
        }
        Task::batch(started)
    }

    /// What a query asked for comes to. One that is not answered yet gets
    /// `reloads` before the rest of its own work, so a query that waits for
    /// them ends its wait and no time has to pass.
    fn outcome(
        &mut self,
        asked: (CommandOutcome, Task<Message>),
        reloads: Task<Message>,
    ) -> CommandOutcome {
        let (CommandOutcome::Deferred { mut ticket }, work) = asked else {
            return asked.0;
        };
        if let Some(outcome) = self.finished(&mut ticket) {
            return outcome;
        }
        self.settle(reloads);
        self.settle(work);
        self.finished(&mut ticket)
            .expect("the query has an outcome")
    }
}

/// What `work` brings, not reported to the app.
fn brought_by(work: Task<Message>) -> Vec<Message> {
    TaskDriver::new().outputs(work).expect("the work ran")
}

/// Every text in `value` that is one of the parts of either branch, sorted
/// and once each.
fn parts_in(value: &Value) -> Vec<String> {
    let mut found = Vec::new();
    let mut left = vec![value];
    while let Some(value) = left.pop() {
        match value {
            Value::String(text) if BEFORE.iter().chain(&AFTER).any(|part| part == text) => {
                found.push(text.clone());
            }
            Value::Array(items) => left.extend(items),
            Value::Object(fields) => left.extend(fields.values()),
            _ => {}
        }
    }
    found.sort();
    found.dedup();
    found
}

fn answered(query: &str, outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("`{query}` did not answer: {other:?}"),
    }
}

fn refused(query: &str, outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("`{query}` was not refused: {other:?}"),
    }
}

/// `answer` without the number each run of a check gets.
fn without_run(mut answer: Value) -> Value {
    if let Value::Object(fields) = &mut answer {
        fields.remove("run");
    }
    answer
}

/// An answer lists the parts of one branch, all of them. A refusal is fine.
fn assert_one_branch(query: &str, outcome: &CommandOutcome) {
    match outcome {
        CommandOutcome::Answered(value) => {
            let parts = parts_in(value);
            assert!(
                parts == BEFORE || parts == AFTER,
                "`{query}` answered {parts:?}, which no branch has: one has \
                 {BEFORE:?}, the other {AFTER:?}"
            );
        }
        CommandOutcome::Disabled { .. } => {}
        other => panic!("`{query}` was neither answered nor refused: {other:?}"),
    }
}

/// What `query` answers when nothing is under way.
fn answered_parts(scene: &mut Scene, query: &str, document: &Path) -> Vec<String> {
    let asked = scene.ask(query, document);
    match scene.outcome(asked, Task::none()) {
        CommandOutcome::Answered(value) => parts_in(&value),
        other => panic!("`{query}` did not answer: {other:?}"),
    }
}

/// `query` asked after the switch landed and before the open sheet's reload
/// did.
fn assert_one_branch_before_the_reload(query: &str, document: &str) {
    let mut scene = Scene::new();
    let document = scene.folder.join(document);
    assert_eq!(answered_parts(&mut scene, query, &document), BEFORE);

    let reloads = scene.switch();
    scene.assert_sheets_are_of_two_branches();
    let asked = scene.ask(query, &document);
    let outcome = scene.outcome(asked, reloads);

    assert_one_branch(query, &outcome);
}

#[test]
fn bom_lines_before_the_reload_lands_is_of_one_branch() {
    assert_one_branch_before_the_reload("bom_lines", OPEN);
}

#[test]
fn variant_bom_before_the_reload_lands_is_of_one_branch() {
    assert_one_branch_before_the_reload("variant_bom", "ProjectA.snxprj");
}

/// The closed sheet is read before the switch and its read lands after it: what
/// was read does not count.
#[test]
fn a_power_tree_read_across_a_switch_is_of_one_branch() {
    let mut scene = Scene::new();
    bound_project(&mut scene.app, &scene.folder);
    let document = scene.folder.join("ProjectA.snxprj");
    let query = "query_power_tree";
    assert_eq!(answered_parts(&mut scene, query, &document), BEFORE);

    let (asked, read) = scene.ask(query, &document);
    assert!(
        matches!(asked, CommandOutcome::Deferred { .. }),
        "the read has not run: {asked:?}"
    );
    let reloads = scene.switch();
    scene.assert_sheets_are_of_two_branches();
    let left = scene.step(read);
    let outcome = scene.outcome((asked, left), reloads);

    assert_one_branch(query, &outcome);
}

/// The same scene once the reload landed: every query answers the branch
/// switched to, so the cases above fail for the time in between only.
#[test]
fn after_the_reload_every_query_answers_the_new_branch() {
    let mut scene = Scene::new();
    bound_project(&mut scene.app, &scene.folder);
    let reloads = scene.switch();
    scene.settle(reloads);

    for (query, document) in [
        ("bom_lines", OPEN),
        ("variant_bom", "ProjectA.snxprj"),
        ("query_power_tree", "ProjectA.snxprj"),
    ] {
        let document = scene.folder.join(document);
        assert_eq!(
            answered_parts(&mut scene, query, &document),
            AFTER,
            "{query}"
        );
    }
}

#[test]
fn the_table_has_every_query_that_reads_its_project_in_one_go() {
    let mut marked: Vec<&str> = (SHELL_QUERIES.iter())
        .filter(|(_, query)| query.reads.is_some())
        .map(|(id, _)| *id)
        .collect();
    marked.sort_unstable();

    assert_eq!(marked, WHOLE_READS.map(|(query, _)| query));
}

#[test]
fn every_query_waits_for_the_reload_and_answers_the_new_branch() {
    for (query, document) in WHOLE_READS {
        let mut scene = Scene::with_board();
        let reloads = scene.switch();
        scene.assert_sheets_are_of_two_branches();

        let asked = scene.ask(query, &scene.folder.join(document));
        assert!(scene.is_waiting(), "`{query}` did not wait: {:?}", asked.0);
        let outcome = scene.outcome(asked, reloads);

        assert!(scene.app.agent.readings.is_empty(), "{query}");
        let waited = without_run(answered(query, outcome));
        assert_eq!(waited, scene.answer(query, document), "{query}");
    }
}

/// The reload of the open sheet began before the list was read and landed
/// after it, so no reload began since.
#[test]
fn a_list_read_before_the_reload_landed_never_counts() {
    let mut scene = Scene::new();
    let reloads = scene.switch();
    let docs = &scene.app.document_state;
    let read = WholeRead::of_project(&docs.projects[0], ProjectReads::Sheets);
    let hold = ReadHold::now(docs, read);

    scene.settle(reloads);

    let docs = &scene.app.document_state;
    assert!(!hold.holds(docs), "it is of two branches");
    let why = hold.change_refusal(docs).expect("a refusal").render_en_us();
    assert!(why.contains("Nothing was changed"), "{why}");
}

/// With no time to wait, a query that waited would be refused.
#[test]
fn with_no_switch_no_query_waits() {
    let mut scene = Scene::with_board();
    scene.app.agent.read_wait = Duration::ZERO;

    for (query, document) in WHOLE_READS {
        let asked = scene.ask(query, &scene.folder.join(document));
        assert!(!scene.is_waiting(), "{query}");
        let outcome = scene.outcome(asked, Task::none());

        answered(query, outcome);
        assert!(scene.app.agent.readings.is_empty(), "{query}");
    }
}

/// `query` read the closed sheet, then that sheet was opened with other
/// content, and then its work lands: the outcome.
fn asked_while_the_closed_sheet_opens(
    scene: &mut Scene,
    query: &str,
    document: &str,
) -> CommandOutcome {
    let (asked, work) = scene.ask(query, &scene.folder.join(document));
    let CommandOutcome::Deferred { ticket } = asked else {
        panic!("`{query}` read nothing off the UI thread: {asked:?}");
    };
    let read = brought_by(work);
    write_sheet(&scene.folder, CLOSED, closed_sheet(AFTER));
    let opened = scene
        .app
        .open_or_focus_sheet_path(scene.folder.join(CLOSED));
    assert!(opened, "the closed sheet opens");

    let left = scene.report(read);

    let finished = &scene.app.document_state.agent_edits.finished;
    assert!(!finished.contains_key(&ticket), "`{query}` answered it");
    scene.outcome((asked, left), Task::none())
}

/// Each kind of landing the queries have: what was read before a document
/// was opened is not answered.
#[test]
fn a_query_that_reads_while_a_document_opens_reads_again() {
    for (query, document) in [
        ("check_board_against_schematic", BOARD),
        ("list_annotations", PROJECT),
        ("list_image_assets", OPEN),
        ("notebook_measurements", PROJECT),
        ("query_bom", PROJECT),
    ] {
        let mut scene = Scene::with_board();
        let outcome = asked_while_the_closed_sheet_opens(&mut scene, query, document);

        assert!(scene.app.agent.readings.is_empty(), "{query}");
        let again = answered(query, outcome);
        assert_eq!(again, scene.answer(query, document), "{query}");
    }
}

/// The run that is dropped gets no number.
#[test]
fn a_check_that_reads_while_a_document_opens_runs_again() {
    let mut scene = Scene::new();

    let outcome = asked_while_the_closed_sheet_opens(&mut scene, "check_erc", OPEN);

    let first = answered("check_erc", outcome);
    assert_eq!(first["run"], 1);
    assert_eq!(without_run(first), scene.answer("check_erc", OPEN));
}

#[test]
fn a_query_with_no_time_left_to_read_again_is_refused() {
    let mut scene = Scene::new();
    scene.app.agent.read_wait = Duration::ZERO;
    let query = "query_bom";
    let (asked, read) = scene.ask(query, &scene.folder.join(PROJECT));
    let reloads = scene.switch();
    let left = scene.step(read);

    let outcome = scene.outcome((asked, left), reloads);

    let text = refused(query, outcome);
    assert!(text.contains("is still being read again"), "{text}");
}

/// The switch removed the open sheet's file, so its reload could not read it.
#[test]
fn a_sheet_left_behind_refuses_every_query_that_reads_open_sheets() {
    let mut scene = Scene::with_board();
    let reloads = scene.switch();
    std::fs::remove_file(scene.folder.join(OPEN)).expect("remove the sheet");
    scene.settle(reloads);

    for (query, document) in WHOLE_READS {
        if query == "list_annotations" {
            // It reads no open sheet.
            scene.answer(query, document);
            continue;
        }
        let asked = scene.ask(query, &scene.folder.join(document));
        let text = refused(query, scene.outcome(asked, Task::none()));
        assert!(text.contains("before the branch switch"), "{query}: {text}");
        assert!(text.contains(OPEN), "{query}: {text}");
    }
}

#[test]
fn a_board_left_behind_refuses_only_the_queries_that_read_a_board() {
    let mut scene = Scene::with_board();
    let board = scene.folder.join(BOARD);
    (scene.app.document_state.document_saves).note_behind_switch(board);

    let asked = scene.ask("query_bom", &scene.folder.join(PROJECT));
    let text = refused("query_bom", scene.outcome(asked, Task::none()));

    assert!(text.contains(BOARD), "{text}");
    scene.answer("query_footprint_assignments", PROJECT);
}
