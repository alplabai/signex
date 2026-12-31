//! The close and quit hook (#3897): before a project closes or the
//! application quits, each extension may say it holds work the person has
//! not reviewed. The reasons are listed in one prompt, in the place of the
//! close or quit prompt, with Review, Close anyway and Cancel. An extension
//! never blocks a close by itself: the host asks, the person decides.
//! An answer may come later than the ask (#4149); the close waits for it
//! at most [`ANSWER_BUDGET`] through a `Task`, then goes on without it.
//! `docs/EXTENSION_API.md`, "Unreviewed work on close", has the contract.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, Local};
use iced::Task;
use iced::futures::channel::oneshot;
use iced::futures::future::{Either, join_all, select};

use super::host::Installed;
use super::{ExtensionHost, ExtensionId, ExtensionMsg};
use crate::app::{Message, ProjectId, ProjectMsg, Signex};
use crate::ignore::IgnoreResult as _;
use crate::io_ports::Clock;

/// How long one extension's answer may take before it is ignored.
pub(crate) const ANSWER_BUDGET: Duration = Duration::from_millis(200);

/// The longest reason the prompt shows, in characters; a longer one is cut.
const REASON_MAX_CHARS: usize = 160;

/// How long past the budget a wait may stay unanswered before it is taken
/// as lost (its message never came) and the next close asks afresh.
const WAIT_LOST_AFTER: Duration = Duration::from_secs(5);

/// What is about to close, as [`Extension::unreviewed_work_later`] is asked.
///
/// [`Extension::unreviewed_work_later`]: super::Extension::unreviewed_work_later
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Closing<'a> {
    /// The open project named `name`, whose folder is `folder`.
    #[non_exhaustive]
    Project {
        /// The project's display name.
        name: &'a str,
        /// The folder its `.snxprj` was opened from.
        folder: &'a Path,
    },
    /// The application quits.
    App,
}

/// An extension's answer to a close or quit: it holds work the person has
/// not reviewed, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreviewedWork {
    reason: String,
}

impl UnreviewedWork {
    /// Work not reviewed yet, for `reason`: a short line the prompt lists
    /// beside the extension's name ("3 suggested edits on Power.snxsch").
    /// Only the first line is shown, cut at 160 characters.
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }

    /// The reason as given.
    pub fn reason(&self) -> &str {
        &self.reason
    }
}

/// Where an extension sends its answer to a close or quit, handed to
/// [`Extension::unreviewed_work_later`] (#4149). It is `Send`: keep it and
/// send when the answer is known, now or later. The host waits at most
/// 200 ms from the ask; an answer after that is dropped, and a reply
/// dropped unanswered counts as no unreviewed work.
///
/// [`Extension::unreviewed_work_later`]: super::Extension::unreviewed_work_later
pub struct UnreviewedWorkReply {
    sender: oneshot::Sender<Option<UnreviewedWork>>,
}

impl UnreviewedWorkReply {
    /// Answer: `Some` holds work the person has not reviewed, `None` holds
    /// none.
    pub fn send(self, work: Option<UnreviewedWork>) {
        self.sender
            .send(work)
            .ignore("the host stopped waiting at its deadline and the close went on");
    }
}

impl std::fmt::Debug for UnreviewedWorkReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnreviewedWorkReply")
            .finish_non_exhaustive()
    }
}

/// The answers to a close or quit once the owed ones arrived or the
/// deadline passed, carried by `ProjectMsg::UnreviewedWorkAnswered`.
#[derive(Debug, Clone)]
pub struct UnreviewedWorkAnswers {
    target: CloseTarget,
    /// When the extensions were asked; names the wait these answers end.
    asked_at: DateTime<Local>,
    listed: Vec<Objection>,
    /// The extensions that held no work, or did not answer in time.
    quiet: Vec<ExtensionId>,
    /// The extensions that had not answered by the deadline.
    late: Vec<ExtensionId>,
}

/// Sent to each extension the prompt listed when the person presses
/// Review: the close or quit was cancelled, and the extension shows its
/// work. It arrives in an `ExtensionMsg` addressed to the extension itself.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CloseReviewRequested {
    /// The reason the prompt listed for this extension.
    pub reason: String,
    /// Whether the person was quitting; else a project was closing.
    pub quitting: bool,
}

/// Sent to each extension the prompt listed when the person presses Close
/// anyway (#4206): the close or quit goes on without its review. It is
/// handed to the extension's `update` before the close or quit goes on;
/// the host does not wait for the task `update` returns, and on a quit
/// that task may not run before the application exits.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CloseAnywayChosen {
    /// The reason the prompt listed for this extension.
    pub reason: String,
    /// Whether the person was quitting; else a project was closing.
    pub quitting: bool,
}

/// What a close or quit prompt is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CloseTarget {
    /// The application quits.
    App,
    /// The project of this id closes.
    Project(ProjectId),
}

/// One reason the prompt lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Objection {
    pub(crate) extension: ExtensionId,
    pub(crate) reason: String,
}

/// The hook's state in the host: the reasons a prompt shows, and the
/// extensions the person waived with Close anyway, each by what is closing.
/// A waiver names the extension, not its reason, so a reason that changes
/// between asks (a count, a time) never brings the stage back.
#[derive(Debug)]
pub(crate) struct CloseCheck {
    shown: Vec<(CloseTarget, Vec<Objection>)>,
    waived: Vec<(CloseTarget, Vec<ExtensionId>)>,
    /// The extensions asked during a close that held no work, or did not
    /// answer in time: not asked again until that close ends (#4149).
    quiet: Vec<(CloseTarget, Vec<ExtensionId>)>,
    /// The closes whose owed answers are being waited for, each with when
    /// its extensions were asked (#4149).
    waiting: Vec<(CloseTarget, DateTime<Local>)>,
    /// The answers a close's next step lists, asked and settled.
    answered: Vec<(CloseTarget, Vec<Objection>)>,
    /// How long one answer may take ([`ANSWER_BUDGET`]; a test lowers it).
    pub(crate) budget: Duration,
}

impl Default for CloseCheck {
    fn default() -> Self {
        Self {
            shown: Vec::new(),
            waived: Vec::new(),
            quiet: Vec::new(),
            waiting: Vec::new(),
            answered: Vec::new(),
            budget: ANSWER_BUDGET,
        }
    }
}

impl CloseCheck {
    /// The reasons the prompt for `target` lists; `None` when its
    /// extension stage is not up.
    pub(crate) fn shown(&self, target: CloseTarget) -> Option<&[Objection]> {
        self.shown
            .iter()
            .find(|(of, _)| *of == target)
            .map(|(_, listed)| listed.as_slice())
    }

    fn take_shown(&mut self, target: CloseTarget) -> Vec<Objection> {
        let at = self.shown.iter().position(|(of, _)| *of == target);
        at.map(|at| self.shown.remove(at).1).unwrap_or_default()
    }

    fn waived_for(&self, target: CloseTarget) -> &[ExtensionId] {
        self.waived
            .iter()
            .find(|(of, _)| *of == target)
            .map(|(_, waived)| waived.as_slice())
            .unwrap_or(&[])
    }

    fn show(&mut self, target: CloseTarget, listed: Vec<Objection>) {
        self.take_shown(target);
        if !listed.is_empty() {
            self.shown.push((target, listed));
        }
    }

    fn waive(&mut self, target: CloseTarget, listed: Vec<Objection>) {
        let ids = listed.into_iter().map(|objection| objection.extension);
        match self.waived.iter_mut().find(|(of, _)| *of == target) {
            Some((_, waived)) => waived.extend(ids),
            None => self.waived.push((target, ids.collect())),
        }
    }

    fn take_answered(&mut self, target: CloseTarget) -> Option<Vec<Objection>> {
        let at = self.answered.iter().position(|(of, _)| *of == target)?;
        Some(self.answered.remove(at).1)
    }

    fn keep_answers(&mut self, target: CloseTarget, listed: Vec<Objection>) {
        self.take_answered(target);
        self.answered.push((target, listed));
    }

    /// Whether answers about `target` were kept for the close's next step.
    pub(crate) fn has_answered(&self, target: CloseTarget) -> bool {
        self.answered.iter().any(|(of, _)| *of == target)
    }

    /// `ids` held no work for this close of `target`, or did not answer.
    fn keep_quiet(&mut self, target: CloseTarget, ids: Vec<ExtensionId>) {
        match self.quiet.iter_mut().find(|(of, _)| *of == target) {
            Some((_, quiet)) => quiet.extend(ids),
            None => self.quiet.push((target, ids)),
        }
    }

    /// The extensions this close of `target` does not ask again: the ones
    /// waived with Close anyway and the ones already quiet.
    fn left_out(&self, target: CloseTarget) -> Vec<ExtensionId> {
        let quiet = self.quiet.iter().filter(|(of, _)| *of == target);
        let quiet = quiet.flat_map(|(_, ids)| ids.iter());
        self.waived_for(target)
            .iter()
            .chain(quiet)
            .cloned()
            .collect()
    }

    /// Whether a wait for `target`'s answers runs at `now`; a wait older
    /// than the budget and [`WAIT_LOST_AFTER`] is taken as lost, and so is
    /// one asked after `now` (a clock stepped back). A fixed clock never
    /// ages a wait: its wait ends by the deadline, which it ends at once.
    fn is_waiting(&self, target: CloseTarget, now: DateTime<Local>) -> bool {
        let lost_after = self.budget + WAIT_LOST_AFTER;
        self.waiting
            .iter()
            .any(|(of, since)| *of == target && !is_older(*since, now, lost_after))
    }

    /// A wait still running is not dropped: it ends by its deadline, and
    /// its arrival goes on with the close then.
    fn forget(&mut self, target: CloseTarget) {
        self.take_shown(target);
        self.take_answered(target);
        self.waived.retain(|(of, _)| *of != target);
        self.quiet.retain(|(of, _)| *of != target);
    }
}

/// Whether more than `age` passed from `since` to `now`. A `now` before
/// `since` (a clock stepped back) counts as older, so a wait is never kept
/// by a clock change.
fn is_older(since: DateTime<Local>, now: DateTime<Local>, age: Duration) -> bool {
    match (now - since).to_std() {
        Ok(passed) => passed > age,
        Err(_) => true,
    }
}

/// An answer still owed when its hook returned.
struct Owed {
    extension: ExtensionId,
    answer: oneshot::Receiver<Option<UnreviewedWork>>,
}

/// What one ask of every extension gave: the reasons answered at once, in
/// install order, the extensions that held none, and the answers still owed.
#[derive(Default)]
struct Asked {
    listed: Vec<Objection>,
    quiet: Vec<ExtensionId>,
    owed: Vec<Owed>,
}

/// One extension's answer as its hook returned.
enum Answer {
    /// Answered (`None`: no work, a panic, a dropped reply or a late answer).
    Now(Option<Objection>),
    /// Not answered yet.
    Owed(Owed),
}

impl ExtensionHost {
    /// Each installed extension's answer to `closing` given by the time its
    /// hook returned, in install order. An extension that panics, or
    /// answers later than the budget by `clock`, is ignored and logged; an
    /// answer still owed is not waited for.
    #[cfg(test)]
    pub(crate) fn unreviewed_work(&self, closing: &Closing<'_>, clock: Clock) -> Vec<Objection> {
        self.ask_about(closing, clock, &[]).listed
    }

    /// Ask each installed extension but the `left_out` ones about `closing`.
    fn ask_about(&self, closing: &Closing<'_>, clock: Clock, left_out: &[ExtensionId]) -> Asked {
        let budget = self.close_check.budget;
        let mut asked = Asked::default();
        for entry in self.installed.iter().filter(|e| !left_out.contains(&e.id)) {
            match answer_of(entry, closing, clock, budget) {
                Answer::Now(Some(objection)) => asked.listed.push(objection),
                Answer::Now(None) => asked.quiet.push(entry.id.clone()),
                Answer::Owed(owed) => asked.owed.push(owed),
            }
        }
        asked
    }
}

/// One extension's answer as its hook returned.
fn answer_of(entry: &Installed, closing: &Closing<'_>, clock: Clock, budget: Duration) -> Answer {
    let (sender, mut answer) = oneshot::channel();
    let reply = UnreviewedWorkReply { sender };
    let started = clock.now();
    let returned = catch_unwind(AssertUnwindSafe(move || {
        entry.extension.unreviewed_work_later(closing, reply)
    }));
    let took = (clock.now() - started).to_std().unwrap_or_default();
    let name = entry.id.name();
    if returned.is_err() {
        crate::diagnostics::log_warning(format!(
            "Extension '{name}' panicked when asked about unreviewed work; it was ignored"
        ));
        return Answer::Now(None);
    }
    if took > budget {
        crate::diagnostics::log_warning(format!(
            "Extension '{name}' took {} ms to say whether it holds unreviewed work; \
             the answer was ignored",
            took.as_millis()
        ));
        return Answer::Now(None);
    }
    match answer.try_recv() {
        Ok(Some(said)) => Answer::Now(said.map(|work| objection(&entry.id, &work))),
        Ok(None) => Answer::Owed(Owed {
            extension: entry.id.clone(),
            answer,
        }),
        // The reply was dropped unanswered: no work.
        Err(oneshot::Canceled) => Answer::Now(None),
    }
}

fn objection(extension: &ExtensionId, work: &UnreviewedWork) -> Objection {
    Objection {
        extension: extension.clone(),
        reason: short_reason(work.reason()),
    }
}

/// An owed answer, as the wait for it ended.
enum Waited {
    Objected(Objection),
    /// No work, or a reply dropped unanswered.
    Quiet(ExtensionId),
    /// No answer by the deadline.
    Late(ExtensionId),
}

/// Wait at most `left` by `clock` for the `owed` answers about `target`,
/// asked at `asked_at`, adding them to what `listed` already holds.
async fn settle_owed(
    target: CloseTarget,
    asked_at: DateTime<Local>,
    mut listed: Vec<Objection>,
    owed: Vec<Owed>,
    clock: Clock,
    left: Duration,
) -> UnreviewedWorkAnswers {
    let mut quiet = Vec::new();
    let mut late = Vec::new();
    let waits = owed
        .into_iter()
        .map(|owed| answer_within(owed, clock, left));
    for waited in join_all(waits).await {
        match waited {
            Waited::Objected(objection) => listed.push(objection),
            Waited::Quiet(extension) => quiet.push(extension),
            Waited::Late(extension) => {
                quiet.push(extension.clone());
                late.push(extension);
            }
        }
    }
    UnreviewedWorkAnswers {
        target,
        asked_at,
        listed,
        quiet,
        late,
    }
}

/// One owed answer if it arrives within `left`.
async fn answer_within(owed: Owed, clock: Clock, left: Duration) -> Waited {
    let Owed { extension, answer } = owed;
    let deadline = Box::pin(clock.sleep(left));
    match select(answer, deadline).await {
        Either::Left((Ok(Some(work)), _)) => Waited::Objected(objection(&extension, &work)),
        Either::Left((Ok(None) | Err(oneshot::Canceled), _)) => Waited::Quiet(extension),
        Either::Right(((), _)) => Waited::Late(extension),
    }
}

/// The first line of `reason`, trimmed and cut at [`REASON_MAX_CHARS`].
fn short_reason(reason: &str) -> String {
    let line = reason.lines().next().unwrap_or_default().trim();
    if line.chars().count() <= REASON_MAX_CHARS {
        return line.to_owned();
    }
    let mut cut: String = line.chars().take(REASON_MAX_CHARS - 1).collect();
    cut.push('…');
    cut
}

/// The extensions' answers about closing `target`, those that settled when
/// [`wait_for_answers`] ran, else asked now, leaving out the extensions the
/// person already waived for it with Close anyway. `true` when a reason is
/// left: the prompt for `target` lists it.
pub(crate) fn hold_for_unreviewed_work(app: &mut Signex, target: CloseTarget) -> bool {
    let asked = match app.extensions.close_check.take_answered(target) {
        Some(listed) => listed,
        None => {
            let Asked { listed, quiet, .. } = ask(app, target);
            app.extensions.close_check.keep_quiet(target, quiet);
            listed
        }
    };
    let check = &mut app.extensions.close_check;
    let waived = check.waived_for(target);
    let left: Vec<Objection> = asked
        .into_iter()
        .filter(|o| !waived.contains(&o.extension))
        .collect();
    check.show(target, left);
    check.shown(target).is_some()
}

/// Ask every extension not waived about closing `target` before the close
/// lists the answers (#4149). `None`: all answered, the close goes on now.
/// `Some`: an answer is owed, and the task waits for it at most the budget,
/// then sends `ProjectMsg::UnreviewedWorkAnswered`, on which the close goes
/// on ([`answers_arrived`]). While that wait runs, a new close of `target`
/// waits with it; a wait whose message never came is dropped after
/// [`WAIT_LOST_AFTER`], and the close asks afresh.
pub(crate) fn wait_for_answers(app: &mut Signex, target: CloseTarget) -> Option<Task<Message>> {
    let clock = app.ui_state.io.clock;
    let asked_at = clock.now();
    let check = &mut app.extensions.close_check;
    if check.is_waiting(target, asked_at) {
        return Some(Task::none());
    }
    check.waiting.retain(|(of, _)| *of != target);
    if app.extensions.is_empty() || app.extensions.close_check.has_answered(target) {
        return None;
    }
    let Asked {
        listed,
        quiet,
        owed,
    } = ask(app, target);
    let check = &mut app.extensions.close_check;
    check.keep_quiet(target, quiet);
    if owed.is_empty() {
        check.keep_answers(target, listed);
        return None;
    }
    let took = (clock.now() - asked_at).to_std().unwrap_or_default();
    let left = check.budget.saturating_sub(took);
    check.waiting.push((target, asked_at));
    Some(Task::perform(
        settle_owed(target, asked_at, listed, owed, clock, left),
        |answers| Message::Project(ProjectMsg::UnreviewedWorkAnswered(answers)),
    ))
}

/// Whether the close of `target` waits for its extensions' answers: a new
/// request to close it then leaves the running close alone.
pub(crate) fn is_waiting(app: &Signex, target: CloseTarget) -> bool {
    let now = app.ui_state.io.clock.now();
    app.extensions.close_check.is_waiting(target, now)
}

/// The owed answers about a close arrived or their deadline passed: the
/// answers are kept for the close's next step, and the close it goes on
/// with is returned. `None` for answers no close waits for (a wait taken
/// as lost meanwhile).
pub(crate) fn answers_arrived(
    app: &mut Signex,
    answers: UnreviewedWorkAnswers,
) -> Option<CloseTarget> {
    let UnreviewedWorkAnswers {
        target,
        asked_at,
        listed,
        quiet,
        late,
    } = answers;
    let check = &mut app.extensions.close_check;
    let at = check
        .waiting
        .iter()
        .position(|(of, since)| *of == target && *since == asked_at)?;
    check.waiting.remove(at);
    check.keep_quiet(target, quiet);
    let budget = check.budget.as_millis();
    for extension in &late {
        crate::diagnostics::log_warning(format!(
            "Extension '{}' did not say within {budget} ms whether it holds unreviewed work; \
             the close went on without its answer",
            extension.name()
        ));
    }
    check.keep_answers(target, listed);
    Some(target)
}

/// The answer about closing `target` of each extension this close has not
/// left out (waived, or already quiet).
fn ask(app: &Signex, target: CloseTarget) -> Asked {
    if app.extensions.is_empty() {
        return Asked::default();
    }
    let clock = app.ui_state.io.clock;
    let left_out = app.extensions.close_check.left_out(target);
    let left_out = left_out.as_slice();
    match target {
        CloseTarget::App => app.extensions.ask_about(&Closing::App, clock, left_out),
        CloseTarget::Project(id) => {
            let projects = &app.document_state.projects;
            let Some(project) = projects.iter().find(|p| p.id == id) else {
                return Asked::default();
            };
            let closing = Closing::Project {
                name: &project.data.name,
                folder: Path::new(&project.data.dir),
            };
            app.extensions.ask_about(&closing, clock, left_out)
        }
    }
}

/// Review: the prompt's reasons go, and each extension it listed gets a
/// [`CloseReviewRequested`].
pub(crate) fn review(app: &mut Signex, target: CloseTarget) -> Task<Message> {
    let listed = app.extensions.close_check.take_shown(target);
    let quitting = target == CloseTarget::App;
    Task::batch(listed.into_iter().map(|objection| {
        let asked = CloseReviewRequested {
            reason: objection.reason,
            quitting,
        };
        Task::done(Message::Extension(ExtensionMsg::new(
            objection.extension,
            asked,
        )))
    }))
}

/// Close anyway: the prompt's reasons go, their extensions are not asked
/// about again until this close ends, and each is handed a
/// [`CloseAnywayChosen`] now, before the close goes on (#4206). The tasks
/// their updates return come back to run beside the close.
pub(crate) fn waive(app: &mut Signex, target: CloseTarget) -> Task<Message> {
    let listed = app.extensions.close_check.take_shown(target);
    let quitting = target == CloseTarget::App;
    let notices: Vec<Task<Message>> = (listed.iter())
        .map(|objection| {
            let chosen = CloseAnywayChosen {
                reason: objection.reason.clone(),
                quitting,
            };
            let notice = ExtensionMsg::new(objection.extension.clone(), chosen);
            app.route_extension_message(notice)
        })
        .collect();
    app.extensions.close_check.waive(target, listed);
    Task::batch(notices)
}

/// The close of `target` ended without closing (Cancel), or a new one
/// starts: nothing shown or waived for it stays.
pub(crate) fn forget(app: &mut Signex, target: CloseTarget) {
    app.extensions.close_check.forget(target);
}
