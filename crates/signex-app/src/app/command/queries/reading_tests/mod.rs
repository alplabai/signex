//! A query that needs sheets which are not open reads them through the
//! document store (#2326), seen through `list_diff_pairs`: which files are
//! read and how often, what an open sheet counts for, what an unread one is
//! called, and what a project folder not bound, or not yet, comes to.

mod binds_tests;
mod bounds;
mod one_state;
mod rounds;
mod variant_edits;
mod variant_edits_state;
mod whole_projects;
mod whole_rules;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::RenderTranslatable as _;
use signex_io::{
    DocumentStore, DocumentWrite, EffectScope, OriginClass, ReadOutcome, Reply, StoreCapabilities,
    StoreKey, WriteOutcome,
};
use signex_types::schematic::{ChildSheet, SchematicSheet};

use crate::app::agent::Origin;
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::diff_pair_classes::list::tests::{nets, pair_names, save};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::{Message, ProjectId, Signex};
use crate::configure::native::native_ports;
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;

/// What the store was asked to read, and which file's answer it loses.
#[derive(Default)]
struct Seen {
    reads: Mutex<Vec<(String, OriginClass)>>,
    loses: Mutex<Option<&'static str>>,
}

struct SeenStore {
    inner: Box<dyn DocumentStore>,
    seen: Arc<Seen>,
}

impl DocumentStore for SeenStore {
    fn capabilities(&self) -> StoreCapabilities {
        self.inner.capabilities()
    }

    fn write(&self, scope: &EffectScope, write: DocumentWrite, reply: Reply<WriteOutcome>) {
        self.inner.write(scope, write, reply);
    }

    fn read(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ReadOutcome>) {
        let name = key.to_string();
        let loses = *self.seen.loses.lock().expect("the lost file");
        let is_lost = loses.is_some_and(|lost| name.ends_with(lost));
        let mut reads = self.seen.reads.lock().expect("the reads");
        reads.push((name, scope.origin().clone()));
        drop(reads);
        if !is_lost {
            self.inner.read(scope, key, reply);
        }
    }
}

/// The project `ProjectA` in a folder of its own, on native ports whose
/// store says what it was asked.
struct Scene {
    base: tempfile::TempDir,
    folder: PathBuf,
    app: Signex,
    project: ProjectId,
    seen: Arc<Seen>,
}

/// A scene with the pages `listed`, its folder bound.
fn scene(listed: &[&str]) -> Scene {
    let mut scene = unbound_scene(listed);
    bound_project(&mut scene.app, &scene.folder);
    scene
}

/// [`scene`] before its bind.
fn unbound_scene(listed: &[&str]) -> Scene {
    let base = tempfile::tempdir().expect("a temp folder");
    let folder = base.path().join("proj");
    std::fs::create_dir(&folder).expect("the project folder");
    let mut app = app_workspace(&folder.to_string_lossy(), listed);
    let seen = Arc::new(Seen::default());
    let ports = native_ports().wrap_document_store(|inner| {
        Box::new(SeenStore {
            inner,
            seen: Arc::clone(&seen),
        })
    });
    app.configure_ports(ports).expect("every required port");
    let project = app.document_state.projects[0].id;
    Scene {
        base,
        folder,
        app,
        project,
        seen,
    }
}

/// A query asked and not answered yet.
struct Asked {
    ticket: u64,
    task: Task<Message>,
}

impl Scene {
    fn save(&self, name: &str, sheet: SchematicSheet) {
        save(&self.folder, name, sheet);
    }

    fn open(&mut self, name: &str, sheet: SchematicSheet) {
        open_with(&mut self.app.document_state, &self.folder.join(name), sheet);
    }

    /// The names of the files read, in order.
    fn read(&self) -> Vec<String> {
        let reads = self.seen.reads.lock().expect("the reads");
        let name = |key: &String| key.rsplit(['/', '\\']).next().map(str::to_string);
        reads.iter().filter_map(|(key, _)| name(key)).collect()
    }

    /// Who the reads were made for, in order.
    #[cfg(unix)]
    fn readers(&self) -> Vec<OriginClass> {
        let reads = self.seen.reads.lock().expect("the reads");
        reads.iter().map(|(_, origin)| origin.clone()).collect()
    }

    /// The person's query, before the task of its first step ran.
    fn start(&mut self) -> Asked {
        ask(&mut self.app)
    }

    /// [`Self::start`] as a request of an agent, which returns before that
    /// task runs.
    fn start_as_agent(&mut self) -> Asked {
        self.app.as_asked(Origin::agent(Some(7)), true, ask)
    }

    /// Run `beside`, which ends the wait of `asked`, and then `asked` to its
    /// end. In one task the driver would run the timer of the wait out first.
    fn settle_beside(&mut self, asked: Asked, beside: Task<Message>) -> CommandOutcome {
        let ran = TaskDriver::new().settle(&mut self.app, beside);
        ran.expect("the work beside the query");
        self.settle(asked)
    }

    fn settle(&mut self, asked: Asked) -> CommandOutcome {
        self.app.settle_deferred(asked.ticket, asked.task).0
    }

    fn answer(&mut self) -> Value {
        let asked = self.start();
        answered(self.settle(asked))
    }

    fn answer_as_agent(&mut self) -> Value {
        let asked = self.start_as_agent();
        answered(self.settle(asked))
    }

    fn refusal(&mut self) -> String {
        let asked = self.start();
        refused(self.settle(asked))
    }

    fn refusal_as_agent(&mut self) -> String {
        let asked = self.start_as_agent();
        refused(self.settle(asked))
    }
}

fn ask(app: &mut Signex) -> Asked {
    ask_for(app, "list_diff_pairs")
}

/// `query` asked about the scene's project.
fn ask_for(app: &mut Signex, query: &str) -> Asked {
    let command = AppCommandId::new(query).expect("a catalog id");
    let file = app.document_state.projects[0].path.display();
    let operand = format!("document={file}");
    let args = CommandArgs::parse_operands(&command, &[operand.as_str()]).expect("operands");
    match app.run_query(&command, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => Asked { ticket, task },
        (outcome, _) => panic!("not deferred: {outcome:?}"),
    }
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn refused(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The names of the pairs listed, sorted.
fn pairs(answer: &Value) -> Vec<String> {
    let mut names = pair_names(answer);
    names.sort();
    names
}

/// The nets `+` and `-` of one pair called `name`.
fn pair(name: &str) -> SchematicSheet {
    nets(&[&format!("{name}+"), &format!("{name}-")])
}

/// [`pair`] on a sheet that places the sheets `children`.
fn parent(name: &str, children: &[&str]) -> SchematicSheet {
    SchematicSheet {
        child_sheets: children.iter().map(|file| child(file)).collect(),
        ..pair(name)
    }
}

fn child(file: &str) -> ChildSheet {
    serde_json::from_value(json!({
        "uuid": uuid::Uuid::now_v7(), "name": file, "filename": file,
        "position": {"x": 0.0, "y": 0.0}, "size": [20.0, 10.0]
    }))
    .expect("a sheet symbol")
}

/// The one entry of `unread_sheets` for `path` under `reason`.
fn unread(path: &Path, reason: &str) -> Value {
    json!({ "path": path.display().to_string(), "reason": reason })
}
