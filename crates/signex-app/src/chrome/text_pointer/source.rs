//! Which text pointer to show: the system's, or ours when the person has no
//! text pointer of their own set in Windows. Only the registry read is
//! Windows-only; the decision is plain and tested everywhere.

use super::image::{MAX_PX, MIN_PX};

/// The pointer size at 100 % when Windows gives none.
pub(crate) const DEFAULT_BASE_PX: u16 = 32;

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
        Some((ibeam, base_size)) => PointerSource::from_settings(ibeam.as_deref(), base_size),
        None => PointerSource::System,
    }
}

/// `IBeam` and `CursorBaseSize`; `None` off Windows.
#[cfg(windows)]
fn registry_values() -> Option<(Option<String>, Option<u32>)> {
    Some((
        registry::string_value("IBeam"),
        registry::dword_value("CursorBaseSize"),
    ))
}

/// `IBeam` and `CursorBaseSize`; `None` off Windows.
#[cfg(not(windows))]
fn registry_values() -> Option<(Option<String>, Option<u32>)> {
    None
}

#[cfg(windows)]
mod registry {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, RRF_NOEXPAND, RRF_RT_REG_DWORD, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
        RegGetValueW,
    };

    const KEY: &str = r"Control Panel\Cursors";

    /// `text` as a NUL-terminated UTF-16 string.
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// A string value of [`KEY`], unexpanded; `None` when it is missing.
    pub(super) fn string_value(name: &str) -> Option<String> {
        let (key, name) = (wide(KEY), wide(name));
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        let mut bytes: u32 = 0;
        // SAFETY: both names are NUL-terminated and outlive the call; a null
        // data pointer asks only for the size, written to `bytes`.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                flags,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut bytes,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
        // SAFETY: `buffer` holds at least `bytes` bytes, the size the call
        // reported; the call writes no more than `bytes` says.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                flags,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let end = buffer
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..end]))
    }

    /// A DWORD value of [`KEY`]; `None` when it is missing.
    pub(super) fn dword_value(name: &str) -> Option<u32> {
        let (key, name) = (wide(KEY), wide(name));
        let mut value: u32 = 0;
        let mut bytes = std::mem::size_of::<u32>() as u32;
        // SAFETY: the names are NUL-terminated; `value` holds the 4 bytes a
        // DWORD takes, and `bytes` says so.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                std::ptr::from_mut(&mut value).cast(),
                &mut bytes,
            )
        };
        (status == ERROR_SUCCESS).then_some(value)
    }
}
