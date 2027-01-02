//! Import Pin Assignments…: the picked file read off the update thread into
//! the preview, or the reason it was refused in Messages.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{I18n, ids, t};
use signex_output::pin_assign::{self, NET_COLUMNS, PIN_COLUMNS, PinFile, PinFileError};

use super::{PinFileRead, PinImportMsg, PinImportState};
use crate::app::sheet_in_view::engine_in_view;
use crate::app::state::ModalId;
use crate::app::untrusted_file::UntrustedRead;
use crate::app::{Message, Signex};

/// The largest pin file read, in bytes: far past any pin table, small enough
/// that an unrelated file picked by mistake is never loaded.
pub(super) const MAX_PIN_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// Why a picked file was not read.
#[derive(Debug, Clone)]
pub enum PinReadError {
    /// The system's words.
    Io(String),
    TooLarge,
    /// A folder, device or pipe.
    NotRegular,
    File(PinFileError),
}

impl PinReadError {
    /// The reason, as the import-failed line says it.
    fn why(&self, i18n: &I18n) -> String {
        let plain = |id| i18n.message_plain(id, &[]);
        match self {
            Self::Io(why) => why.clone(),
            Self::TooLarge => t!(
                i18n,
                ids::PIN_IMPORT_WHY_TOO_LARGE,
                "megabytes" => MAX_PIN_FILE_BYTES / (1024 * 1024)
            )
            .into_string(),
            Self::NotRegular => plain(ids::PIN_IMPORT_WHY_NOT_REGULAR),
            Self::File(PinFileError::NotUtf8) => plain(ids::PIN_IMPORT_WHY_NOT_UTF8),
            Self::File(PinFileError::Empty) => plain(ids::PIN_IMPORT_WHY_EMPTY),
            Self::File(PinFileError::NoPinColumn) => t!(
                i18n,
                ids::PIN_IMPORT_WHY_NO_PIN_COLUMN,
                "titles" => PIN_COLUMNS.join(", ")
            )
            .into_string(),
            Self::File(PinFileError::NoNetColumn) => t!(
                i18n,
                ids::PIN_IMPORT_WHY_NO_NET_COLUMN,
                "titles" => NET_COLUMNS.join(", ")
            )
            .into_string(),
            Self::File(PinFileError::DuplicatePin {
                pin,
                first_line,
                line,
                first_net,
                net,
            }) => t!(
                i18n,
                ids::PIN_IMPORT_WHY_DUPLICATE,
                "pin" => pin.clone(),
                "first_line" => *first_line,
                "line" => *line,
                "first_net" => first_net.clone(),
                "net" => net.clone()
            )
            .into_string(),
            Self::File(PinFileError::BadLine { line, expected }) => t!(
                i18n,
                ids::PIN_IMPORT_WHY_BAD_LINE,
                "line" => *line,
                "expected" => (*expected).to_string()
            )
            .into_string(),
            Self::File(PinFileError::UnsupportedFile { name }) => t!(
                i18n,
                ids::PIN_IMPORT_WHY_UNSUPPORTED,
                "name" => name.clone()
            )
            .into_string(),
        }
    }
}

/// Blocking: the bytes of the regular file at `path`, at most
/// [`MAX_PIN_FILE_BYTES`], read as the format its name ends in. The read
/// goes through the shell's capped-read port.
pub(super) fn read_pin_file(path: &Path) -> Result<PinFile, PinReadError> {
    let bytes =
        crate::io_ports::read_capped(path, MAX_PIN_FILE_BYTES).map_err(|why| match why {
            UntrustedRead::TooLarge { .. } => PinReadError::TooLarge,
            UntrustedRead::NotARegularFile => PinReadError::NotRegular,
            UntrustedRead::Io(error) => PinReadError::Io(error.to_string()),
        })?;
    let name = (path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    pin_assign::parse(&name, &bytes).map_err(PinReadError::File)
}

impl Signex {
    /// Ask for a pin file and read it off the update thread, for the
    /// project of the active sheet.
    pub(super) fn request_pin_import(&mut self) -> Task<Message> {
        if engine_in_view(self).is_none() {
            return Task::none();
        }
        let Some(sheet) = self.sheet_in_view().map(std::path::Path::to_path_buf) else {
            return Task::none();
        };
        let i18n = &self.ui_state.i18n;
        let mut dialog = self
            .ui_state
            .io
            .picker
            .dialog()
            .title_in(i18n, ids::PIN_IMPORT_TITLE)
            .filter_in(
                i18n,
                ids::PIN_IMPORT_FILTER_FILES,
                &["ioc", "xdc", "csv", "tsv", "txt"],
            )
            .filter_in(i18n, ids::FILE_FILTER_ALL_FILES, &["*"]);
        if let Some(dir) = sheet.parent() {
            dialog = dialog.set_directory(dir);
        }
        Task::perform(
            async move {
                let path = dialog.pick_file().await?;
                let read = path.clone();
                let result = crate::io_ports::worker::run_job(move || read_pin_file(&read))
                    .await
                    .map_err(PinReadError::Io)
                    .and_then(std::convert::identity);
                Some((path, result))
            },
            move |picked| PinImportMsg::FileRead { sheet, picked }.into(),
        )
    }

    /// The file was read: open the preview for the project of `sheet`, or
    /// say in Messages why the file was refused.
    pub(super) fn pin_import_read(
        &mut self,
        sheet: PathBuf,
        picked: Option<PinFileRead>,
    ) -> Task<Message> {
        let Some((file, result)) = picked else {
            return Task::none();
        };
        match result {
            Ok(parsed) => {
                let part_ref = self.suggested_pin_part(&sheet, &parsed);
                self.ui_state.pin_import = Some(Box::new(PinImportState {
                    sheet,
                    file,
                    parsed,
                    part_ref,
                    flipped: Default::default(),
                }));
                self.handle_detach_modal(ModalId::PinImport)
            }
            Err(error) => {
                let why = error.why(&self.ui_state.i18n);
                let line = t!(
                    self.ui_state.i18n,
                    ids::PIN_IMPORT_FAILED,
                    "file" => file.display().to_string(),
                    "why" => why
                );
                crate::diagnostics::log_worded_warning(line.into_string());
                Task::none()
            }
        }
    }

    /// The reference of the open sheets of `sheet`'s project whose pins the
    /// most assignments of `parsed` name; blank when no part takes any.
    fn suggested_pin_part(&self, sheet: &Path, parsed: &PinFile) -> String {
        let paths = self.open_project_sheets(sheet);
        let documents = self.parameter_documents_of(&paths);
        let sheets: Vec<_> = documents.iter().map(|d| (d.path, d.doc)).collect();
        pin_assign::suggest_part(&sheets, parsed).unwrap_or_default()
    }
}
