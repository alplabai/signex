//! The host conversion (#3707). Every test names its `SeparatorRule`, so the
//! Windows rule runs on every OS.

use std::path::Path;

use super::{SeparatorRule, StoreKey, StoreKeyError};
use crate::Confine;

const POSIX: SeparatorRule = SeparatorRule::Slash;
const WINDOWS: SeparatorRule = SeparatorRule::SlashAndBackslash;

fn proj() -> StoreKey {
    StoreKey::root("/store").unwrap().join("proj").unwrap()
}

fn names(key: &StoreKey) -> Vec<&[u8]> {
    key.names().collect()
}

#[test]
fn only_windows_splits_at_a_backslash() {
    for byte in 0..=u8::MAX {
        assert_eq!(POSIX.is_separator(byte), byte == b'/', "{byte}");
        assert_eq!(
            WINDOWS.is_separator(byte),
            byte == b'/' || byte == b'\\',
            "{byte}"
        );
    }
}

#[test]
fn a_host_name_with_a_backslash_is_refused_on_windows_only() {
    for name in [&b"a\\b"[..], b"..\\..\\x", b"\\", b"x\\"] {
        assert_eq!(
            proj().join_host_name(name, WINDOWS),
            Err(StoreKeyError::SeparatorInName(name.to_vec())),
            "{name:?}"
        );
        let key = proj().join_host_name(name, POSIX).unwrap();
        assert_eq!(names(&key), [&b"proj"[..], name], "{name:?}");
    }
}

#[test]
fn a_host_name_keeps_the_join_refusals() {
    for rule in [POSIX, WINDOWS] {
        assert_eq!(
            proj().join_host_name("a/b", rule),
            Err(StoreKeyError::SeparatorInName(b"a/b".to_vec()))
        );
        for bad in [&b""[..], b".", b"..", b"a\0"] {
            assert_eq!(
                proj().join_host_name(bad, rule),
                Err(StoreKeyError::InvalidName(bad.to_vec())),
                "{bad:?}"
            );
        }
    }
}

#[test]
fn a_dot_dot_backslash_path_is_refused_on_windows() {
    for path in ["..\\..\\x", "sub\\..\\..\\x", "..\\x"] {
        assert_eq!(
            proj().join_path(Path::new(path), WINDOWS),
            Err(StoreKeyError::InvalidName(b"..".to_vec())),
            "{path}"
        );
    }
}

#[test]
fn a_backslash_path_is_one_name_on_posix() {
    let key = proj().join_path(Path::new("..\\..\\x"), POSIX).unwrap();
    assert_eq!(names(&key), [&b"proj"[..], b"..\\..\\x"]);
    let key = proj().join_path(Path::new("a\\b"), WINDOWS).unwrap();
    assert_eq!(names(&key), [&b"proj"[..], b"a", b"b"]);
}

#[test]
fn normal_paths_convert() {
    for rule in [POSIX, WINDOWS] {
        let key = proj()
            .join_path(Path::new("sheets/a.snxsch"), rule)
            .unwrap();
        assert_eq!(names(&key), [&b"proj"[..], b"sheets", b"a.snxsch"]);
        assert_eq!(proj().join_path(Path::new(""), rule).unwrap(), proj());
        let key = proj().join_path(Path::new("...hidden"), rule).unwrap();
        assert_eq!(names(&key), [&b"proj"[..], b"...hidden"]);
    }
    for path in ["sheets\\a.snxsch", "sheets/a.snxsch"] {
        let key = proj().join_path(Path::new(path), WINDOWS).unwrap();
        assert_eq!(names(&key), [&b"proj"[..], b"sheets", b"a.snxsch"]);
    }
    let key = proj()
        .join_path(Path::new("a/b\\c.snxsch"), WINDOWS)
        .unwrap();
    assert_eq!(names(&key), [&b"proj"[..], b"a", b"b", b"c.snxsch"]);
}

#[test]
fn a_path_refuses_empty_dot_and_dot_dot_components() {
    for rule in [POSIX, WINDOWS] {
        for (path, bad) in [
            ("/abs", &b""[..]),
            ("a//b", b""),
            ("a/", b""),
            ("./a", b"."),
            ("a/..", b".."),
            ("a\0b", b"a\0b"),
        ] {
            assert_eq!(
                proj().join_path(Path::new(path), rule),
                Err(StoreKeyError::InvalidName(bad.to_vec())),
                "{path:?}"
            );
        }
    }
    for (path, bad) in [("\\abs", &b""[..]), ("a\\\\b", b""), ("a\\", b"")] {
        assert_eq!(
            proj().join_path(Path::new(path), WINDOWS),
            Err(StoreKeyError::InvalidName(bad.to_vec())),
            "{path:?}"
        );
    }
}

/// The escape from the issue: the bare `join` still builds `[proj,
/// "..\..\x"]`, which `starts_with([proj])` and `Confine::new` accept. On a
/// Windows host the conversion never hands that key out.
#[test]
fn the_confine_escape_is_not_reachable_through_the_windows_conversion() {
    let escape = proj().join("..\\..\\x").unwrap();
    assert!(escape.starts_with(&proj()));
    assert!(Confine::new([proj()], [escape]).is_ok());

    assert!(proj().join_path(Path::new("..\\..\\x"), WINDOWS).is_err());
    assert!(proj().join_host_name("..\\..\\x", WINDOWS).is_err());

    let inside = proj().join_path(Path::new("sub\\x"), WINDOWS).unwrap();
    assert!(inside.names().all(|name| !name.contains(&b'\\')));
    assert!(Confine::new([proj()], [inside]).is_ok());
}

#[test]
fn a_separator_in_a_name_reads_as_a_person_reads_it() {
    let err = StoreKeyError::SeparatorInName(b"..\\x".to_vec());
    assert_eq!(
        err.to_string(),
        "store key name \"..\\\\x\" holds a path separator of this host"
    );
}
