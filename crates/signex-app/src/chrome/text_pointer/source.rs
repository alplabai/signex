//! Which text pointer to show: the system's, or ours when the person has no
//! text pointer of their own set in Windows. Only the registry calls are
//! Windows-only; reading their status and the decision are plain and tested
//! everywhere.

use super::image::{MAX_PX, MIN_PX};

/// The pointer size at 100 % when Windows gives none.
pub(crate) const DEFAULT_BASE_PX: u16 = 32;

/// The Win32 status of a read that found the value (`ERROR_SUCCESS`).
pub(crate) const STATUS_SUCCESS: u32 = 0;
/// The Win32 status of a read of a value that does not exist
/// (`ERROR_FILE_NOT_FOUND`).
pub(crate) const STATUS_FILE_NOT_FOUND: u32 = 2;

/// The status of one registry read and the value it gave.
pub(crate) type RawRead<T> = (u32, Option<T>);

/// What a read says: the value, `None` when it does not exist, or the
/// status of a read that failed.
pub(crate) type ReadVerdict<T> = Result<Option<T>, u32>;

/// The text pointer the app shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerSource {
    /// The system's own.
    System,
    /// Ours, `base_px` pixels square at 100 % display scale.
    Ours { base_px: u16 },
}

impl PointerSource {
    /// The pointer for the values of `HKCU\Control Panel\Cursors`: `ibeam`,
    /// the file of the person's text pointer (missing or blank when their
    /// scheme has none of its own), and `base_size`, `CursorBaseSize`.
    pub(crate) fn from_settings(ibeam: Option<&str>, base_size: Option<u32>) -> Self {
        if ibeam.is_some_and(|file| !file.trim().is_empty()) {
            return Self::System;
        }
        Self::Ours {
            base_px: base_px(base_size),
        }
    }

    /// The pointer for the verdicts of the two reads. An `IBeam` that could
    /// not be read may be the person's own, so the system's stays. A
    /// `CursorBaseSize` that could not be read draws ours at
    /// [`DEFAULT_BASE_PX`].
    pub(crate) fn from_reads(ibeam: ReadVerdict<String>, base_size: ReadVerdict<u32>) -> Self {
        let Ok(ibeam) = ibeam else {
            return Self::System;
        };
        Self::from_settings(ibeam.as_deref(), base_size.ok().flatten())
    }
}

/// The verdict of a read: found, missing (only `ERROR_FILE_NOT_FOUND`), or
/// failed (any other status, its own included).
pub(crate) fn read_verdict<T>((status, value): RawRead<T>) -> ReadVerdict<T> {
    match status {
        STATUS_SUCCESS => Ok(value),
        STATUS_FILE_NOT_FOUND => Ok(None),
        failed => Err(failed),
    }
}

/// The pointer size at 100 %: `CursorBaseSize`, kept within what is drawn,
/// or [`DEFAULT_BASE_PX`] when it is missing or 0.
fn base_px(raw: Option<u32>) -> u16 {
    match raw {
        None | Some(0) => DEFAULT_BASE_PX,
        Some(px) => {
            let px = px.clamp(u32::from(MIN_PX), u32::from(MAX_PX));
            u16::try_from(px).unwrap_or(DEFAULT_BASE_PX)
        }
    }
}

/// The signed-in person's text pointer; the system's off Windows.
pub(crate) fn read() -> PointerSource {
    match registry_values() {
        Some((ibeam, base_size)) => {
            PointerSource::from_reads(read_verdict(ibeam), read_verdict(base_size))
        }
        None => PointerSource::System,
    }
}

/// The reads of `IBeam` and `CursorBaseSize`; `None` off Windows.
#[cfg(windows)]
fn registry_values() -> Option<(RawRead<String>, RawRead<u32>)> {
    Some((
        registry::string_value("IBeam"),
        registry::dword_value("CursorBaseSize"),
    ))
}

/// The reads of `IBeam` and `CursorBaseSize`; `None` off Windows.
#[cfg(not(windows))]
fn registry_values() -> Option<(RawRead<String>, RawRead<u32>)> {
    None
}

#[cfg(windows)]
mod registry {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_ROUTINE_FLAGS, RRF_NOEXPAND, RRF_RT_REG_DWORD, RRF_RT_REG_EXPAND_SZ,
        RRF_RT_REG_SZ, RegGetValueW,
    };

    use super::{RawRead, STATUS_FILE_NOT_FOUND, STATUS_SUCCESS};

    // The plain statuses `read_verdict` matches are the Win32 ones.
    const _: () = assert!(ERROR_SUCCESS == STATUS_SUCCESS);
    const _: () = assert!(ERROR_FILE_NOT_FOUND == STATUS_FILE_NOT_FOUND);

    const KEY: &str = r"Control Panel\Cursors";

    /// `text` as a NUL-terminated UTF-16 string.
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// One `RegGetValueW` of the value `name` of [`KEY`] into `data`, which
    /// holds `bytes` bytes (null: only the size is asked); `bytes` is set to
    /// the size the value takes.
    fn get(
        name: &[u16],
        flags: REG_ROUTINE_FLAGS,
        data: *mut core::ffi::c_void,
        bytes: &mut u32,
    ) -> u32 {
        let key = wide(KEY);
        // SAFETY: both names are NUL-terminated and outlive the call; every
        // caller passes a null `data` or one that holds `*bytes` bytes.
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                flags,
                std::ptr::null_mut(),
                data,
                bytes,
            )
        }
    }

    /// A string value of [`KEY`], unexpanded. A value that grew between
    /// the size and the read (`ERROR_MORE_DATA`) is read once more at its
    /// new size.
    pub(super) fn string_value(name: &str) -> RawRead<String> {
        let name = wide(name);
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        let mut bytes: u32 = 0;
        let status = get(&name, flags, std::ptr::null_mut(), &mut bytes);
        if status != ERROR_SUCCESS {
            return (status, None);
        }
        let mut status = ERROR_MORE_DATA;
        for _ in 0..2 {
            let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
            status = get(&name, flags, buffer.as_mut_ptr().cast(), &mut bytes);
            if status == ERROR_SUCCESS {
                let end = buffer
                    .iter()
                    .position(|&unit| unit == 0)
                    .unwrap_or(buffer.len());
                return (status, Some(String::from_utf16_lossy(&buffer[..end])));
            }
            if status != ERROR_MORE_DATA {
                break;
            }
        }
        (status, None)
    }

    /// A DWORD value of [`KEY`].
    pub(super) fn dword_value(name: &str) -> RawRead<u32> {
        let name = wide(name);
        let mut value: u32 = 0;
        let mut bytes = std::mem::size_of::<u32>() as u32;
        let data = std::ptr::from_mut(&mut value).cast();
        let status = get(&name, RRF_RT_REG_DWORD, data, &mut bytes);
        (status, (status == ERROR_SUCCESS).then_some(value))
    }
}
