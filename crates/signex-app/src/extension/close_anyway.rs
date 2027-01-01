//! Close anyway tells each extension the prompt listed (#4206), once the
//! close goes through: when the project is removed, or at the quit's last
//! step before the window closes. A Cancel later in the same close (the
//! unsaved stage, a vanished prompt, a refused quit) tells nobody.
//!
//! A quit waits for the extensions' replies through a `Task`, at most the
//! close check's budget ([`super::close_check::ANSWER_BUDGET`]); at the
//! deadline it goes on and Messages names each extension that did not
//! answer. A reply dropped unanswered, as by an extension that ignores the
//! notice, ends its wait at once. A project close does not wait: the app
//! stays open. `docs/EXTENSION_API.md`, "Unreviewed work on close".

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Local};
use iced::Task;
use iced::futures::channel::oneshot;
use iced::futures::future::{Either, join_all, select};

use super::close_check::{CloseTarget, Objection, WAIT_LOST_AFTER, is_older};
use super::{ExtensionId, ExtensionMsg};
use crate::app::{Message, ProjectId, ProjectMsg, Signex};
use crate::ignore::IgnoreResult as _;
use crate::io_ports::Clock;

/// What went on closing after Close anyway.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ClosedAnyway {
    /// The project named `name`, whose folder is `folder`.
    #[non_exhaustive]
    Project {
        /// The project's display name.
        name: String,
        /// The folder its `.snxprj` was opened from.
        folder: PathBuf,
    },
    /// The application quits.
    App,
}

/// Sent to each extension the Close Project or Exit prompt listed, once
/// the person picked Close anyway and the close goes through. It arrives
/// in an `ExtensionMsg` addressed to the extension itself. On a quit the
/// window closes once the extension answers through [`Self::reply`], or
/// drops the reply, or the deadline passes.
#[non_exhaustive]
pub struct CloseAnywayChosen {
    /// The reason the prompt listed for this extension.
    pub reason: String,
    /// What is closing.
    pub closing: ClosedAnyway,
    reply: Mutex<Option<CloseAnywayReply>>,
}

impl CloseAnywayChosen {
    /// Where to say the extension's work is finished: the first call gets
    /// it, later ones `None`. Keep it while a write finishes (from `update`
    /// or a worker of its own) and call [`CloseAnywayReply::finished`];
    /// one never taken, or dropped, ends the quit's wait at once.
    pub fn reply(&self) -> Option<CloseAnywayReply> {
        self.reply.lock().ok()?.take()
    }
}

impl std::fmt::Debug for CloseAnywayChosen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloseAnywayChosen")
            .field("reason", &self.reason)
            .field("closing", &self.closing)
            .finish_non_exhaustive()
    }
}

/// An extension's answer to a [`CloseAnywayChosen`]: its work is finished.
/// It is `Send`.
pub struct CloseAnywayReply {
    sender: oneshot::Sender<()>,
}

impl CloseAnywayReply {
    /// The work the extension had running is finished: the quit may go on.
    pub fn finished(self) {
        self.sender
            .send(())
            .ignore("the quit stopped waiting at its deadline and went on");
    }
}

impl std::fmt::Debug for CloseAnywayReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloseAnywayReply").finish_non_exhaustive()
    }
}

/// A notice owed once its close goes through.
#[derive(Debug, Clone)]
struct Owed {
    extension: ExtensionId,
    reason: String,
    closing: ClosedAnyway,
}

/// The notices Close anyway owes, by what is closing, and the quit's wait
/// for their replies.
#[derive(Debug, Default)]
pub(crate) struct Notices {
    owed: Vec<(CloseTarget, Vec<Owed>)>,
    /// When the quit's notices went out, while it waits for the replies.
    telling: Option<DateTime<Local>>,
}

impl Notices {
    /// The close of `target` ended or starts afresh: nothing is owed.
    pub(super) fn forget(&mut self, target: CloseTarget) {
        self.owed.retain(|(of, _)| *of != target);
    }

    fn take(&mut self, target: CloseTarget) -> Vec<Owed> {
        let at = self.owed.iter().position(|(of, _)| *of == target);
        at.map(|at| self.owed.remove(at).1).unwrap_or_default()
    }
}

/// The replies to a quit's notices once they all came or the deadline
/// passed, carried by `ProjectMsg::CloseAnywayAnswered`.
#[derive(Debug, Clone)]
pub struct CloseAnywayAnswers {
    told_at: DateTime<Local>,
    /// The extensions that had not answered by the deadline.
    late: Vec<ExtensionId>,
}

/// Close anyway listed `listed` for `target`: each is owed a notice once
/// the close goes through.
pub(super) fn owe_notices(app: &mut Signex, target: CloseTarget, listed: &[Objection]) {
    if listed.is_empty() {
        return;
    }
    let closing = match target {
        CloseTarget::App => ClosedAnyway::App,
        CloseTarget::Project(id) => {
            let projects = &app.document_state.projects;
            let Some(project) = projects.iter().find(|p| p.id == id) else {
                return;
            };
            ClosedAnyway::Project {
                name: project.data.name.clone(),
                folder: project.dir().to_path_buf(),
            }
        }
    };
    let owed = listed.iter().map(|objection| Owed {
        extension: objection.extension.clone(),
        reason: objection.reason.clone(),
        closing: closing.clone(),
    });
    let notices = &mut app.extensions.close_check.anyway;
    match notices.owed.iter_mut().find(|(of, _)| *of == target) {
        Some((_, all)) => all.extend(owed),
        None => notices.owed.push((target, owed.collect())),
    }
}

/// A reply still to come.
type Waiting = (ExtensionId, oneshot::Receiver<()>);

/// Hand each notice owed for `target` to its extension's `update` now:
/// the tasks the updates return, and the replies to wait for.
fn tell(app: &mut Signex, target: CloseTarget) -> (Task<Message>, Vec<Waiting>) {
    let owed = app.extensions.close_check.anyway.take(target);
    let mut tasks = Vec::with_capacity(owed.len());
    let mut replies = Vec::with_capacity(owed.len());
    for Owed {
        extension,
        reason,
        closing,
    } in owed
    {
        let (sender, answer) = oneshot::channel();
        let chosen = CloseAnywayChosen {
            reason,
            closing,
            reply: Mutex::new(Some(CloseAnywayReply { sender })),
        };
        let notice = ExtensionMsg::new(extension.clone(), chosen);
        tasks.push(app.route_extension_message(notice));
        replies.push((extension, answer));
    }
    (Task::batch(tasks), replies)
}

/// The close of `target` ended without closing: its notices are dropped.
pub(crate) fn forget_notices(app: &mut Signex, target: CloseTarget) {
    app.extensions.close_check.anyway.forget(target);
}

/// The project `id` is removed now: each extension Close anyway listed
/// for it is told. The app stays open, so nothing waits for a reply.
pub(crate) fn tell_project_closed(app: &mut Signex, id: ProjectId) -> Task<Message> {
    tell(app, CloseTarget::Project(id)).0
}

/// The quit's last step before the window closes: each extension Close
/// anyway listed is told, and the quit waits for the replies at most the
/// budget. `None`: nothing is owed and no wait runs, the quit goes on now.
/// A quit asked for while a wait runs waits with it; a wait whose message
/// never came is dropped after [`WAIT_LOST_AFTER`].
pub(crate) fn tell_before_exit(app: &mut Signex) -> Option<Task<Message>> {
    if is_telling(app) {
        return Some(Task::none());
    }
    let clock = app.ui_state.io.clock;
    let now = clock.now();
    let budget = app.extensions.close_check.budget;
    // A wait taken as lost is dropped.
    app.extensions.close_check.anyway.telling = None;
    let (told, replies) = tell(app, CloseTarget::App);
    if replies.is_empty() {
        return None;
    }
    app.extensions.close_check.anyway.telling = Some(now);
    // The window stays usable during the wait, as in the other quit waits:
    // the unsaved work is marked, so an edit made meanwhile asks again
    // (`Signex::resume_quit_after_wait`).
    if app.ui_state.main_window_opened {
        app.ui_state.quit_wait_unsaved = Some(app.unsaved_with_revisions());
    }
    let wait = Task::perform(finished_within(now, replies, clock, budget), |answers| {
        Message::Project(ProjectMsg::CloseAnywayAnswered(answers))
    });
    Some(Task::batch([told, wait]))
}

/// Whether the quit is waiting for the replies to its notices: the window
/// closes when the wait ends, so a second quit asked for meanwhile must not
/// run the quit gate again (a prompt it opened would close with the
/// window). A wait whose message never came stops counting after
/// [`WAIT_LOST_AFTER`].
pub(crate) fn is_telling(app: &Signex) -> bool {
    let check = &app.extensions.close_check;
    let now = app.ui_state.io.clock.now();
    let lost_after = check.budget + WAIT_LOST_AFTER;
    (check.anyway.telling).is_some_and(|since| !is_older(since, now, lost_after))
}

/// Wait at most `left` by `clock` for each reply.
async fn finished_within(
    told_at: DateTime<Local>,
    replies: Vec<Waiting>,
    clock: Clock,
    left: Duration,
) -> CloseAnywayAnswers {
    let waits = replies.into_iter().map(|(extension, answer)| async move {
        let deadline = Box::pin(clock.sleep(left));
        match select(answer, deadline).await {
            // Finished, or the reply was dropped.
            Either::Left(_) => None,
            Either::Right(((), _)) => Some(extension),
        }
    });
    let late = join_all(waits).await.into_iter().flatten().collect();
    CloseAnywayAnswers { told_at, late }
}

/// The replies a quit waited for came, or the deadline passed: whether
/// the quit goes on (`false` for a wait taken as lost meanwhile). Messages
/// names each extension that did not answer in time.
pub(crate) fn answers_arrived(app: &mut Signex, answers: CloseAnywayAnswers) -> bool {
    let notices = &mut app.extensions.close_check.anyway;
    if notices.telling != Some(answers.told_at) {
        return false;
    }
    notices.telling = None;
    let budget = app.extensions.close_check.budget.as_millis();
    for extension in &answers.late {
        crate::diagnostics::log_warning(format!(
            "Extension '{}' did not say within {budget} ms that its work after Close anyway \
             finished; the quit went on without it",
            extension.name()
        ));
    }
    true
}
