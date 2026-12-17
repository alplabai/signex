//! The stale check of device sheet symbols (#3511, mockup row 230 state 3).
//! When a sheet opens, the library sheet of each of its device sheet
//! symbols is read off the update thread (a library is found among the open
//! libraries by its name), and each symbol's entries are compared with the
//! read sheet's ports. A difference flags the symbol and is said once in
//! Messages; nothing changes until Update from Library. A closed library or
//! an unreadable file leaves the symbol as it is and is said too. Pure: the
//! reads arrive in a message. The rules: docs/DECISIONS.md, 2026-12-04.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_engine::DevicePortChanges;
use signex_types::schematic::{ChildSheet, LibrarySheetLink, SchematicSheet};
use uuid::Uuid;

use super::listing::DeviceLibrary;

/// A library sheet: the name of its library and its path inside it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LibrarySheetKey {
    pub library: String,
    pub path: String,
}

impl LibrarySheetKey {
    pub fn of(link: &LibrarySheetLink) -> Self {
        Self {
            library: link.library.clone(),
            path: link.path.clone(),
        }
    }
}

/// A library sheet to read, and the folder of its library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibrarySheetJob {
    pub key: LibrarySheetKey,
    pub root: PathBuf,
}

/// A library sheet as read: the sheet, or why it could not be read.
pub type LibrarySheetResult = Result<Arc<SchematicSheet>, String>;

/// One library sheet, read.
#[derive(Debug, Clone)]
pub struct LibrarySheetRead {
    pub key: LibrarySheetKey,
    pub read: LibrarySheetResult,
}

/// How a device sheet symbol stands against its library sheet.
#[derive(Debug, Clone, PartialEq)]
pub enum DeviceSymbolStatus {
    /// Its entries match the library sheet's ports.
    Current,
    /// The ports differ: what Update from Library applies.
    Differs(DevicePortChanges),
    /// Its library is not open.
    LibraryClosed,
    /// Its library sheet could not be read: why.
    Unreadable(String),
}

/// The check of one device sheet symbol.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceSymbolCheck {
    pub status: DeviceSymbolStatus,
    /// The library sheet's own uuid is not the one the link saved: the
    /// file was replaced by another sheet.
    pub replaced: bool,
}

/// What a Messages line of the check says.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DeviceNoteKind {
    Differs,
    Closed,
    CannotRead(String),
    Replaced,
}

/// A Messages line of the check, said once while it holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeviceSheetNote {
    /// The sheet the symbol is on.
    pub sheet: PathBuf,
    pub symbol: Uuid,
    /// The symbol's name.
    pub name: String,
    pub key: LibrarySheetKey,
    pub kind: DeviceNoteKind,
}

/// The check's state in the model.
#[derive(Debug, Default)]
pub struct DeviceSheetChecks {
    /// The open libraries the reads were made under; another set drops them.
    libraries: Vec<DeviceLibrary>,
    /// Bumped with the libraries, so a read started before is dropped.
    epoch: u64,
    /// The open sheets whose symbols were checked since they opened.
    checked: HashSet<PathBuf>,
    /// Each library sheet's last read, kept while it is read again.
    reads: HashMap<LibrarySheetKey, LibrarySheetResult>,
    /// The library sheets being read.
    reading: HashSet<LibrarySheetKey>,
    /// The checks of the symbols on the open sheets, by sheet and symbol.
    findings: BTreeMap<(PathBuf, Uuid), DeviceSymbolCheck>,
    /// The lines said, kept while they hold, so none is said twice.
    said: HashSet<DeviceSheetNote>,
}

/// The device sheet symbols of `sheet`, with their links.
pub(crate) fn device_symbols(
    sheet: &SchematicSheet,
) -> impl Iterator<Item = (&ChildSheet, &LibrarySheetLink)> {
    sheet
        .child_sheets
        .iter()
        .filter_map(|symbol| Some((symbol, symbol.library_sheet.as_ref()?)))
}

impl DeviceSheetChecks {
    /// Nothing checked, read or said: the pass has nothing to keep.
    pub(crate) fn is_idle(&self) -> bool {
        self.reads.is_empty()
            && self.reading.is_empty()
            && self.findings.is_empty()
            && self.checked.is_empty()
            && self.said.is_empty()
    }

    /// The reads to start for the open `sheets` under the open `libraries`:
    /// a library sheet no read holds yet, and every library sheet of a sheet
    /// that opened since the last pass, read again. With the reads' epoch.
    pub(crate) fn plan(
        &mut self,
        libraries: Vec<DeviceLibrary>,
        sheets: &[(&Path, &SchematicSheet)],
    ) -> Option<(u64, Vec<LibrarySheetJob>)> {
        if libraries != self.libraries {
            self.libraries = libraries;
            self.reads.clear();
            self.reading.clear();
            self.checked.clear();
            self.epoch += 1;
        }
        let mut jobs: Vec<LibrarySheetJob> = Vec::new();
        for (path, sheet) in sheets {
            let opened = !self.checked.contains(*path);
            for (_, link) in device_symbols(sheet) {
                let key = LibrarySheetKey::of(link);
                let Some(root) = self.root_of(&key.library).map(Path::to_path_buf) else {
                    continue;
                };
                let due = opened || !self.reads.contains_key(&key);
                if due && self.reading.insert(key.clone()) {
                    jobs.push(LibrarySheetJob { key, root });
                }
            }
            self.checked.insert(path.to_path_buf());
        }
        self.checked
            .retain(|checked| sheets.iter().any(|(open, _)| checked.as_path() == *open));
        (!jobs.is_empty()).then_some((self.epoch, jobs))
    }

    /// Reads of `epoch` landed; `false` when the libraries changed since.
    pub(crate) fn take_reads(&mut self, epoch: u64, reads: &[LibrarySheetRead]) -> bool {
        if epoch != self.epoch {
            return false;
        }
        for read in reads {
            if self.reading.remove(&read.key) {
                self.reads.insert(read.key.clone(), read.read.clone());
            }
        }
        true
    }

    /// Check every device sheet symbol on the open `sheets` again; the lines
    /// not said yet, in sheet order. A line whose cause went is forgotten,
    /// so it is said again when the cause comes back.
    pub(crate) fn refresh(&mut self, sheets: &[(&Path, &SchematicSheet)]) -> Vec<DeviceSheetNote> {
        let mut findings = BTreeMap::new();
        let mut notes = Vec::new();
        for (path, sheet) in sheets {
            for (symbol, link) in device_symbols(sheet) {
                let Some(check) = self.check_of(symbol, link) else {
                    continue;
                };
                notes.extend(notes_of(path, symbol, link, &check));
                findings.insert((path.to_path_buf(), symbol.uuid), check);
            }
        }
        self.findings = findings;
        let fresh: Vec<DeviceSheetNote> = (notes.iter())
            .filter(|note| !self.said.contains(*note))
            .cloned()
            .collect();
        self.said = notes.into_iter().collect();
        fresh
    }

    /// The check of the symbol `symbol` on the sheet at `sheet`; `None`
    /// while its library sheet is being read.
    pub(crate) fn check(&self, sheet: &Path, symbol: Uuid) -> Option<&DeviceSymbolCheck> {
        self.findings.get(&(sheet.to_path_buf(), symbol))
    }

    /// The last read of the library sheet `link` names; `None` while there
    /// is none yet.
    pub(crate) fn library_sheet(&self, link: &LibrarySheetLink) -> Option<&LibrarySheetResult> {
        self.reads.get(&LibrarySheetKey::of(link))
    }

    /// The folder of the open library named `name`.
    fn root_of(&self, name: &str) -> Option<&Path> {
        (self.libraries.iter())
            .find(|library| library.name == name)
            .map(|library| library.root.as_path())
    }

    /// `symbol` against its library sheet; `None` while it is being read.
    fn check_of(&self, symbol: &ChildSheet, link: &LibrarySheetLink) -> Option<DeviceSymbolCheck> {
        if self.root_of(&link.library).is_none() {
            return Some(DeviceSymbolCheck {
                status: DeviceSymbolStatus::LibraryClosed,
                replaced: false,
            });
        }
        Some(match self.library_sheet(link)? {
            Err(why) => DeviceSymbolCheck {
                status: DeviceSymbolStatus::Unreadable(why.clone()),
                replaced: false,
            },
            Ok(library_sheet) => {
                let changes = signex_engine::device_port_changes(symbol, library_sheet);
                DeviceSymbolCheck {
                    status: if changes.is_empty() {
                        DeviceSymbolStatus::Current
                    } else {
                        DeviceSymbolStatus::Differs(changes)
                    },
                    replaced: library_sheet.uuid != link.sheet_uuid,
                }
            }
        })
    }
}

/// The Messages lines `check` of `symbol` on the sheet at `path` calls for.
fn notes_of(
    path: &Path,
    symbol: &ChildSheet,
    link: &LibrarySheetLink,
    check: &DeviceSymbolCheck,
) -> Vec<DeviceSheetNote> {
    let note = |kind| DeviceSheetNote {
        sheet: path.to_path_buf(),
        symbol: symbol.uuid,
        name: symbol.name.clone(),
        key: LibrarySheetKey::of(link),
        kind,
    };
    let mut notes = Vec::new();
    if check.replaced {
        notes.push(note(DeviceNoteKind::Replaced));
    }
    match &check.status {
        DeviceSymbolStatus::Current => {}
        DeviceSymbolStatus::Differs(_) => notes.push(note(DeviceNoteKind::Differs)),
        DeviceSymbolStatus::LibraryClosed => notes.push(note(DeviceNoteKind::Closed)),
        DeviceSymbolStatus::Unreadable(why) => {
            notes.push(note(DeviceNoteKind::CannotRead(why.clone())));
        }
    }
    notes
}
