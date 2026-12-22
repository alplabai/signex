//! The Windows name forms (#4031). Every test names its `SeparatorRule`, so
//! the Windows rule runs on every OS.

use std::path::Path;

use super::{SeparatorRule, StoreKey, StoreKeyError};

const POSIX: SeparatorRule = SeparatorRule::Slash;
const WINDOWS: SeparatorRule = SeparatorRule::SlashAndBackslash;

fn proj() -> StoreKey {
    StoreKey::root("/store").unwrap().join("proj").unwrap()
}

fn names(key: &StoreKey) -> Vec<&[u8]> {
    key.names().collect()
}

#[test]
fn a_drive_relative_name_is_refused_on_windows_only() {
    for name in [&b"C:x"[..], b"C:", b"z:sheet.snxsch", b"D:.."] {
        assert_eq!(
            proj().join_host_name(name, WINDOWS),
            Err(StoreKeyError::DriveRelativeName(name.to_vec())),
            "{name:?}"
        );
        let key = proj().join_host_name(name, POSIX).unwrap();
        assert_eq!(names(&key), [&b"proj"[..], name], "{name:?}");
    }
}

#[test]
fn a_stream_name_is_refused_on_windows_only() {
    for name in [
        &b"file.snxsch:stream"[..],
        b"ab:c",
        b"::$DATA",
        b"1:x",
        b"xy:",
    ] {
        assert_eq!(
            proj().join_host_name(name, WINDOWS),
            Err(StoreKeyError::StreamName(name.to_vec())),
            "{name:?}"
        );
        assert!(proj().join_host_name(name, POSIX).is_ok(), "{name:?}");
    }
}

#[test]
fn a_reserved_device_name_is_refused_on_windows_only() {
    for name in [
        &b"CON"[..],
        b"con",
        b"NUL",
        b"nul.txt",
        b"PRN.snxsch",
        b"AUX",
        b"COM1",
        b"com9.log",
        b"LPT1",
        b"lpt5.a.b",
        b"NUL .txt",
        b"CONIN$",
        b"conout$",
        "COM\u{b9}".as_bytes(),
        "LPT\u{b3}.x".as_bytes(),
    ] {
        assert_eq!(
            proj().join_host_name(name, WINDOWS),
            Err(StoreKeyError::ReservedDeviceName(name.to_vec())),
            "{name:?}"
        );
        assert!(proj().join_host_name(name, POSIX).is_ok(), "{name:?}");
    }
}

#[test]
fn names_that_only_look_like_devices_pass_on_windows() {
    for name in [
        &b"CONSOLE"[..],
        b"COM",
        b"COM0",
        b"COM10",
        b"LPT",
        b"NULL.txt",
        b"x.CON",
        b"my-con",
        b"AUXILIARY.snxsch",
        b"connector.snxsym",
    ] {
        let key = proj().join_host_name(name, WINDOWS).unwrap();
        assert_eq!(names(&key), [&b"proj"[..], name], "{name:?}");
    }
}

#[test]
fn a_windows_path_refuses_each_form_by_its_own_variant() {
    for (path, err) in [
        (
            "sheets\\C:x",
            StoreKeyError::DriveRelativeName(b"C:x".to_vec()),
        ),
        ("C:\\abs", StoreKeyError::DriveRelativeName(b"C:".to_vec())),
        (
            "sheets/a.snxsch:s",
            StoreKeyError::StreamName(b"a.snxsch:s".to_vec()),
        ),
        (
            "out/nul.snxsch",
            StoreKeyError::ReservedDeviceName(b"nul.snxsch".to_vec()),
        ),
    ] {
        assert_eq!(
            proj().join_path(Path::new(path), WINDOWS),
            Err(err),
            "{path}"
        );
    }
}

#[test]
fn the_join_refusals_still_come_first_on_windows() {
    assert_eq!(
        proj().join_host_name(b"a:\0".to_vec(), WINDOWS),
        Err(StoreKeyError::InvalidName(b"a:\0".to_vec()))
    );
    assert_eq!(
        proj().join_host_name("C:\\x", WINDOWS),
        Err(StoreKeyError::SeparatorInName(b"C:\\x".to_vec()))
    );
}

#[test]
fn each_windows_refusal_gives_its_reason() {
    assert_eq!(
        StoreKeyError::DriveRelativeName(b"C:x".to_vec()).to_string(),
        "store key name \"C:x\" names a drive, which a Windows host reads against that drive's current folder"
    );
    assert_eq!(
        StoreKeyError::StreamName(b"a:s".to_vec()).to_string(),
        "store key name \"a:s\" holds `:`, which a Windows host reads as a data stream"
    );
    assert_eq!(
        StoreKeyError::ReservedDeviceName(b"CON".to_vec()).to_string(),
        "store key name \"CON\" is a device name a Windows host reserves"
    );
}
