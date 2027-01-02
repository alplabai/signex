//! The pictures a sheet still owes its project (#1116, #3249, ADR-0006):
//! which copies a save makes, which sheets stay unsaved for one, and what
//! follows once a copy ended. The copies are written in `app::images::copy`.
//! Rules: docs/SCHEMATIC_IMAGES.md, "Copy on save".

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_types::image_asset::PendingImageCopy;
use signex_types::schematic::{SchDrawing, SchematicSheet};

use super::{AskLease, DocumentState, LoadedProject, SaveAsListing, StepLease};

/// `(file, hash)` of a picture a library body names: its copy keeps its path.
pub(crate) type BodyPictures = HashSet<(String, String)>;

/// The sheet a save writes: open at `source` until the write lands, its
/// pictures belonging to `root`.
pub(crate) struct SavedSheet<'a> {
    pub(crate) source: &'a Path,
    pub(crate) root: &'a Path,
}

/// How one copy ended; `F` is the writer's failure, carried through.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CopyEnd<F> {
    Written,
    /// Written at this free path: another file held its own.
    Renamed(String),
    /// Not written: another file holds its path.
    NameTaken(F),
    Failed(F),
}

/// What follows once a copy ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AfterCopy<F> {
    /// It is owed no more.
    Landed,
    /// The images that name it show this path now.
    ImagesFollow(String),
    /// A library body names its path, so it takes no other one (#4367): it
    /// stays owed.
    NameHeld,
    /// It stays owed.
    Owed(F),
}

/// What follows a copy that ended so; `in_body` when a library body names it.
pub(crate) fn after_copy<F>(end: CopyEnd<F>, in_body: bool) -> AfterCopy<F> {
    match end {
        CopyEnd::Renamed(_) | CopyEnd::NameTaken(_) if in_body => AfterCopy::NameHeld,
        CopyEnd::Written => AfterCopy::Landed,
        CopyEnd::Renamed(to) => AfterCopy::ImagesFollow(to),
        CopyEnd::NameTaken(failure) | CopyEnd::Failed(failure) => AfterCopy::Owed(failure),
    }
}

/// `(file, hash)` of every image of `sheet`, the pictures of its library
/// bodies (#4367) included.
fn named_images(sheet: &SchematicSheet) -> HashSet<(&str, &str)> {
    sheet
        .drawings
        .iter()
        .filter_map(|d| match d {
            SchDrawing::Image(image) => Some(image),
            _ => None,
        })
        .chain(sheet.body_images())
        .map(|image| (image.file.as_str(), image.hash.as_str()))
        .collect()
}

/// The folder `sheet`'s image paths are relative to, `project` owning it.
fn root_in(project: Option<&LoadedProject>, sheet: &Path) -> PathBuf {
    match project {
        Some(project) => project.dir().to_path_buf(),
        None => sheet.parent().map(Path::to_path_buf).unwrap_or_default(),
    }
}

impl DocumentState {
    /// The folder a sheet's image paths are relative to: its project's, or
    /// for a sheet in no project, its own.
    pub(crate) fn image_root(&self, sheet: &Path) -> PathBuf {
        root_in(self.document_project(sheet), sheet)
    }

    /// The project whose file points at `target` once a save of the sheet at
    /// `source` landed there, unless that file is held: the caller asks the
    /// lease hook for it. `None` when the save changes no project.
    pub(crate) fn project_followed_by_save(
        &self,
        source: &Path,
        target: &Path,
    ) -> Option<&LoadedProject> {
        if source == target {
            return None;
        }
        (self.document_project(source))
            .filter(|project| SaveAsListing::of(project, source, target) == SaveAsListing::Lists)
    }

    /// The folder the pictures of a save of `source` to `target` belong to:
    /// that of the project listing `target` once the save landed. A Save As
    /// of a listed sheet beside itself is listed only after its write, so
    /// its project's folder is taken before it lists the new file (#3275).
    /// `lease` is the answer for [`Self::project_followed_by_save`]: a held
    /// project file is not pointed at the copy.
    pub(crate) fn image_root_of_save(
        &self,
        source: &Path,
        target: &Path,
        lease: StepLease,
    ) -> PathBuf {
        match self.project_followed_by_save(source, target) {
            Some(project) if !lease.is_held() => project.dir().to_path_buf(),
            _ => self.image_root(target),
        }
    }

    /// [`Self::image_root`] of every open sheet, from one read of the
    /// ownership index: a read per sheet made a scan O(sheets²) (#3749).
    pub(crate) fn image_roots(&self) -> HashMap<PathBuf, PathBuf> {
        let index = self.ownership_index();
        (self.engines.keys())
            .map(|path| {
                (
                    path.clone(),
                    root_in(index.owner(&self.projects, path), path),
                )
            })
            .collect()
    }

    /// `(file, hash)` of every picture a library body of an open sheet holds.
    pub(crate) fn body_pictures(&self) -> BodyPictures {
        (self.engines.values())
            .flat_map(|engine| engine.document().body_images())
            .map(|image| (image.file.clone(), image.hash.clone()))
            .collect()
    }

    /// The copies a save of the sheet at `source` to `target` makes, into the
    /// folder of [`Self::image_root_of_save`]; `lease` is asked about the
    /// project file that would point at `target`.
    pub(crate) fn image_copies_of_save(
        &self,
        source: &Path,
        target: &Path,
        lease: AskLease<'_>,
    ) -> Vec<PendingImageCopy> {
        let root = self.picture_root_of_save(source, target, lease);
        self.image_copies_into(source, &root)
    }

    /// [`Self::image_root_of_save`], `lease` asked only about the project
    /// file that would point at `target`.
    pub(crate) fn picture_root_of_save(
        &self,
        source: &Path,
        target: &Path,
        lease: AskLease<'_>,
    ) -> PathBuf {
        let lease = (self.project_followed_by_save(source, target))
            .map_or(StepLease::Granted, |project| lease(self, &project.path));
        self.image_root_of_save(source, target, lease)
    }

    /// The copies a save of the sheet at `source` makes into `root`: every
    /// waiting one whose path and content an image of the sheet names. The
    /// waiting list stays: a copy leaves it only once it landed.
    pub(crate) fn image_copies_into(&self, source: &Path, root: &Path) -> Vec<PendingImageCopy> {
        let Some(engine) = self.engines.get(source) else {
            return Vec::new();
        };
        let named = named_images(engine.document());
        let mut out: Vec<PendingImageCopy> = Vec::new();
        for copy in &self.image_copies {
            if !named.contains(&(copy.file.as_str(), copy.hash.as_str())) {
                continue;
            }
            if out.iter().any(|c| c.writes(root, &copy.file, &copy.hash)) {
                continue;
            }
            out.push(PendingImageCopy {
                root: root.to_path_buf(),
                ..copy.clone()
            });
        }
        out
    }

    /// Every waiting copy an open sheet of `sheets` names, once, as it waits.
    pub(crate) fn image_copies_named_by(&self, sheets: &[PathBuf]) -> Vec<PendingImageCopy> {
        let mut taken: HashSet<(&str, &str)> = HashSet::new();
        let mut out: Vec<PendingImageCopy> = Vec::new();
        for engine in sheets.iter().filter_map(|path| self.engines.get(path)) {
            let named = named_images(engine.document());
            for copy in &self.image_copies {
                let key = (copy.file.as_str(), copy.hash.as_str());
                if named.contains(&key) && taken.insert(key) {
                    out.push(copy.clone());
                }
            }
        }
        out
    }

    /// Whether the open sheet at `path` names a picture owed to `root`: its
    /// copy waits, or the read of a pasted part's picture that may become one
    /// is still pending. Until it landed the sheet is unsaved work.
    pub(crate) fn owes_image_copy(&self, path: &Path, root: &Path) -> bool {
        if self.image_copies.is_empty() && self.pasted_pictures.is_empty() {
            return false;
        }
        let Some(engine) = self.engines.get(path) else {
            return false;
        };
        let named = named_images(engine.document());
        let copy_owed = (self.image_copies.iter()).any(|copy| {
            copy.root == root && named.contains(&(copy.file.as_str(), copy.hash.as_str()))
        });
        let read_pending = (self.pasted_pictures.iter()).any(|read| {
            read.root == root && named.contains(&(read.file.as_str(), read.hash.as_str()))
        });
        copy_owed || read_pending
    }

    /// A write of the sheet at `path` landed: it stays unsaved while it owes
    /// a picture to `root`, so the close and quit gates ask (#3249).
    pub(crate) fn keep_unsaved_while_copy_owed(&mut self, path: &Path, root: &Path) {
        if self.owes_image_copy(path, root) {
            self.mark_document_dirty_display_only(path);
        }
    }

    /// Keep `copy` waiting for the next save, once.
    pub(crate) fn owe_image_copy(&mut self, copy: PendingImageCopy) {
        let mut waiting = self.image_copies.iter();
        if !waiting.any(|c| c.writes(&copy.root, &copy.file, &copy.hash)) {
            self.image_copies.push(copy);
        }
    }

    /// Take the copy that landed off the waiting list.
    pub(crate) fn forget_image_copy(&mut self, landed: &PendingImageCopy) {
        self.image_copies
            .retain(|copy| !copy.writes(&landed.root, &landed.file, &landed.hash));
    }

    /// The open sheets whose images name `copy` in its root, sorted; the
    /// sheet being saved counts in the root its save writes into.
    pub(crate) fn sheets_naming(
        &self,
        saved: &SavedSheet<'_>,
        copy: &PendingImageCopy,
    ) -> Vec<PathBuf> {
        let key = (copy.file.as_str(), copy.hash.as_str());
        let in_root = |path: &Path| {
            if path == saved.source {
                saved.root == copy.root
            } else {
                self.image_root(path) == copy.root
            }
        };
        let mut paths: Vec<PathBuf> = (self.engines.iter())
            .filter(|(path, engine)| {
                named_images(engine.document()).contains(&key) && in_root(path)
            })
            .map(|(path, _)| path.clone())
            .collect();
        paths.sort();
        paths
    }

    /// `copy` is still owed: its bytes wait and the sheets that name it are
    /// dirty, so the quit and close prompts ask before they are lost.
    pub(crate) fn keep_image_copy_owed(&mut self, saved: &SavedSheet<'_>, copy: PendingImageCopy) {
        for path in self.sheets_naming(saved, &copy) {
            self.mark_document_dirty(&path);
        }
        self.owe_image_copy(copy);
    }

    /// `copy` went to the free path `to` and the images of `sheets` follow
    /// it. A sheet a Save As takes into another folder names `to` too, and
    /// stays in its own folder should the write fail: what it owes there.
    pub(crate) fn copy_owed_at_source(
        &self,
        saved: &SavedSheet<'_>,
        sheets: &[PathBuf],
        copy: &PendingImageCopy,
        to: &str,
    ) -> Option<PendingImageCopy> {
        let root = self.image_root(saved.source);
        let is_followed = sheets.iter().any(|path| path == saved.source);
        (is_followed && root != copy.root).then(|| PendingImageCopy {
            root,
            file: to.to_string(),
            ..copy.clone()
        })
    }

    /// A save of `source` to `target` landed `copy` at `file` of its root.
    /// That of a Save As is kept until the write lands, so it is owed again
    /// should the project not list the target then (#3275).
    pub(crate) fn note_save_as_landed(
        &mut self,
        source: &Path,
        target: &Path,
        copy: &PendingImageCopy,
        file: &str,
    ) {
        if source != target {
            let landed = PendingImageCopy {
                file: file.to_string(),
                ..copy.clone()
            };
            self.keep_save_as_landed_copy(target.to_path_buf(), landed);
        }
    }

    /// A Save As landed and its sheet's pictures belong to `root`: each of
    /// its copies that went to another root is owed there again.
    pub(crate) fn owe_landed_copies_at(&mut self, landed: Vec<PendingImageCopy>, root: &Path) {
        for copy in landed {
            if copy.root != root {
                self.owe_image_copy(PendingImageCopy {
                    root: root.to_path_buf(),
                    ..copy
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "owed_pictures_tests.rs"]
mod tests;
