//! The configured artifact sink tells a granted folder's case rule from that
//! folder's own entries alone (#4348).

use std::path::Path;
use std::sync::Arc;

use signex_io::{
    ActorId, ArtifactSink, BindEpoch, Confine, EffectScope, FolderListAsk, FolderListing,
    OriginClass, answer_inline,
};

use super::{artifact_sink_over, project_key};

/// The configured sink's listing of `folder`, granted to the person.
fn listing_of(folder: &Path) -> FolderListing {
    let key = project_key(folder).expect("a key");
    let confine = Confine::new([key.clone()], [key.clone()]).expect("a confine");
    let actor = ActorId::opaque("native-tests").expect("an actor id");
    let scope = EffectScope::new(OriginClass::Person, actor, confine, BindEpoch::new(1));
    let ask = FolderListAsk {
        folder: key,
        named_after: "snxlib".into(),
    };
    let sink = artifact_sink_over(Arc::default());
    answer_inline(|reply| sink.list_folder(&scope, ask, reply))
        .expect("answered")
        .expect("listed")
}

#[test]
fn the_configured_sink_tells_the_case_rule_of_a_folder_whose_entries_decide_it() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let real = std::fs::canonicalize(dir.path()).expect("resolved");
    std::fs::write(real.join("Board.pdf"), b"pdf").expect("an entry");
    let ignores_case = real.join("bOARD.PDF").exists();

    assert_eq!(listing_of(&real).ignores_case, Some(ignores_case));
}

/// An empty folder decides nothing, and the folder above it, whose entry
/// would decide, is not asked: the listing reads nothing outside the folder.
#[test]
fn the_configured_sink_never_asks_the_folder_above_an_empty_one() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let real = std::fs::canonicalize(dir.path()).expect("resolved");
    std::fs::write(real.join("Board.pdf"), b"pdf").expect("an entry above");
    let empty = real.join("out");
    std::fs::create_dir(&empty).expect("an empty folder");

    assert_eq!(listing_of(&empty).ignores_case, None);
}
