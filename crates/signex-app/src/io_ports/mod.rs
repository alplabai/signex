//! The two native side effects a command can ask for, behind one port each
//! (#1931): a file picker and an opener (browser, file viewer, file manager).
//!
//! The GUI uses the native adapters in [`native`], the only module allowed to
//! name `rfd` or `webbrowser` or start a launcher process (rule io-launch of
//! `scripts/check_io_census.sh`). A headless run takes picker answers from
//! plain arguments and refuses every launch, reporting why. Delete moves files
//! to the OS bin through a third port, [`RecycleBin`] (#2652). Pure work
//! runs off the UI thread through the shell's effect runner, [`worker`]
//! (#3522). A new file, or a move to a new name, never replaces what is
//! there ([`new_file`], #3750); a folder path is made level by level,
//! reporting the levels it made (#3581).

mod capped_read;
mod clock;
pub(crate) mod cores;
mod native;
mod new_file;
mod picker;
mod recycle_bin;

pub(crate) mod worker;

pub(crate) use capped_read::{
    FileHead, LocalRegularFiles, RegularFileRead, is_nothing_at, read_capped,
};
pub use clock::Clock;
pub(crate) use clock::{Stopwatch, TimeLimit, sleep};
#[cfg(test)]
pub(crate) use new_file::move_no_replace;
pub(crate) use new_file::{create_folders, create_noclobber, move_to_free_slot, write_new};
pub(crate) use picker::replace_refusal;
pub use picker::{FileDialog, FolderPick, HeadlessAnswers, Picker, SavePick};
#[cfg(any(test, feature = "__internal_tests"))]
pub use recycle_bin::FakeBin;
pub use recycle_bin::{BinRefusal, RecycleBin, bin_name, bin_name_for};

use std::path::Path;

/// Ask a two-answer question in a native dialog; `true` when `yes` is
/// pressed. Not an `IoPorts` port: the only caller is the one-time macOS
/// shortcut prompt, which `Signex::boot` alone builds, so a headless boot
/// (`boot_headless`) never asks.
pub(crate) async fn ask_two(title: &str, description: &str, yes: &str, no: &str) -> bool {
    native::ask_two(title, description, yes, no).await
}

/// Put `text` on the clipboard: the shell's clipboard, a task iced runs
/// (ADR-0006: dialogs and clipboard are shell-own). Every copy of text goes
/// through it.
pub(crate) fn copy_text<T: Send + 'static>(text: String) -> iced::Task<T> {
    iced::clipboard::write(text).discard()
}

/// Put `image` on the clipboard, answering whether it was taken.
pub(crate) fn copy_image(
    image: iced::clipboard::Image,
) -> iced::Task<Result<(), iced::clipboard::Error>> {
    iced::clipboard::write(image)
}

/// The text on the clipboard; `None` when it holds none or cannot be read.
pub(crate) fn clipboard_text() -> iced::Task<Option<String>> {
    iced::clipboard::read_text().map(|text| text.ok().map(|text| (*text).clone()))
}

/// The ports `update` hands to the tasks it returns.
#[derive(Debug, Clone, Default)]
pub struct IoPorts {
    pub picker: Picker,
    pub opener: Opener,
    /// The wall clock the runtime reads and its timers wait on
    /// (`Clock::System` but in a test).
    pub clock: Clock,
}

impl IoPorts {
    /// A headless run: dialogs answered from `answers` (replaced per command,
    /// see [`HeadlessAnswers::replace_all`]), launches refused.
    pub fn headless(answers: HeadlessAnswers) -> Self {
        Self {
            picker: Picker::Headless(answers),
            opener: Opener::Refuse,
            clock: Clock::System,
        }
    }
}

/// Where a browser or viewer launch goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Opener {
    /// The platform's browser, viewer and file manager.
    #[default]
    Native,
    /// A headless run: nothing is launched and the caller reports why.
    Refuse,
}

/// Why a launch did not happen.
#[derive(Debug)]
pub enum OpenError {
    /// A headless run launches nothing.
    Refused,
    /// The launcher failed to start or reported a failure.
    Failed(std::io::Error),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused => f.write_str("a headless run does not launch browsers or viewers"),
            Self::Failed(error) => write!(f, "{error}"),
        }
    }
}

impl Opener {
    /// Open `url` in the default browser. Blocks on the launcher.
    pub fn browse(self, url: &str) -> Result<(), OpenError> {
        self.launch(|| native::browse(url))
    }

    /// Open `path` in its default viewer. Blocks on the launcher.
    pub fn view(self, path: &Path) -> Result<(), OpenError> {
        self.launch(|| native::view(path))
    }

    /// Show `path` in the file manager.
    pub fn reveal(self, path: &Path) -> Result<(), OpenError> {
        self.launch(|| native::reveal(path))
    }

    fn launch(self, native: impl FnOnce() -> std::io::Result<()>) -> Result<(), OpenError> {
        match self {
            Self::Native => native().map_err(OpenError::Failed),
            Self::Refuse => Err(OpenError::Refused),
        }
    }
}

#[cfg(test)]
mod headless_tests;
