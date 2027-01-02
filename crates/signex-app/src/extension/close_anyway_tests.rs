//! The quit's wait for the extensions told of a Close anyway (#4206): an
//! answer in time closes the window after it, one that never comes is
//! named in Messages at the deadline, and a dropped reply ends the wait at
//! once.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::Task;

use super::{
    CloseAnywayChosen, CloseAnywayReply, Closing, Extension, ExtensionHost, ExtensionMsg,
    UnreviewedWork,
};
use crate::app::{Message, ProjectCloseChoice, ProjectMsg, Signex, WindowMsg};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::io_ports::Clock;
use crate::task_driver::TaskDriver;
use crate::test_scope::OwnLines;

/// What a [`Teller`] does with the reply of its Close anyway notice.
#[derive(Debug, Clone, Copy)]
enum Keeps {
    /// It says it finished from a thread of its own, after this long.
    FinishesAfter(Duration),
    /// It keeps the reply and never answers.
    Never,
    /// It takes the reply and drops it.
    Drops,
}

/// What a [`Teller`] saw: the notices it was sent, and the reply it kept.
#[derive(Debug, Default)]
struct Seen {
    told: usize,
    kept: Option<CloseAnywayReply>,
    finished_at: Option<Instant>,
}

/// An extension that always holds work, so the Exit prompt lists it, and
/// treats its Close anyway notice as `keeps` says.
struct Teller {
    name: &'static str,
    keeps: Keeps,
    seen: Arc<Mutex<Seen>>,
}

impl Extension for Teller {
    fn name(&self) -> &str {
        self.name
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        let Some(chosen) = message.payload::<CloseAnywayChosen>() else {
            return Task::none();
        };
        let mut seen = self.seen.lock().expect("seen");
        seen.told += 1;
        let reply = chosen.reply().expect("the first take gets the reply");
        assert!(chosen.reply().is_none(), "a second take gets none");
        match self.keeps {
            Keeps::FinishesAfter(after) => {
                let seen = Arc::clone(&self.seen);
                std::thread::spawn(move || {
                    std::thread::sleep(after);
                    seen.lock().expect("seen").finished_at = Some(Instant::now());
                    reply.finished();
                });
            }
            Keeps::Never => seen.kept = Some(reply),
            Keeps::Drops => drop(reply),
        }
        Task::none()
    }

    fn unreviewed_work(&self, _closing: &Closing<'_>) -> Option<UnreviewedWork> {
        Some(UnreviewedWork::new("1 suggested edit on Power.snxsch"))
    }
}

/// A booted app with one [`Teller`] named `name`, its Exit prompt up and
/// Close anyway not yet pressed; the quit waits at most `budget`.
fn at_exit_prompt(
    name: &'static str,
    keeps: Keeps,
    budget: Duration,
) -> (TaskDriver, Signex, Arc<Mutex<Seen>>) {
    let seen = Arc::<Mutex<Seen>>::default();
    let teller = Teller {
        name,
        keeps,
        seen: Arc::clone(&seen),
    };
    let host = ExtensionHost::install(vec![Box::new(teller)]).expect("installs");
    let (app, boot) = Signex::new();
    let mut app = app.with_extensions(host);
    let mut driver = TaskDriver::new();
    driver.settle(&mut app, boot).expect("boot settled");
    app.extensions.close_check.budget = budget;
    let quit = Message::Window(WindowMsg::QuitRequested);
    driver.send(&mut app, quit).expect("the quit settled");
    assert!(
        app.ui_state.app_quit_confirm.is_some(),
        "fixture: the prompt"
    );
    (driver, app, seen)
}

fn close_anyway(driver: &mut TaskDriver, app: &mut Signex) {
    let choice = Message::Project(ProjectMsg::AppQuitConfirm(ProjectCloseChoice::CloseAnyway));
    driver.send(app, choice).expect("Close anyway settled");
}

fn named_late(caught: &OwnLines, name: &str) -> usize {
    caught.count(&format!("Extension '{name}' did not say within"))
}

/// Press Close anyway and run the quit until the extension is told: the task
/// left is the quit's wait for its reply.
fn close_anyway_until_told(
    driver: &mut TaskDriver,
    app: &mut Signex,
    seen: &Arc<Mutex<Seen>>,
) -> Task<Message> {
    /// More steps than the quit takes before it tells anybody.
    const STEPS: usize = 20;
    let choice = Message::Project(ProjectMsg::AppQuitConfirm(ProjectCloseChoice::CloseAnyway));
    let mut waiting = app.update(choice);
    for _ in 0..STEPS {
        if seen.lock().expect("seen").told > 0 {
            break;
        }
        let messages = driver.outputs(waiting).expect("the quit goes on");
        waiting = Task::batch(messages.into_iter().map(|message| app.update(message)));
    }
    assert!(!driver.has_exited(), "fixture: the quit waits");
    assert_eq!(seen.lock().expect("seen").told, 1, "fixture: told");
    waiting
}

/// An answer 50 ms after the notice: the window closes after it, and
/// Messages names nobody.
#[test]
fn an_answer_in_time_closes_the_window_after_it() {
    let _root = IsolatedConfigRoot::new();
    let name = "teller_4206_in_time";
    let after = Duration::from_millis(50);
    let budget = Duration::from_secs(30);
    let (mut driver, mut app, seen) = at_exit_prompt(name, Keeps::FinishesAfter(after), budget);
    let caught = OwnLines::begin();
    let started = Instant::now();

    close_anyway(&mut driver, &mut app);

    assert!(driver.has_exited(), "the quit went on");
    let seen = seen.lock().expect("seen");
    assert_eq!(seen.told, 1, "told once");
    let finished = seen.finished_at.expect("it finished");
    assert!(finished >= started + after, "fixture: it answered late");
    assert!(started.elapsed() < budget, "the deadline did not pass");
    assert_eq!(
        named_late(&caught, name),
        0,
        "an answer in time is not named"
    );
}

/// A reply kept and never answered: the quit goes on at the deadline, and
/// Messages names the extension.
#[test]
fn no_answer_quits_at_the_deadline_and_names_the_extension() {
    let _root = IsolatedConfigRoot::new();
    let name = "teller_4206_silent";
    let (mut driver, mut app, seen) = at_exit_prompt(name, Keeps::Never, Duration::from_secs(30));
    // A fixed clock ends the deadline at once: no real wait.
    app.configure_clock(Clock::Fixed(chrono::Local::now()));
    let caught = OwnLines::begin();

    close_anyway(&mut driver, &mut app);

    assert!(driver.has_exited(), "the quit went on");
    let seen = seen.lock().expect("seen");
    assert_eq!(seen.told, 1, "told once");
    assert!(seen.kept.is_some(), "fixture: it never answered");
    assert_eq!(named_late(&caught, name), 1, "Messages names it");
}

/// A second quit asked for while the wait runs does not run the quit gate
/// again: the extension, which still holds work, is not asked, no Exit
/// prompt opens under the window about to close, and the quit exits once
/// the wait ends.
#[test]
fn a_second_quit_during_the_wait_opens_no_prompt() {
    let _root = IsolatedConfigRoot::new();
    let name = "teller_4206_second_quit";
    let (mut driver, mut app, seen) = at_exit_prompt(name, Keeps::Never, Duration::from_secs(30));
    let waiting = close_anyway_until_told(&mut driver, &mut app, &seen);
    assert!(
        app.ui_state.app_quit_confirm.is_none(),
        "fixture: no prompt"
    );

    let again = app.update(Message::Window(WindowMsg::QuitRequested));
    driver
        .settle(&mut app, again)
        .expect("the second quit settled");

    assert!(app.ui_state.app_quit_confirm.is_none(), "no prompt opened");
    assert!(!driver.has_exited(), "the wait still runs");
    let reply = seen
        .lock()
        .expect("seen")
        .kept
        .take()
        .expect("it kept the reply");
    reply.finished();
    driver.settle(&mut app, waiting).expect("the wait settled");
    assert!(driver.has_exited(), "the quit exits when the wait ends");
    assert!(app.ui_state.app_quit_confirm.is_none());
    assert_eq!(seen.lock().expect("seen").told, 1, "told once");
}

/// [`at_exit_prompt`] with the main window open, as a person quits: the
/// quit waits for the reply, and the window stays usable meanwhile.
fn at_exit_prompt_with_a_window(
    name: &'static str,
) -> (TaskDriver, Signex, Arc<Mutex<Seen>>, Task<Message>) {
    let (mut driver, mut app, seen) = at_exit_prompt(name, Keeps::Never, Duration::from_secs(30));
    app.ui_state.main_window_opened = true;
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    let waiting = close_anyway_until_told(&mut driver, &mut app, &seen);
    (driver, app, seen, waiting)
}

/// The quit has a last wait before and after the extension is told (#4567);
/// the owed library updates are named once.
#[test]
fn a_close_anyway_names_the_owed_library_updates_once() {
    let _root = IsolatedConfigRoot::new();
    let name = "teller_4567_owed";
    let (mut driver, mut app, seen) = at_exit_prompt(name, Keeps::Drops, Duration::from_secs(30));
    let owing = std::path::Path::new("/p/Opamp.snxsym");
    (app.library.owed_cascades).set(owing, &[uuid::Uuid::now_v7()]);
    let lines = OwnLines::begin();

    close_anyway(&mut driver, &mut app);

    assert!(driver.has_exited(), "the quit went on");
    assert_eq!(seen.lock().expect("seen").told, 1, "fixture: told");
    let named = lines.count("Quit with rows still awaiting an update from: Opamp");
    assert_eq!(named, 1);
}

/// An edit in the quit's last wait (#4567) is asked about before anybody is
/// told of the Close anyway, and after Cancel there nobody is.
#[test]
fn a_quit_called_off_in_its_last_wait_tells_nobody() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().expect("tempdir");
    let name = "teller_4567_called_off";
    let (mut driver, mut app, seen) = at_exit_prompt(name, Keeps::Drops, Duration::from_secs(30));
    let choose = |choice| Message::Project(ProjectMsg::AppQuitConfirm(choice));

    let last_wait = app.update(choose(ProjectCloseChoice::CloseAnyway));
    let edited = dir.path().join("edited-4567.snxsch");
    app.document_state.mark_document_dirty(&edited);
    driver
        .settle(&mut app, last_wait)
        .expect("the quit settled");

    assert!(!driver.has_exited(), "the quit exited and lost the edit");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    assert_eq!(confirm.expect("the Exit confirm").dirty_paths, [edited]);
    driver
        .send(&mut app, choose(ProjectCloseChoice::Cancel))
        .expect("Cancel settled");
    assert!(!driver.has_exited());
    assert_eq!(
        seen.lock().expect("seen").told,
        0,
        "the quit was called off"
    );
}

fn answer(seen: &Arc<Mutex<Seen>>) {
    let reply = seen.lock().expect("seen").kept.take();
    reply.expect("it kept the reply").finished();
}

/// #4536 review point 5: a board edited while the quit waits for the
/// reply is asked about before the window closes, as after the other quit
/// waits; the extension is not told again.
#[test]
fn an_edit_during_the_wait_is_asked_about_before_the_window_closes() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().expect("tempdir");
    let name = "teller_4206_edit_in_wait";
    let (mut driver, mut app, seen, waiting) = at_exit_prompt_with_a_window(name);

    let edited = dir.path().join("edited-4206.snxpcb");
    let board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    app.open_pcb_tab(edited.clone(), "edited".into(), board);
    app.document_state.mark_document_dirty(&edited);
    answer(&seen);
    driver.settle(&mut app, waiting).expect("the wait settled");

    assert!(!driver.has_exited(), "the quit exited and lost the edit");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("the Exit confirm opened again");
    assert!(
        confirm.dirty_paths.contains(&edited),
        "{:?}",
        confirm.dirty_paths
    );
    assert_eq!(seen.lock().expect("seen").told, 1, "told once");
}

/// The control of the test above: with the window open and nothing edited
/// in the wait, the answer closes the window.
#[test]
fn with_a_window_and_no_edit_the_answer_closes_the_window() {
    let _root = IsolatedConfigRoot::new();
    let name = "teller_4206_window_no_edit";
    let (mut driver, mut app, seen, waiting) = at_exit_prompt_with_a_window(name);

    answer(&seen);
    driver.settle(&mut app, waiting).expect("the wait settled");

    assert!(driver.has_exited(), "the window closed");
    assert!(app.ui_state.app_quit_confirm.is_none());
}

/// A reply dropped unanswered ends the wait at once: a 30 s budget is not
/// waited out, and nobody is named.
#[test]
fn a_dropped_reply_goes_on_at_once() {
    let _root = IsolatedConfigRoot::new();
    let name = "teller_4206_drops";
    let budget = Duration::from_secs(30);
    let (mut driver, mut app, seen) = at_exit_prompt(name, Keeps::Drops, budget);
    let caught = OwnLines::begin();
    let started = Instant::now();

    close_anyway(&mut driver, &mut app);

    assert!(driver.has_exited(), "the quit went on");
    assert!(
        started.elapsed() < budget / 2,
        "the deadline was not waited"
    );
    assert_eq!(seen.lock().expect("seen").told, 1, "told once");
    assert_eq!(named_late(&caught, name), 0, "a dropped reply is not named");
}
