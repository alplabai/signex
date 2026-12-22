//! The deferred close and quit hook (#4149): the host waits for an owed
//! answer at most the budget. One that never comes is ignored and the quit
//! goes on; one that comes in time opens the Exit prompt on its reason.

use std::sync::{Arc, Mutex};

use super::close_check::CloseTarget;
use super::{Closing, Extension, ExtensionHost, UnreviewedWork, UnreviewedWorkReply};
use crate::app::{Message, ProjectCloseChoice, ProjectMsg, Signex, WindowMsg};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::io_ports::Clock;
use crate::task_driver::TaskDriver;

/// A [`Later`]'s name.
pub(crate) const NAME: &str = "deferred";
/// The reason a test sends through a [`Later`]'s reply.
pub(crate) const REASON: &str = "2 suggested edits on Power.snxsch";

/// What a [`Later`] was asked, and the reply it keeps unanswered.
#[derive(Debug, Default)]
pub(crate) struct Kept {
    pub asked: usize,
    pub reply: Option<UnreviewedWorkReply>,
}

/// An extension that keeps its reply and answers only when a test sends it.
struct Later {
    kept: Arc<Mutex<Kept>>,
}

/// One [`Later`], installed, and what it keeps.
pub(crate) fn later() -> (ExtensionHost, Arc<Mutex<Kept>>) {
    let kept = Arc::<Mutex<Kept>>::default();
    let later = Later {
        kept: Arc::clone(&kept),
    };
    let host = ExtensionHost::install(vec![Box::new(later)]).expect("installs");
    (host, kept)
}

impl Extension for Later {
    fn name(&self) -> &str {
        NAME
    }

    fn unreviewed_work_later(&self, _closing: &Closing<'_>, reply: UnreviewedWorkReply) {
        let mut kept = self.kept.lock().expect("kept");
        kept.asked += 1;
        kept.reply = Some(reply);
    }
}

/// A booted app with its main window open and one [`Later`].
fn booted() -> (TaskDriver, Signex, Arc<Mutex<Kept>>) {
    let (host, kept) = later();
    let (app, boot) = Signex::new();
    let mut app = app.with_extensions(host);
    let mut driver = TaskDriver::new();
    driver.settle(&mut app, boot).expect("boot settled");
    (driver, app, kept)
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
fn a_deferred_hook_that_never_answers_is_ignored_and_the_quit_exits() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, kept) = booted();
    // A fixed clock ends the deadline at once: no real wait.
    app.configure_clock(Clock::Fixed(chrono::Local::now()));

    let quit = Message::Window(WindowMsg::QuitRequested);
    driver.send(&mut app, quit).expect("the quit settled");

    let kept = kept.lock().expect("kept");
    assert_eq!(kept.asked, 1, "asked once");
    assert!(kept.reply.is_some(), "fixture: it never answered");
    assert!(app.ui_state.app_quit_confirm.is_none(), "no prompt");
    assert!(driver.has_exited(), "the quit exits");
}

#[test]
fn a_deferred_answer_in_time_opens_the_exit_prompt_on_its_reason() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, kept) = booted();

    let waiting = app.update(Message::Window(WindowMsg::QuitRequested));
    assert!(
        app.ui_state.app_quit_confirm.is_none(),
        "the quit waits for the answer"
    );
    let reply = kept
        .lock()
        .expect("kept")
        .reply
        .take()
        .expect("it was asked");
    reply.send(Some(UnreviewedWork::new(REASON)));
    driver
        .settle(&mut app, waiting)
        .expect("the answer settled");

    assert!(app.ui_state.app_quit_confirm.is_some(), "the prompt is up");
    assert_eq!(listed(&app), vec![(NAME.into(), REASON.into())]);
    assert!(!driver.has_exited(), "an objection never quits by itself");
    assert_eq!(kept.lock().expect("kept").asked, 1, "asked once");
}

/// An extension on the synchronous hook that objects at once.
struct Objector;

impl Extension for Objector {
    fn name(&self) -> &str {
        "objector"
    }

    fn unreviewed_work(&self, _closing: &Closing<'_>) -> Option<UnreviewedWork> {
        Some(UnreviewedWork::new(REASON))
    }
}

/// A close asks each extension once: after Close anyway the quit's next
/// step leaves out the waived objector and the extension that never
/// answered, and the quit exits.
#[test]
fn close_anyway_after_a_missing_answer_asks_no_extension_again_and_quits() {
    let _root = IsolatedConfigRoot::new();
    let kept = Arc::<Mutex<Kept>>::default();
    let later = Later {
        kept: Arc::clone(&kept),
    };
    let host = ExtensionHost::install(vec![Box::new(Objector), Box::new(later)]).expect("installs");
    let (app, boot) = Signex::new();
    let mut app = app.with_extensions(host);
    let mut driver = TaskDriver::new();
    driver.settle(&mut app, boot).expect("boot settled");
    // A fixed clock ends the deadline at once: no real wait.
    app.configure_clock(Clock::Fixed(chrono::Local::now()));

    let quit = Message::Window(WindowMsg::QuitRequested);
    driver.send(&mut app, quit).expect("the quit settled");
    assert_eq!(
        listed(&app),
        vec![("objector".into(), REASON.into())],
        "fixture: the objector's stage is up"
    );

    let close_anyway =
        Message::Project(ProjectMsg::AppQuitConfirm(ProjectCloseChoice::CloseAnyway));
    driver
        .send(&mut app, close_anyway)
        .expect("Close anyway settled");

    assert_eq!(kept.lock().expect("kept").asked, 1, "asked once per close");
    assert!(driver.has_exited(), "Close anyway quits");
}
