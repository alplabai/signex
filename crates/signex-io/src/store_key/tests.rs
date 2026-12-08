use super::{StoreKey, StoreKeyError};

fn key(names: &[&[u8]]) -> StoreKey {
    names
        .iter()
        .try_fold(StoreKey::root("/store").unwrap(), |key, name| {
            key.join(name.to_vec())
        })
        .unwrap()
}

#[test]
fn a_root_refuses_empty_and_nul() {
    assert_eq!(StoreKey::root(""), Err(StoreKeyError::InvalidRoot));
    assert_eq!(
        StoreKey::root(b"/a\0b".to_vec()),
        Err(StoreKeyError::InvalidRoot)
    );
    assert!(StoreKey::root("C:\\").is_ok());
}

#[test]
fn a_name_refuses_empty_slash_nul_dot_and_dot_dot() {
    let root = StoreKey::root("/store").unwrap();
    for bad in [&b""[..], b"a/b", b"/", b"a\0", b".", b".."] {
        assert_eq!(
            root.join(bad.to_vec()),
            Err(StoreKeyError::InvalidName(bad.to_vec())),
            "{bad:?}"
        );
    }
    for good in [&b"..."[..], b".hidden", b"a.b", b"a\\b", &[0xff, 0xfe]] {
        assert!(root.join(good.to_vec()).is_ok(), "{good:?}");
    }
}

#[test]
fn join_leaves_the_parent_unchanged() {
    let parent = key(&[b"sheets"]);
    let child = parent.join("a").unwrap();
    assert_eq!(parent.names().count(), 1);
    assert_eq!(child.names().collect::<Vec<_>>(), [&b"sheets"[..], b"a"]);
    assert_eq!(child.root_bytes(), b"/store");
}

#[test]
fn equality_and_order_are_exact_bytes_without_a_case_fold() {
    assert_ne!(key(&[b"Sheet"]), key(&[b"sheet"]));
    assert!(key(&[b"B"]) < key(&[b"a"]));
    assert_ne!(
        StoreKey::root("/Store").unwrap(),
        StoreKey::root("/store").unwrap()
    );
}

#[test]
fn starts_with_compares_whole_components() {
    let a = key(&[b"sheets", b"a"]);
    assert!(key(&[b"sheets", b"a", b"x.snxsch"]).starts_with(&a));
    assert!(a.starts_with(&a));
    assert!(a.starts_with(&key(&[])));
    assert!(!key(&[b"sheets", b"ab"]).starts_with(&a));
    assert!(!key(&[b"sheets"]).starts_with(&a));
    let other_root = StoreKey::root("/other").unwrap().join("sheets").unwrap();
    assert!(!other_root.starts_with(&key(&[b"sheets"])));
}

#[test]
fn serde_round_trips_a_name_that_is_not_utf8() {
    let original = key(&[b"sheets", &[0x66, 0xff, 0x6f]]);
    let json = serde_json::to_string(&original).unwrap();
    assert_eq!(
        json,
        r#"{"root":[47,115,116,111,114,101],"names":[[115,104,101,101,116,115],[102,255,111]]}"#
    );
    assert_eq!(serde_json::from_str::<StoreKey>(&json).unwrap(), original);
}

#[test]
fn serde_refuses_what_the_constructors_refuse() {
    for bad in [
        r#"{"root":[],"names":[]}"#,
        r#"{"root":[47],"names":[[46,46]]}"#,
        r#"{"root":[47],"names":[[97,47,98]]}"#,
        r#"{"root":[47],"names":[[]]}"#,
    ] {
        assert!(serde_json::from_str::<StoreKey>(bad).is_err(), "{bad}");
    }
}
