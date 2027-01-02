//! What a query that needs a closed sheet does while the project folder is
//! not bound, is being bound or moved, or is not the one that was bound.

use std::time::Duration;

use signex_commands::admission::{Ceiling, Membership};
use signex_commands::capability::Capability;
use signex_commands::permission::AgentPermissionMode;
use signex_io::{BindOutcome, BindRefusal};

use super::*;
use crate::app::core::ports::admission::{Admission, BindCompletion, BindHolder};
use crate::app::root_binding::folder_key;

/// The root store refused the scene's folder: what follows its answer.
fn refuse_the_bind(scene: &mut Scene, refusal: BindRefusal) -> Task<Message> {
    let root = folder_key(&scene.folder).expect("a key");
    let holder = BindHolder::Project(scene.project);
    let refused = BindCompletion::for_tests(holder, root, BindOutcome::Refused(refusal));
    scene.app.handle_root_bound(scene.project, Ok(refused))
}

/// The rule the command line holds a refusal to: every path in it is a whole
/// absolute path in backticks, in `folder`.
fn assert_names_paths_only_in_backticks(text: &str, folder: &Path) {
    let pieces: Vec<&str> = text.split('`').collect();
    assert_eq!(pieces.len() % 2, 1, "every backtick is closed: {text}");
    for (index, piece) in pieces.iter().enumerate() {
        let is_path = piece.contains(['/', '\\']);
        let may_hold = index % 2 == 1 && Path::new(piece).starts_with(folder);
        assert!(!is_path || may_hold, "`{piece}` in {text}");
    }
}

#[test]
fn an_unbound_project_with_every_sheet_open_answers_from_memory() {
    let mut scene = unbound_scene(&["a.snxsch", "b.snxsch"]);
    scene.open("a.snxsch", pair("A"));
    scene.open("b.snxsch", pair("B"));

    let answer = scene.answer_as_agent();

    assert_eq!(pairs(&answer), ["A", "B"], "{answer}");
    assert_eq!(scene.read(), Vec::<String>::new());
}

/// One closed sheet, for each reason a folder is not bound: the refusal
/// names the sheet, the folder and the reason, and nothing is read. The
/// platform's own words are left out, as they may name another path.
#[test]
fn an_unbound_project_with_a_sheet_closed_is_refused_with_the_binds_reason() {
    let platform = || "denied at /private/elsewhere".to_string();
    let told = |refusal: BindRefusal| (Some(refusal.clone()), refusal.to_string());
    let cases = [
        told(BindRefusal::NoStableIdentity),
        told(BindRefusal::NotFound),
        told(BindRefusal::NotAFolder),
        told(BindRefusal::RefusedReference),
        told(BindRefusal::AnotherFolder),
        told(BindRefusal::UnsupportedKey),
        (
            Some(BindRefusal::PermissionNeeded(platform())),
            "access to it is not permitted".to_string(),
        ),
        (
            Some(BindRefusal::Io(platform())),
            "the system reported an error".to_string(),
        ),
        (None, "was not bound".to_string()),
    ];
    for (refusal, reason) in cases {
        let mut scene = unbound_scene(&["a.snxsch", "b.snxsch"]);
        scene.open("a.snxsch", pair("A"));
        scene.save("b.snxsch", pair("B"));
        if let Some(refusal) = refusal {
            // Its later tasks are not this test's.
            drop(refuse_the_bind(&mut scene, refusal));
        }

        let text = scene.refusal_as_agent();

        let sheet = scene.folder.join("b.snxsch");
        assert!(text.contains(&format!("`{}`", sheet.display())), "{text}");
        let folder = format!("`{}`", scene.folder.display());
        assert!(text.contains(&folder), "{text}");
        assert!(text.contains(&reason), "{reason}: {text}");
        // The word, then the cause when the store gave one.
        assert!(text.contains("(folder_not_bound"), "{text}");
        assert_names_paths_only_in_backticks(&text, &scene.folder);
        assert_eq!(scene.read(), Vec::<String>::new());
    }
}

/// A scene with `b` closed, whose bind was started and has not answered.
fn binding_scene() -> (Scene, Task<Message>) {
    let mut scene = unbound_scene(&["a.snxsch", "b.snxsch"]);
    scene.open("a.snxsch", pair("A"));
    scene.save("b.snxsch", pair("B"));
    let folder = scene.folder.clone();
    let bind = scene.app.bind_project_root(scene.project, &folder);
    (scene, bind)
}

#[test]
fn a_query_asked_while_the_folder_is_being_bound_is_answered_after_it() {
    let (mut scene, bind) = binding_scene();
    let asked = scene.start();
    assert!(scene.read().is_empty(), "it waits");

    let answer = answered(scene.settle_beside(asked, bind));

    assert_eq!(pairs(&answer), ["A", "B"], "{answer}");
}

#[test]
fn a_query_that_waited_for_a_bind_the_store_refused_is_refused() {
    let (mut scene, _bind) = binding_scene();
    let asked = scene.start();
    let after = refuse_the_bind(&mut scene, BindRefusal::NoStableIdentity);

    let text = refused(scene.settle_beside(asked, after));

    assert!(text.contains("could not be bound safely"), "{text}");
    assert!(scene.read().is_empty());
}

/// The root store's answer was lost: the bind is over and nothing is bound.
#[test]
fn a_query_that_waited_for_a_bind_whose_answer_was_lost_is_refused() {
    let (mut scene, _bind) = binding_scene();
    let asked = scene.start();
    let lost = Err("the answer was lost".to_string());
    let after = scene.app.handle_root_bound(scene.project, lost);

    let text = refused(scene.settle_beside(asked, after));

    assert!(text.contains("was not bound"), "{text}");
    assert_names_paths_only_in_backticks(&text, &scene.folder);
    assert!(scene.read().is_empty());
}

#[test]
fn a_query_stops_waiting_for_a_bind_that_never_answers() {
    let (mut scene, _bind) = binding_scene();
    scene.app.agent.read_wait = Duration::from_millis(50);

    let text = scene.refusal();

    assert!(text.contains("is still being bound"), "{text}");
    assert_names_paths_only_in_backticks(&text, &scene.folder);
}

/// The folder moves while its old root is still recorded: the query waits
/// for the move and then reads at the new place.
#[test]
fn a_query_asked_while_the_folder_moves_reads_at_the_new_place() {
    let mut scene = scene(&["b.snxsch"]);
    scene.save("b.snxsch", pair("B"));
    let project = scene.project;
    let renames = &mut scene.app.document_state.project_folder_renames;
    renames.insert(project);
    let asked = scene.start();
    assert!(scene.read().is_empty(), "it waits");

    let moved = scene.base.path().join("moved");
    std::fs::rename(&scene.folder, &moved).expect("the folder moved");
    let docs = &mut scene.app.document_state;
    docs.projects[0].path = moved.join("ProjectA.snxprj");
    docs.project_folder_renames.remove(&project);
    let rebind = scene.app.rebind_project_root(project, &moved);
    let answer = answered(scene.settle_beside(asked, rebind));

    assert_eq!(pairs(&answer), ["B"], "{answer}");
    let reads = scene.seen.reads.lock().expect("the reads");
    let at_the_new_place = |(key, _): &(String, OriginClass)| key.contains("moved");
    assert!(reads.iter().all(at_the_new_place), "{reads:?}");
}

#[test]
fn a_query_that_waited_for_a_move_that_failed_reads_at_the_old_place() {
    let mut scene = scene(&["b.snxsch"]);
    scene.save("b.snxsch", pair("B"));
    let project = scene.project;
    scene
        .app
        .document_state
        .project_folder_renames
        .insert(project);
    let asked = scene.start();

    let docs = &mut scene.app.document_state;
    docs.project_folder_renames.remove(&project);
    let ended = scene.app.journal_rename_ended(project);
    let answer = answered(scene.settle_beside(asked, ended));

    assert_eq!(pairs(&answer), ["B"], "{answer}");
    assert_eq!(scene.read(), ["b.snxsch"]);
}

/// After the wait the request is long over: the reads are still the agent's,
/// and an open sheet that links out of the folder is still not listed.
#[cfg(unix)]
#[test]
fn an_agents_query_is_still_the_agents_after_a_wait() {
    let (mut scene, bind) = binding_scene();
    let page = &mut scene.app.document_state.projects[0].data.sheets[0];
    page.filename = "out.snxsch".into();
    scene.app.document_state.projects[0].data.schematic_root = Some("b.snxsch".into());
    save(scene.base.path(), "far.snxsch", pair("FAR"));
    let out = scene.folder.join("out.snxsch");
    std::os::unix::fs::symlink(scene.base.path().join("far.snxsch"), &out).expect("a link");
    scene.open("out.snxsch", pair("HELD"));

    let asked = scene.start_as_agent();
    let answer = answered(scene.settle_beside(asked, bind));

    assert!(!pairs(&answer).contains(&"HELD".to_string()), "{answer}");
    assert!(pairs(&answer).contains(&"B".to_string()), "{answer}");
    assert_eq!(answer["unread_sheets"], json!([unread(&out, "refused")]));
    assert_eq!(scene.readers(), [OriginClass::Agent]);
}

/// Another folder is put where the bound one was.
#[cfg(unix)]
fn replace_the_folder(scene: &Scene) {
    std::fs::rename(&scene.folder, scene.base.path().join("aside")).expect("moved aside");
    std::fs::create_dir(&scene.folder).expect("another folder");
}

#[cfg(unix)]
#[test]
fn open_sheets_count_after_the_folder_was_replaced() {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    scene.open("a.snxsch", pair("A"));
    scene.open("b.snxsch", pair("B"));
    replace_the_folder(&scene);

    let answer = scene.answer_as_agent();

    assert_eq!(pairs(&answer), ["A", "B"], "{answer}");
}

#[cfg(unix)]
#[test]
fn a_closed_sheet_of_a_replaced_folder_refuses_the_query() {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    scene.open("a.snxsch", pair("A"));
    replace_the_folder(&scene);
    scene.save("b.snxsch", pair("OTHER"));

    let text = scene.refusal_as_agent();

    assert!(
        text.contains("changed since the project was opened"),
        "{text}"
    );
    assert_names_paths_only_in_backticks(&text, &scene.folder);
}

#[cfg(unix)]
#[test]
fn a_query_says_when_the_project_folder_is_gone() {
    let mut scene = scene(&["b.snxsch"]);
    std::fs::rename(&scene.folder, scene.base.path().join("aside")).expect("moved aside");

    let text = scene.refusal_as_agent();

    assert!(text.contains("is not there"), "{text}");
    assert_names_paths_only_in_backticks(&text, &scene.folder);
}

#[test]
fn a_project_closed_while_a_read_runs_refuses_the_query() {
    let mut scene = scene(&["b.snxsch"]);
    scene.save("b.snxsch", pair("B"));
    let asked = scene.start();
    scene.app.document_state.projects.clear();

    let text = refused(scene.settle(asked));

    assert_eq!(text, "The project is no longer open.");
    assert!(
        scene.app.document_state.engines.is_empty(),
        "nothing opened"
    );
    assert!(scene.app.agent.readings.is_empty(), "nothing waits");
}

/// Admission is asked first: a caller it does not allow learns nothing about
/// the folder.
#[test]
fn a_caller_admission_does_not_allow_is_told_only_that() {
    let mut scene = unbound_scene(&["b.snxsch"]);
    scene.save("b.snxsch", pair("B"));
    let ceiling = Ceiling {
        project_read: true,
        capabilities: [Capability::Edit].into_iter().collect(),
        most_trusting_mode: AgentPermissionMode::FullAuto,
        session_wide: true,
    };
    let person = signex_io::ActorId::opaque("member-a").expect("an opaque id");
    scene.app.configured_person = person.clone();
    let membership = Membership::new([(person, ceiling)]).expect("one member");
    scene.app.document_state.admission = Admission::desktop(membership).0;

    let text = scene.refusal_as_agent();

    assert!(text.contains("outside-ceiling"), "{text}");
    let folder = scene.folder.display().to_string();
    assert!(!text.contains(&folder), "{text}");
}
