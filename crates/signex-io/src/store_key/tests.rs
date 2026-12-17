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

fn assert_golden(original: &StoreKey, golden: &str) {
    assert_eq!(serde_json::to_string(original).unwrap(), golden);
    assert_eq!(&serde_json::from_str::<StoreKey>(golden).unwrap(), original);
}

#[test]
fn serde_writes_a_utf8_key_as_strings() {
    assert_golden(
        &key(&[b"sheets", "t\u{f6}p.snxsch".as_bytes()]),
        r#"{"root":"/store","names":["sheets","töp.snxsch"]}"#,
    );
}

#[test]
fn serde_writes_a_byte_that_is_not_utf8_as_hex() {
    assert_golden(
        &key(&[b"sheets", &[0x66, 0xff, 0x6f]]),
        r#"{"root":"/store","names":["sheets",{"hex":"66ff6f"}]}"#,
    );
    let root = StoreKey::root(vec![0x2f, 0xfe]).unwrap();
    assert_golden(&root, r#"{"root":{"hex":"2ffe"},"names":[]}"#);
}

#[test]
fn serde_writes_a_wtf8_lone_surrogate_as_hex() {
    assert_golden(
        &key(&[&[0xed, 0xa0, 0x80]]),
        r#"{"root":"/store","names":[{"hex":"eda080"}]}"#,
    );
}

#[test]
fn serde_refuses_the_hex_form_of_utf8() {
    // "abc" and "/store": UTF-8, so only the string form is accepted.
    for bad in [
        r#"{"root":"/store","names":[{"hex":"616263"}]}"#,
        r#"{"root":{"hex":"2f73746f7265"},"names":[]}"#,
        r#"{"root":"/store","names":[{"hex":""}]}"#,
    ] {
        let err = serde_json::from_str::<StoreKey>(bad).unwrap_err();
        assert!(
            err.to_string().contains("must be written as a string"),
            "{bad}: {err}"
        );
    }
}

#[test]
fn serde_refuses_hex_that_is_not_lowercase_byte_pairs() {
    for bad in [
        r#"{"root":"/store","names":[{"hex":"66FF6F"}]}"#,
        r#"{"root":"/store","names":[{"hex":"6ff"}]}"#,
        r#"{"root":"/store","names":[{"hex":"zz"}]}"#,
    ] {
        let err = serde_json::from_str::<StoreKey>(bad).unwrap_err();
        assert!(
            err.to_string().contains("not lowercase hex"),
            "{bad}: {err}"
        );
    }
    for bad in [
        r#"{"root":"/store","names":[{"hex":"ff","x":1}]}"#,
        r#"{"root":"/store","names":[[102,255]]}"#,
    ] {
        assert!(serde_json::from_str::<StoreKey>(bad).is_err(), "{bad}");
    }
    let extra = r#"{"root":"/s","names":[],"extra":1}"#;
    let err = serde_json::from_str::<StoreKey>(extra).unwrap_err();
    assert!(err.to_string().contains("unknown field `extra`"), "{err}");
}

#[test]
fn serde_refuses_what_the_constructors_refuse() {
    for (bad, reason) in [
        (r#"{"root":"","names":[]}"#, "root"),
        (r#"{"root":"/a\u0000","names":[]}"#, "root"),
        (r#"{"root":"/","names":[".."]}"#, "name"),
        (r#"{"root":"/","names":["."]}"#, "name"),
        (r#"{"root":"/","names":["a/b"]}"#, "name"),
        (r#"{"root":"/","names":["a\u0000"]}"#, "name"),
        (r#"{"root":"/","names":[""]}"#, "name"),
    ] {
        let err = serde_json::from_str::<StoreKey>(bad).unwrap_err();
        assert!(err.to_string().contains(reason), "{bad}: {err}");
    }
}

#[test]
fn display_is_lossy_and_slash_joined() {
    assert_eq!(
        key(&[b"sheets", b"a.snxsch"]).to_string(),
        "/store/sheets/a.snxsch"
    );
    assert_eq!(key(&[&[0x66, 0xff]]).to_string(), "/store/f\u{fffd}");
    let slash_root = StoreKey::root("/").unwrap().join("a").unwrap();
    assert_eq!(slash_root.to_string(), "/a");
    assert_eq!(
        StoreKey::root("C:\\")
            .unwrap()
            .join("x")
            .unwrap()
            .to_string(),
        "C:\\/x"
    );
}
