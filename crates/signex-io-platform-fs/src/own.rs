//! Read a file of one name in a folder of one name, both held below the
//! root: the journal read (`.signex/<journal>`). Nothing is created and no
//! link is followed; a lookup that a rename raced is made again, so a
//! healthy file being replaced is read whole, never reported missing.

use std::ffi::OsStr;
use std::path::{Component, Path};
use std::time::Duration;

use crate::ConfineError;
use crate::imp;
use crate::root::{Entry, Root, read_capped, require_plain_names};

/// How many times a lookup a rename raced is made in all.
const OWN_READ_ATTEMPTS: usize = 5;

/// The pause before a lookup is made again.
const OWN_READ_PAUSE: Duration = Duration::from_millis(10);

/// Which of the two names a refusal of [`Root::read_own_in`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnName {
    Folder,
    File,
}

/// One lookup's answer.
enum Lookup {
    /// The folder or the file is not there, and the root still is.
    Missing,
    Read(Vec<u8>),
    /// A rename raced the lookup: make it again, or give this error up.
    Again(ConfineError),
}

impl Root {
    /// Read at most `max_bytes` of the regular file `name` in the folder
    /// `folder` of the root. Each must be one plain name. The folder is
    /// opened from the held root and the file from the held folder, neither
    /// through a link, nothing is made, and the file must have one link.
    /// `Ok(None)`: the root is still in place and holds no such folder or
    /// no such file.
    ///
    /// # Errors
    ///
    /// The name the refusal is about, with why: not one plain name; the
    /// bound root no longer at its path; a link or anything but a folder at
    /// the folder's name; a link, a second link or anything but a regular
    /// file at the file's name; `TooLarge`; the platform's IO error. A lookup
    /// that a rename raced is made again a few times; its last error comes
    /// back, never `None`.
    pub fn read_own_in(
        &self,
        folder: &OsStr,
        name: &OsStr,
        max_bytes: u64,
    ) -> Result<Option<Vec<u8>>, (OwnName, ConfineError)> {
        one_name(folder).map_err(|error| (OwnName::Folder, error))?;
        one_name(name).map_err(|error| (OwnName::File, error))?;
        retry_lookups(|| self.look_up(folder, name, max_bytes))
    }

    fn look_up(
        &self,
        folder: &OsStr,
        name: &OsStr,
        max_bytes: u64,
    ) -> Result<Lookup, (OwnName, ConfineError)> {
        let in_folder = |error| (OwnName::Folder, error);
        let in_file = |error| (OwnName::File, error);
        imp::root_in_place(self).map_err(in_folder)?;
        let held = match imp::open_folder_in(self, folder) {
            Ok(held) => held,
            Err(ConfineError::NotFound) => {
                imp::root_in_place(self).map_err(in_folder)?;
                return Ok(Lookup::Missing);
            }
            Err(error) => return Err(in_folder(error)),
        };
        after_own_hold();
        let entry = match imp::entry(&held, name) {
            Ok(entry) => entry,
            Err(error) => return entry_again_or_refused(error),
        };
        match entry {
            Entry::File { .. } => {}
            Entry::Nothing => return self.missing_if_still(folder, &held),
            Entry::Link => return Err(in_file(ConfineError::Link)),
            Entry::Other => return Err(in_file(ConfineError::NotAFile)),
        }
        let file = match imp::open_file(&held, name) {
            Ok(file) => file,
            Err(error) => return again_or_refused(error),
        };
        before_own_checks();
        if !file
            .metadata()
            .map_err(ConfineError::from_io)
            .map_err(in_file)?
            .is_file()
        {
            return Err(in_file(ConfineError::NotAFile));
        }
        if let Err(error) = imp::require_one_link(&file) {
            return Ok(Lookup::Again(error));
        }
        // The folder handles go before the bytes are read.
        drop(held);
        read_capped(file, max_bytes)
            .map(Lookup::Read)
            .map_err(in_file)
    }

    /// The held folder had nothing at the name: missing only if the root is
    /// still in place and (Unix, where a held folder can be renamed) the
    /// folder at its name is still the one held.
    fn missing_if_still(
        &self,
        folder: &OsStr,
        held: &imp::Folder,
    ) -> Result<Lookup, (OwnName, ConfineError)> {
        imp::root_in_place(self).map_err(|error| (OwnName::Folder, error))?;
        #[cfg(unix)]
        {
            let again = match imp::open_folder_in(self, folder) {
                Ok(again) => again,
                Err(error) => return Ok(Lookup::Again(error)),
            };
            if !imp::same_folder(held, &again).map_err(|error| (OwnName::Folder, error))? {
                return Ok(Lookup::Again(ConfineError::NotFound));
            }
        }
        #[cfg(windows)]
        let _held_cannot_move = (folder, held);
        Ok(Lookup::Missing)
    }
}

/// Make a lookup up to [`OWN_READ_ATTEMPTS`] times, [`OWN_READ_PAUSE`]
/// apart, while a rename races it; then its last error. Any other answer,
/// a refusal included, comes back at once.
fn retry_lookups(
    mut look_up: impl FnMut() -> Result<Lookup, (OwnName, ConfineError)>,
) -> Result<Option<Vec<u8>>, (OwnName, ConfineError)> {
    let mut last = ConfineError::NotFound;
    for attempt in 0..OWN_READ_ATTEMPTS {
        if attempt > 0 {
            std::thread::sleep(OWN_READ_PAUSE);
        }
        match look_up()? {
            Lookup::Missing => return Ok(None),
            Lookup::Read(bytes) => return Ok(Some(bytes)),
            Lookup::Again(error) => last = error,
        }
    }
    Err((OwnName::File, last))
}

/// A failed look at what is at the file's name (`imp::entry`): made again
/// only for a refusal a rotation's replace can cause for a moment (see
/// [`may_be_rotation_race`]), else the refusal, about the file.
fn entry_again_or_refused(error: ConfineError) -> Result<Lookup, (OwnName, ConfineError)> {
    if may_be_rotation_race(&error) {
        Ok(Lookup::Again(error))
    } else {
        Err((OwnName::File, error))
    }
}

/// A failed open of the file a lookup found: made again when a rename may
/// have raced it, else the refusal, about the file.
fn again_or_refused(error: ConfineError) -> Result<Lookup, (OwnName, ConfineError)> {
    if raced(&error) {
        Ok(Lookup::Again(error))
    } else {
        Err((OwnName::File, error))
    }
}

/// Whether an open of a file a lookup found failed because a rename raced it.
fn raced(error: &ConfineError) -> bool {
    matches!(
        error,
        ConfineError::Link | ConfineError::NotFound | ConfineError::Busy(_)
    ) || may_be_rotation_race(error)
}

/// Windows: a refusal a rotation's replace can cause for a moment (#4264),
/// so a lookup is made again within the same bounded attempts: the file at
/// the name being deleted (`ERROR_DELETE_PENDING`, kept apart by
/// `windows_nt::nt_error`), and "access is denied", which a replace can
/// briefly answer to an open. A refusal that lasts comes back after the
/// attempts with its own code and text. Never on Unix.
fn may_be_rotation_race(error: &ConfineError) -> bool {
    #[cfg(windows)]
    {
        use crate::error_class::win::{ERROR_ACCESS_DENIED, ERROR_DELETE_PENDING};
        matches!(error, ConfineError::PermissionNeeded(cause)
            if matches!(cause.raw_os_error(), Some(ERROR_DELETE_PENDING | ERROR_ACCESS_DENIED)))
    }
    #[cfg(not(windows))]
    {
        let _no_such_state_here = error;
        false
    }
}

/// Refuse `name` unless it is exactly one plain name: no separator, no
/// `.` or `..`, no root or prefix, no NUL.
fn one_name(name: &OsStr) -> Result<(), ConfineError> {
    let path = Path::new(name);
    let mut parts = path.components();
    let one = matches!(parts.next(), Some(Component::Normal(part)) if part == name)
        && parts.next().is_none()
        && !name.as_encoded_bytes().contains(&0);
    if !one {
        return Err(ConfineError::UnsupportedName);
    }
    require_plain_names(path)
}

#[cfg(test)]
thread_local! {
    /// Runs once right after the folder is held, before the file is looked
    /// up, so a test can replace the folder at that moment.
    pub(crate) static AFTER_OWN_HOLD: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    /// Runs once right after the file is opened, before its checks, so a
    /// test can rotate the file at that moment.
    pub(crate) static BEFORE_OWN_CHECKS: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

/// The test hook of [`AFTER_OWN_HOLD`]; nothing outside tests.
fn after_own_hold() {
    #[cfg(test)]
    AFTER_OWN_HOLD.with(|hook| {
        if let Some(hook) = hook.borrow_mut().take() {
            hook();
        }
    });
}

/// The test hook of [`BEFORE_OWN_CHECKS`]; nothing outside tests.
fn before_own_checks() {
    #[cfg(test)]
    BEFORE_OWN_CHECKS.with(|hook| {
        if let Some(hook) = hook.borrow_mut().take() {
            hook();
        }
    });
}

#[cfg(test)]
mod retry_tests {
    //! #4264: on Windows, "access is denied" and a file being deleted (both
    //! a rotation's replace can cause for a moment) count as a raced lookup;
    //! elsewhere neither does. The retries stay bounded, and a refusal that
    //! lasts is reported with its own code; any other refusal at once.

    use super::*;

    /// A missing permission with the platform `code`.
    fn refusal(code: i32) -> ConfineError {
        ConfineError::PermissionNeeded(std::io::Error::from_raw_os_error(code))
    }

    /// "access is denied" (5), "being deleted" (303), and a code neither.
    const DENIED: i32 = 5;
    const BEING_DELETED: i32 = 303;
    const OTHER: i32 = 1;

    /// The code of a missing permission an answer reports.
    fn code_of(answer: &Result<Option<Vec<u8>>, (OwnName, ConfineError)>) -> Option<i32> {
        match answer {
            Err((OwnName::File, ConfineError::PermissionNeeded(cause))) => cause.raw_os_error(),
            _ => None,
        }
    }

    type Answer = Result<Option<Vec<u8>>, (OwnName, ConfineError)>;

    /// A lookup that keeps failing with `error` through `mapping` (one of
    /// [`Root::look_up`]'s: the entry's or the open's); how many were made.
    fn lasting_with(
        mapping: fn(ConfineError) -> Result<Lookup, (OwnName, ConfineError)>,
        error: impl Fn() -> ConfineError,
    ) -> (usize, Answer) {
        let mut calls = 0;
        let answer = retry_lookups(|| {
            calls += 1;
            mapping(error())
        });
        (calls, answer)
    }

    /// A lookup whose open of the file keeps failing with `code`.
    fn lasting(code: i32) -> (usize, Answer) {
        lasting_with(again_or_refused, || refusal(code))
    }

    /// On Windows the entry's lookup is made again on "access is denied"
    /// and "being deleted" as the open's is, a bounded number of times;
    /// elsewhere at once. Any other entry refusal, a link or a busy file
    /// among them (which the open makes again), comes back at once.
    #[test]
    fn the_entry_lookup_is_made_again_only_on_a_rotation_refusal() {
        for code in [DENIED, BEING_DELETED] {
            let (calls, answer) = lasting_with(entry_again_or_refused, || refusal(code));
            let want = if cfg!(windows) { OWN_READ_ATTEMPTS } else { 1 };
            assert_eq!(calls, want, "{code}");
            assert_eq!(code_of(&answer), Some(code), "{code}: {answer:?}");
        }
        let (calls, answer) = lasting_with(entry_again_or_refused, || refusal(OTHER));
        assert_eq!((calls, code_of(&answer)), (1, Some(OTHER)), "{answer:?}");
        let (calls, answer) = lasting_with(entry_again_or_refused, || ConfineError::Link);
        assert_eq!(calls, 1, "{answer:?}");
        assert!(matches!(answer, Err((OwnName::File, ConfineError::Link))));
        let busy = || ConfineError::Busy(std::io::Error::from_raw_os_error(32));
        let (calls, _) = lasting_with(entry_again_or_refused, busy);
        assert_eq!(calls, 1, "the entry is not made again on a busy file");
        let (calls, _) = lasting_with(again_or_refused, busy);
        assert_eq!(calls, OWN_READ_ATTEMPTS, "the open is");
    }

    #[test]
    fn access_denied_and_being_deleted_are_races_on_windows_only() {
        for code in [DENIED, BEING_DELETED] {
            assert_eq!(raced(&refusal(code)), cfg!(windows), "{code}");
            assert_eq!(
                may_be_rotation_race(&refusal(code)),
                cfg!(windows),
                "{code}"
            );
        }
        assert!(!raced(&refusal(OTHER)));
        assert!(raced(&ConfineError::NotFound), "as before");
    }

    /// On Windows a lasting "access is denied" or "being deleted" is made
    /// exactly [`OWN_READ_ATTEMPTS`] times, then reported with its own
    /// code; elsewhere it comes back from the first lookup.
    #[test]
    fn a_lasting_refusal_is_made_again_a_bounded_number_of_times_on_windows() {
        for code in [DENIED, BEING_DELETED] {
            let (calls, answer) = lasting(code);
            let want = if cfg!(windows) { OWN_READ_ATTEMPTS } else { 1 };
            assert_eq!(calls, want, "{code}");
            assert_eq!(code_of(&answer), Some(code), "{code}: {answer:?}");
        }
    }

    /// Any other refusal comes back from the first lookup, on every
    /// platform.
    #[test]
    fn another_refusal_is_reported_at_once() {
        let (calls, answer) = lasting(OTHER);
        assert_eq!(calls, 1);
        assert_eq!(code_of(&answer), Some(OTHER), "{answer:?}");
    }

    /// A race that clears reads the file.
    #[test]
    fn a_race_that_clears_reads_the_file() {
        let mut calls = 0;
        let answer = retry_lookups(|| {
            calls += 1;
            Ok(if calls < 3 {
                Lookup::Again(refusal(BEING_DELETED))
            } else {
                Lookup::Read(b"line\n".to_vec())
            })
        });
        assert_eq!(answer.ok().flatten().as_deref(), Some(&b"line\n"[..]));
    }
}
