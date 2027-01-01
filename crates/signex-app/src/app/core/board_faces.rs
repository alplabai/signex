//! The TrueType faces board strings are drawn from (#4383): the faces of a
//! project's fonts folder, taken from the bytes the project font read
//! already holds, so nothing here reads a file. A board string draws from
//! the project's own file even when the same family is installed, bundled
//! or held by another open project (maintainer decision of 2026-12-28);
//! which faces a file gives, and which one a string takes, is the rule
//! `signex-batch` reads too (`pcb_geom::project_faces`,
//! `pcb_geom::project_face_lookup`). Written only by the `DocumentState`
//! operations of `app/state/board_faces.rs`. Rules: `docs/PCB_TOOLS.md`,
//! "Fonts and inverted strings".

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use pcb_geom::{FaceLookup, FaceWanted, ListedFile, ProjectFace};
use signex_types::pcb_text_face::FaceRef;

use super::project_id::ProjectId;

/// How a project's font read saw one listed file on disk, for which files
/// its board strings may draw from. Fails closed: a file the project's own
/// read never found good draws nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListedRead {
    /// Already loaded for the run under its hash name, so not read again:
    /// trusted as the fonts tab trusts it.
    Kept,
    /// Read now and gave faces.
    Verified,
    /// Read now and gave none (not named by its hash, or no font this
    /// build draws from).
    Faceless,
    /// Not read now (refused before, too large, unreadable, past the
    /// caps): drawn from only if an earlier read of this project verified
    /// it.
    Unread,
}

/// A listed file on disk: the families (lower case) the project lists it
/// under, and how the read saw it.
pub(crate) type Listing = BTreeMap<String, (Vec<String>, ListedRead)>;

/// A project's font list as its board strings depend on it (#4408): each
/// family (as `pcb_geom::listed_family` keys it) with each listed file.
/// The licence and the other keys do not change which faces are drawn.
pub(crate) type ListedFonts = BTreeSet<(String, String)>;

/// The [`ListedFonts`] of `fonts`.
pub(crate) fn listed_fonts(fonts: &[signex_types::project::ProjectFontFamily]) -> ListedFonts {
    (fonts.iter())
        .flat_map(|family| {
            let name = pcb_geom::listed_family(&family.family);
            (family.files.iter()).map(move |file| (name.clone(), file.path.clone()))
        })
        .collect()
}

/// The faces a board read from disk is drawn from, as the app's open boards
/// are: what [`BoardFaces`] holds of its project, taken on the update
/// thread for the worker that reads the board. Nothing here reads a file.
#[derive(Debug, Clone, Default)]
pub(crate) enum DiskBoardFaces {
    /// In a project that lists no fonts: families are missing.
    #[default]
    NoFonts,
    /// In no open project (#4408): families are missing, and a reader that
    /// would compare the strings as printed refuses the board.
    Loose,
    /// The project's font read has not landed: nothing is known yet.
    Unread,
    /// Per listed file, its faces and the families it is listed under.
    Read(Vec<(Vec<ProjectFace>, Vec<String>)>),
}

impl DiskBoardFaces {
    /// Give the strings of `board`, just read from disk, their glyphs: the
    /// one step every closed-board read takes. A string left without
    /// (`BoardText::glyphs_pending`) is for the reader to report.
    pub(crate) fn fill(&self, board: &mut signex_types::pcb::PcbBoard) {
        pcb_geom::fill_glyphs(board, |wanted| self.lookup(wanted), |_, _| {});
    }

    fn lookup(&self, wanted: &FaceWanted) -> FaceLookup<'_> {
        match self {
            Self::NoFonts | Self::Loose => FaceLookup::Missing,
            Self::Unread => FaceLookup::Unknown,
            Self::Read(files) => pcb_geom::project_face_lookup(
                (files.iter()).map(|(faces, listed)| ListedFile { faces, listed }),
                wanted,
            ),
        }
    }
}

/// The board faces of the open projects.
#[derive(Debug, Default)]
pub(crate) struct BoardFaces {
    /// Faces by font file, named by its hash as the fonts folder names it,
    /// so the same content is held once. A file is kept for the run, as
    /// the font system keeps it: a later read of the project finds it
    /// loaded and does not read it again, so its faces live only here.
    by_file: BTreeMap<String, Vec<ProjectFace>>,
    /// What a schematic export may embed of each face of `by_file` (#4410),
    /// checked by the font read off the UI thread; kept with the faces, by
    /// the same hash-named file, so a result never goes stale.
    export_checks: signex_output::FaceChecks,
    /// Per project folder whose font read landed, its listed files on disk
    /// and the families (lower case) the project lists each under.
    present: BTreeMap<PathBuf, BTreeMap<String, Vec<String>>>,
    /// Per project folder, the listed files its own reads found good.
    verified: BTreeMap<PathBuf, BTreeSet<String>>,
    /// Per board, the families and strings already said in Messages.
    said_missing: BTreeSet<(PathBuf, String)>,
    /// Moves when the faces change: every board's glyphs are due again.
    generation: u64,
    /// Per board, the revision and face generation its glyphs were last
    /// worked out for, so an update that changed neither does no work.
    synced: BTreeMap<PathBuf, (u64, u64)>,
    /// Projects whose font list or folder changed with no read started
    /// yet; the end of the update starts them.
    reads_owed: Vec<ProjectId>,
    /// Per project folder, each open project's font lists (#4408). Kept per
    /// project: two projects in one folder list fonts of their own, and a
    /// read is measured only against the list it was started for.
    lists: BTreeMap<PathBuf, HashMap<ProjectId, ProjectLists>>,
}

/// One project's font lists as its reads and updates left them (#4408).
#[derive(Debug, Default)]
struct ProjectLists {
    /// The font list its last landed read was started for.
    read_for: Option<ListedFonts>,
    /// Its font list as the last update left it. While it differs from
    /// `read_for`, a read of the new list is on its way: the folder's
    /// families are not known yet, not missing.
    listed_now: Option<ListedFonts>,
    /// The stored font list `listed_now` was taken from (outer `None`: not
    /// taken yet), so an update that left it alone reads nothing again.
    listed_raw: Option<Option<serde_json::Value>>,
}

impl ProjectLists {
    /// Whether this project lists other fonts than its last landed read was
    /// for. An empty list whose folder draws from no file may start no read
    /// at all, so it is never behind, or its strings would wait for good. It
    /// is a rule here, not a read noted for the empty list, so a later read
    /// is not measured against a list it was never started for.
    fn is_read_behind(&self, draws_from_files: bool) -> bool {
        match (&self.read_for, &self.listed_now) {
            (_, Some(now)) if now.is_empty() && !draws_from_files => false,
            (Some(read), Some(now)) => read != now,
            _ => false,
        }
    }
}

impl BoardFaces {
    /// The project at `project_dir` read its fonts: keep the faces of the
    /// files it read now (by file) and, per listed file on disk its boards
    /// may draw from ([`ListedRead`]), the families it is listed under.
    pub(crate) fn keep_read(
        &mut self,
        project_dir: &Path,
        faces: &[(String, Vec<ProjectFace>)],
        listing: Listing,
    ) {
        // A file is named by its content's hash, so the first faces kept
        // for a name stay: another project's file under the same name that
        // fails the hash check gives none and cannot replace them.
        for (file, of_file) in faces.iter().filter(|(_, of_file)| !of_file.is_empty()) {
            (self.by_file)
                .entry(file.clone())
                .or_insert_with(|| of_file.clone());
        }
        let verified = self.verified.entry(project_dir.to_path_buf()).or_default();
        let mut present = BTreeMap::new();
        for (file, (families, read)) in listing {
            let drawn_from = match read {
                ListedRead::Kept => true,
                ListedRead::Verified => {
                    verified.insert(file.clone());
                    true
                }
                ListedRead::Faceless => {
                    verified.remove(&file);
                    false
                }
                ListedRead::Unread => verified.contains(&file),
            };
            if drawn_from {
                present.insert(file, families);
            }
        }
        self.present.insert(project_dir.to_path_buf(), present);
        self.generation += 1;
    }

    /// Keep the export checks a font read made of the faces it read; the
    /// first result for a face stays, as its faces do.
    pub(crate) fn keep_export_checks(&mut self, checks: &[(FaceRef, signex_output::FaceCheck)]) {
        for (face, check) in checks {
            (self.export_checks).entry(face.clone()).or_insert(*check);
        }
    }

    /// The listed files the reads of the project at `project_dir` found
    /// good, for the next read to trust without reading them again.
    pub(crate) fn verified_files(&self, project_dir: &Path) -> BTreeSet<String> {
        self.verified.get(project_dir).cloned().unwrap_or_default()
    }

    /// The project at `project_dir` closed. The faces stay with their
    /// file; a reopened project reads each of its files once to find them
    /// good again.
    pub(crate) fn forget_project(&mut self, project_dir: &Path) {
        self.present.remove(project_dir);
        self.verified.remove(project_dir);
        self.lists.remove(project_dir);
        self.said_missing
            .retain(|(board, _)| !board.starts_with(project_dir));
        self.generation += 1;
    }

    /// The project folder `from` is now `to`: what its reads and its boards
    /// left under the old folder follows. Its boards are due again.
    pub(crate) fn rekey_project(&mut self, from: &Path, to: &Path) {
        if let Some(present) = self.present.remove(from) {
            self.present.insert(to.to_path_buf(), present);
        }
        if let Some(verified) = self.verified.remove(from) {
            self.verified.insert(to.to_path_buf(), verified);
        }
        if let Some(lists) = self.lists.remove(from) {
            self.lists.insert(to.to_path_buf(), lists);
        }
        self.said_missing = std::mem::take(&mut self.said_missing)
            .into_iter()
            .map(|(board, key)| match board.strip_prefix(from) {
                Ok(rest) => (to.join(rest), key),
                Err(_) => (board, key),
            })
            .collect();
        self.synced.retain(|board, _| !board.starts_with(from));
        self.generation += 1;
    }

    /// Whether boards of the project at `project_dir` may draw from a file.
    pub(crate) fn draws_from_files(&self, project_dir: &Path) -> bool {
        self.present
            .get(project_dir)
            .is_some_and(|files| !files.is_empty())
    }

    fn lists_mut(&mut self, project_dir: &Path, id: ProjectId) -> &mut ProjectLists {
        let folder = self.lists.entry(project_dir.to_path_buf()).or_default();
        folder.entry(id).or_default()
    }

    /// The read of the project `id` at `project_dir` that just landed was
    /// started for the font list `listed`.
    pub(crate) fn note_read_for(&mut self, project_dir: &Path, id: ProjectId, listed: ListedFonts) {
        self.lists_mut(project_dir, id).read_for = Some(listed);
        self.generation += 1;
    }

    /// The project `id` at `project_dir` lists `listed` now. A change makes
    /// every board due again, so a string in a family just added reads as
    /// not read yet until the read of the new list lands.
    pub(crate) fn note_listed(&mut self, project_dir: &Path, id: ProjectId, listed: ListedFonts) {
        let lists = self.lists_mut(project_dir, id);
        if lists.listed_now.as_ref() == Some(&listed) {
            return;
        }
        lists.listed_now = Some(listed);
        self.generation += 1;
    }

    /// Whether the stored font list of the project `id` at `project_dir` is
    /// `raw`, as the last [`Self::note_listed_raw`] kept it.
    pub(crate) fn is_list_unchanged(
        &self,
        project_dir: &Path,
        id: ProjectId,
        raw: Option<&serde_json::Value>,
    ) -> bool {
        (self.lists.get(project_dir))
            .and_then(|folder| folder.get(&id)?.listed_raw.as_ref())
            .is_some_and(|kept| kept.as_ref() == raw)
    }

    /// The stored font list [`Self::note_listed`] was just given for the
    /// project `id` at `project_dir`.
    pub(crate) fn note_listed_raw(
        &mut self,
        project_dir: &Path,
        id: ProjectId,
        raw: Option<serde_json::Value>,
    ) {
        self.lists_mut(project_dir, id).listed_raw = Some(raw);
    }

    /// Whether a project at `project_dir` lists other fonts than its own
    /// last landed read was for: a read of its new list has not landed yet.
    /// The folder's faces are shared by its projects, so all its boards
    /// wait for it.
    fn is_read_behind(&self, project_dir: &Path) -> bool {
        let draws = self.draws_from_files(project_dir);
        (self.lists.get(project_dir))
            .is_some_and(|folder| folder.values().any(|lists| lists.is_read_behind(draws)))
    }

    /// Whether the fonts of the project `id` at `project_dir` are read for
    /// `listed`, its font list as it is now, and the folder's strings wait
    /// for no other read: what its boards draw with is what it lists. A
    /// list just changed, with the read of it still out, is not read.
    #[cfg(test)]
    pub(crate) fn is_read_for_current_list(
        &self,
        project_dir: &Path,
        id: ProjectId,
        listed: &ListedFonts,
    ) -> bool {
        let own =
            (self.lists.get(project_dir)).and_then(|folder| folder.get(&id)?.read_for.as_ref());
        self.fonts_read(project_dir) && own == Some(listed) && !self.is_read_behind(project_dir)
    }

    /// Whether the fonts of the project at `project_dir` were read since it
    /// opened.
    pub(crate) fn fonts_read(&self, project_dir: &Path) -> bool {
        self.present.contains_key(project_dir)
    }

    /// Whether a schematic export of the project at `project_dir` comes
    /// before the fonts it draws from are known (#4480): its first read has
    /// not landed, or a read of a changed list is still out. The export
    /// then prints those texts in the bundled default and says so, as the
    /// folder's boards wait for the same read.
    pub(crate) fn is_export_read_pending(&self, project_dir: &Path) -> bool {
        !self.fonts_read(project_dir) || self.is_read_behind(project_dir)
    }

    /// Whether the faces the project `id` at `project_dir`, listing `listed`
    /// now, holds are not known yet (#4546): as for an export, or its own
    /// list moved past its last landed read earlier in this update, before
    /// the update's end notes the list. A bold text waits for that read.
    /// An empty list whose folder draws from no file starts no read, so it
    /// is never behind (as `ProjectLists::is_read_behind` has it).
    pub(crate) fn is_face_read_pending(
        &self,
        project_dir: &Path,
        id: ProjectId,
        listed: &ListedFonts,
    ) -> bool {
        if self.is_export_read_pending(project_dir) {
            return true;
        }
        if listed.is_empty() && !self.draws_from_files(project_dir) {
            return false;
        }
        let own =
            (self.lists.get(project_dir)).and_then(|folder| folder.get(&id)?.read_for.as_ref());
        own.is_some_and(|read| read != listed)
    }

    /// The project `id` owes a font read.
    pub(crate) fn owe_read(&mut self, id: ProjectId) {
        if !self.reads_owed.contains(&id) {
            self.reads_owed.push(id);
        }
    }

    /// The projects that owe a font read, no longer owed after this.
    pub(crate) fn take_owed_reads(&mut self) -> Vec<ProjectId> {
        std::mem::take(&mut self.reads_owed)
    }

    /// Whether the board at `board`, at `revision`, owes a glyph pass:
    /// it or the faces changed since the last one.
    pub(crate) fn is_due(&self, board: &Path, revision: u64) -> bool {
        self.synced.get(board) != Some(&(revision, self.generation))
    }

    /// The board at `board` had its glyph pass at `revision`.
    pub(crate) fn note_synced(&mut self, board: &Path, revision: u64) {
        let generation = self.generation;
        self.synced
            .insert(board.to_path_buf(), (revision, generation));
    }

    /// What is known of `wanted` for a board of the project at
    /// `project_dir` (None: a board in no project, which carries no fonts).
    pub(crate) fn lookup(&self, project_dir: Option<&Path>, wanted: &FaceWanted) -> FaceLookup<'_> {
        if project_dir.is_some_and(|dir| self.is_read_behind(dir)) {
            return FaceLookup::Unknown;
        }
        let Some(present) = project_dir.and_then(|dir| self.present.get(dir)) else {
            return match project_dir {
                Some(_) => FaceLookup::Unknown,
                None => FaceLookup::Missing,
            };
        };
        pcb_geom::project_face_lookup(self.listed_files(present), wanted)
    }

    /// The files of `present` whose faces are held.
    fn listed_files<'a>(
        &'a self,
        present: &'a BTreeMap<String, Vec<String>>,
    ) -> impl Iterator<Item = ListedFile<'a>> {
        (present.iter()).filter_map(|(file, listed)| {
            let faces = self.by_file.get(file)?;
            Some(ListedFile { faces, listed })
        })
    }

    /// What [`Self::lookup`] would answer for the project at `project_dir`,
    /// taken whole for a worker. The font bytes are shared, not copied.
    pub(crate) fn capture(&self, project_dir: Option<&Path>) -> DiskBoardFaces {
        let Some(dir) = project_dir else {
            return DiskBoardFaces::NoFonts;
        };
        let Some(present) = self.present.get(dir) else {
            return DiskBoardFaces::Unread;
        };
        if self.is_read_behind(dir) {
            return DiskBoardFaces::Unread;
        }
        let files = self.listed_files(present);
        DiskBoardFaces::Read(
            files
                .map(|file| (file.faces.to_vec(), file.listed.to_vec()))
                .collect(),
        )
    }

    /// The faces a schematic export of the project at `project_dir` draws
    /// in (#4410): each listed file on disk whose faces are held, for the
    /// families `accepted` (family, lower case, to the files the fonts tab
    /// accepted it from) takes it for. A file the fonts tab refused for a
    /// family is not drawn for it, so it never replaces a bundled or
    /// installed family. None before the project's font read lands; a face
    /// is drawn as its stored export check says, so nothing is parsed here.
    /// `used` names the families (lower case) the exported texts are in.
    pub(crate) fn export_faces(
        &self,
        project_dir: &Path,
        accepted: &BTreeMap<String, BTreeSet<String>>,
        used: impl Fn(&str) -> bool,
    ) -> signex_output::ProjectFaces {
        // A read of a changed list still out: what the folder holds is not
        // known yet, as for its boards (#4480).
        if self.is_export_read_pending(project_dir) {
            return signex_output::ProjectFaces::default();
        }
        let Some(present) = self.present.get(project_dir) else {
            return signex_output::ProjectFaces::default();
        };
        let is_accepted = |family: &String, file: &String| {
            accepted
                .get(family)
                .is_some_and(|files| files.contains(file))
        };
        let files = (present.iter())
            .filter_map(|(file, listed)| {
                let faces = self.by_file.get(file)?;
                let families: Vec<String> = (listed.iter())
                    .filter(|family| is_accepted(family, file))
                    .cloned()
                    .collect();
                (!families.is_empty()).then(|| (faces.clone(), families))
            })
            .collect();
        signex_output::ProjectFaces::new(files, &self.export_checks, used)
    }

    /// Whether `key` (a family or a string) on the board at `board` is
    /// said for the first time; later calls for the pair say no.
    pub(crate) fn first_missing_note(&mut self, board: &Path, key: &str) -> bool {
        self.said_missing
            .insert((board.to_path_buf(), key.to_string()))
    }

    /// `key` on the board at `board` no longer applies: the next
    /// [`Self::first_missing_note`] for it says yes again.
    pub(crate) fn forget_note(&mut self, board: &Path, key: &str) {
        if self.said_missing.is_empty() {
            return;
        }
        self.said_missing
            .remove(&(board.to_path_buf(), key.to_string()));
    }
}

#[cfg(test)]
mod tests;
