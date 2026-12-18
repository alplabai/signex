//! Windows: the DACL of a replaced file, copied to the file that replaces
//! it, so a replace keeps who may read and write the document.

use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle as _;

use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    GetSecurityInfo, SE_FILE_OBJECT, SetSecurityInfo,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorControl,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SE_DACL_PROTECTED,
    UNPROTECTED_DACL_SECURITY_INFORMATION,
};

/// A file's DACL, read from its handle.
pub(crate) struct Dacl {
    descriptor: PSECURITY_DESCRIPTOR,
    /// The access-control list inside `descriptor`.
    acl: *mut ACL,
    protected: bool,
}

impl Dacl {
    /// The DACL of `file`, opened with `READ_CONTROL`.
    pub(crate) fn of(file: &File) -> io::Result<Self> {
        let mut dacl: *mut ACL = std::ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: the handle is open; the out-parameters are writable, and
        // the descriptor the call allocates is freed in `drop`.
        let status = unsafe {
            GetSecurityInfo(
                file.as_raw_handle() as HANDLE,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut dacl,
                std::ptr::null_mut(),
                &raw mut descriptor,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status.cast_signed()));
        }
        // Held from here, so the descriptor is freed on every way out.
        let mut held = Self {
            descriptor,
            acl: dacl,
            protected: false,
        };
        let mut control = 0_u16;
        let mut revision = 0_u32;
        // SAFETY: the descriptor was just returned by `GetSecurityInfo`.
        let read = unsafe {
            GetSecurityDescriptorControl(descriptor, &raw mut control, &raw mut revision)
        };
        if read == 0 {
            return Err(io::Error::last_os_error());
        }
        held.protected = control & SE_DACL_PROTECTED != 0;
        Ok(held)
    }

    /// Give `file`, opened with `WRITE_DAC`, this DACL. An unprotected DACL
    /// keeps taking the folder's inherited entries, as the replaced file did.
    pub(crate) fn apply(&self, file: &File) -> io::Result<()> {
        let inheritance = if self.protected {
            PROTECTED_DACL_SECURITY_INFORMATION
        } else {
            UNPROTECTED_DACL_SECURITY_INFORMATION
        };
        // SAFETY: the handle is open and the DACL lives in the descriptor
        // this value holds.
        let status = unsafe {
            SetSecurityInfo(
                file.as_raw_handle() as HANDLE,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | inheritance,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                self.acl,
                std::ptr::null(),
            )
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(status.cast_signed()))
        }
    }
}

impl Drop for Dacl {
    fn drop(&mut self) {
        // SAFETY: the descriptor was allocated by `GetSecurityInfo` and is
        // freed once, here.
        unsafe { LocalFree(self.descriptor) };
    }
}
