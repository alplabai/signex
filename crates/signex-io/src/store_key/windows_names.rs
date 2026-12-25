//! The name forms a Windows host treats specially (#4031): a drive-relative
//! component (`C:x`), an alternate data stream (`a.snxsch:s`) and a reserved
//! device name (`CON`, `NUL.txt`, `COM1`). Lexical only, as the rest of the
//! store key; the on-disk confine check stays the backstop.

use super::StoreKeyError;

/// The device names a Windows host reserves in every folder, upper case.
const RESERVED: [&[u8]; 6] = [b"CON", b"PRN", b"AUX", b"NUL", b"CONIN$", b"CONOUT$"];

/// The device families that take one digit, upper case.
const NUMBERED: [&[u8]; 2] = [b"COM", b"LPT"];

/// The digits a numbered device takes: `1`..`9` and the superscripts `¹`,
/// `²`, `³`, as UTF-8.
const DEVICE_DIGITS: [&[u8]; 12] = [
    b"1",
    b"2",
    b"3",
    b"4",
    b"5",
    b"6",
    b"7",
    b"8",
    b"9",
    "\u{b9}".as_bytes(),
    "\u{b2}".as_bytes(),
    "\u{b3}".as_bytes(),
];

/// Why a Windows host cannot hold `name` as one name component, or `None`
/// when it can. `name` has already passed the separator and join checks.
pub(super) fn refusal(name: &[u8]) -> Option<StoreKeyError> {
    if is_drive_relative(name) {
        return Some(StoreKeyError::DriveRelativeName(name.to_vec()));
    }
    if name.contains(&b':') {
        return Some(StoreKeyError::StreamName(name.to_vec()));
    }
    if is_reserved_device(name) {
        return Some(StoreKeyError::ReservedDeviceName(name.to_vec()));
    }
    None
}

/// `C:` or `C:x`: a drive letter and a colon, which a Windows host reads as
/// the current folder of that drive.
fn is_drive_relative(name: &[u8]) -> bool {
    matches!(name, [letter, b':', ..] if letter.is_ascii_alphabetic())
}

/// A reserved device name, with or without an extension: the part before
/// the first `.`, trailing spaces dropped, compared without case.
fn is_reserved_device(name: &[u8]) -> bool {
    let stem = name.split(|&byte| byte == b'.').next().unwrap_or(name);
    let stem = stem.trim_ascii_end();
    if RESERVED
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device))
    {
        return true;
    }
    NUMBERED.iter().any(|family| {
        stem.len() > family.len()
            && stem[..family.len()].eq_ignore_ascii_case(family)
            && DEVICE_DIGITS.contains(&&stem[family.len()..])
    })
}
