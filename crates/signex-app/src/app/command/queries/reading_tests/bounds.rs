//! A query reads only in the folder of the project it is about, whatever
//! else is bound or allowed, and says nothing of how another place is bound.

use super::*;
#[cfg(unix)]
use crate::app::agent::journal::tests_support::another_bound_project;

#[cfg(unix)]
#[test]
fn a_child_that_links_into_another_open_project_is_refused() {
    let mut scene = scene(&["a.snxsch"]);
    let other = scene.base.path().join("other");
    std::fs::create_dir(&other).expect("the other project's folder");
    save(&other, "theirs.snxsch", pair("THEIRS"));
    another_bound_project(&mut scene.app, &other.join("Other.snxprj"));
    scene.save("a.snxsch", parent("A", &["link.snxsch"]));
    let link = scene.folder.join("link.snxsch");
    std::os::unix::fs::symlink(other.join("theirs.snxsch"), &link).expect("a link");

    let answer = scene.answer_as_agent();

    assert_eq!(pairs(&answer), ["A"], "{answer}");
    assert_eq!(answer["unread_sheets"], json!([unread(&link, "refused")]));
}

/// In a project bound and one not bound alike.
#[cfg(unix)]
#[test]
fn an_open_sheet_that_links_out_is_not_listed_for_an_agent() {
    for make in [scene, unbound_scene] {
        let mut scene = make(&["a.snxsch", "out.snxsch"]);
        save(scene.base.path(), "far.snxsch", pair("FAR"));
        let out = scene.folder.join("out.snxsch");
        std::os::unix::fs::symlink(scene.base.path().join("far.snxsch"), &out).expect("a link");
        scene.open("a.snxsch", pair("A"));
        scene.open("out.snxsch", pair("HELD"));

        let answer = scene.answer_as_agent();

        assert_eq!(pairs(&answer), ["A"], "{answer}");
        assert_eq!(answer["unread_sheets"], json!([unread(&out, "refused")]));
        assert_eq!(scene.read(), Vec::<String>::new());
    }
}

/// A folder a run was allowed (`--allow-path`) is not the project's.
#[test]
fn an_allowed_folder_does_not_widen_what_a_query_reads() {
    let allowed = tempfile::tempdir().expect("a temp folder");
    save(allowed.path(), "far.snxsch", pair("FAR"));
    let far = allowed.path().join("far.snxsch");
    let mut scene = unbound_scene(&["a.snxsch", &far.to_string_lossy()]);
    scene.save("a.snxsch", pair("A"));
    let folder = scene.folder.clone();
    scene
        .app
        .bind_run_roots(&folder, &[allowed.path().to_path_buf()])
        .expect("the run's folders");
    bound_project(&mut scene.app, &folder);

    let answer = scene.answer_as_agent();

    assert_eq!(pairs(&answer), ["A"], "{answer}");
    assert_eq!(answer["unread_sheets"], json!([unread(&far, "refused")]));
    assert_eq!(scene.read(), ["a.snxsch"]);
}
