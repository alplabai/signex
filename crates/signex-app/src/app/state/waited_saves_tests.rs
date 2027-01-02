//! How the saves that waited go on, and in which order.

use std::path::{Path, PathBuf};

use signex_commands::admission::Subject;
use signex_io::ActorId;

use super::{QueuedNext, land_then_queued};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::path_ops::PathOpId;
use crate::app::root_binding::folder_key;
use crate::app::state::DocumentState;
use crate::app::state::document_kinds::resumed_save_of;
use crate::persist::{AskedSave, ContentHash, QueuedAfter};

const A: &str = "/w/foo/a.snxsch";
const B: &str = "/w/foo/b.snxsch";
const LOOSE: &str = "/x/c.snxsch";

fn docs() -> DocumentState {
    app_workspace("/w/foo", &["a.snxsch", "b.snxsch"]).document_state
}

fn asked(path: &str) -> AskedSave {
    let person = Subject::person(ActorId::opaque("person").expect("an id"));
    (path.into(), person)
}

/// A store write of `path` ended, `lost` or answered, with a save behind it.
fn ended(docs: &mut DocumentState, path: &str, lost: Option<&[u8]>) -> (PathBuf, QueuedAfter) {
    docs.document_saves.store_write_started(Path::new(path));
    docs.queue_store_save(asked(path), 7);
    let lost = lost.map(ContentHash::of);
    let after = docs.store_save_ended(Path::new(path), lost, None);
    (path.into(), after)
}

/// What runs the saves, and what it saw: each step, and which of the two
/// files a save still held its token for.
struct Host {
    docs: DocumentState,
    steps: Vec<(String, [bool; 2])>,
}

impl Host {
    fn note(&mut self, step: &str) {
        let held = [A, B].map(|path| self.docs.document_saves.is_saving(Path::new(path)));
        self.steps.push((step.into(), held));
    }

    fn run(&mut self, next: QueuedNext) -> u8 {
        match next {
            QueuedNext::Begins((path, _), before) => {
                assert_eq!(before, PathOpId::from_mark(7));
                self.note(&format!("begins {}", path.display()));
                1
            }
            QueuedNext::Refused((path, _)) => {
                self.note(&format!("refused {}", path.display()));
                2
            }
        }
    }
}

fn land(host: &mut Host, ended: Vec<(PathBuf, QueuedAfter)>) -> Vec<u8> {
    let landed = |host: &mut Host| {
        host.note("landed");
        0
    };
    let hand_over = |host: &mut Host, path: &Path| host.docs.queued_save_handed_over(path);
    land_then_queued(host, ended, landed, Host::run, hand_over)
}

/// The result is taken first; each queued save keeps its token until it has
/// begun, and no longer.
#[test]
fn a_queued_save_goes_on_after_the_landing_and_gives_its_token_back_last() {
    let mut docs = docs();
    let both = vec![ended(&mut docs, A, None), ended(&mut docs, B, None)];
    let mut host = Host {
        docs,
        steps: Vec::new(),
    };
    assert_eq!(land(&mut host, both), [0, 1, 1]);
    host.note("end");
    let steps = [
        ("landed".to_string(), [true, true]),
        (format!("begins {A}"), [true, true]),
        (format!("begins {B}"), [false, true]),
        ("end".to_string(), [false, false]),
    ];
    assert_eq!(host.steps, steps);
}

/// Its token went when the write before it was lost: it is given back once.
#[test]
fn a_save_behind_a_lost_write_is_refused_after_the_landing() {
    let mut docs = docs();
    let lost = vec![
        ended(&mut docs, A, Some(b"lost")),
        (B.into(), QueuedAfter::None),
    ];
    let mut host = Host {
        docs,
        steps: Vec::new(),
    };
    assert_eq!(land(&mut host, lost), [0, 2]);
    let steps = [
        ("landed".to_string(), [false, false]),
        (format!("refused {A}"), [false, false]),
    ];
    assert_eq!(host.steps, steps);
}

/// A document closed and saved by the write before its queued save has
/// nothing to write; one still held, or one that was not queued, is refused.
#[test]
fn a_save_no_kind_takes_ends_quietly_only_when_queued_and_closed() {
    let docs = docs();
    let symbol = Path::new("/w/foo/a.snxsym");
    for (was_queued, is_held, is_refused) in [
        (true, false, false),
        (true, true, true),
        (false, false, true),
        (false, true, true),
    ] {
        let resumed = resumed_save_of(&docs, symbol, was_queued, || is_held);
        assert_eq!(resumed.is_err(), is_refused, "{was_queued} {is_held}");
        assert!(resumed.ok().flatten().is_none());
    }
    let sheet = resumed_save_of(&docs, Path::new(A), true, || panic!("not asked"));
    assert!(sheet.expect("a sheet's save goes on").is_some());
}

#[test]
fn only_a_written_document_needs_no_read_after_an_earlier_lost_write() {
    let path = Path::new(A);
    let carried = ContentHash::of(b"lost");
    for (is_written, left) in [(false, Some(carried)), (true, None)] {
        let mut docs = docs();
        docs.document_saves.store_write_started(path);
        let _ = docs.store_document_ended(path, false, Some(carried), None);
        docs.document_saves.store_write_started(path);
        let _ = docs.store_document_ended(path, is_written, None, None);
        assert_eq!(docs.document_saves.lost_store_write(path), left);
    }
}

/// Run again it would ask for the same bind once more, without end.
#[test]
fn a_save_whose_loose_folder_was_refused_does_not_go_on() {
    let mut docs = docs();
    let folder = folder_key(Path::new("/x")).expect("a key");
    docs.loose_bind_started(folder.clone());
    assert!(docs.resume_after_bind(&asked(LOOSE), None).is_ok());

    docs.loose_bind_failed(folder);
    let refusal = docs.resume_after_bind(&asked(LOOSE), None);
    let why = format!("{:#}", refusal.expect_err("its folder was refused"));
    let recorded = docs.document_saves.failure(Path::new(LOOSE));
    assert_eq!(recorded, Some(why.as_str()));

    assert!(docs.resume_after_bind(&asked(A), None).is_ok());
    assert_eq!(docs.document_saves.failure(Path::new(A)), None);
}

/// The next save reads first again: the file may hold anything.
#[test]
fn a_file_that_cannot_be_read_after_a_lost_write_is_not_written() {
    let mut docs = docs();
    let path = Path::new(A);
    let carried = ContentHash::of(b"lost");
    drop(ended(&mut docs, A, Some(b"lost")));

    let refused = docs.lost_save_verified(path, Err("denied".into()));
    let why = "after its lost save the file could not be read: denied";
    assert_eq!(refused, Err(why.to_string()));
    assert_eq!(docs.document_saves.failure(path), Some(why));
    assert_eq!(docs.document_saves.lost_store_write(path), Some(carried));

    assert_eq!(docs.lost_save_verified(path, Ok(Some(carried))), Ok(()));
    assert_eq!(docs.document_saves.baseline(path), Some(carried));
    assert_eq!(docs.document_saves.lost_store_write(path), None);
}

/// Another program's file is compared with what the document knew before.
#[test]
fn a_lost_write_that_did_not_land_leaves_the_comparison_as_it_was() {
    for found in [Some(ContentHash::of(b"foreign")), None] {
        let mut docs = docs();
        drop(ended(&mut docs, A, Some(b"lost")));
        assert_eq!(docs.lost_save_verified(Path::new(A), Ok(found)), Ok(()));
        assert_eq!(docs.document_saves.baseline(Path::new(A)), None);
    }
}
