//! A failed edit of a library profile stays listed, and its profile marked
//! not saved, until it is applied again or dropped (#4220). Each runner of
//! the writes (the queue's worker, New Project, the quit's flush) lists it
//! the same way; a later edit that lands does not take it off.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use iced::Task;
use signex_erc::{RuleKind, Severity};

use crate::app::state::NotSavedAtQuit;
use crate::app::state::rule_profile_ui::QueuedWrite;
use crate::app::{FileMsg, Message, ProjectCloseChoice, ProjectMsg, Signex, WindowMsg};
use crate::persist::run_task::outputs;
use crate::preferences::ProfilesMsg;
use crate::rule_profiles::RuleEdit;
use crate::task_driver::TaskDriver;
use crate::test_scope::TestScope;

fn app() -> Signex {
    let (mut app, _) = Signex::new();
    app.document_state.machine_rules.severity.clear();
    app.document_state.machine_rules.pin_matrix.clear();
    app
}

/// The profile "Company", with no rules of its own, in the test's own
/// library, listed and selected on the page. Returns the library folder.
fn library_with_company(app: &mut Signex) -> PathBuf {
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    std::fs::create_dir_all(&lib).unwrap();
    crate::rule_profiles::save_named_profile(&lib, "Company", "1.0", Default::default(), false)
        .unwrap();
    relist(app, &lib);
    let _ = app.handle_profiles_message(ProfilesMsg::Selected("Company".into()));
    lib
}

fn relist(app: &mut Signex, lib: &Path) {
    let listing = crate::rule_profiles::list_library(Some(lib));
    let _ = app.handle_profiles_message(ProfilesMsg::Listed(std::sync::Arc::new(listing)));
}

fn cell(edit_cell: u8, severity: Severity) -> RuleEdit {
    RuleEdit::PinCell(edit_cell, edit_cell, severity)
}

/// Queue `edit` of `name`; returns its place in the order.
fn queue(app: &mut Signex, name: &str, edit: RuleEdit) -> u64 {
    let write = QueuedWrite::ProfileEdit {
        name: name.into(),
        edit,
    };
    let _ = app.submit_profile_write(name, write);
    let pending = app.pending_profile_writes();
    pending.last().expect("setup: queued").seq
}

/// Run every queued write as the queue's worker does, applying each report.
fn worker_runs_the_queue(app: &mut Signex, lib: &Path) {
    while let Some(write) = app.running_profile_write() {
        let ran = write.run(lib);
        let _ = app.handle_profile_write_finished(&ran);
    }
}

fn missing(app: &Signex, key: &str) -> Vec<u64> {
    let changes = app.document_state.missing_profile_changes();
    changes.of(key).map(|change| change.seq).collect()
}

/// The pin matrix the profile file `name` holds.
fn pin_matrix(lib: &Path, name: &str) -> BTreeMap<String, String> {
    let file = lib.join(crate::rule_profiles::file_name_for(name));
    let bytes = std::fs::read(file).unwrap();
    let profile = signex_types::project::RuleProfile::from_json_bytes(&bytes).unwrap();
    profile.erc.pin_matrix
}

/// The pin matrix after `edits`, from the empty one.
fn matrix_with(edits: &[RuleEdit]) -> BTreeMap<String, String> {
    let mut erc = signex_types::project::ErcRules::default();
    for edit in edits {
        edit.apply(&mut erc);
    }
    erc.pin_matrix
}

/// Edit 1 of "Company" fails once; edit 2 lands after it. Returns the two
/// places in the order.
fn edit_1_fails_and_edit_2_waits(app: &mut Signex) -> (u64, u64) {
    let one = queue(app, "Company", cell(1, Severity::Off));
    app.profile_write_gate.fail_write(one, "disk full");
    let two = queue(app, "Company", cell(2, Severity::Warning));
    (one, two)
}

/// The queue's worker: edit 1 fails and edit 2 lands. Edit 1 stays listed;
/// applied again, it lands and leaves the list, and the file holds both.
#[test]
fn the_worker_lists_a_failed_edit_until_it_is_applied_again() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    assert!(shows_saved(&app), "setup: Saved before any edit");
    let (one, _) = edit_1_fails_and_edit_2_waits(&mut app);

    worker_runs_the_queue(&mut app, &lib);
    assert_eq!(missing(&app, "company"), vec![one], "a later edit landed");
    assert_eq!(
        pin_matrix(&lib, "Company"),
        matrix_with(&[cell(2, Severity::Warning)]),
        "setup: edit 1 is not in the file"
    );
    relist(&mut app, &lib);
    assert!(!shows_saved(&app), "edit 1 is missing, so not Saved");

    // The worker's task is not run: the test runs the queue itself.
    let _ = app.handle_profiles_message(ProfilesMsg::MissingChangeApplyAgainRequested(one));
    worker_runs_the_queue(&mut app, &lib);

    assert!(missing(&app, "company").is_empty(), "applied again");
    assert_eq!(
        pin_matrix(&lib, "Company"),
        matrix_with(&[cell(2, Severity::Warning), cell(1, Severity::Off)])
    );
    relist(&mut app, &lib);
    assert!(shows_saved(&app), "Saved once edit 1 landed");
}

fn shows_saved(app: &Signex) -> bool {
    crate::preferences::profiles_page_texts(app)
        .iter()
        .any(|t| t == "Saved")
}

/// New Project's drain: edit 1 fails and edit 2 lands. Edit 1 stays listed;
/// dropped, it leaves the list and nothing is written.
#[test]
fn new_project_lists_a_failed_edit_until_it_is_dropped() {
    let _scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let (one, _) = edit_1_fails_and_edit_2_waits(&mut app);

    let create = app
        .start_new_project(tmp.path().join("Missing.snxprj"), Default::default())
        .expect("started");
    let written = outputs(create)
        .into_iter()
        .find(|message| matches!(message, Message::File(FileMsg::NewProjectWritten { .. })))
        .expect("the New Project worker reported");
    let _ = app.update(written);
    assert_eq!(missing(&app, "company"), vec![one]);

    let dropped = app.handle_profiles_message(ProfilesMsg::MissingChangeDropRequested(one));
    for message in outputs(dropped) {
        let _ = app.update(message);
    }
    assert!(missing(&app, "company").is_empty(), "dropped");
    assert_eq!(
        pin_matrix(&lib, "Company"),
        matrix_with(&[cell(2, Severity::Warning)]),
        "nothing was written"
    );
}

/// The quit's flush: edit 1 fails and edit 2 lands. Edit 1 is listed.
#[test]
fn the_quit_flush_lists_a_failed_edit() {
    let _scope = TestScope::begin();
    let mut app = app();
    let _lib = library_with_company(&mut app);
    let (one, _) = edit_1_fails_and_edit_2_waits(&mut app);

    for message in outputs(app.wait_for_profile_writes_then(Task::none())) {
        let _ = app.update(message);
    }

    assert_eq!(missing(&app, "company"), vec![one]);
}

/// Two failed edits of one profile, then one that lands: both are listed,
/// in the order they were made.
#[test]
fn two_failed_edits_are_listed_in_the_order_they_were_made() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let one = queue(&mut app, "Company", cell(1, Severity::Off));
    let two = queue(&mut app, "Company", cell(2, Severity::Off));
    app.profile_write_gate.fail_write(one, "disk full");
    app.profile_write_gate.fail_write(two, "disk full");
    let _three = queue(&mut app, "Company", cell(3, Severity::Warning));

    worker_runs_the_queue(&mut app, &lib);

    assert_eq!(missing(&app, "company"), vec![one, two]);
}

/// Run a profile action the page started and apply its end.
fn finish_action(app: &mut Signex, task: Task<Message>) {
    for message in outputs(task) {
        let _ = app.update(message);
    }
}

/// Edit 1 fails, then the profile is deleted: its change goes with it,
/// Apply again writes nothing, and a new profile of the same name lists
/// nothing.
#[test]
fn a_deleted_profile_takes_its_missing_changes_with_it() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let (one, _) = edit_1_fails_and_edit_2_waits(&mut app);
    worker_runs_the_queue(&mut app, &lib);
    assert_eq!(missing(&app, "company"), vec![one], "setup");

    let _ = app.handle_profiles_message(ProfilesMsg::DeleteRequested);
    let delete = app.handle_profiles_message(ProfilesMsg::DeleteConfirmed);
    finish_action(&mut app, delete);
    assert!(
        !lib.join(crate::rule_profiles::file_name_for("Company"))
            .exists(),
        "setup"
    );

    assert!(missing(&app, "company").is_empty());
    let again = app.handle_profiles_message(ProfilesMsg::MissingChangeApplyAgainRequested(one));
    assert!(outputs(again).is_empty(), "nothing is queued");
    assert!(app.document_state.profile_writes_idle());
    assert!(
        !lib.join(crate::rule_profiles::file_name_for("Company"))
            .exists(),
        "nothing is written to the deleted profile"
    );
}

/// Edit 1 fails, then the profile is renamed: its change is listed under
/// the new name only, and applied again it lands in the renamed file.
#[test]
fn a_renamed_profile_keeps_its_missing_changes_under_the_new_name() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let (one, _) = edit_1_fails_and_edit_2_waits(&mut app);
    worker_runs_the_queue(&mut app, &lib);

    let _ = app.handle_profiles_message(ProfilesMsg::NameInputChanged("Renamed".into()));
    let rename = app.handle_profiles_message(ProfilesMsg::RenameRequested);
    finish_action(&mut app, rename);
    relist(&mut app, &lib);
    assert!(
        lib.join(crate::rule_profiles::file_name_for("Renamed"))
            .exists(),
        "setup"
    );

    assert!(
        missing(&app, "company").is_empty(),
        "not under the old name"
    );
    assert_eq!(missing(&app, "renamed"), vec![one]);
    let _ = app.handle_profiles_message(ProfilesMsg::MissingChangeApplyAgainRequested(one));
    worker_runs_the_queue(&mut app, &lib);
    assert!(missing(&app, "renamed").is_empty());
    assert_eq!(
        pin_matrix(&lib, "Renamed"),
        matrix_with(&[cell(2, Severity::Warning), cell(1, Severity::Off)])
    );
}

/// The machine's rules keep their behaviour: a later write that lands holds
/// the whole rule set, so an earlier failure leaves nothing listed and the
/// rules are saved.
#[test]
fn a_failed_machine_rules_write_lists_nothing_and_a_later_one_saves_them() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    std::fs::create_dir_all(&lib).unwrap();
    // The boot read's origin, as the queue's machine-rules tests start from.
    app.document_state.set_machine_rules_origin(
        crate::app::core::checks::machine_rules::MachineRulesOrigin::UserDefault,
    );
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Off);
    let first = app.pending_profile_writes()[0].seq;
    app.profile_write_gate.fail_write(first, "disk full");
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Info);

    worker_runs_the_queue(&mut app, &lib);

    assert!(missing(&app, "user default").is_empty());
    assert_eq!(app.ui_state.machine_rules_problem, None);
}

/// The rules the profile file `name` holds.
fn file_rules(lib: &Path, name: &str) -> signex_types::project::ErcRules {
    let file = lib.join(crate::rule_profiles::file_name_for(name));
    let bytes = std::fs::read(file).unwrap();
    signex_types::project::RuleProfile::from_json_bytes(&bytes)
        .unwrap()
        .erc
}

/// `rules` with `edit` applied.
fn rules_after(
    rules: &signex_types::project::ErcRules,
    edit: RuleEdit,
) -> signex_types::project::ErcRules {
    let mut rules = rules.clone();
    edit.apply(&mut rules);
    rules
}

fn page_shows(app: &Signex, line: &str) -> bool {
    crate::preferences::profiles_page_texts(app)
        .iter()
        .any(|t| t == line)
}

const OVERTAKEN: &str = "A newer change of the same rules was saved after it.";
const APPLY_OVER: &str =
    "Apply this change again? It goes back over the newer change saved after it.";

fn unused_pin(severity: Severity) -> RuleEdit {
    RuleEdit::Severity(RuleKind::UnusedPin, severity)
}

/// Review case A: "Unused pin: Off" fails, then "Unused pin: Error" lands.
/// The row says a newer change was saved after it; Apply again asks first
/// and writes nothing until confirmed, then writes Off.
#[test]
fn apply_again_over_a_newer_saved_change_of_the_rule_asks_first() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let created = file_rules(&lib, "Company");
    let off = queue(&mut app, "Company", unused_pin(Severity::Off));
    app.profile_write_gate.fail_write(off, "disk full");
    let _error = queue(&mut app, "Company", unused_pin(Severity::Error));
    worker_runs_the_queue(&mut app, &lib);
    let saved = file_rules(&lib, "Company");
    assert_eq!(
        saved,
        rules_after(&created, unused_pin(Severity::Error)),
        "setup: Error landed"
    );
    assert!(page_shows(&app, OVERTAKEN), "the row says so");

    let ask = app.handle_profiles_message(ProfilesMsg::MissingChangeApplyAgainRequested(off));
    assert!(outputs(ask).is_empty(), "nothing is queued");
    assert!(app.document_state.profile_writes_idle());
    assert_eq!(app.ui_state.profile_manager.confirm_apply_again, Some(off));
    assert!(page_shows(&app, APPLY_OVER), "the page asks");
    assert_eq!(file_rules(&lib, "Company"), saved, "the file is unchanged");

    let _ = app.handle_profiles_message(ProfilesMsg::MissingChangeApplyAgainConfirmed);
    worker_runs_the_queue(&mut app, &lib);

    assert_eq!(
        file_rules(&lib, "Company"),
        rules_after(&saved, unused_pin(Severity::Off))
    );
    assert!(missing(&app, "company").is_empty(), "applied again");
    assert_eq!(app.ui_state.profile_manager.confirm_apply_again, None);
}

/// Cancelled, the asked Apply again writes nothing and the change stays
/// listed.
#[test]
fn a_cancelled_apply_again_writes_nothing() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let off = queue(&mut app, "Company", unused_pin(Severity::Off));
    app.profile_write_gate.fail_write(off, "disk full");
    let _error = queue(&mut app, "Company", unused_pin(Severity::Error));
    worker_runs_the_queue(&mut app, &lib);
    let saved = file_rules(&lib, "Company");

    let _ = app.handle_profiles_message(ProfilesMsg::MissingChangeApplyAgainRequested(off));
    let _ = app.handle_profiles_message(ProfilesMsg::MissingChangeApplyAgainCancelled);
    let late = app.handle_profiles_message(ProfilesMsg::MissingChangeApplyAgainConfirmed);

    assert!(outputs(late).is_empty(), "a late confirm does nothing");
    assert!(app.document_state.profile_writes_idle());
    assert_eq!(file_rules(&lib, "Company"), saved);
    assert_eq!(missing(&app, "company"), vec![off]);
    assert!(!page_shows(&app, APPLY_OVER));
}

/// Review case B: Reset to Default fails, then two edits land. The row
/// says a newer change was saved after it; Apply again goes through the
/// Reset button's confirm and writes nothing until it is confirmed.
#[test]
fn apply_again_on_a_reset_goes_through_the_reset_confirm() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let reset = queue(&mut app, "Company", RuleEdit::ResetToShipped);
    app.profile_write_gate.fail_write(reset, "disk full");
    let _cell = queue(&mut app, "Company", cell(2, Severity::Warning));
    let _rule = queue(&mut app, "Company", unused_pin(Severity::Error));
    worker_runs_the_queue(&mut app, &lib);
    let saved = file_rules(&lib, "Company");
    assert_eq!(missing(&app, "company"), vec![reset], "setup");
    assert!(page_shows(&app, OVERTAKEN), "the row says so");

    let ask = app.handle_profiles_message(ProfilesMsg::MissingChangeApplyAgainRequested(reset));
    assert!(outputs(ask).is_empty(), "nothing is queued");
    assert!(app.document_state.profile_writes_idle());
    assert_eq!(
        app.ui_state.profile_manager.confirm_reset.as_deref(),
        Some("Company"),
        "the reset confirm asks"
    );
    assert_eq!(file_rules(&lib, "Company"), saved, "the file is unchanged");

    let _ = app.handle_profiles_message(ProfilesMsg::ResetConfirmed);
    worker_runs_the_queue(&mut app, &lib);

    assert_eq!(
        file_rules(&lib, "Company"),
        rules_after(&saved, RuleEdit::ResetToShipped)
    );
    assert!(missing(&app, "company").is_empty(), "the reset landed");
}

/// The app with its main window open, as a quit asks in it. Closing the
/// window is `iced::exit()` here (no window id).
fn open_the_window(app: &mut Signex) {
    app.ui_state.main_window_opened = true;
    app.ui_state.main_window_id = None;
}

fn quit(app: &mut Signex, driver: &mut TaskDriver) {
    let quit = app.update(Message::Window(WindowMsg::CloseMainWindow));
    driver.settle(app, quit).expect("the quit settles");
}

fn answer(app: &mut Signex, driver: &mut TaskDriver, choice: ProjectCloseChoice) {
    let task = app.update(Message::Project(ProjectMsg::AppQuitConfirm(choice)));
    driver.settle(app, task).expect("settles");
}

/// The Exit confirm's rule-profile rows: each write's place in the order,
/// profile and how it did not save.
fn quit_rows(app: &Signex) -> Vec<(u64, Option<String>, NotSavedAtQuit)> {
    let Some(writes) = app.ui_state.quit_profile_writes.as_deref() else {
        return Vec::new();
    };
    (writes.rows.iter())
        .map(|(write, how)| (write.seq, write.profile_name().map(str::to_string), *how))
        .collect()
}

/// Review Major 2: edit 1 fails in the worker and edit 2 lands; the quit
/// asks about edit 1 instead of closing over it, and Discard All gives it
/// up and closes.
#[test]
fn a_quit_asks_about_a_missing_change_and_discard_all_drops_it() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let (one, _) = edit_1_fails_and_edit_2_waits(&mut app);
    worker_runs_the_queue(&mut app, &lib);
    open_the_window(&mut app);
    let mut driver = TaskDriver::new();

    quit(&mut app, &mut driver);

    assert!(!driver.has_exited(), "the quit closed over edit 1");
    assert!(
        app.ui_state.app_quit_confirm.is_some(),
        "the Exit confirm asks"
    );
    assert_eq!(
        quit_rows(&app),
        vec![(one, Some("Company".into()), NotSavedAtQuit::Failed)]
    );

    answer(&mut app, &mut driver, ProjectCloseChoice::DiscardAll);

    assert!(driver.has_exited(), "Discard All closed the app");
    assert!(missing(&app, "company").is_empty(), "given up");
    assert_eq!(
        pin_matrix(&lib, "Company"),
        matrix_with(&[cell(2, Severity::Warning)]),
        "nothing more was written"
    );
}

/// Discard All agrees to give edit 1 up; it goes when the quit does. An edit
/// in the last wait is asked about without edit 1, and after Cancel there
/// edit 1 is still listed. The next quit asks about the file alone, and its
/// Discard All runs edit 1 again instead of dropping it unseen (#4567).
#[test]
fn a_quit_called_off_after_discard_all_keeps_the_missing_change() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let (one, _) = edit_1_fails_and_edit_2_waits(&mut app);
    worker_runs_the_queue(&mut app, &lib);
    open_the_window(&mut app);
    let mut driver = TaskDriver::new();
    quit(&mut app, &mut driver);
    assert_eq!(quit_rows(&app).len(), 1, "setup: edit {one} asked about");
    let edited = PathBuf::from("/p/edited-in-the-wait.snxsch");

    let discard = Message::Project(ProjectMsg::AppQuitConfirm(ProjectCloseChoice::DiscardAll));
    let last_wait = app.update(discard);
    app.document_state.mark_document_dirty(&edited);
    driver
        .settle(&mut app, last_wait)
        .expect("the quit settles");

    assert!(!driver.has_exited(), "the quit exited and lost the edit");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    assert_eq!(confirm.expect("the Exit confirm").dirty_paths, [edited]);
    assert!(quit_rows(&app).is_empty(), "edit 1 was answered");
    answer(&mut app, &mut driver, ProjectCloseChoice::Cancel);
    assert_eq!(missing(&app, "company"), vec![one], "edit 1 is kept");

    quit(&mut app, &mut driver);
    answer(&mut app, &mut driver, ProjectCloseChoice::DiscardAll);

    assert!(driver.has_exited(), "the file was discarded");
    assert!(missing(&app, "company").is_empty());
    assert_eq!(
        pin_matrix(&lib, "Company"),
        matrix_with(&[cell(2, Severity::Warning), cell(1, Severity::Off)]),
        "edit 1 was written"
    );
}

/// After Cancel, the next quit runs the missing change again; it lands and
/// the app closes without asking.
#[test]
fn the_next_quit_saves_a_missing_change_and_closes() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let (one, _) = edit_1_fails_and_edit_2_waits(&mut app);
    worker_runs_the_queue(&mut app, &lib);
    open_the_window(&mut app);
    let mut driver = TaskDriver::new();
    quit(&mut app, &mut driver);
    assert_eq!(quit_rows(&app).len(), 1, "setup: edit {one} asked about");
    answer(&mut app, &mut driver, ProjectCloseChoice::Cancel);
    assert!(!driver.has_exited(), "setup");

    quit(&mut app, &mut driver);

    assert!(driver.has_exited(), "edit 1 landed, so the quit closed");
    assert!(missing(&app, "company").is_empty());
    assert_eq!(
        pin_matrix(&lib, "Company"),
        matrix_with(&[cell(2, Severity::Warning), cell(1, Severity::Off)])
    );
}

/// Off fails, then Error of the same rule lands. Off is overtaken: the
/// quit after Cancel does not run it again over Error. It stays listed
/// and the app stays open.
#[test]
fn the_next_quit_does_not_run_an_overtaken_change_again() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let off = queue(&mut app, "Company", unused_pin(Severity::Off));
    app.profile_write_gate.fail_write(off, "disk full");
    let _error = queue(&mut app, "Company", unused_pin(Severity::Error));
    worker_runs_the_queue(&mut app, &lib);
    let saved = file_rules(&lib, "Company");
    open_the_window(&mut app);
    let mut driver = TaskDriver::new();
    quit(&mut app, &mut driver);
    answer(&mut app, &mut driver, ProjectCloseChoice::Cancel);

    quit(&mut app, &mut driver);

    assert!(!driver.has_exited(), "Off is still not saved");
    assert_eq!(
        quit_rows(&app),
        vec![(off, Some("Company".into()), NotSavedAtQuit::Failed)]
    );
    assert_eq!(file_rules(&lib, "Company"), saved, "the file keeps Error");
}

/// Off fails and is asked about; after Cancel, Error of the same rule is
/// made but not written yet. The next quit does not run Off again behind
/// it: Error lands, the file keeps Error and Off stays listed.
#[test]
fn the_next_quit_does_not_run_a_change_again_behind_a_newer_queued_one() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let created = file_rules(&lib, "Company");
    let off = queue(&mut app, "Company", unused_pin(Severity::Off));
    app.profile_write_gate.fail_write(off, "disk full");
    worker_runs_the_queue(&mut app, &lib);
    open_the_window(&mut app);
    let mut driver = TaskDriver::new();
    quit(&mut app, &mut driver);
    assert_eq!(quit_rows(&app).len(), 1, "setup: Off asked about");
    answer(&mut app, &mut driver, ProjectCloseChoice::Cancel);
    let _error = queue(&mut app, "Company", unused_pin(Severity::Error));
    assert!(!app.document_state.profile_writes_idle(), "setup: queued");

    quit(&mut app, &mut driver);

    assert!(!driver.has_exited(), "Off is still not saved");
    assert_eq!(
        quit_rows(&app),
        vec![(off, Some("Company".into()), NotSavedAtQuit::Failed)]
    );
    assert_eq!(
        file_rules(&lib, "Company"),
        rules_after(&created, unused_pin(Severity::Error)),
        "the file keeps Error"
    );
}

/// Caner, 2026-12-31 ("Ask again"): a failed reset is only listed at quit.
/// After Cancel the next quit does not run it again: it stays listed, the
/// file is unchanged and the app stays open.
#[test]
fn the_next_quit_does_not_run_a_failed_reset_again() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let created = file_rules(&lib, "Company");
    let reset = queue(&mut app, "Company", RuleEdit::ResetToShipped);
    app.profile_write_gate.fail_write(reset, "disk full");
    worker_runs_the_queue(&mut app, &lib);
    open_the_window(&mut app);
    let mut driver = TaskDriver::new();
    quit(&mut app, &mut driver);
    assert_eq!(
        quit_rows(&app),
        vec![(reset, Some("Company".into()), NotSavedAtQuit::Failed)],
        "setup: the reset is asked about"
    );
    answer(&mut app, &mut driver, ProjectCloseChoice::Cancel);

    quit(&mut app, &mut driver);

    assert!(!driver.has_exited(), "the reset is still not saved");
    assert_eq!(
        quit_rows(&app),
        vec![(reset, Some("Company".into()), NotSavedAtQuit::Failed)]
    );
    assert_eq!(missing(&app, "company"), vec![reset], "still listed");
    assert_eq!(file_rules(&lib, "Company"), created, "nothing was written");
}

/// Preferences reopened forgets an asked Apply again: a late confirm then
/// writes nothing.
#[test]
fn reopened_preferences_forget_an_asked_apply_again() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company(&mut app);
    let off = queue(&mut app, "Company", unused_pin(Severity::Off));
    app.profile_write_gate.fail_write(off, "disk full");
    let _error = queue(&mut app, "Company", unused_pin(Severity::Error));
    worker_runs_the_queue(&mut app, &lib);
    let _ = app.handle_profiles_message(ProfilesMsg::MissingChangeApplyAgainRequested(off));
    assert_eq!(
        app.ui_state.profile_manager.confirm_apply_again,
        Some(off),
        "setup"
    );

    app.ui_state.profile_manager.clear_transient();

    assert_eq!(app.ui_state.profile_manager.confirm_apply_again, None);
    let late = app.handle_profiles_message(ProfilesMsg::MissingChangeApplyAgainConfirmed);
    assert!(outputs(late).is_empty(), "nothing is queued");
    assert!(app.document_state.profile_writes_idle());
}
