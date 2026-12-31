//! New Project copies a rule profile after running the profile writes still
//! queued; when a write of that profile fails, Messages says the new
//! project's rules lack the change (#4268). A failure of another profile, or
//! a machine-rules failure a later landed write replaced, says nothing.

use signex_erc::{RuleKind, Severity};

use crate::app::state::rule_profile_ui::QueuedWrite;
use crate::app::{FileMsg, Message, Signex};
use crate::persist::run_task::outputs;
use crate::preferences::ProfilesMsg;
use crate::rule_profiles::RuleEdit;
use crate::test_scope::TestScope;

const LACK: &str = "New project rules lack a change, check them";

fn app() -> Signex {
    let (mut app, _) = Signex::new();
    app.document_state.machine_rules.severity.clear();
    app.document_state.machine_rules.pin_matrix.clear();
    app
}

/// The profile "Company" in the test's own library, picked as the default
/// new projects copy.
fn company_is_the_default(app: &mut Signex) {
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    std::fs::create_dir_all(&lib).unwrap();
    crate::rule_profiles::save_named_profile(&lib, "Company", "1.0", Default::default(), false)
        .unwrap();
    app.set_default_rule_profile(Some("Company".into()));
}

/// Queue an edit of the profile `name`; returns its place in the order.
fn queue_edit(app: &mut Signex, name: &str) -> u64 {
    let write = QueuedWrite::ProfileEdit {
        name: name.into(),
        edit: RuleEdit::PinCell(1, 1, Severity::Off),
    };
    let _ = app.submit_profile_write(name, write);
    let pending = app.pending_profile_writes();
    pending.last().expect("setup: queued").seq
}

/// A machine-rules change; returns its write's place in the order.
fn change_machine_rules(app: &mut Signex, severity: Severity) -> u64 {
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, severity);
    let pending = app.pending_profile_writes();
    pending.last().expect("setup: queued").seq
}

/// Start New Project for `name` in `dir`, run its worker and apply its
/// report; returns the report's writes as `(seq, landed)`.
fn create_project(app: &mut Signex, dir: &std::path::Path, name: &str) -> Vec<(u64, bool)> {
    let create = app
        .start_new_project(dir.join(format!("{name}.snxprj")), Default::default())
        .expect("started");
    let written = outputs(create)
        .into_iter()
        .find(|message| matches!(message, Message::File(FileMsg::NewProjectWritten { .. })))
        .expect("the New Project worker reported");
    let ran = match &written {
        Message::File(FileMsg::NewProjectWritten {
            result,
            profile_writes,
            ..
        }) => {
            assert!(result.is_ok(), "the project is still created: {result:?}");
            let ended = profile_writes.as_ref().map(|ended| ended.0.as_slice());
            (ended.unwrap_or_default().iter())
                .map(|w| (w.seq, w.failed.is_none()))
                .collect()
        }
        _ => unreachable!(),
    };
    let _ = app.update(written);
    ran
}

/// The `.snxprj` New Project wrote for `name` under `dir`.
fn written_project(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let file = format!("{name}.snxprj");
    [dir.join(name).join(&file), dir.join(&file)]
        .into_iter()
        .find(|path| path.is_file())
        .expect("the project file is written")
}

fn shown(message: &str) -> String {
    message.replace(['\u{2068}', '\u{2069}'], "")
}

/// The Messages lines saying a new project's rules lack a change, as shown.
fn lack_lines(scope: &TestScope) -> Vec<String> {
    (scope.lines().into_iter())
        .map(|line| shown(&line.message))
        .filter(|message| message.starts_with(LACK))
        .collect()
}

#[test]
fn a_failed_write_of_the_copied_profile_says_the_project_lacks_the_change() {
    let scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    company_is_the_default(&mut app);
    let seq = queue_edit(&mut app, "Company");
    app.profile_write_gate.fail_write(seq, "disk full");

    let ran = create_project(&mut app, tmp.path(), "Board");

    assert_eq!(ran, [(seq, false)], "setup: the drain failed the edit");
    assert_eq!(
        lack_lines(&scope),
        [format!(
            "{LACK}: \"Board\" copied \"Company\" without a change that was not saved: disk full"
        )]
    );
}

#[test]
fn a_failed_write_of_the_machine_rules_says_a_project_copying_them_lacks_it() {
    let scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    // The machine's rules are saved once, so User Default is in the library.
    let _ = change_machine_rules(&mut app, Severity::Off);
    let saved = app.running_profile_write().unwrap().run(&lib);
    assert!(saved.is_ok(), "setup: the first change landed: {saved:?}");
    let _ = app.handle_profile_write_finished(&saved);
    let seq = change_machine_rules(&mut app, Severity::Info);
    app.profile_write_gate.fail_write(seq, "disk full");

    let ran = create_project(&mut app, tmp.path(), "Board");

    assert_eq!(ran, [(seq, false)], "setup: the drain failed the change");
    assert_eq!(
        lack_lines(&scope),
        [format!(
            "{LACK}: \"Board\" copied \"User Default\" without a change that was not saved: disk full"
        )]
    );
}

#[test]
fn a_failed_write_of_another_profile_does_not_say_the_project_lacks_it() {
    let scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    company_is_the_default(&mut app);
    let seq = queue_edit(&mut app, "Other");
    app.profile_write_gate.fail_write(seq, "disk full");

    let ran = create_project(&mut app, tmp.path(), "Board");

    assert_eq!(ran, [(seq, false)], "setup: the drain failed the edit");
    assert_eq!(lack_lines(&scope), Vec::<String>::new());
}

#[test]
fn a_failed_machine_rules_write_a_landed_one_replaced_says_nothing() {
    let scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let first = change_machine_rules(&mut app, Severity::Off);
    app.profile_write_gate.fail_write(first, "disk full");
    let second = change_machine_rules(&mut app, Severity::Info);
    assert!(second > first, "setup: a second write is queued");

    let ran = create_project(&mut app, tmp.path(), "Board");

    assert_eq!(
        ran,
        [(first, false), (second, true)],
        "setup: the drain failed the first change and saved the second"
    );
    assert_eq!(lack_lines(&scope), Vec::<String>::new());
}

/// The picked profile's file cannot be read: its queued edit fails and New
/// Project copies the shipped profile instead, so no line says the project
/// copied the picked one.
#[test]
fn a_fallback_to_the_shipped_profile_says_nothing_of_the_picked_one() {
    let scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    company_is_the_default(&mut app);
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    let file = (std::fs::read_dir(&lib).unwrap())
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_string_lossy().contains("Company"))
        .expect("setup: Company's file");
    std::fs::write(&file, "not a rule profile").unwrap();
    let seq = queue_edit(&mut app, "Company");

    let ran = create_project(&mut app, tmp.path(), "Board");

    assert_eq!(ran, [(seq, false)], "setup: the edit failed on the file");
    let written = written_project(tmp.path(), "Board");
    let data = signex_types::project::parse_project(&written).unwrap();
    let source = data.rules.and_then(|rules| rules.profile).map(|r| r.source);
    assert_eq!(
        source.as_deref(),
        Some(signex_erc::project_rules::profile::SOURCE_BUILTIN),
        "setup: the project starts from the shipped profile"
    );
    assert_eq!(lack_lines(&scope), Vec::<String>::new());
}

/// An edit of `name` that fails in the queue's own worker before New
/// Project, so the Rule Profiles page lists it as not saved (#4220).
/// Returns its place in the order.
fn listed_before_new_project(app: &mut Signex, name: &str) -> u64 {
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    let seq = queue_edit(app, name);
    app.profile_write_gate.fail_write(seq, "disk full");
    let ran = app
        .running_profile_write()
        .expect("setup: running")
        .run(&lib);
    assert!(ran.is_err(), "setup: the edit failed: {ran:?}");
    let _ = app.handle_profile_write_finished(&ran);
    assert!(
        app.document_state.profile_writes_idle(),
        "setup: nothing queued"
    );
    let listed = app.document_state.missing_profile_changes();
    assert!(listed.get(seq).is_some(), "setup: listed as not saved");
    seq
}

#[test]
fn a_listed_change_of_the_copied_profile_says_the_project_lacks_it() {
    let scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    company_is_the_default(&mut app);
    let _ = listed_before_new_project(&mut app, "Company");

    let ran = create_project(&mut app, tmp.path(), "Board");

    assert!(ran.is_empty(), "setup: the drain ran nothing: {ran:?}");
    let lines = lack_lines(&scope);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let head = format!(
        "{LACK}: \"Board\" copied \"Company\" without a change still listed on its Rule Profiles page: Pin matrix cell "
    );
    assert!(lines[0].starts_with(&head), "{}", lines[0]);
    assert!(lines[0].ends_with(": Off was not saved"), "{}", lines[0]);
}

/// A listed Off that a newer Error of the same cell came after: the project
/// holds Error, so the line carries the page's note (#4464).
#[test]
fn an_overtaken_listed_change_says_a_newer_one_was_saved() {
    let scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    company_is_the_default(&mut app);
    let seq = listed_before_new_project(&mut app, "Company");
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    let write = QueuedWrite::ProfileEdit {
        name: "Company".into(),
        edit: RuleEdit::PinCell(1, 1, Severity::Error),
    };
    let _ = app.submit_profile_write("Company", write);
    let newer = app
        .running_profile_write()
        .expect("setup: running")
        .run(&lib);
    assert!(newer.is_ok(), "setup: Error landed: {newer:?}");
    let _ = app.handle_profile_write_finished(&newer);
    let listed = app.document_state.missing_profile_changes();
    assert!(
        listed.get(seq).is_some_and(|change| change.overtaken),
        "setup: Off is listed and overtaken"
    );

    let _ = create_project(&mut app, tmp.path(), "Board");

    let lines = lack_lines(&scope);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let tail = ": Off was not saved. A newer change of the same rules was saved after it.";
    assert!(lines[0].ends_with(tail), "{}", lines[0]);
}

#[test]
fn a_listed_change_of_another_profile_does_not_say_the_project_lacks_it() {
    let scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    company_is_the_default(&mut app);
    let _ = listed_before_new_project(&mut app, "Other");

    let _ = create_project(&mut app, tmp.path(), "Board");

    assert_eq!(lack_lines(&scope), Vec::<String>::new());
}

/// A listed change applied again from the page, which lands before New
/// Project: it is no longer listed, so no line.
#[test]
fn a_listed_change_applied_again_before_new_project_says_nothing() {
    let scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    company_is_the_default(&mut app);
    let seq = listed_before_new_project(&mut app, "Company");
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    let listing = crate::rule_profiles::list_library(Some(&lib));
    let _ = app.handle_profiles_message(ProfilesMsg::Listed(std::sync::Arc::new(listing)));
    let _ = app.handle_profiles_message(ProfilesMsg::Selected("Company".into()));
    let _ = app.handle_profiles_message(ProfilesMsg::MissingChangeApplyAgainRequested(seq));
    let again = app
        .running_profile_write()
        .expect("setup: applied again")
        .run(&lib);
    assert!(again.is_ok(), "setup: it landed: {again:?}");
    let _ = app.handle_profile_write_finished(&again);
    let listed = app.document_state.missing_profile_changes();
    assert!(!listed.has("company"), "setup: no longer listed");

    let _ = create_project(&mut app, tmp.path(), "Board");

    assert_eq!(lack_lines(&scope), Vec::<String>::new());
}

/// A long project name and reason: the line is kept whole in Messages, and
/// a cut at 160 bytes still says the project's rules lack a change.
#[test]
fn the_line_still_says_it_after_the_cut_of_a_long_line() {
    let scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    company_is_the_default(&mut app);
    let seq = queue_edit(&mut app, "Company");
    let why = format!("the disk is full{}", " and more".repeat(20));
    app.profile_write_gate.fail_write(seq, &why);
    let name = "N".repeat(100);

    let _ = create_project(&mut app, tmp.path(), &name);

    let line = (scope.lines().into_iter())
        .map(|line| line.message)
        .find(|message| shown(message).starts_with(LACK))
        .expect("the line is logged");
    assert!(shown(&line).ends_with(&why), "kept whole: {line}");
    let cut = shown(&crate::diagnostics::compact_message(&line));
    assert!(cut.len() < shown(&line).len(), "setup: the line is cut");
    assert!(cut.starts_with(LACK), "{cut}");
}
