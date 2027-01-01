//! The close and quit hook (#3897): with no extension objecting a quit goes
//! on as before; an objection opens the Exit prompt on its reason, where
//! Review, Close anyway and Cancel each do what they say; an extension that
//! panics or answers too late is ignored and the quit goes on. The Close
//! Project side is tested in `close_project/unreviewed_tests.rs`, the
//! prompt as drawn in `unreviewed_work_tests.rs`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::Task;

use super::close_check::CloseTarget;
use super::{
    CloseAnywayChosen, CloseReviewRequested, ClosedAnyway, Closing, Extension, ExtensionHost,
    ExtensionMsg, UnreviewedWork,
};
use crate::app::{Message, ProjectCloseChoice, ProjectMsg, Signex, WindowMsg};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::task_driver::TaskDriver;

/// The reason a [`Holder`] gives.
pub(crate) const REASON: &str = "3 suggested edits on Power.snxsch";
/// A [`Holder`]'s name.
pub(crate) const HOLDER: &str = "holder";

/// What a [`Holder`] answers when asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    /// No unreviewed work.
    Nothing,
    /// [`REASON`].
    Holds,
    /// It panics.
    Panics,
    /// [`REASON`], after 30 ms.
    Slow,
    /// [`REASON`] with how often it was asked, so each answer differs.
    Counts,
}

/// A second extension's name, one that holds no work.
pub(crate) const QUIET: &str = "quiet";

/// What a [`Holder`] was asked about, and the reviews and Close anyway
/// notices it was sent.
#[derive(Debug, Default)]
pub(crate) struct Log {
    /// `"app"` for a quit, else the closing project's name.
    pub asked: Vec<String>,
    pub reviewed: Vec<CloseReviewRequested>,
    /// Each Close anyway notice's reason and what it said is closing.
    pub closed_anyway: Vec<(String, ClosedAnyway)>,
}

pub(crate) type Shared = Arc<Mutex<Log>>;

/// An extension that answers the close and quit hook with `answer`.
pub(crate) struct Holder {
    name: &'static str,
    answer: Answer,
    log: Shared,
}

impl Extension for Holder {
    fn name(&self) -> &str {
        self.name
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        let mut log = self.log.lock().expect("log");
        if let Some(asked) = message.payload::<CloseReviewRequested>() {
            log.reviewed.push(asked.clone());
        }
        // The reply is never taken: the quit goes on at once.
        if let Some(chosen) = message.payload::<CloseAnywayChosen>() {
            let closing = chosen.closing.clone();
            log.closed_anyway.push((chosen.reason.clone(), closing));
        }
        Task::none()
    }

    fn unreviewed_work(&self, closing: &Closing<'_>) -> Option<UnreviewedWork> {
        let what = match closing {
            Closing::App => "app".to_owned(),
            Closing::Project { name, .. } => (*name).to_owned(),
        };
        let asked = {
            let mut log = self.log.lock().expect("log");
            log.asked.push(what);
            log.asked.len()
        };
        match self.answer {
            Answer::Nothing => None,
            Answer::Holds => Some(UnreviewedWork::new(REASON)),
            Answer::Panics => panic!("the hook failed"),
            Answer::Slow => {
                std::thread::sleep(Duration::from_millis(30));
                Some(UnreviewedWork::new(REASON))
            }
            Answer::Counts => Some(UnreviewedWork::new(format!("{REASON} (asked {asked})"))),
        }
    }
}

/// One [`Holder`] answering `answer`, installed, and its log.
pub(crate) fn holder(answer: Answer) -> (ExtensionHost, Shared) {
    let log = Shared::default();
    let host = ExtensionHost::install(vec![Box::new(Holder {
        name: HOLDER,
        answer,
        log: Arc::clone(&log),
    })])
    .expect("installs");
    (host, log)
}

/// The budget a test of a [`Holder`] answering `answer` runs with. The
/// hook is timed on the system clock, so a budget one busy machine can
/// outrun drops an answer at random (#4538). A slow answer sleeps 30 ms,
/// so 1 ms is always past; any other answers at once, and a minute is
/// never past, however long the test thread is held up.
pub(crate) fn budget_for(answer: Answer) -> Duration {
    match answer {
        Answer::Slow => Duration::from_millis(1),
        _ => Duration::from_secs(60),
    }
}

/// A [`Holder`] answering `answer` and, installed after it, one named
/// [`QUIET`] that holds nothing; their logs, in that order.
pub(crate) fn holder_and_quiet(answer: Answer) -> (ExtensionHost, Shared, Shared) {
    let (log, quiet_log) = (Shared::default(), Shared::default());
    let host = ExtensionHost::install(vec![
        Box::new(Holder {
            name: HOLDER,
            answer,
            log: Arc::clone(&log),
        }),
        Box::new(Holder {
            name: QUIET,
            answer: Answer::Nothing,
            log: Arc::clone(&quiet_log),
        }),
    ])
    .expect("installs");
    (host, log, quiet_log)
}

/// A booted app with its main window open and one [`Holder`]; a slow
/// answer is over the budget, any other within it ([`budget_for`]).
fn booted(answer: Answer) -> (TaskDriver, Signex, Shared) {
    let (host, log) = holder(answer);
    boot_with(host, log, budget_for(answer))
}

fn boot_with(host: ExtensionHost, log: Shared, budget: Duration) -> (TaskDriver, Signex, Shared) {
    let (app, boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.extensions.close_check.budget = budget;
    let mut driver = TaskDriver::new();
    driver.settle(&mut app, boot).expect("boot settled");
    (driver, app, log)
}

fn quit(driver: &mut TaskDriver, app: &mut Signex) {
    let quit = Message::Window(WindowMsg::QuitRequested);
    driver.send(app, quit).expect("the quit settled");
}

fn choose(driver: &mut TaskDriver, app: &mut Signex, choice: ProjectCloseChoice) {
    let message = Message::Project(ProjectMsg::AppQuitConfirm(choice));
    driver.send(app, message).expect("the choice settled");
}

fn listed(app: &Signex) -> Vec<(String, String)> {
    let shown = app.extensions.close_check.shown(CloseTarget::App);
    shown.map_or_else(Vec::new, |listed| {
        listed
            .iter()
            .map(|o| (o.extension.name().to_owned(), o.reason.clone()))
            .collect()
    })
}

#[test]
fn with_no_extension_objecting_the_quit_exits_as_before() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, log) = booted(Answer::Nothing);

    quit(&mut driver, &mut app);

    let asked = log.lock().expect("log").asked.clone();
    assert!(
        !asked.is_empty() && asked.iter().all(|a| a == "app"),
        "{asked:?}"
    );
    assert!(app.ui_state.app_quit_confirm.is_none(), "no prompt");
    assert!(driver.has_exited(), "the quit exits");
}

#[test]
fn an_objection_opens_the_exit_prompt_on_its_reason() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, _log) = booted(Answer::Holds);

    quit(&mut driver, &mut app);

    assert!(app.ui_state.app_quit_confirm.is_some(), "the prompt is up");
    assert_eq!(listed(&app), vec![(HOLDER.into(), REASON.into())]);
    assert!(!driver.has_exited(), "an objection never quits by itself");
    assert_eq!(
        driver.cancelled_quits(),
        0,
        "the request waits for an answer"
    );
}

#[test]
fn review_keeps_the_app_open_and_asks_the_extension_to_show_its_work() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, log) = booted(Answer::Holds);
    quit(&mut driver, &mut app);

    choose(&mut driver, &mut app, ProjectCloseChoice::Review);

    assert!(app.ui_state.app_quit_confirm.is_none(), "the prompt closed");
    assert!(listed(&app).is_empty());
    assert!(!driver.has_exited(), "Review does not quit");
    assert_eq!(
        driver.cancelled_quits(),
        1,
        "the system request is declined"
    );
    let reviewed = &log.lock().expect("log").reviewed;
    assert_eq!(reviewed.len(), 1, "{reviewed:?}");
    assert_eq!(reviewed[0].reason, REASON);
    assert!(reviewed[0].quitting);
}

#[test]
fn close_anyway_quits_although_the_extension_still_holds_its_work() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, log) = booted(Answer::Holds);
    quit(&mut driver, &mut app);

    choose(&mut driver, &mut app, ProjectCloseChoice::CloseAnyway);

    assert!(driver.has_exited(), "Close anyway always quits");
    assert!(log.lock().expect("log").reviewed.is_empty());
}

/// #4206: Close anyway on Exit tells the extension it listed, once, that
/// the quit goes on; an extension that held nothing is told nothing.
#[test]
fn close_anyway_on_exit_tells_each_listed_extension_once() {
    let _root = IsolatedConfigRoot::new();
    let (host, log, quiet_log) = holder_and_quiet(Answer::Holds);
    let budget = budget_for(Answer::Holds);
    let (mut driver, mut app, _) = boot_with(host, Shared::clone(&log), budget);
    quit(&mut driver, &mut app);
    assert_eq!(listed(&app), vec![(HOLDER.into(), REASON.into())]);

    choose(&mut driver, &mut app, ProjectCloseChoice::CloseAnyway);

    assert!(driver.has_exited(), "Close anyway always quits");
    let log = log.lock().expect("log");
    let told = vec![(REASON.to_owned(), ClosedAnyway::App)];
    assert_eq!(log.closed_anyway, told);
    assert!(log.reviewed.is_empty());
    let quiet = quiet_log.lock().expect("log");
    assert!(quiet.closed_anyway.is_empty() && quiet.reviewed.is_empty());
}

/// Review sends no Close anyway notice, and Cancel neither.
#[test]
fn review_and_cancel_send_no_close_anyway_notice() {
    let _root = IsolatedConfigRoot::new();
    for choice in [ProjectCloseChoice::Review, ProjectCloseChoice::Cancel] {
        let (mut driver, mut app, log) = booted(Answer::Holds);
        quit(&mut driver, &mut app);
        choose(&mut driver, &mut app, choice);
        let log = log.lock().expect("log");
        assert!(log.closed_anyway.is_empty(), "{choice:?}");
    }
}

/// The waiver names the extension, not its reason: a reason that changes
/// on every ask still quits on one Close anyway.
#[test]
fn close_anyway_quits_although_the_reason_changes_on_every_ask() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, _log) = booted(Answer::Counts);
    quit(&mut driver, &mut app);
    assert_eq!(listed(&app).len(), 1, "fixture: the extension stage");

    choose(&mut driver, &mut app, ProjectCloseChoice::CloseAnyway);

    assert!(driver.has_exited(), "Close anyway always quits");
}

/// A quit whose extension stage was waived with Close anyway, with a kept
/// keyboard shortcuts draft behind it: the Exit prompt is up on that draft.
fn waived_with_unsaved_prompt_up(answer: Answer) -> (TaskDriver, Signex, Shared) {
    let (mut driver, mut app, log) = booted(answer);
    app.ui_state.preferences_pages.keymap_draft_kept = true;
    quit(&mut driver, &mut app);
    choose(&mut driver, &mut app, ProjectCloseChoice::CloseAnyway);
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    assert!(
        confirm.is_some_and(|c| c.keymap_draft),
        "fixture: the unsaved prompt is up"
    );
    assert!(listed(&app).is_empty(), "fixture: the reason was waived");
    (driver, app, log)
}

/// #4206: the quit had not gone through when Close anyway was pressed, so
/// a Cancel on the unsaved stage after it tells nobody, and a later quit
/// does not carry the notice either.
#[test]
fn close_anyway_then_cancel_on_the_unsaved_stage_sends_no_notice() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, log) = waived_with_unsaved_prompt_up(Answer::Holds);
    assert!(log.lock().expect("log").closed_anyway.is_empty(), "not yet");

    choose(&mut driver, &mut app, ProjectCloseChoice::Cancel);
    assert!(!driver.has_exited(), "Cancel does not quit");
    assert!(log.lock().expect("log").closed_anyway.is_empty());

    app.ui_state.preferences_pages.keymap_draft_kept = false;
    quit(&mut driver, &mut app);
    assert_eq!(listed(&app), vec![(HOLDER.into(), REASON.into())]);
    assert!(log.lock().expect("log").closed_anyway.is_empty());
}

/// #4206: Discard All on the unsaved stage after Close anyway quits, and
/// the extension is told once, as the quit goes through.
#[test]
fn close_anyway_then_discard_on_the_unsaved_stage_sends_the_notice_once() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, log) = waived_with_unsaved_prompt_up(Answer::Holds);

    choose(&mut driver, &mut app, ProjectCloseChoice::DiscardAll);

    assert!(driver.has_exited(), "Discard All quits");
    let told = vec![(REASON.to_owned(), ClosedAnyway::App)];
    assert_eq!(log.lock().expect("log").closed_anyway, told);
}

/// A waived quit that ended without exiting (a failed Save All (exit)
/// takes the prompt down and declines) leaves no waiver: the next quit
/// the person starts lists the reason again.
#[test]
fn a_quit_started_after_a_waived_quit_ended_lists_the_reason_again() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, _log) = waived_with_unsaved_prompt_up(Answer::Holds);
    app.ui_state.app_quit_confirm = None;

    quit(&mut driver, &mut app);

    assert_eq!(listed(&app), vec![(HOLDER.into(), REASON.into())]);
    assert!(!driver.has_exited());
}

/// The detached Exit prompt's window vanishing is a Cancel: the waiver
/// goes with it, so even a step of a quit asks the extension again.
#[test]
fn a_vanished_exit_prompt_leaves_no_waiver() {
    let _root = IsolatedConfigRoot::new();
    let (_driver, mut app, _log) = waived_with_unsaved_prompt_up(Answer::Holds);

    let _ = app.app_quit_prompt_vanished();
    assert!(
        app.ui_state.app_quit_confirm.is_none(),
        "the prompt is gone"
    );

    let _ = app.handle_app_quit_requested();
    assert_eq!(listed(&app), vec![(HOLDER.into(), REASON.into())]);
}

#[test]
fn cancel_keeps_the_app_open_and_the_next_quit_asks_again() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, log) = booted(Answer::Holds);
    quit(&mut driver, &mut app);

    choose(&mut driver, &mut app, ProjectCloseChoice::Cancel);

    assert!(app.ui_state.app_quit_confirm.is_none(), "the prompt closed");
    assert!(!driver.has_exited(), "Cancel does not quit");
    assert_eq!(
        driver.cancelled_quits(),
        1,
        "the system request is declined"
    );
    assert!(log.lock().expect("log").reviewed.is_empty());

    quit(&mut driver, &mut app);
    assert_eq!(listed(&app), vec![(HOLDER.into(), REASON.into())]);
    assert_eq!(log.lock().expect("log").asked.len(), 2);
}

/// The stage's prompt offers no save or discard: a forced one leaves it up.
#[test]
fn a_save_or_discard_sent_to_the_extension_stage_leaves_it_up() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, _log) = booted(Answer::Holds);
    quit(&mut driver, &mut app);

    for choice in [ProjectCloseChoice::SaveAll, ProjectCloseChoice::DiscardAll] {
        choose(&mut driver, &mut app, choice);
        assert!(app.ui_state.app_quit_confirm.is_some(), "{choice:?}");
        assert_eq!(listed(&app).len(), 1, "{choice:?}");
    }
    assert!(!driver.has_exited());
}

#[test]
fn an_extension_that_panics_is_ignored_and_the_quit_exits() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, log) = booted(Answer::Panics);

    quit(&mut driver, &mut app);

    assert!(!log.lock().expect("log").asked.is_empty(), "it was asked");
    assert!(app.ui_state.app_quit_confirm.is_none(), "no prompt");
    assert!(driver.has_exited(), "the quit exits");
}

#[test]
fn an_answer_past_the_budget_is_ignored_and_the_quit_exits() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, log) = booted(Answer::Slow);

    quit(&mut driver, &mut app);

    assert!(!log.lock().expect("log").asked.is_empty(), "it was asked");
    assert!(app.ui_state.app_quit_confirm.is_none(), "no prompt");
    assert!(driver.has_exited(), "the quit exits");
}

/// The same slow answer within the budget objects: the budget is what
/// ignored it above, not the answer.
#[test]
fn a_slow_answer_within_the_budget_objects() {
    let (mut host, _log) = holder(Answer::Slow);
    host.close_check.budget = budget_for(Answer::Nothing);
    let clock = crate::io_ports::Clock::System;
    assert_eq!(host.unreviewed_work(&Closing::App, clock).len(), 1);
}

/// Only the first line is listed, cut at 160 characters.
#[test]
fn a_long_reason_is_cut_to_its_first_line_and_160_characters() {
    struct Long;
    impl Extension for Long {
        fn name(&self) -> &str {
            "long"
        }
        fn unreviewed_work(&self, _closing: &Closing<'_>) -> Option<UnreviewedWork> {
            Some(UnreviewedWork::new(format!(
                "{}\nsecond line",
                "x".repeat(400)
            )))
        }
    }
    let host = ExtensionHost::install(vec![Box::new(Long)]).expect("installs");
    let asked = host.unreviewed_work(&Closing::App, crate::io_ports::Clock::System);
    let reason = &asked[0].reason;
    assert_eq!(reason.chars().count(), 160);
    assert!(reason.ends_with('…') && !reason.contains("second"));
}
