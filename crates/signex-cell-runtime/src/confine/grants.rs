//! The AppContainer's grants on Windows (#3215): its SID, and the entries
//! of a [`Grant`] in its folder's access list. What each entry allows and
//! why: `docs/NOTEBOOK_CELLS.md`, "The Windows AppContainer".

use std::path::{Path, PathBuf};

use signex_notebook::cell::WorkerProblem;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::{
    EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, SE_FILE_OBJECT, SetEntriesInAclW,
    SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_WELL_KNOWN_GROUP, TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::DeriveAppContainerSidFromAppContainerName;
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation,
    CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, EqualSid, FreeSid, GetAce, GetAclInformation,
    GetSecurityDescriptorControl, INHERIT_ONLY_ACE, INHERITED_ACE, OBJECT_INHERIT_ACE,
    OBJECT_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSID, SE_DACL_PROTECTED,
    SUB_CONTAINERS_AND_OBJECTS_INHERIT, UNPROTECTED_DACL_SECURITY_INFORMATION,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_DELETE_CHILD, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
};
use windows_sys::Win32::System::SystemServices::ACCESS_ALLOWED_ACE_TYPE;

use super::command_line::wide;
use super::container::{Access, Grant};

/// What a read grant allows: read and run files, list folders.
pub(super) const READ: u32 = FILE_GENERIC_READ | FILE_GENERIC_EXECUTE;
/// What a write grant allows on its folder: read, make and change, and
/// delete what is in it. Never the access list or the owner, and not the
/// folder itself (Landlock does not let a cell remove a cell folder).
pub(super) const WRITE_HERE: u32 = READ | FILE_GENERIC_WRITE | FILE_DELETE_CHILD;
/// The bits an entry's spread is read from.
const SPREAD_BITS: u32 = OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE | INHERIT_ONLY_ACE;

/// The access-list entries of a grant: (rights, inheritance flags). A
/// write grant's `DELETE` is on an inherit-only entry, so it reaches what
/// is under the folder and not the folder.
pub(super) fn entries(access: Access) -> &'static [(u32, u32)] {
    match access {
        Access::Read => &[(READ, SUB_CONTAINERS_AND_OBJECTS_INHERIT)],
        Access::Write => &[
            (WRITE_HERE, SUB_CONTAINERS_AND_OBJECTS_INHERIT),
            (
                DELETE,
                SUB_CONTAINERS_AND_OBJECTS_INHERIT | INHERIT_ONLY_ACE,
            ),
        ],
    }
}

/// A SID the system allocated; freed on drop.
pub(super) struct Sid(pub(super) PSID);

impl Sid {
    /// The AppContainer SID of `name`. No profile is made: the container
    /// gets no folder or registry of its own.
    pub(super) fn derive(name: &str) -> std::io::Result<Sid> {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut sid: PSID = std::ptr::null_mut();
        // SAFETY: the name is NUL-terminated; the SID is written to a local
        // and freed with FreeSid.
        let result =
            unsafe { DeriveAppContainerSidFromAppContainerName(wide.as_ptr(), &raw mut sid) };
        if result < 0 || sid.is_null() {
            return Err(std::io::Error::from_raw_os_error(result));
        }
        Ok(Sid(sid))
    }
}

impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: the SID came from DeriveAppContainerSidFromAppContainerName
        // and is freed once.
        unsafe {
            FreeSid(self.0);
        }
    }
}

/// A buffer the system allocated with `LocalAlloc`; freed on drop.
struct Local(*mut core::ffi::c_void);

impl Drop for Local {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the pointer came from the call that documents
            // LocalFree as its release, and is freed once.
            unsafe {
                LocalFree(self.0);
            }
        }
    }
}

/// A folder's access list as read, alive while its descriptor is.
pub(super) struct Dacl {
    _descriptor: Local,
    /// Null: the folder has no access list (everyone in).
    list: *mut ACL,
    /// Whether the list inherits nothing from the folder's parent.
    pub(super) protected: bool,
}

impl Dacl {
    /// The access list of the file or folder named by the NUL-ended `name`;
    /// an error is the system's code.
    pub(super) fn read(name: &[u16]) -> Result<Dacl, u32> {
        let mut list: *mut ACL = std::ptr::null_mut();
        let mut descriptor = std::ptr::null_mut();
        // SAFETY: the name is NUL-terminated; the list points into the
        // descriptor, which the system allocated and `Local` frees.
        let read = unsafe {
            GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut list,
                std::ptr::null_mut(),
                &raw mut descriptor,
            )
        };
        let descriptor = Local(descriptor);
        if read != 0 {
            return Err(read);
        }
        let mut control = 0u16;
        let mut revision = 0u32;
        // SAFETY: the descriptor is alive; both are written to locals.
        let got = unsafe {
            GetSecurityDescriptorControl(descriptor.0, &raw mut control, &raw mut revision)
        };
        Ok(Dacl {
            _descriptor: descriptor,
            list,
            protected: got != 0 && control & SE_DACL_PROTECTED != 0,
        })
    }

    /// The access-allowed entries `sid` holds in the list itself (not
    /// inherited): each one's rights and its spread bits.
    pub(super) fn entries_of(&self, sid: PSID) -> Vec<(u32, u32)> {
        let mut found = Vec::new();
        if self.list.is_null() {
            return found;
        }
        let mut size = ACL_SIZE_INFORMATION::default();
        let length = u32::try_from(std::mem::size_of::<ACL_SIZE_INFORMATION>()).unwrap_or(0);
        // SAFETY: the list is alive with `self`; the size goes to a local.
        let info = unsafe {
            GetAclInformation(
                self.list,
                (&raw mut size).cast(),
                length,
                AclSizeInformation,
            )
        };
        if info == 0 {
            return found;
        }
        for index in 0..size.AceCount {
            let mut ace = std::ptr::null_mut();
            // SAFETY: index below the count; the entry points into the list.
            if unsafe { GetAce(self.list, index, &raw mut ace) } == 0 {
                continue;
            }
            // SAFETY: every entry starts with its header.
            let header: ACE_HEADER = unsafe { *ace.cast::<ACE_HEADER>() };
            let flags = u32::from(header.AceFlags);
            if u32::from(header.AceType) != ACCESS_ALLOWED_ACE_TYPE || flags & INHERITED_ACE != 0 {
                continue;
            }
            let allowed = ace.cast::<ACCESS_ALLOWED_ACE>();
            // SAFETY: an access-allowed entry is this struct with its SID
            // from `SidStart` on.
            let (granted, ace_sid) = unsafe {
                (
                    (*allowed).Mask,
                    (&raw mut (*allowed).SidStart).cast::<core::ffi::c_void>(),
                )
            };
            // SAFETY: both SIDs are valid.
            if unsafe { EqualSid(ace_sid, sid) } != 0 {
                found.push((granted, flags & SPREAD_BITS));
            }
        }
        found
    }

    /// Whether the list already holds every entry of `access` for `sid`.
    fn holds(&self, sid: PSID, access: Access) -> bool {
        let held = self.entries_of(sid);
        entries(access).iter().all(|&(mask, spread)| {
            held.iter()
                .any(|&(granted, bits)| granted & mask == mask && bits == spread)
        })
    }
}

/// Set `list` as the access list of `name`, keeping whether it inherits
/// from its parent as it was; the system's code on failure.
fn set_dacl(name: &[u16], list: *const ACL, protected: bool) -> u32 {
    let keep: OBJECT_SECURITY_INFORMATION = if protected {
        PROTECTED_DACL_SECURITY_INFORMATION
    } else {
        UNPROTECTED_DACL_SECURITY_INFORMATION
    };
    // SAFETY: the name is NUL-terminated and the list alive; only the DACL
    // is set.
    unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | keep,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            list,
            std::ptr::null(),
        )
    }
}

fn os_error(code: u32) -> std::io::Error {
    std::io::Error::from_raw_os_error(i32::try_from(code).unwrap_or(i32::MAX))
}

/// Give the container `grant` on its folder and everything under it,
/// unless an earlier run did. The first grant spreads to every file and
/// folder below, so a folder with a link or junction under it is refused
/// first: the grant must not reach what the link names. A spread that
/// fails puts the old list back.
pub(super) fn apply(sid: &Sid, grant: &Grant) -> Result<(), WorkerProblem> {
    let failed = |why: String| WorkerProblem::NotConfined {
        why: format!("{}: {why}", grant.path.display()),
    };
    let name = wide(grant.path.as_os_str());
    let dacl = Dacl::read(&name)
        .map_err(|code| failed(format!("access list not read: {}", os_error(code))))?;
    // No access list lets everyone in; one made from it would shut the
    // person out of their own folder. Refused, untouched.
    if dacl.list.is_null() {
        return Err(failed("has no access list".to_string()));
    }
    if dacl.holds(sid.0, grant.access) {
        return Ok(());
    }
    match first_link(&grant.path) {
        Ok(None) => {}
        Ok(Some(link)) => {
            return Err(WorkerProblem::LinkedFolder {
                path: link.display().to_string(),
            });
        }
        Err(error) => return Err(failed(error.to_string())),
    }
    let wanted: Vec<EXPLICIT_ACCESS_W> = entries(grant.access)
        .iter()
        .map(|&(mask, spread)| EXPLICIT_ACCESS_W {
            grfAccessPermissions: mask,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: spread,
            Trustee: TRUSTEE_W {
                pMultipleTrustee: std::ptr::null_mut(),
                MultipleTrusteeOperation: 0,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
                ptstrName: sid.0.cast(),
            },
        })
        .collect();
    let count = u32::try_from(wanted.len()).unwrap_or(0);
    let mut merged: *mut ACL = std::ptr::null_mut();
    // SAFETY: the entries and the old list alive, the new one freed by
    // `Local`.
    let made = unsafe { SetEntriesInAclW(count, wanted.as_ptr(), dacl.list, &raw mut merged) };
    let _merged = Local(merged.cast());
    if made != 0 {
        return Err(failed(format!("access list not made: {}", os_error(made))));
    }
    let set = set_dacl(&name, merged, dacl.protected);
    if set == 0 {
        return Ok(());
    }
    // A spread stopped part way would leave the folder's entry, and the
    // next run would take the grant as made: the old list goes back.
    let back = set_dacl(&name, dacl.list, dacl.protected);
    let restored = if back == 0 {
        "the old one put back".to_string()
    } else {
        format!("the old one not put back: {}", os_error(back))
    };
    Err(failed(format!(
        "access list not set: {}; {restored}",
        os_error(set)
    )))
}

/// The first link or junction at or under `root`, not followed.
pub(super) fn first_link(root: &Path) -> std::io::Result<Option<PathBuf>> {
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        if std::fs::symlink_metadata(&folder)?.file_type().is_symlink() {
            return Ok(Some(folder));
        }
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            let kind = std::fs::symlink_metadata(&path)?.file_type();
            if kind.is_symlink() {
                return Ok(Some(path));
            }
            if kind.is_dir() {
                folders.push(path);
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
#[path = "grants_tests.rs"]
mod tests;
