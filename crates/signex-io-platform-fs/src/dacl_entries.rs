//! Whether two DACLs of a file grant the same access, read from their raw
//! ACL bytes (platform-neutral, so it is tested everywhere; the Windows
//! side reads the bytes, `windows_dacl.rs`).
//!
//! Bytes are not compared: a file's DACL made by inheritance when it was
//! created and the same DACL rebuilt by `SetSecurityInfo` can differ in the
//! ACL header (revision, size, unused space), in ACE flags and in the order
//! of entries that only allow, and still grant exactly the same access.
//! What is compared is what the access check reads for a file:
//!
//! - an inherit-only ACE applies to children only, and a file has none, so
//!   it is left out; the inheritance flags (`OBJECT_INHERIT`,
//!   `CONTAINER_INHERIT`, `NO_PROPAGATE`, `INHERITED`) grant nothing on a
//!   file and are ignored;
//! - generic rights are mapped to the file rights they mean;
//! - when every ACE only allows, the access is the union per SID, so order
//!   and duplicates do not matter; with any other ACE (a deny, an object or
//!   callback ACE) order decides, so the entries must match in order.
//!
//! Anything that cannot be read is never the same, so the replace is
//! refused rather than an equivalence assumed.

use std::collections::BTreeMap;

const ACCESS_ALLOWED: u8 = 0;
const ACCESS_DENIED: u8 = 1;
const INHERIT_ONLY: u8 = 0x08;

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const GENERIC_EXECUTE: u32 = 0x2000_0000;
const GENERIC_ALL: u32 = 0x1000_0000;
/// The Windows SDK file mapping of the generic rights (`FILE_GENERIC_READ`,
/// `FILE_GENERIC_WRITE`, `FILE_GENERIC_EXECUTE`, `FILE_ALL_ACCESS`).
const FILE_MAPPING: [(u32, u32); 4] = [
    (GENERIC_READ, 0x0012_0089),
    (GENERIC_WRITE, 0x0012_0116),
    (GENERIC_EXECUTE, 0x0012_00A0),
    (GENERIC_ALL, 0x001F_01FF),
];

/// One ACE as the access check of a file reads it.
#[derive(Debug, PartialEq, Eq)]
enum Ace {
    Allow {
        sid: Vec<u8>,
        mask: u32,
    },
    Deny {
        sid: Vec<u8>,
        mask: u32,
    },
    /// Any other type, kept whole (flags cleared of inheritance) and matched
    /// exactly.
    Other(Vec<u8>),
}

/// Whether DACLs `a` and `b` (raw ACL bytes, `None` for a null DACL, which
/// grants everyone everything) grant the same access to a file.
pub(crate) fn same_access(a: Option<&[u8]>, b: Option<&[u8]>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => match (entries(a), entries(b)) {
            (Some(a), Some(b)) => equivalent(&a, &b),
            _ => false,
        },
        _ => false,
    }
}

fn equivalent(a: &[Ace], b: &[Ace]) -> bool {
    match (allowed(a), allowed(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

/// The access per SID when every ACE only allows, `None` otherwise.
fn allowed(entries: &[Ace]) -> Option<BTreeMap<&[u8], u32>> {
    let mut access = BTreeMap::new();
    for ace in entries {
        let Ace::Allow { sid, mask } = ace else {
            return None;
        };
        if *mask != 0 {
            *access.entry(sid.as_slice()).or_insert(0) |= mask;
        }
    }
    Some(access)
}

/// The ACEs that apply to a file, in order; `None` when the bytes are not a
/// well-formed ACL.
fn entries(acl: &[u8]) -> Option<Vec<Ace>> {
    let count = usize::from(u16::from_le_bytes([*acl.get(4)?, *acl.get(5)?]));
    let mut at = 8;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let header = acl.get(at..at + 4)?;
        let size = usize::from(u16::from_le_bytes([header[2], header[3]]));
        if size < 4 {
            return None;
        }
        let ace = acl.get(at..at + size)?;
        at += size;
        if ace[1] & INHERIT_ONLY != 0 {
            continue;
        }
        out.push(read_ace(ace)?);
    }
    Some(out)
}

fn read_ace(ace: &[u8]) -> Option<Ace> {
    let kind = ace[0];
    if kind != ACCESS_ALLOWED && kind != ACCESS_DENIED {
        let mut whole = ace.to_vec();
        whole[1] = 0;
        return Some(Ace::Other(whole));
    }
    let mask = map_generic(u32::from_le_bytes(ace.get(4..8)?.try_into().ok()?));
    let sid = ace.get(8..)?.to_vec();
    if sid.is_empty() {
        return None;
    }
    Some(if kind == ACCESS_ALLOWED {
        Ace::Allow { sid, mask }
    } else {
        Ace::Deny { sid, mask }
    })
}

fn map_generic(mask: u32) -> u32 {
    FILE_MAPPING.iter().fold(mask, |mapped, &(generic, file)| {
        if mask & generic == 0 {
            mapped
        } else {
            (mapped & !generic) | file
        }
    })
}

#[cfg(test)]
mod tests {
    use super::same_access;

    const USER: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
    const USERS: [u8; 16] = [1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 33, 2, 0, 0];

    fn ace(kind: u8, flags: u8, mask: u32, sid: &[u8]) -> Vec<u8> {
        let size = u16::try_from(8 + sid.len()).expect("small");
        let mut out = vec![kind, flags];
        out.extend(size.to_le_bytes());
        out.extend(mask.to_le_bytes());
        out.extend(sid);
        out
    }

    /// An ACL of `aces` with `revision` and `slack` unused bytes at the end.
    fn acl(revision: u8, slack: usize, aces: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = aces.concat();
        let size = u16::try_from(8 + body.len() + slack).expect("small");
        let count = u16::try_from(aces.len()).expect("small");
        let mut out = vec![revision, 0];
        out.extend(size.to_le_bytes());
        out.extend(count.to_le_bytes());
        out.extend([0, 0]);
        out.extend(body);
        out.extend(std::iter::repeat_n(0xAA, slack));
        out
    }

    const FULL: u32 = 0x001F_01FF;
    const READ: u32 = 0x0012_0089;
    const INHERITED: u8 = 0x10;

    /// The case Windows CI hit: the target's DACL made by inheritance and
    /// the same entries rebuilt by `SetSecurityInfo` differ in revision,
    /// size, flags and order, and grant the same access.
    #[test]
    fn the_same_access_written_differently_is_the_same() {
        let target = acl(
            2,
            0,
            &[
                ace(0, INHERITED, FULL, &USER),
                ace(0, INHERITED, READ, &USERS),
            ],
        );
        let rebuilt = acl(
            4,
            12,
            &[
                ace(0, 0, READ, &USERS),
                ace(0, 0, 0x1000_0000, &USER),
                ace(0, 0x0B, READ, &USERS),
            ],
        );
        assert!(same_access(Some(&target), Some(&rebuilt)));
    }

    /// A file moved in from a private folder: the rebuilt DACL lets another
    /// SID in, or more rights, which is never the same.
    #[test]
    fn wider_access_is_not_the_same() {
        let private = acl(2, 0, &[ace(0, INHERITED, FULL, &USER)]);
        let shared = acl(
            2,
            0,
            &[
                ace(0, INHERITED, FULL, &USER),
                ace(0, INHERITED, READ, &USERS),
            ],
        );
        assert!(!same_access(Some(&private), Some(&shared)));
        let more = acl(2, 0, &[ace(0, 0, FULL, &USERS)]);
        let less = acl(2, 0, &[ace(0, 0, READ, &USERS)]);
        assert!(!same_access(Some(&less), Some(&more)));
        assert!(!same_access(Some(&less), None));
    }

    /// With a deny, order decides who gets in, so it must match.
    #[test]
    fn a_deny_keeps_its_place() {
        let deny_first = acl(2, 0, &[ace(1, 0, FULL, &USERS), ace(0, 0, FULL, &USER)]);
        let deny_last = acl(2, 0, &[ace(0, 0, FULL, &USER), ace(1, 0, FULL, &USERS)]);
        assert!(same_access(Some(&deny_first), Some(&deny_first.clone())));
        assert!(!same_access(Some(&deny_first), Some(&deny_last)));
    }

    /// Bytes that are not a well-formed ACL are never the same.
    #[test]
    fn a_malformed_acl_is_not_the_same() {
        let good = acl(2, 0, &[ace(0, 0, FULL, &USER)]);
        let mut cut = good.clone();
        cut.truncate(good.len() - 4);
        assert!(!same_access(Some(&good), Some(&cut)));
        assert!(!same_access(Some(&[2, 0]), Some(&[2, 0])));
    }
}
