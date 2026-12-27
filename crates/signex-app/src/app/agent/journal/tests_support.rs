//! Test setup for the journal queue: the native ports installed and a
//! project at a folder bound, as a configurator and a project open make
//! them, so a queued line is stamped and written through the
//! `JournalSink` port as in the app (IO grant series S4).

use std::path::{Path, PathBuf};

use iced::Task;

use super::append::Journal;
use crate::app::{LoadedProject, Message, ProjectId, Signex};
use crate::configure::native::native_ports;
use crate::task_driver::TaskDriver;

/// The native ports, installed once.
pub(crate) fn with_native_ports(app: &mut Signex) {
    if app.effect_ports.is_none() {
        app.configure_ports(native_ports())
            .expect("the native set has every required port");
    }
}

/// Turn the journals on as a configurator and the project opens make them:
/// the native ports installed and every open project's folder bound.
pub(crate) fn journals_on(app: &mut Signex) {
    with_native_ports(app);
    app.agent.journals_on = true;
    let open: Vec<(ProjectId, PathBuf)> = app
        .document_state
        .projects
        .iter()
        .filter_map(|project| Some((project.id, project.path.parent()?.to_path_buf())))
        .collect();
    for (id, dir) in open {
        if app.document_state.admission.project_root(id).is_none() {
            bind(app, id, &dir);
        }
    }
}

/// The open project in `dir`, bound: the first open there, else one opened
/// now. Its file and id.
pub(crate) fn bound_project(app: &mut Signex, dir: &Path) -> (PathBuf, ProjectId) {
    with_native_ports(app);
    let open = app
        .document_state
        .projects
        .iter()
        .find(|project| project.path.parent() == Some(dir))
        .map(|project| (project.path.clone(), project.id));
    let (file, id) = open.unwrap_or_else(|| {
        let file = dir.join("journal.snxprj");
        (file.clone(), loaded(app, &file))
    });
    if app.document_state.admission.project_root(id).is_none() {
        bind(app, id, dir);
    }
    (file, id)
}

/// Open the project `file`, beside any open in its folder, and bind it.
pub(crate) fn another_bound_project(app: &mut Signex, file: &Path) -> ProjectId {
    with_native_ports(app);
    let id = loaded(app, file);
    bind(
        app,
        id,
        file.parent().expect("a project file is in a folder"),
    );
    id
}

/// Queue `line` for `journal` of the open project `project`: the task
/// that writes it, or says why it is not written.
pub(crate) fn queue_line_for(
    app: &mut Signex,
    project: ProjectId,
    journal: Journal,
    line: String,
) -> Task<Message> {
    let file = app
        .document_state
        .projects
        .iter()
        .find(|open| open.id == project)
        .map(|open| open.path.clone())
        .expect("the project is open");
    let subject = app.agent_subject();
    app.enqueue_journal_line(&file, journal, line, subject)
}

/// Queue `line` for `journal` of the project in `dir` (bound first): the
/// task that writes it.
pub(crate) fn queue_line(
    app: &mut Signex,
    dir: &Path,
    journal: Journal,
    line: String,
) -> Task<Message> {
    let (file, _) = bound_project(app, dir);
    let subject = app.agent_subject();
    app.enqueue_journal_line(&file, journal, line, subject)
}

/// [`queue_line`] without starting its task.
pub(crate) fn hold_line(app: &mut Signex, dir: &Path, journal: Journal, line: String) {
    let (file, _) = bound_project(app, dir);
    let subject = app.agent_subject();
    app.hold_journal_line(&file, journal, line, subject);
}

/// Bind the project `id`'s folder `dir`, and settle it.
pub(crate) fn bind(app: &mut Signex, id: ProjectId, dir: &Path) {
    let bind = app.bind_project_root(id, dir);
    TaskDriver::new()
        .settle(app, bind)
        .expect("the bind settles");
}

/// Read the journal at `path` (`<project>/.signex/<journal file>`) through
/// the native `JournalReader` under a bind of its project made for this
/// read alone, as the app reads it: a journal that cannot be read is an
/// error, a missing one the empty report.
pub(crate) fn sink_read<T: serde::de::DeserializeOwned>(
    path: &Path,
) -> Result<super::Report<T>, String> {
    let bytes = sink_bytes(path)?;
    Ok(super::read::report(bytes.as_deref()))
}

/// The bytes of the journal at `path`, read as [`sink_read`] reads them.
pub(crate) fn sink_bytes(path: &Path) -> Result<Option<Vec<u8>>, String> {
    use signex_io::{
        ActorId, Confine, EffectScope, JournalKind, JournalRead, JournalReader as _, OriginClass,
        Reply, StoreKey,
    };
    let name = path.file_name().and_then(|name| name.to_str());
    let journal = [Journal::Edits, Journal::Access, Journal::Admission]
        .into_iter()
        .find(|journal| Some(journal.file_name()) == name)
        .ok_or_else(|| format!("{} is not a journal path", path.display()))?;
    let kind: JournalKind = journal.kind();
    let dir = path
        .parent()
        .and_then(Path::parent)
        .and_then(Path::to_str)
        .ok_or_else(|| format!("{} is not a journal path", path.display()))?;
    let project = StoreKey::root(dir).map_err(|error| error.to_string())?;
    let fs = std::sync::Arc::new(signex_io_native::ScopedFs::default());
    let epoch = fs
        .bind(project.clone())
        .map_err(|refused| format!("{refused:?}"))?;
    let confine = Confine::new([project.clone()], [project.clone()]).map_err(|e| e.to_string())?;
    let scope = EffectScope::new(OriginClass::Agent, ActorId::default_local(), confine, epoch)
        .held_by(project.clone(), epoch);
    let answer = std::sync::Arc::new(std::sync::Mutex::new(None));
    let kept = std::sync::Arc::clone(&answer);
    signex_io_native::NativeJournalReader::new(fs).read(
        &scope,
        JournalRead { project, kind },
        Reply::new(move |done| *kept.lock().expect("lock") = Some(done)),
    );
    let done = answer
        .lock()
        .expect("lock")
        .take()
        .expect("answered inline");
    done.map_err(|_| "the read was lost".to_string())?
        .map_err(|failure| {
            let why = super::said::read_failure_words(&failure);
            super::said::unread(Path::new(dir), journal, &why)
        })
}

/// The project `file` pushed as loaded (no file is read): its id.
pub(crate) fn loaded(app: &mut Signex, file: &Path) -> ProjectId {
    let dir = file.parent().expect("a project file is in a folder");
    let data = serde_json::from_value(serde_json::json!({
        "name": "journal",
        "dir": dir.display().to_string(),
        "schematic_root": null,
        "sheets": [],
        "pcb_file": null,
    }))
    .expect("project data");
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: file.to_path_buf(),
        data,
        pending_libraries: std::collections::HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    id
}
