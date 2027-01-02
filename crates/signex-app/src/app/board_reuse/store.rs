//! Where a project's reuse blocks live (#2410): one `.snxpcb` file per block
//! in the project folder's `reuse-blocks` folder, named after the block, and
//! in the Model once read or saved. The file functions block: they run off
//! the update thread. A block file that could not be read is never replaced.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use signex_commands::admission::Subject;
use signex_types::format::{FormatError, SnxPcb};
use signex_types::format_version::FormatVersionError;
use signex_types::pcb::PcbBoard;
use signex_types::reuse::{MAX_NAME_CHARS, NameRefusal};

use super::SavedBlock;
use crate::app::handlers::document_files::store_create::{NotCreated, StoreFiles};
use crate::persist::ContentHash;

/// A block file write: what was saved, the file's text, who asked for it and
/// the ticket of the command that waits for its end, if one does.
pub(crate) type BlockWrite = (SavedBlock, String, Subject, Option<u64>);

/// Why a block file could not be read: the cause in words of its own, and
/// the reader's text, which may hold words of the file.
pub(crate) type Unread = (&'static str, String);

const READ_FAILED: &str = "the system refused the read";
const NEWER_FORMAT: &str = "it was written by a newer Signex";
const NOT_A_BLOCK: &str = "it is not a board file this Signex can read";

/// Why nothing is known of a project's blocks before its folder is read.
pub(crate) const NOT_READ_YET: &str = "the project's reuse blocks are not read yet";

/// What a refusal over an unread block file says was not done, and what helps.
const NOT_REPLACED: &str = "it is not replaced; repair or remove it, or save under another name";
const NOT_PLACED: &str = "it cannot be placed; repair it, then place it again";

/// Why a block was not saved or not placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockRefusal {
    /// What a command is answered: causes only, no text of a reader.
    pub(crate) why: String,
    /// What the person reads, with the reader's text.
    pub(crate) said: String,
}

impl From<String> for BlockRefusal {
    fn from(why: String) -> Self {
        Self {
            said: why.clone(),
            why,
        }
    }
}

/// How often a block file that changed under its save is read again.
const WRITE_TRIES: usize = 3;

/// The folder of a project's blocks, under the project folder.
pub(crate) const BLOCK_FOLDER: &str = "reuse-blocks";

/// The extension of a block file: a board file holding the block alone.
const BLOCK_EXTENSION: &str = "snxpcb";

/// Whether a project's block folder has been read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum ReadState {
    #[default]
    NotRead,
    Read,
    /// The folder could not be listed: why, and whether a request was
    /// already refused for it. A refused failure is read again on the next
    /// request; one no request has met yet is not, so the request that
    /// waited for the read does not start another.
    Failed {
        why: String,
        answered: bool,
    },
}

/// One project's blocks, by name.
#[derive(Debug, Clone, Default)]
struct ProjectBlocks {
    state: ReadState,
    blocks: BTreeMap<String, PcbBoard>,
    /// The names whose file was read or written here: a save replaces these
    /// files and no others.
    on_disk: BTreeSet<String>,
    /// The names whose file the last read could not read, each with why.
    unread: BTreeMap<String, Unread>,
}

/// Every open project's reuse blocks, keyed by the project folder.
#[derive(Debug, Clone, Default)]
pub struct ReuseBlockStore {
    projects: HashMap<PathBuf, ProjectBlocks>,
    /// Block files being written, each with the newest save that waits for
    /// that write to land: one file is never written twice at once, so the
    /// last save is what the file holds.
    writes: HashMap<PathBuf, Option<BlockWrite>>,
}

impl ReuseBlockStore {
    /// Whether the blocks of the project in `folder` are still to be read.
    pub(crate) fn needs_read(&self, folder: &Path) -> bool {
        self.projects
            .get(folder)
            .is_none_or(|p| p.state == ReadState::NotRead)
    }

    /// Why the project's block folder could not be read, if it could not.
    #[cfg(test)]
    pub(crate) fn read_failure(&self, folder: &Path) -> Option<&str> {
        match &self.projects.get(folder)?.state {
            ReadState::Failed { why, .. } => Some(why),
            _ => None,
        }
    }

    /// Why the folder could not be read, for a request refused for it: the
    /// next request reads it again ([`Self::retry_answered_failure`]).
    pub(crate) fn answer_read_failure(&mut self, folder: &Path) -> Option<String> {
        match &mut self.projects.get_mut(folder)?.state {
            ReadState::Failed { why, answered } => {
                *answered = true;
                Some(why.clone())
            }
            _ => None,
        }
    }

    /// A request starts: a failed read a request was already refused for is
    /// to be read again. The blocks kept stay.
    pub(crate) fn retry_answered_failure(&mut self, folder: &Path) {
        if let Some(project) = self.projects.get_mut(folder)
            && matches!(project.state, ReadState::Failed { answered: true, .. })
        {
            project.state = ReadState::NotRead;
        }
    }

    /// A board menu opens: any failed read is to be read again.
    pub(crate) fn retry_failed_read(&mut self, folder: &Path) {
        if let Some(project) = self.projects.get_mut(folder)
            && matches!(project.state, ReadState::Failed { .. })
        {
            project.state = ReadState::NotRead;
        }
    }

    /// The names of the project's blocks, sorted.
    pub(crate) fn names(&self, folder: &Path) -> Vec<String> {
        self.projects
            .get(folder)
            .map(|p| p.blocks.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub(crate) fn block(&self, folder: &Path, name: &str) -> Option<&PcbBoard> {
        self.projects.get(folder)?.blocks.get(name)
    }

    /// Keep `block` as the project's block `name`, over one of that name.
    pub(crate) fn put(&mut self, folder: &Path, name: &str, block: PcbBoard) {
        self.projects
            .entry(folder.to_path_buf())
            .or_default()
            .blocks
            .insert(name.to_string(), block);
    }

    /// The block file a save as `name` would replace although it could not be
    /// read, as a refusal. A name in another case counts too: a case-blind
    /// file system keeps one file for both. The refusal is answered with it:
    /// the next request reads the folder again.
    pub(crate) fn refuse_unread(&mut self, folder: &Path, name: &str) -> Result<(), BlockRefusal> {
        match self.answer_unread(folder, name, NOT_REPLACED) {
            Some(refusal) => Err(refusal),
            None => Ok(()),
        }
    }

    /// Why the block `name`, which is not kept here, cannot be placed: its
    /// file could not be read, answered as [`Self::refuse_unread`] does, the
    /// folder is to be read, or the project has none so named.
    pub(crate) fn refuse_missing(&mut self, folder: &Path, name: &str) -> BlockRefusal {
        if let Some(refusal) = self.answer_unread(folder, name, NOT_PLACED) {
            return refusal;
        }
        // A refusal over an unread file marks a folder that was read to be
        // read again; its unread files stay known.
        let was_read = (self.projects.get(folder))
            .is_some_and(|p| p.state == ReadState::Read || !p.unread.is_empty());
        if was_read {
            format!("the project has no reuse block named {name}").into()
        } else {
            format!("{NOT_READ_YET}; right-click the board to read them, then place it again")
                .into()
        }
    }

    /// The refusal over the file of `name`, if the last read could not read
    /// it, ending with what is `not_done`.
    fn answer_unread(&mut self, folder: &Path, name: &str, not_done: &str) -> Option<BlockRefusal> {
        let project = self.projects.get_mut(folder)?;
        let key = name.to_lowercase();
        let (unread, why) =
            (project.unread.iter()).find(|(unread, _)| unread.to_lowercase() == key)?;
        let refusal = unread_refusal(&block_file(folder, unread), why, not_done);
        project.state = ReadState::NotRead;
        Some(refusal)
    }

    /// Whether the file of block `name` was read or written here.
    pub(crate) fn is_on_disk(&self, folder: &Path, name: &str) -> bool {
        (self.projects.get(folder)).is_some_and(|project| project.on_disk.contains(name))
    }

    /// The write to start for `write`: itself, or none while its file is
    /// being written, when it waits for that write to land instead. A later
    /// save of the file replaces a waiting one; its text is older. Second,
    /// the ticket of the save it replaced, whose command is to be answered.
    pub(crate) fn begin_write(&mut self, write: BlockWrite) -> (Option<BlockWrite>, Option<u64>) {
        match self.writes.get_mut(&write.0.file) {
            Some(waiting) => {
                let replaced = waiting.replace(write);
                (None, replaced.and_then(|(.., ticket)| ticket))
            }
            None => {
                self.writes.insert(write.0.file.clone(), None);
                (Some(write), None)
            }
        }
    }

    /// The write of `file` landed: the save that waited for it, to write
    /// now, if one did. After a failed write the folder may hold what the
    /// last read did not find, so the next request reads it again; the
    /// blocks kept stay.
    pub(crate) fn end_write(&mut self, file: &Path, is_written: bool) -> Option<BlockWrite> {
        if let Some(project) = self.projects.get_mut(project_folder(file)) {
            match file.file_stem().and_then(|stem| stem.to_str()) {
                Some(name) if is_written => {
                    project.on_disk.insert(name.to_string());
                }
                _ => project.state = ReadState::NotRead,
            }
        }
        let next = self.writes.get_mut(file)?.take();
        if next.is_none() {
            self.writes.remove(file);
        }
        next
    }

    /// The write [`Self::end_write`] handed out is dropped, not started:
    /// the file is free again.
    pub(crate) fn drop_write(&mut self, file: &Path) {
        self.writes.remove(file);
    }

    /// Whether a write of `file` is running.
    #[cfg(test)]
    pub(crate) fn is_writing(&self, file: &Path) -> bool {
        self.writes.contains_key(file)
    }

    /// Take a read of the project's folder in. A block saved while the read
    /// ran is newer than its file, so it stays.
    pub(crate) fn land(&mut self, folder: &Path, read: &BlocksOnDisk) {
        let project = self.projects.entry(folder.to_path_buf()).or_default();
        project.state = match &read.error {
            Some(why) => ReadState::Failed {
                why: why.clone(),
                answered: false,
            },
            None => ReadState::Read,
        };
        if read.error.is_none() {
            project.unread = read.unread.iter().cloned().collect();
        }
        for (name, block) in &read.blocks {
            project.on_disk.insert(name.clone());
            project
                .blocks
                .entry(name.clone())
                .or_insert_with(|| block.clone());
        }
    }
}

/// What a read of a project's block folder found.
#[derive(Debug, Default)]
pub struct BlocksOnDisk {
    pub(crate) blocks: Vec<(String, PcbBoard)>,
    /// Block files that could not be read, each with why.
    pub(crate) failures: Vec<String>,
    /// The names of those files, each with why.
    pub(crate) unread: Vec<(String, Unread)>,
    /// Why the folder could not be listed.
    pub(crate) error: Option<String>,
}

/// The block name `name` as stored, or why it cannot name a file: the one
/// rule of `signex_types::reuse`, in a block's words.
pub(crate) fn checked_name(name: &str) -> Result<String, String> {
    signex_types::reuse::checked_name(name).map_err(|refusal| {
        let name = name.trim();
        match refusal {
            NameRefusal::Empty => "a reuse block needs a name".to_string(),
            NameRefusal::TooLong => {
                format!("a reuse block name is at most {MAX_NAME_CHARS} characters")
            }
            NameRefusal::Characters => format!(
                "`{name}` cannot name a block: use letters, digits, spaces, `-`, `_` and `.` inside"
            ),
            NameRefusal::Reserved => format!("`{name}` is a name the system keeps for itself"),
        }
    })
}

/// The file of block `name` of the project in `folder`.
pub(crate) fn block_file(folder: &Path, name: &str) -> PathBuf {
    folder
        .join(BLOCK_FOLDER)
        .join(format!("{name}.{BLOCK_EXTENSION}"))
}

/// The project folder the block file `file` lies under.
pub(crate) fn project_folder(file: &Path) -> &Path {
    file.ancestors().nth(2).unwrap_or(Path::new(""))
}

/// Every block file in the project's block folder. Blocking.
pub(crate) fn read_blocks(folder: &Path) -> BlocksOnDisk {
    let dir = folder.join(BLOCK_FOLDER);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return BlocksOnDisk::default();
        }
        Err(error) => {
            return BlocksOnDisk {
                error: Some(format!("{}: {error}", dir.display())),
                ..BlocksOnDisk::default()
            };
        }
    };
    let mut read = BlocksOnDisk::default();
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(error) => {
                read.failures.push(format!("{}: {error}", dir.display()));
                continue;
            }
        };
        if path.extension().and_then(|e| e.to_str()) != Some(BLOCK_EXTENSION) {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let parsed = std::fs::read_to_string(&path)
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::InvalidData => (NOT_A_BLOCK, error.to_string()),
                _ => (READ_FAILED, error.to_string()),
            })
            .and_then(|text| parsed_block(&text));
        match parsed {
            Ok(file) => read.blocks.push((name.to_string(), file.board)),
            Err(why) => {
                (read.failures).push(format!("{}: {}", path.display(), why.1));
                read.unread.push((name.to_string(), why));
            }
        }
    }
    read.blocks.sort_by(|a, b| a.0.cmp(&b.0));
    read
}

/// The refusal over the block file `file`, which could not be read, ending
/// with what is `not_done` ([`NOT_REPLACED`], [`NOT_PLACED`]).
fn unread_refusal(file: &Path, (cause, text): &Unread, not_done: &str) -> BlockRefusal {
    let worded = |why: &str| {
        format!(
            "{} could not be read ({why}), so {not_done}",
            file.display()
        )
    };
    BlockRefusal {
        why: worded(cause),
        said: worded(text),
    }
}

/// Why no block is saved or placed while the block folder of the project in
/// `folder` could not be listed: which names have a file is not known.
pub(crate) fn unlisted_refusal(folder: &Path, text: &str) -> BlockRefusal {
    let dir = folder.join(BLOCK_FOLDER);
    let why = format!("the folder {} could not be listed", dir.display());
    let worded = |why: &str| format!("the project's reuse blocks could not be read: {why}");
    BlockRefusal {
        why: worded(&why),
        said: worded(text),
    }
}

/// Write `text` as the block file `file`, its folder made if missing. What is
/// there is read right before, and replaced only while it still holds that:
/// a file that cannot be read is left alone, and so is one that is not
/// `known`, which appeared since the blocks were read. Blocking. The outer
/// `Err` is a write that failed, the inner one a file left alone.
pub(crate) fn write_block(
    files: &mut StoreFiles,
    file: &Path,
    text: &str,
    known: bool,
) -> Result<Result<(), BlockRefusal>, String> {
    for _ in 0..WRITE_TRIES {
        let found = match files.read(file) {
            Ok(Some(found)) => found,
            Ok(None) => match files.create_with_folders(file, text.as_bytes()) {
                Ok(()) => return Ok(Ok(())),
                // It appeared meanwhile: read it.
                Err(NotCreated::Exists) => continue,
                Err(NotCreated::Failed(why)) => return Err(why),
            },
            Err(why) => return Ok(Err(unread_refusal(file, &(READ_FAILED, why), NOT_REPLACED))),
        };
        if let Err(why) = block_in(&found) {
            return Ok(Err(unread_refusal(file, &why, NOT_REPLACED)));
        }
        if !known {
            let why = format!(
                "{} appeared since the project's reuse blocks were read, so it is not replaced; \
                 save again to replace it, or save under another name",
                file.display()
            );
            return Ok(Err(why.into()));
        }
        if files.replace(file, text.as_bytes(), ContentHash::of(&found))? {
            return Ok(Ok(()));
        }
    }
    Err("another program keeps changing it".to_string())
}

/// The block file `bytes` hold, or why they hold none.
fn block_in(bytes: &[u8]) -> Result<SnxPcb, Unread> {
    let text = std::str::from_utf8(bytes).map_err(|error| (NOT_A_BLOCK, error.to_string()))?;
    parsed_block(text)
}

fn parsed_block(text: &str) -> Result<SnxPcb, Unread> {
    SnxPcb::parse(text).map_err(|error| {
        let cause = match &error {
            FormatError::Version(FormatVersionError::Newer { .. }) => NEWER_FORMAT,
            _ => NOT_A_BLOCK,
        };
        (cause, error.to_string())
    })
}

#[cfg(test)]
mod tests {
    use signex_io::ActorId;

    use super::*;

    #[test]
    fn a_block_name_is_trimmed_and_must_be_able_to_name_a_file() {
        assert_eq!(checked_name("  amp 1 "), Ok("amp 1".to_string()));
        assert!(checked_name("").is_err());
        assert!(checked_name("../amp").is_err(), "no folder steps");
        assert!(checked_name("amp.").is_err(), "no trailing dot");
        assert!(checked_name(&"x".repeat(MAX_NAME_CHARS + 1)).is_err());
    }

    fn write(file: &str, text: &str) -> BlockWrite {
        let saved = SavedBlock {
            name: "amp".into(),
            file: PathBuf::from(file),
            footprints: 0,
            tracks: 0,
            vias: 0,
        };
        let person = ActorId::opaque("p").expect("an id");
        (saved, text.into(), Subject::person(person), None)
    }

    /// A file the last read could not read is refused in any case of its
    /// name, and the next request reads the folder again.
    #[test]
    fn a_name_whose_file_could_not_be_read_is_refused_until_a_read_finds_it_well() {
        let folder = Path::new("p");
        let bad = BlocksOnDisk {
            unread: vec![("Amp".into(), (NOT_A_BLOCK, "no header".into()))],
            ..BlocksOnDisk::default()
        };
        let mut store = ReuseBlockStore::default();
        store.land(folder, &bad);
        assert_eq!(store.refuse_unread(folder, "filter"), Ok(()));
        assert!(!store.needs_read(folder));

        let why = store.refuse_unread(folder, "amp").expect_err("refused");

        assert!(
            why.said.contains("Amp.snxpcb") && why.said.contains("no header"),
            "{why:?}"
        );
        assert!(
            why.why.contains("Amp.snxpcb") && why.why.contains(NOT_A_BLOCK),
            "{why:?}"
        );
        assert!(!why.why.contains("no header"), "a command gets the cause");
        assert!(store.needs_read(folder), "the next request reads again");
        store.land(folder, &BlocksOnDisk::default());
        assert_eq!(store.refuse_unread(folder, "amp"), Ok(()));
    }

    /// A block that is not kept is missing once the folder was read, also
    /// after a refusal over another file asks for a new read.
    #[test]
    fn a_missing_block_is_said_to_be_missing_only_after_a_read() {
        let folder = Path::new("p");
        let none = "the project has no reuse block named filter";
        let mut store = ReuseBlockStore::default();
        let why = store.refuse_missing(folder, "filter").why;
        assert!(why.starts_with(NOT_READ_YET), "{why}");

        store.land(folder, &BlocksOnDisk::default());
        assert_eq!(store.refuse_missing(folder, "filter").why, none);

        let bad = BlocksOnDisk {
            unread: vec![("Amp".into(), (NOT_A_BLOCK, "no header".into()))],
            ..BlocksOnDisk::default()
        };
        store.land(folder, &bad);
        let why = store.refuse_missing(folder, "Amp").why;
        assert!(why.contains(NOT_PLACED), "{why}");
        assert!(store.needs_read(folder), "the next request reads again");
        assert_eq!(store.refuse_missing(folder, "filter").why, none);
    }

    /// #2451: a second save of one file waits for the first write to land,
    /// a third replaces the second, and the last save is written last.
    #[test]
    fn writes_of_one_file_run_one_at_a_time_and_the_newest_waits() {
        let mut store = ReuseBlockStore::default();
        let begin = |store: &mut ReuseBlockStore, write| store.begin_write(write).0;
        assert_eq!(begin(&mut store, write("a", "1")), Some(write("a", "1")));
        let mut asked = write("a", "2");
        asked.3 = Some(7);
        assert_eq!(store.begin_write(asked), (None, None));
        assert_eq!(
            store.begin_write(write("a", "3")),
            (None, Some(7)),
            "the command of the save it replaced is answered"
        );
        assert_eq!(
            begin(&mut store, write("b", "1")),
            Some(write("b", "1")),
            "another file is written at once"
        );
        let end = |store: &mut ReuseBlockStore| store.end_write(Path::new("a"), true);
        assert_eq!(end(&mut store), Some(write("a", "3")));
        assert_eq!(begin(&mut store, write("a", "4")), None, "3 is running");
        assert_eq!(end(&mut store), Some(write("a", "4")));
        assert_eq!(end(&mut store), None);
        assert_eq!(begin(&mut store, write("a", "5")), Some(write("a", "5")));
    }

    /// #2451: a failed folder listing is read again on the next request
    /// once a request was refused for it, and on any menu open; not by the
    /// request that waited for the failed read itself.
    #[test]
    fn a_failed_read_is_retried_on_the_next_request_or_menu_open() {
        let folder = Path::new("p");
        let failed = BlocksOnDisk {
            error: Some("busy".into()),
            ..BlocksOnDisk::default()
        };
        let mut store = ReuseBlockStore::default();
        store.land(folder, &failed);
        store.retry_answered_failure(folder);
        assert!(!store.needs_read(folder), "the waiting request meets it");
        assert_eq!(store.answer_read_failure(folder).as_deref(), Some("busy"));
        store.retry_answered_failure(folder);
        assert!(store.needs_read(folder), "the next request reads again");

        store.land(folder, &failed);
        store.retry_failed_read(folder);
        assert!(store.needs_read(folder), "a menu open reads again");
        store.land(folder, &BlocksOnDisk::default());
        assert_eq!(store.read_failure(folder), None);
    }

    #[test]
    fn a_reserved_name_is_refused_with_or_without_a_dot_after_it() {
        for name in ["CON", "nul", "com1.amp", "Lpt9 .x"] {
            assert!(
                checked_name(name).is_err_and(|why| why.contains("keeps for itself")),
                "{name}"
            );
        }
        assert_eq!(checked_name("console"), Ok("console".to_string()));
    }
}
