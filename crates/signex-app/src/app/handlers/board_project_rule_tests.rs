//! #4338: one rule for the project an open board is in when two open
//! projects list it: its tab's project, when that project lists it, else
//! the first project in load order that does. `check_drc`, `fix_drc`, Update
//! PCB's `project_named` and the consent ticket all read it, so they work in
//! the same project.

use std::path::{Path, PathBuf};

use signex_commands::DocumentTarget;
use signex_types::project::DrcRuleSet;

use super::project_tests::{NARROW, rules, two_projects, wide};
use super::tests::{answer, document, run};
use crate::app::Signex;
use crate::app::command::queries::check_drc_tests::{drc_serial, report};
use crate::app::state::ProjectId;

fn second(app: &Signex) -> (ProjectId, PathBuf) {
    let project = &app.document_state.projects[1];
    (project.id, project.path.clone())
}

/// Put the board's tab in the project `id`.
fn tab_in(app: &mut Signex, path: &Path, id: ProjectId) {
    let tab = (app.document_state.tabs.iter_mut())
        .find(|tab| tab.path == path)
        .expect("the board's tab");
    tab.project_id = Some(id);
}

/// The project each resolution gives the board at `path`: the one rule,
/// Update PCB's `owning_project` and `project_named`, and the entry
/// `check_drc`, `fix_drc` and a consent ticket read.
fn resolved(app: &Signex, path: &Path) -> [Option<ProjectId>; 4] {
    let target = DocumentTarget::parse(&path.to_string_lossy()).expect("a target");
    let entry = app.resolve_document_target(&target).expect("the board");
    let docs = &app.document_state;
    let by_entry = (entry.named_project())
        .and_then(|named| docs.projects.iter().find(|p| p.path == named))
        .map(|p| p.id);
    [
        docs.open_document_project(path).map(|p| p.id),
        app.owning_project(path).map(|p| p.id),
        app.project_named(&target).ok().map(|p| p.id),
        by_entry,
    ]
}

/// With the board's tab in the second project, every command works in the
/// second project: check_drc reads its stored rule, fix_drc acts on it
/// (finding nothing to fix under its 0.01 mm rule), and Update PCB names it.
#[test]
fn with_the_tab_in_the_second_project_every_command_works_in_it() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, _first) = two_projects(&dir);
    let (b, _) = second(&app);
    tab_in(&mut app, &path, b);

    assert_eq!(resolved(&app, &path), [Some(b); 4]);
    let checked = report(&mut app, &path, &[]);
    let narrow = DrcRuleSet {
        dsl: Some(NARROW.into()),
        ..DrcRuleSet::default()
    };
    assert_eq!(
        checked["rule_set"]["sha256"],
        narrow.sha256_hex(),
        "{checked}"
    );
    assert_eq!(checked["rule_set"]["source"], "project", "{checked}");
    let fixed = answer(run(&mut app, "fix_drc", &[&document(&path)]));
    assert!(
        !rules(&fixed["fixed"]).contains(&"user::wide".to_string()),
        "the first project's rule is not read: {fixed}"
    );
    assert_ne!(checked["rule_set"]["sha256"], wide().sha256_hex());
    // fix_drc ran under the second project's rules: what it says remains
    // is what check_drc, which reports B's rule set, finds afterwards.
    let after = report(&mut app, &path, &[]);
    assert_eq!(after["rule_set"]["sha256"], narrow.sha256_hex(), "{after}");
    let remaining = &fixed["remaining"];
    assert_eq!(
        rules(&remaining["findings"]),
        rules(&after["findings"]),
        "{fixed}\n{after}"
    );
    assert_eq!(
        remaining["complete"].as_bool(),
        after["incomplete"].as_bool().map(|incomplete| !incomplete),
        "{fixed}\n{after}"
    );
}

/// A consent ticket hashes the revisions of the project the command's
/// entry names: with the tab in the second project, a change of the board
/// counts in the second project's footprint, not the first's, so a ticket
/// issued for a command on the board and the command name the same project.
#[test]
fn the_consent_ticket_and_the_command_name_the_same_project() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, _first) = two_projects(&dir);
    let (b, b_path) = second(&app);
    let a_path = app.document_state.projects[0].path.clone();
    tab_in(&mut app, &path, b);

    app.document_state.note_document_changed(&path);

    let in_project = |project: &Path| {
        (app.document_state.footprint_revisions(Some(project)).iter())
            .any(|(changed, _)| changed == &path)
    };
    assert!(in_project(&b_path), "the ticket's project holds the board");
    assert!(!in_project(&a_path), "the first project does not");
    assert_eq!(resolved(&app, &path)[3], Some(b), "the command's project");
}

/// No tab: a board two projects list is in the first in load order, for
/// every resolution.
#[test]
fn with_no_tab_the_first_project_in_load_order_is_taken() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, first) = two_projects(&dir);
    app.document_state.tabs.retain(|tab| tab.path != path);

    assert_eq!(resolved(&app, &path), [Some(first); 4]);
}

/// A tab whose project no longer lists the board does not decide: the
/// first project that lists it does.
#[test]
fn a_tab_whose_project_no_longer_lists_the_board_falls_back_to_the_owner() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, first) = two_projects(&dir);
    let (b, _) = second(&app);
    tab_in(&mut app, &path, b);
    app.document_state.projects[1].data.pcb_file = None;

    assert_eq!(resolved(&app, &path), [Some(first); 4]);
}
