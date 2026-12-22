//! A scope tied to one holder's bind (ADR-0008 D4, the co-holder criterion):
//! two projects in one folder each hold its root; once one closes, a scope
//! stamped for it no longer reaches the folder through the other's bind,
//! and a reopen does not revive it. The epoch bound still applies on top.

use signex_io::{BindEpoch, Failure};

use crate::ScopedFs;
use crate::tests::{key_in, root_key, scope_at};

/// Two holders of one folder: `(fs, first, second)`.
fn two_holders(dir: &std::path::Path) -> (ScopedFs, BindEpoch, BindEpoch) {
    let fs = ScopedFs::default();
    let first = fs.bind(root_key(dir)).expect("the first bind");
    let second = fs.bind(root_key(dir)).expect("the second bind");
    (fs, first, second)
}

#[test]
fn a_scope_tied_to_a_closed_holder_is_refused_while_the_other_holder_works() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (fs, a, b) = two_holders(dir.path());
    let key = key_in(dir.path(), &["a.snxsch"]);
    let for_a = scope_at(dir.path(), b).held_by(root_key(dir.path()), a);
    let for_b = scope_at(dir.path(), b).held_by(root_key(dir.path()), b);
    assert!(fs.for_write(&for_a, &key).is_ok(), "A's bind holds it");

    assert!(fs.release(&root_key(dir.path()), a), "A closed");

    let refused = fs.for_write(&for_a, &key).map(drop);
    assert_eq!(refused, Err(Failure::RefusedReference));
    let unbound = fs.for_write_or_unbound(&for_a, &key).map(drop);
    assert_eq!(unbound, Err(Failure::RefusedReference), "B still binds it");
    assert!(fs.for_write(&for_b, &key).is_ok(), "B keeps working");
    // A whole-store scope is tied to no holder: unchanged (S1-S3).
    assert!(fs.for_write(&scope_at(dir.path(), b), &key).is_ok());
}

#[test]
fn a_reopen_does_not_revive_a_scope_tied_to_the_closed_holder() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (fs, a, b) = two_holders(dir.path());
    let key = key_in(dir.path(), &["a.snxsch"]);
    let old = scope_at(dir.path(), b).held_by(root_key(dir.path()), a);
    assert!(fs.release(&root_key(dir.path()), a), "A closed");

    let reopened = fs.bind(root_key(dir.path())).expect("A again");

    assert!(reopened > b);
    let refused = fs.for_read(&old, &key).map(drop);
    assert_eq!(refused, Err(Failure::RefusedReference));
    let new = scope_at(dir.path(), reopened).held_by(root_key(dir.path()), reopened);
    assert!(
        fs.for_read(&new, &key).is_ok(),
        "the reopened A's own stamp"
    );
}

#[test]
fn a_tied_scope_still_meets_the_epoch_bound() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let fs = ScopedFs::default();
    let first = fs.bind(root_key(dir.path())).expect("bound");
    assert!(fs.release(&root_key(dir.path()), first));
    let again = fs.bind(root_key(dir.path())).expect("bound again");
    let key = key_in(dir.path(), &["a.snxsch"]);
    // Tied to the live bind, but stamped before it was made.
    let early = scope_at(dir.path(), first).held_by(root_key(dir.path()), again);

    let refused = fs.for_write(&early, &key).map(drop);

    assert_eq!(refused, Err(Failure::RefusedReference));
}

#[test]
fn a_tie_to_another_root_leaves_this_root_to_the_epoch_bound() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("a temp folder");
    let fs = ScopedFs::default();
    let epoch = fs.bind(root_key(dir.path())).expect("bound");
    let scope = scope_at(dir.path(), epoch).held_by(root_key(other.path()), BindEpoch::new(99));

    assert!(fs.for_write(&scope, &key_in(dir.path(), &["a"])).is_ok());
}
