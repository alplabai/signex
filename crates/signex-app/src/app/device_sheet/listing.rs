//! The device sheets of the open libraries (#3511): the `.snxsch` files in
//! the `devices/` folder of each, read and parsed, with what the picker
//! shows and the tool places. The folder is listed by
//! `signex_types::reuse::list` and each file is read by the sheet sync's
//! `read_child`, so nothing here touches the disk itself. Blocking: run it
//! off the update thread.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_types::reuse::{ReuseKind, ReuseScope};
use signex_types::schematic::{LibrarySheetLink, SchematicSheet};
use uuid::Uuid;

/// An open library whose device sheets are listed: the name it is opened
/// by (its manifest name) and its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceLibrary {
    pub name: String,
    pub root: PathBuf,
}

/// One device sheet, read.
#[derive(Debug, Clone)]
pub struct DeviceSheet {
    /// The name of the library holding it.
    pub library: String,
    /// Its path inside the library: `/`-separated, under `devices/`.
    pub path: String,
    /// Its title block's title, else its file name without the extension.
    pub name: String,
    /// The parsed sheet's own uuid, which the link records.
    pub uuid: Uuid,
    /// How many ports it exposes: the placed symbol's entries.
    pub ports: usize,
    /// The sheet itself, read-only: the symbol's entries come from it.
    pub sheet: Arc<SchematicSheet>,
}

impl DeviceSheet {
    /// What a placed symbol saves to find this sheet again.
    pub fn link(&self) -> LibrarySheetLink {
        LibrarySheetLink {
            library: self.library.clone(),
            path: self.path.clone(),
            sheet_uuid: self.uuid,
        }
    }
}

/// What a read of the libraries' `devices/` folders found.
#[derive(Debug, Clone, Default)]
pub struct DeviceSheetListing {
    /// By library in the order the libraries were given, then by name.
    pub sheets: Vec<DeviceSheet>,
    /// Folders and files that could not be read, each with why. The other
    /// sheets are kept.
    pub unreadable: Vec<String>,
}

/// The device sheets of `libraries`. A library with no `devices/` folder
/// holds none; the folders under `devices/` are not read.
pub(crate) fn read_device_sheets(libraries: &[DeviceLibrary]) -> DeviceSheetListing {
    let mut listing = DeviceSheetListing::default();
    for library in libraries {
        let found = signex_types::reuse::list(
            &[(ReuseScope::Library, library.root.clone())],
            &[ReuseKind::DeviceSheet],
        );
        listing.unreadable.extend(found.unreadable);
        for entry in found.entries {
            match crate::app::sheet_sync::read_child(&entry.file) {
                Ok(read) => listing.sheets.push(device_sheet(
                    library,
                    &entry.name,
                    &entry.file,
                    &read.sheet,
                )),
                Err(why) => listing
                    .unreadable
                    .push(format!("{}: {why}", entry.file.display())),
            }
        }
    }
    listing
}

fn device_sheet(
    library: &DeviceLibrary,
    stem: &str,
    file: &Path,
    sheet: &SchematicSheet,
) -> DeviceSheet {
    DeviceSheet {
        library: library.name.clone(),
        path: library_path(&library.root, file),
        name: title_of(sheet).unwrap_or(stem).to_string(),
        uuid: sheet.uuid,
        ports: signex_engine::exposed_sheet_ports(sheet).len(),
        sheet: Arc::new(sheet.clone()),
    }
}

/// The title block's title of `sheet`, when it has one.
fn title_of(sheet: &SchematicSheet) -> Option<&str> {
    sheet
        .title_block
        .get("title")
        .map(|title| title.trim())
        .filter(|title| !title.is_empty())
}

/// The name of the device sheet at `path` in its library, as the picker
/// and a placed symbol's link show it: its title when `sheet` is read and
/// has one, else its file name without the extension.
pub(crate) fn sheet_name(sheet: Option<&SchematicSheet>, path: &str) -> String {
    let stem = path.rsplit('/').next().unwrap_or(path);
    let stem = stem.strip_suffix(".snxsch").unwrap_or(stem);
    sheet.and_then(title_of).unwrap_or(stem).to_string()
}

/// `file` relative to `root`, `/`-separated on every platform.
fn library_path(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}
