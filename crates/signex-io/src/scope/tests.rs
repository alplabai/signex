use super::{ActorId, Confine, ConfineError, EffectScope, OriginClass};
use crate::StoreKey;

fn key(names: &[&str]) -> StoreKey {
    names
        .iter()
        .try_fold(StoreKey::root("/store").unwrap(), |key, name| {
            key.join(*name)
        })
        .unwrap()
}

#[test]
fn a_confine_refuses_an_empty_part() {
    assert_eq!(Confine::new([], [key(&[])]), Err(ConfineError::EmptyRead));
    assert_eq!(Confine::new([key(&[])], []), Err(ConfineError::EmptyWrite));
}

#[test]
fn a_confine_refuses_a_write_root_outside_every_read_root() {
    let outside = key(&["sheets", "ab"]);
    assert_eq!(
        Confine::new([key(&["sheets", "a"]), key(&["lib"])], [outside.clone()]),
        Err(ConfineError::WriteOutsideRead(outside))
    );
    let other_root = StoreKey::root("/other").unwrap();
    assert_eq!(
        Confine::new([key(&[])], [other_root.clone()]),
        Err(ConfineError::WriteOutsideRead(other_root))
    );
}

#[test]
fn a_write_outside_read_names_the_key_as_a_person_reads_it() {
    let err = ConfineError::WriteOutsideRead(key(&["sheets", "ab"]));
    assert_eq!(
        err.to_string(),
        "write root /store/sheets/ab lies outside every read root"
    );
}

#[test]
fn a_confine_accepts_write_roots_within_read_roots() {
    let confine = Confine::new(
        [key(&["sheets"]), key(&["lib"])],
        [key(&["sheets", "a"]), key(&["lib"])],
    )
    .unwrap();
    assert_eq!(confine.read().len(), 2);
    assert!(confine.write().contains(&key(&["sheets", "a"])));
}

#[test]
fn the_whole_store_is_the_bound_root_in_both_parts() {
    let root = key(&[]);
    let confine = Confine::new([root.clone()], [root.clone()]).unwrap();
    assert_eq!(confine.read(), confine.write());
    assert!(confine.write().contains(&root));
}

#[test]
fn a_scope_hands_back_what_it_was_built_from() {
    let confine = Confine::new([key(&[])], [key(&[])]).unwrap();
    let id = "@local/probe".parse().unwrap();
    let scope = EffectScope::new(
        OriginClass::Extension { id },
        ActorId::default_local(),
        confine.clone(),
    );
    assert_eq!(scope.actor(), &ActorId::default_local());
    assert_eq!(scope.confine(), &confine);
    assert!(matches!(scope.origin(), OriginClass::Extension { id } if id.name() == "probe"));
}
