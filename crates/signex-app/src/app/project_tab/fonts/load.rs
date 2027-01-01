//! Loading the project's font files so its families draw and can be picked
//! (#3358). The files are read on a worker (`read_font_files`, blocking IO,
//! never in `update`); `update` then registers the family names
//! (`fonts::project_fonts`) and hands the bytes to iced's font system.
//! Which listed files are gone from disk comes back with the read, so the
//! tab can mark them without touching the disk in `view`.
//!
//! A project arrives from someone else and a face cannot be unloaded, so a
//! file is only accepted when
//! - it is named by the SHA-256 of its content (what Add font file... writes),
//!   so the process-wide record of loaded content cannot be poisoned,
//! - every family name the font database registers for it is not reserved (a
//!   bundled or installed family, or one another project registered), and
//!   a face names a family the project lists for the file (a collection
//!   registers only such faces, the others skipped, #3401 Q12),
//!
//! and a project loads at most [`MAX_PROJECT_FONT_FILES`] files and
//! [`MAX_PROJECT_FONT_TOTAL_BYTES`] bytes. A file read from disk counts
//! toward both whether it is accepted or not, and a file already in the font
//! system (`fonts::project_fonts::loaded_content`) counts again for each
//! project that lists it, so closing and reopening a project resets nothing.
//! The faces cut out of a collection count toward the byte cap on top of
//! the file, on the read that cuts them and on every later one that keeps
//! them.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use signex_i18n::{Translatable, ids};
use signex_types::font::BUNDLED_DEFAULT_FAMILY;
use signex_types::pcb_text_face::FaceRef;
use signex_types::project::{
    MAX_PROJECT_FONT_BYTES, MAX_PROJECT_FONT_FILES, MAX_PROJECT_FONT_TOTAL_BYTES,
    ProjectFontFamily, is_project_font_asset_path,
};

use crate::app::core::board_faces::{ListedRead, Listing};
use crate::app::state::untrusted_file::read_regular_file;
use crate::fonts::catalog::FontCatalog;
use crate::fonts::project_fonts::{LoadedContent, LoadedFace};

use super::collection::{
    self, lacks_listed_face, listed_cut_bytes, listed_face_names, names_listed, registered_families,
};

/// One font file read from the project's folder and accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadFontFile {
    /// Relative to the project folder, as the font list stores it.
    pub path: String,
    pub bytes: Arc<Vec<u8>>,
    /// Every family name the font database registers for it.
    pub families: Vec<String>,
    /// The size of the file on disk, the whole collection when `bytes` is
    /// one face of it: what counts toward the caps.
    pub file_bytes: u64,
    /// The face's index in the file; 0 for a file handed over whole.
    pub index: usize,
    /// The size of `bytes` when they were cut out of a collection, which
    /// counts toward the byte cap too; 0 for a file handed over whole.
    pub cut_bytes: u64,
}

impl ReadFontFile {
    /// What the process-wide record keeps once this face is in the font
    /// system: a later read keeps the file and charges what this one did.
    pub fn loaded_content(&self) -> LoadedContent {
        LoadedContent {
            bytes: self.file_bytes,
            families: self.families.clone(),
            faces: vec![LoadedFace {
                index: self.index,
                families: self.families.clone(),
                cut_bytes: self.cut_bytes,
            }],
        }
    }
}

/// A file this read refused, and why, for the Messages line.
#[derive(Debug, Clone)]
pub struct RefusedFont {
    pub path: String,
    pub why: Translatable,
}

/// What reading the listed font files found.
#[derive(Debug, Clone, Default)]
pub struct ProjectFontRead {
    /// Files read and accepted now: not loaded into the font system yet.
    pub files: Vec<ReadFontFile>,
    /// Files already in the font system and still on disk; not read again.
    pub kept: Vec<String>,
    /// Listed paths with no file to read: gone, not a regular file, or not a
    /// path this build reads. A file too large or unreadable is a warning.
    pub missing: Vec<String>,
    /// Files refused now or by an earlier read; never loaded.
    pub refused: Vec<String>,
    /// The files refused by this read, for the Messages lines.
    pub warnings: Vec<RefusedFont>,
    /// Per accepted or kept path, the family names the file contains: only
    /// these can be registered for it.
    pub names: HashMap<String, Vec<String>>,
    /// The faces board strings can be drawn in (#4383), per file read now:
    /// every file named by its hash, a file the fonts tab refuses for a
    /// reserved or held name too, since a board string draws from the
    /// project's own file (maintainer decision of 2026-12-28).
    pub(crate) board_faces: Vec<(String, Vec<pcb_geom::ProjectFace>)>,
    /// What a schematic export may embed of each face of `board_faces`
    /// (#4410), checked here, off the UI thread, by file and face.
    pub(crate) export_checks: Vec<(FaceRef, signex_output::FaceCheck)>,
    /// Files read now that give board strings no face (not named by their
    /// hash, or no font this build draws from): left out of the project's
    /// board listing, so it never borrows the faces another project's file
    /// under the same name gave.
    pub(crate) board_faceless: Vec<String>,
    /// The font list the read was started for (#4408): until a read of the
    /// project's list as it is now lands, its boards wait.
    pub(crate) read_for: crate::app::core::board_faces::ListedFonts,
}

impl ProjectFontRead {
    /// Every listed path that is on disk and loaded or about to be.
    pub fn loaded_paths(&self) -> HashSet<String> {
        self.files
            .iter()
            .map(|file| file.path.clone())
            .chain(self.kept.iter().cloned())
            .collect()
    }
}

/// What to read, and what is already decided.
pub(super) struct ReadPlan<'a> {
    pub fonts: &'a [ProjectFontFamily],
    /// Paths an earlier read of this tab refused: named by their hash, so
    /// the verdict holds and they are not read or warned about again.
    pub rejected: &'a HashSet<String>,
    /// The content already in the font system under a path (process-wide).
    pub loaded: &'a dyn Fn(&str) -> Option<LoadedContent>,
    /// Whether another open project registered a family (first argument)
    /// from different content than the file named by the second (`None`: a
    /// file not loaded yet).
    pub held_elsewhere: &'a dyn Fn(&str, Option<&str>) -> bool,
    /// Whether this project's own read already found the file under a path
    /// good for its board strings (#4383). A loaded path it did not is read
    /// again, so a file under another project's hash name is checked for
    /// this project too.
    pub board_verified: &'a dyn Fn(&str) -> bool,
    pub max_files: usize,
    pub max_total_bytes: u64,
}

fn never_held(_: &str, _: Option<&str>) -> bool {
    false
}

fn all_verified(_: &str) -> bool {
    true
}

impl<'a> ReadPlan<'a> {
    pub(super) fn new(
        fonts: &'a [ProjectFontFamily],
        rejected: &'a HashSet<String>,
        loaded: &'a dyn Fn(&str) -> Option<LoadedContent>,
    ) -> Self {
        Self {
            fonts,
            rejected,
            loaded,
            held_elsewhere: &never_held,
            board_verified: &all_verified,
            max_files: MAX_PROJECT_FONT_FILES,
            max_total_bytes: MAX_PROJECT_FONT_TOTAL_BYTES,
        }
    }
}

/// Per listed font file this read did not find gone, the families
/// (trimmed, lower case) the project lists it under and how this read saw
/// it: what the board faces need to tell which files board strings may
/// draw from (#4383).
pub(super) fn board_listing(fonts: &[ProjectFontFamily], read: &ProjectFontRead) -> Listing {
    (listed_paths(fonts).into_iter())
        .filter(|path| !read.missing.contains(path))
        .map(|path| {
            let listed = (families_listing(fonts, &path).into_iter())
                .map(pcb_geom::listed_family)
                .collect();
            // A file read in this pass is judged by that read, even when the
            // fonts tab also keeps it (a loaded file read again for this
            // project), so it is verified once and then trusted.
            let seen = if read.board_faces.iter().any(|(file, _)| *file == path) {
                ListedRead::Verified
            } else if read.board_faceless.contains(&path) {
                ListedRead::Faceless
            } else if read.kept.contains(&path) {
                ListedRead::Kept
            } else {
                ListedRead::Unread
            };
            (path, (listed, seen))
        })
        .collect()
}

/// Every file the list names, each once, in list order.
pub(super) fn listed_paths(fonts: &[ProjectFontFamily]) -> Vec<String> {
    let mut seen = HashSet::new();
    fonts
        .iter()
        .flat_map(|family| family.files.iter())
        .filter(|file| seen.insert(file.path.clone()))
        .map(|file| file.path.clone())
        .collect()
}

/// Whether a project font may not take `family`: it is the bundled default or
/// a family the machine has.
pub(super) fn is_reserved_family(catalog: &FontCatalog, family: &str) -> bool {
    family.trim().eq_ignore_ascii_case(BUNDLED_DEFAULT_FAMILY) || catalog.has(family)
}

/// The families the list gives `path`.
fn families_listing<'a>(fonts: &'a [ProjectFontFamily], path: &str) -> Vec<&'a str> {
    fonts
        .iter()
        .filter(|family| family.files.iter().any(|file| file.path == path))
        .map(|family| family.family.as_str())
        .collect()
}

/// Why a font whose faces register `faces` may not load for a file the
/// project lists under `listed`, if it may not. Any reserved name refuses it,
/// wherever in the name table it sits, in every face. At least one face must
/// name a family the project lists (a face may carry a style-qualified name
/// besides its family): a single-face file must name one, and a collection
/// listed under some of its families loads for those faces only, the others
/// skipped ([`listed_face_names`]; Caner, 2026-12-02, #3401 Q12).
fn judge(
    faces: &[Vec<String>],
    listed: &[&str],
    is_reserved: &dyn Fn(&str) -> bool,
) -> Option<Translatable> {
    if faces.is_empty() {
        return Some(Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_UNREADABLE));
    }
    if let Some(name) = faces.iter().flatten().find(|name| is_reserved(name)) {
        return Some(
            Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_RESERVED)
                .arg("family", name.trim().to_string()),
        );
    }
    if faces.iter().any(|face| names_listed(face, listed)) {
        return None;
    }
    Some(
        Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_WRONG_FAMILY)
            .arg("found", faces[0].first().cloned().unwrap_or_default()),
    )
}

/// Why a file whose family name records go past the bounds is refused: the
/// font system would register names the read never saw (#4393).
fn names_cut_refusal() -> Translatable {
    Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_NAMES_CUT)
        .arg("names", pcb_geom::MAX_FAMILY_NAMES)
        .arg("records", pcb_geom::MAX_NAME_RECORDS)
        .arg("bytes", pcb_geom::MAX_NAME_RECORD_BYTES)
}

/// Whether the file name of `path` is the SHA-256 of `bytes`.
fn is_named_by_hash(path: &str, bytes: &[u8]) -> bool {
    signex_types::project::is_named_by_content_hash(path, bytes)
}

/// Read the listed files under `project_dir`. Blocking. A path that is not a
/// font file of `assets/fonts/` is never opened. A file already in the font
/// system, and already found good for this project's board strings, is only
/// checked to still be there, and counts toward the caps. A
/// new file is accepted only when [`judge`] passes and it is named by its
/// hash, and only while the file and byte caps hold; the first file past a
/// cap is named once and reading new files stops.
pub(super) fn read_font_files(
    project_dir: &Path,
    plan: &ReadPlan<'_>,
    is_reserved: &dyn Fn(&str) -> bool,
) -> ProjectFontRead {
    let mut read = ProjectFontRead::default();
    let mut count = 0_usize;
    let mut total = 0_u64;
    let mut capped = false;
    for path in listed_paths(plan.fonts) {
        let target = project_dir.join(&path);
        if !is_project_font_asset_path(&path) {
            read.missing.push(path);
        } else if plan.rejected.contains(&path) {
            read.refused.push(path);
        } else if let Some(content) = (plan.loaded)(&path)
            .filter(|content| !lacks_listed_face(&families_listing(plan.fonts, &path), content))
            .filter(|_| (plan.board_verified)(&path))
        {
            if !std::fs::metadata(&target).is_ok_and(|meta| meta.is_file()) {
                read.missing.push(path);
                continue;
            }
            // Every listed family is in the content (a file lacking one is
            // read again below), so only the names are checked here.
            let listed = families_listing(plan.fonts, &path);
            // The content passed this when it was loaded, but another project
            // may hold one of its names now from different content. The same
            // file under the same name in two projects is fine.
            if let Some(name) = content
                .families
                .iter()
                .find(|name| is_reserved(name) || (plan.held_elsewhere)(name, Some(&path)))
            {
                let why = Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_RESERVED)
                    .arg("family", name.trim().to_string());
                read.refused.push(path.clone());
                read.warnings.push(RefusedFont { path, why });
                continue;
            }
            count += 1;
            // The same charge as the read that loaded it: the file, plus the
            // listed faces cut out of it.
            total = (total.saturating_add(content.bytes))
                .saturating_add(listed_cut_bytes(&content.faces, &listed));
            warn_absent_families(&mut read, &path, &listed, &content.families);
            read.names.insert(path.clone(), content.families);
            read.kept.push(path);
        } else if !capped {
            let size = match std::fs::metadata(&target) {
                Ok(meta) if meta.is_file() => meta.len(),
                _ => {
                    read.missing.push(path);
                    continue;
                }
            };
            let over = if count >= plan.max_files {
                Some(
                    Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_TOO_MANY)
                        .arg("max", plan.max_files),
                )
            } else if total.saturating_add(size) > plan.max_total_bytes {
                Some(
                    Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_TOO_BIG)
                        .arg("mib", plan.max_total_bytes / (1024 * 1024)),
                )
            } else {
                None
            };
            if let Some(why) = over {
                capped = true;
                read.warnings.push(RefusedFont { path, why });
                continue;
            }
            // Over the cap: refused for good, not missing.
            if size > MAX_PROJECT_FONT_BYTES {
                let why = Translatable::new(ids::PROJECT_FONTS_TOO_LARGE)
                    .arg("file", path.clone())
                    .arg("mib", MAX_PROJECT_FONT_BYTES / (1024 * 1024));
                read.refused.push(path.clone());
                read.warnings.push(RefusedFont { path, why });
                continue;
            }
            let Ok(bytes) = read_regular_file(&target, MAX_PROJECT_FONT_BYTES) else {
                // Listed, a regular file a moment ago, and not readable now:
                // say so, once per read, instead of calling it missing.
                let why = Translatable::new(ids::PROJECT_FONTS_UNREAD).arg("file", path.clone());
                read.warnings.push(RefusedFont { path, why });
                continue;
            };
            // What was read is spent, accepted or not.
            count += 1;
            total = total.saturating_add(bytes.len() as u64);
            // A name walk that met a bound refuses the file below (#4393).
            let (faces, names_cut) = match registered_families(&bytes) {
                Ok(faces) => (faces, false),
                Err(pcb_geom::NamesCut) => (Vec::new(), true),
            };
            // Board strings read the whole file, each face at its index,
            // whatever the fonts tab decides for it below (#4383).
            let board = pcb_geom::project_faces(&path, Arc::new(bytes.clone()));
            if board.is_empty() {
                read.board_faceless.push(path.clone());
            } else {
                let check = |face: &pcb_geom::ProjectFace| {
                    let id = face.face.id().clone();
                    (id, signex_output::check_export_face(&face.face))
                };
                read.export_checks.extend(board.iter().map(check));
                read.board_faces.push((path.clone(), board));
            }
            let names: Vec<Vec<String>> = faces.iter().map(|(_, names)| names.clone()).collect();
            let listed = families_listing(plan.fonts, &path);
            // A collection some project loaded for other families: the
            // faces already in the font system are not loaded again, and
            // the same file under the same name is not shadowing.
            let prior = (plan.loaded)(&path);
            let content = prior.is_some().then_some(path.as_str());
            // Only the faces the project lists reach the font system, so
            // only their names are judged (#3453).
            let judged: Vec<Vec<String>> = (names.iter())
                .filter(|face| names_listed(face, &listed))
                .cloned()
                .collect();
            let why = if !is_named_by_hash(&path, &bytes) {
                Some(Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_NOT_HASHED))
            } else if names_cut {
                Some(names_cut_refusal())
            } else {
                let judged = if judged.is_empty() { &names } else { &judged };
                judge(judged, &listed, &|name| {
                    is_reserved(name) || (plan.held_elsewhere)(name, content)
                })
            };
            let file_bytes = bytes.len() as u64;
            let prior_faces = prior.map(|prior| prior.faces).unwrap_or_default();
            let loaded_faces: Vec<usize> = prior_faces.iter().map(|face| face.index).collect();
            // The faces cut from a collection count toward the byte budget
            // as well as the file they came from: those cut now, and the
            // listed ones an earlier read cut (as the kept path charges).
            let is_cut = collection::is_collection(&bytes);
            let prior_cut = listed_cut_bytes(&prior_faces, &listed);
            let cut = match why {
                Some(_) => Ok(Vec::new()),
                None => collection::faces_to_load(
                    bytes,
                    &faces,
                    &|names| names_listed(names, &listed),
                    &loaded_faces,
                    (plan.max_total_bytes.saturating_sub(total)).saturating_sub(prior_cut),
                ),
            };
            match (why, cut) {
                (Some(why), _) => {
                    read.refused.push(path.clone());
                    read.warnings.push(RefusedFont { path, why });
                }
                (None, Err(refusal)) => {
                    let why = refusal.why(plan.max_total_bytes);
                    read.refused.push(path.clone());
                    read.warnings.push(RefusedFont { path, why });
                }
                (None, Ok(cut)) => {
                    total = total.saturating_add(prior_cut);
                    let families = listed_face_names(names, &listed);
                    warn_absent_families(&mut read, &path, &listed, &families);
                    read.names.insert(path.clone(), families);
                    if cut.is_empty() {
                        read.kept.push(path.clone());
                    }
                    for face in cut {
                        let cut_bytes = if is_cut { face.bytes.len() as u64 } else { 0 };
                        total = total.saturating_add(cut_bytes);
                        read.files.push(ReadFontFile {
                            path: path.clone(),
                            bytes: Arc::new(face.bytes),
                            families: face.families,
                            file_bytes,
                            index: face.index,
                            cut_bytes,
                        });
                    }
                }
            }
        }
    }
    read
}

/// A Messages warning for each family the project lists for `path` that the
/// file does not contain: it is not registered for that file.
fn warn_absent_families(read: &mut ProjectFontRead, path: &str, listed: &[&str], names: &[String]) {
    for family in listed {
        if !names
            .iter()
            .any(|name| name.trim().eq_ignore_ascii_case(family.trim()))
        {
            read.warnings.push(RefusedFont {
                path: path.to_string(),
                why: Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_FAMILY_ABSENT)
                    .arg("family", (*family).to_string()),
            });
        }
    }
}

/// The listed families with at least one accepted file on disk that really
/// contains that family name: the ones that can draw. A listed name the file
/// does not hold is left out. Each once, as the list spells it.
#[cfg(test)]
pub(super) fn present_families(fonts: &[ProjectFontFamily], read: &ProjectFontRead) -> Vec<String> {
    present_sources(fonts, read)
        .into_iter()
        .map(|(family, _)| family)
        .collect()
}

/// [`present_families`], each with the accepted files it is registered from.
pub(super) fn present_sources(
    fonts: &[ProjectFontFamily],
    read: &ProjectFontRead,
) -> Vec<(String, Vec<String>)> {
    let present = read.loaded_paths();
    let holds = |path: &str, family: &str| {
        read.names.get(path).is_some_and(|names| {
            names
                .iter()
                .any(|name| name.trim().eq_ignore_ascii_case(family.trim()))
        })
    };
    fonts
        .iter()
        .filter_map(|family| {
            let files: Vec<String> = family
                .files
                .iter()
                .filter(|file| present.contains(&file.path) && holds(&file.path, &family.family))
                .map(|file| file.path.clone())
                .collect();
            (!files.is_empty()).then(|| (family.family.clone(), files))
        })
        .collect()
}

/// Whether the family has a listed file that is gone from disk.
pub(super) fn family_file_missing(family: &ProjectFontFamily, missing: &[String]) -> bool {
    family.files.iter().any(|file| missing.contains(&file.path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use signex_i18n::RenderTranslatable;
    use signex_types::project::{FontEmbedding, ProjectFontFile};

    const ROBOTO: &[u8] = include_bytes!("../../../../assets/fonts/Roboto-Regular.ttf");

    fn family(name: &str, paths: &[String]) -> ProjectFontFamily {
        ProjectFontFamily {
            family: name.into(),
            files: paths
                .iter()
                .map(|path| ProjectFontFile {
                    path: path.clone(),
                    style: String::new(),
                    embedding: FontEmbedding::Installable,
                    unknown: Default::default(),
                })
                .collect(),
            license: None,
            unknown: Default::default(),
        }
    }

    fn nothing_reserved(_: &str) -> bool {
        false
    }

    fn nothing_loaded(_: &str) -> Option<LoadedContent> {
        None
    }

    /// Roboto plus `n` trailing bytes: still a font, a different file.
    fn variant(n: usize) -> Vec<u8> {
        let mut bytes = ROBOTO.to_vec();
        bytes.extend(std::iter::repeat_n(0, n));
        bytes
    }

    /// The path a font with these bytes is listed under.
    fn hashed(bytes: &[u8]) -> String {
        format!("assets/fonts/{:x}.ttf", Sha256::digest(bytes))
    }

    /// A project folder holding each of `contents` under its hash name, and
    /// the paths.
    fn folder_with(contents: &[Vec<u8>]) -> (tempfile::TempDir, Vec<String>) {
        let dir = tempfile::tempdir().expect("a folder");
        std::fs::create_dir_all(dir.path().join("assets/fonts")).expect("fonts folder");
        let paths: Vec<String> = contents.iter().map(|bytes| hashed(bytes)).collect();
        for (path, bytes) in paths.iter().zip(contents) {
            std::fs::write(dir.path().join(path), bytes).expect("a font");
        }
        (dir, paths)
    }

    fn read_with(
        dir: &Path,
        fonts: &[ProjectFontFamily],
        max_files: usize,
        max_total_bytes: u64,
        is_reserved: &dyn Fn(&str) -> bool,
    ) -> ProjectFontRead {
        let none = HashSet::new();
        let plan = ReadPlan {
            max_files,
            max_total_bytes,
            ..ReadPlan::new(fonts, &none, &nothing_loaded)
        };
        read_font_files(dir, &plan, is_reserved)
    }

    #[test]
    fn a_file_listed_under_two_families_is_read_once() {
        let one = "assets/fonts/one.ttf".to_string();
        let two = "assets/fonts/two.ttf".to_string();
        let fonts = [
            family("A", &[one.clone(), two.clone()]),
            family("B", std::slice::from_ref(&one)),
        ];
        assert_eq!(listed_paths(&fonts), [one, two]);
    }

    #[test]
    fn reading_keeps_the_present_files_and_names_the_gone_and_unsafe_ones() {
        let (dir, paths) = folder_with(&[variant(1), variant(2)]);
        std::fs::write(dir.path().join("secret.ttf"), b"secret").expect("a file");
        let gone = hashed(b"gone");
        let fonts = [family(
            "Roboto",
            &[
                paths[0].clone(),
                paths[1].clone(),
                gone.clone(),
                "../secret.ttf".to_string(),
            ],
        )];
        // The second file is already in the font system.
        let second = paths[1].clone();
        let loaded = move |path: &str| {
            (path == second).then(|| LoadedContent {
                bytes: 5,
                families: vec!["Roboto".into()],
                faces: Vec::new(),
            })
        };
        let none = HashSet::new();
        let plan = ReadPlan::new(&fonts, &none, &loaded);
        let read = read_font_files(dir.path(), &plan, &nothing_reserved);

        assert_eq!(read.files.len(), 1);
        assert_eq!(read.files[0].path, paths[0]);
        assert_eq!(*read.files[0].bytes, variant(1));
        assert!(read.files[0].families.contains(&"Roboto".to_string()));
        assert_eq!(read.kept, [paths[1].clone()], "not read twice");
        assert_eq!(read.missing, [gone, "../secret.ttf".to_string()]);
        assert!(read.warnings.is_empty());
    }

    /// A project font may not take the name of a bundled or installed
    /// family: faces cannot be unloaded, so it would restyle every project.
    #[test]
    fn a_face_named_like_a_bundled_or_installed_family_is_refused_with_a_warning() {
        let (dir, paths) = folder_with(&[variant(0)]);
        let fonts = [family("Roboto", &paths)];
        let read = read_with(dir.path(), &fonts, 64, u64::MAX, &|name| name == "Roboto");

        assert!(read.files.is_empty(), "nothing reaches the font system");
        assert_eq!(read.refused, paths);
        assert_eq!(read.warnings.len(), 1);
        assert_eq!(read.warnings[0].path, paths[0]);
        let why = read.warnings[0].why.render_en_us();
        assert!(why.contains("bundled or installed"), "{why}");
        assert!(present_families(&fonts, &read).is_empty());
    }

    /// The font database registers every name record, not one per face: a
    /// reserved name in a secondary record refuses the file even when the
    /// first name is the listed, harmless one.
    #[test]
    fn a_reserved_name_in_a_secondary_record_refuses_the_file() {
        let reserved = |name: &str| name.eq_ignore_ascii_case("Iosevka");
        let faces = [vec!["Robotz".to_string(), "Iosevka".to_string()]];
        let why = judge(&faces, &["Robotz"], &reserved).expect("refused");
        let words = why.render_en_us();
        assert!(
            words.contains("Iosevka") && words.contains("bundled or installed"),
            "{words}"
        );

        let second_face = [
            vec!["Robotz".to_string()],
            vec!["Other".into(), "Iosevka".into()],
        ];
        assert!(judge(&second_face, &["Robotz", "Other"], &reserved).is_some());
        assert!(judge(&faces[..1], &["Robotz"], &nothing_reserved).is_none());
    }

    #[test]
    fn each_face_must_name_a_listed_family_but_may_carry_a_style_qualified_name() {
        let listed = ["Foo"];
        let semibold = [vec!["Foo Semibold".to_string(), "Foo".to_string()]];
        assert!(judge(&semibold, &listed, &nothing_reserved).is_none());
        // Caner (2026-12-02), #3401 Q12: a collection listed under one of its
        // families loads for that family's faces, the others skipped (was:
        // refused, naming Bar); a single face of an unlisted family is
        // still refused.
        let collection = [vec!["Foo".to_string()], vec!["Bar".to_string()]];
        assert!(judge(&collection, &listed, &nothing_reserved).is_none());
        assert_eq!(
            listed_face_names(collection.to_vec(), &listed),
            ["Foo"],
            "Bar is not registered from it"
        );
        let stranger = [vec!["Bar".to_string()]];
        let why = judge(&stranger, &listed, &nothing_reserved).expect("refused");
        assert!(why.render_en_us().contains("Bar"));
        let unlisted_collection = [vec!["Bar".to_string()], vec!["Baz".to_string()]];
        assert!(judge(&unlisted_collection, &listed, &nothing_reserved).is_some());
        assert!(judge(&[], &listed, &nothing_reserved).is_some(), "no face");
    }

    #[test]
    fn the_bundled_default_and_the_machines_families_are_reserved() {
        let catalog = FontCatalog::from_families(["Fira Mono"]);
        assert!(is_reserved_family(&catalog, "iosevka"));
        assert!(is_reserved_family(&catalog, " Iosevka "));
        assert!(is_reserved_family(&catalog, "fira mono"));
        assert!(is_reserved_family(&catalog, "Roboto"));
        assert!(!is_reserved_family(&catalog, "Project Slab"));
    }

    #[test]
    fn a_face_whose_family_the_project_does_not_list_for_it_is_refused() {
        let (dir, paths) = folder_with(&[variant(0)]);
        let fonts = [family("Some Other Family", &paths)];
        let read = read_with(dir.path(), &fonts, 64, u64::MAX, &nothing_reserved);

        assert!(read.files.is_empty());
        assert_eq!(read.refused, paths);
        let why = read.warnings[0].why.render_en_us();
        assert!(why.contains("Roboto"), "{why}");
        assert!(why.contains("not a family the project lists"), "{why}");
    }

    #[test]
    fn a_file_that_is_not_a_font_is_refused_not_loaded() {
        let (dir, paths) = folder_with(&[b"not a font".to_vec()]);
        let fonts = [family("Roboto", &paths)];
        let read = read_with(dir.path(), &fonts, 64, u64::MAX, &nothing_reserved);
        assert!(read.files.is_empty());
        assert_eq!(read.refused, paths);
    }

    #[test]
    fn a_font_not_named_by_its_hash_is_refused() {
        let (dir, _) = folder_with(&[]);
        std::fs::write(dir.path().join("assets/fonts/house.ttf"), ROBOTO).expect("a font");
        let fonts = [family("Roboto", &["assets/fonts/house.ttf".to_string()])];
        let read = read_with(dir.path(), &fonts, 64, u64::MAX, &nothing_reserved);
        assert!(read.files.is_empty());
        let why = read.warnings[0].why.render_en_us();
        assert!(why.contains("SHA-256"), "{why}");
    }

    #[test]
    fn the_file_cap_stops_new_files_and_warns_once() {
        let (dir, paths) = folder_with(&[variant(1), variant(2), variant(3), variant(4)]);
        let fonts = [family("Roboto", &paths)];
        let read = read_with(dir.path(), &fonts, 2, u64::MAX, &nothing_reserved);

        assert_eq!(read.files.len(), 2);
        assert_eq!(read.warnings.len(), 1, "one warning, then reading stops");
        assert_eq!(read.warnings[0].path, paths[2]);
        let why = read.warnings[0].why.render_en_us();
        assert!(why.contains("at most 2 font files"), "{why}");
    }

    #[test]
    fn the_byte_cap_stops_new_files_before_they_are_read() {
        let (dir, paths) = folder_with(&[variant(1), variant(2)]);
        let fonts = [family("Roboto", &paths)];
        let one_and_a_bit = ROBOTO.len() as u64 + 8;
        let read = read_with(dir.path(), &fonts, 64, one_and_a_bit, &nothing_reserved);

        assert_eq!(read.files.len(), 1);
        assert_eq!(read.warnings.len(), 1);
        assert_eq!(read.warnings[0].path, paths[1]);
        assert!(read.warnings[0].why.render_en_us().contains("MiB"));
    }

    /// Content already in the font system counts for every project that
    /// lists it, so closing and reopening a project (a fresh tab, nothing
    /// remembered but the process-wide record) cannot get past the caps.
    #[test]
    fn already_loaded_content_is_not_read_again_and_still_counts_toward_the_caps() {
        let (dir, paths) = folder_with(&[variant(1), variant(2), variant(3)]);
        let fonts = [family("Roboto", &paths)];
        let first = paths[0].clone();
        let loaded = move |path: &str| {
            (path == first).then(|| LoadedContent {
                bytes: 10,
                families: vec!["Roboto".into()],
                faces: Vec::new(),
            })
        };
        let none = HashSet::new();
        let plan = ReadPlan {
            max_files: 2,
            ..ReadPlan::new(&fonts, &none, &loaded)
        };
        let read = read_font_files(dir.path(), &plan, &nothing_reserved);

        assert_eq!(read.kept, [paths[0].clone()]);
        assert_eq!(read.files.len(), 1, "one slot was already taken");
        assert_eq!(read.warnings.len(), 1);
        assert_eq!(read.warnings[0].path, paths[2]);
    }

    #[test]
    fn a_family_draws_while_any_file_is_on_disk_and_is_marked_when_one_is_gone() {
        let a = "assets/fonts/a.ttf".to_string();
        let b = "assets/fonts/b.ttf".to_string();
        let c = "assets/fonts/c.ttf".to_string();
        let fonts = [
            family("Both", &[a.clone(), b.clone()]),
            family("None", std::slice::from_ref(&c)),
        ];
        let read = ProjectFontRead {
            kept: vec![a.clone()],
            missing: vec![b, c],
            names: HashMap::from([(a, vec!["Both".to_string()])]),
            ..Default::default()
        };
        assert_eq!(present_families(&fonts, &read), ["Both"]);
        assert!(family_file_missing(&fonts[0], &read.missing));
        assert!(family_file_missing(&fonts[1], &read.missing));
        assert!(!family_file_missing(&fonts[0], &[]));
    }

    /// Review #4383 round 3, T2: the board listing says how this read saw
    /// each file, so the board faces draw only from files the project's
    /// own read found good (a tampered hash-named file is faceless; a file
    /// not read now is unread).
    #[test]
    fn the_board_listing_says_how_each_file_was_read() {
        let (a, b, c) = (
            "assets/fonts/a.ttf".to_string(),
            "assets/fonts/b.ttf".to_string(),
            "assets/fonts/c.ttf".to_string(),
        );
        let d = "assets/fonts/d.ttf".to_string();
        let fonts = [family("All", &[a.clone(), b.clone(), c.clone(), d.clone()])];
        // d: read in this pass and kept by the fonts tab too.
        let read = ProjectFontRead {
            kept: vec![a.clone(), d.clone()],
            board_faceless: vec![b.clone()],
            board_faces: vec![(d.clone(), Vec::new())],
            ..Default::default()
        };
        let listing = board_listing(&fonts, &read);
        let seen = |path: &String| listing.get(path).map(|(_, read)| *read);
        assert_eq!(seen(&a), Some(ListedRead::Kept));
        assert_eq!(seen(&b), Some(ListedRead::Faceless));
        assert_eq!(seen(&c), Some(ListedRead::Unread));
        assert_eq!(
            seen(&d),
            Some(ListedRead::Verified),
            "this pass's read first"
        );
    }

    /// A project may list a family name its file does not contain (to take
    /// another project's or a machine's name); only names the font holds
    /// are registered, and the extra one is warned about.
    #[test]
    fn a_listed_family_the_file_does_not_contain_is_not_registered() {
        let (dir, paths) = folder_with(&[variant(0)]);
        let fonts = [family("Roboto", &paths), family("Extra Name", &paths)];
        let read = read_with(dir.path(), &fonts, 64, u64::MAX, &nothing_reserved);

        assert_eq!(read.files.len(), 1, "the file itself is fine");
        assert_eq!(present_families(&fonts, &read), ["Roboto"]);
        assert_eq!(read.warnings.len(), 1);
        let why = read.warnings[0].why.render_en_us();
        assert!(
            why.contains("Extra Name") && why.contains("not contain"),
            "{why}"
        );
    }

    /// Content already in the font system is checked again: another project
    /// may hold one of its names by now. Another project holding the name
    /// from DIFFERENT content refuses it; from the same file it is fine (a
    /// shared company font open in two projects).
    #[test]
    fn kept_content_is_refused_for_a_name_held_from_other_content_but_not_the_same_file() {
        let (dir, paths) = folder_with(&[variant(0)]);
        let fonts = [family("Roboto", &paths)];
        let first = paths[0].clone();
        let loaded = move |path: &str| {
            (path == first).then(|| LoadedContent {
                bytes: 10,
                families: vec!["Roboto".into()],
                faces: Vec::new(),
            })
        };
        let none = HashSet::new();

        // The first project registered "Roboto" from some other file.
        let other_file = |_: &str, _: Option<&str>| true;
        let plan = ReadPlan {
            held_elsewhere: &other_file,
            ..ReadPlan::new(&fonts, &none, &loaded)
        };
        let read = read_font_files(dir.path(), &plan, &nothing_reserved);
        assert!(read.kept.is_empty());
        assert_eq!(read.refused, paths);
        assert!(present_families(&fonts, &read).is_empty());
        let why = read.warnings[0].why.render_en_us();
        assert!(why.contains("bundled or installed"), "{why}");

        // It registered it from this very file: the glyphs are identical.
        let same_file = paths[0].clone();
        let held_from_same =
            move |_: &str, content: Option<&str>| content != Some(same_file.as_str());
        let plan = ReadPlan {
            held_elsewhere: &held_from_same,
            ..ReadPlan::new(&fonts, &none, &loaded)
        };
        let read = read_font_files(dir.path(), &plan, &nothing_reserved);
        assert_eq!(
            read.kept, paths,
            "the same file loads for the second project"
        );
        assert!(read.refused.is_empty());
        assert_eq!(present_families(&fonts, &read), ["Roboto"]);
    }

    /// A NEW file claiming a name another project holds is refused: it can
    /// only be different content.
    #[test]
    fn a_new_file_claiming_a_name_another_project_holds_is_refused() {
        let (dir, paths) = folder_with(&[variant(0)]);
        let fonts = [family("Roboto", &paths)];
        let none = HashSet::new();
        let held = |name: &str, content: Option<&str>| name == "Roboto" && content.is_none();
        let plan = ReadPlan {
            held_elsewhere: &held,
            ..ReadPlan::new(&fonts, &none, &nothing_loaded)
        };
        let read = read_font_files(dir.path(), &plan, &nothing_reserved);
        assert!(read.files.is_empty());
        assert_eq!(read.refused, paths);
    }

    /// Review #4383 round 4, U1, in the order it happens: project A loads
    /// the file first; project B lists the same hash name with other bytes.
    /// B's own file is read and checked (not trusted as loaded), so B's
    /// board strings draw in the stroke font while A's keep their face; a
    /// genuine copy in a third project still draws.
    #[test]
    fn a_loaded_name_is_checked_again_for_a_project_that_never_read_it() {
        use crate::app::core::board_faces::BoardFaces;
        let mut faces = BoardFaces::default();
        let read_into = |faces: &mut BoardFaces, dir: &Path, bytes: &[u8], loaded: bool| {
            std::fs::create_dir_all(dir.join("assets/fonts")).expect("fonts folder");
            let path = hashed(ROBOTO);
            std::fs::write(dir.join(&path), bytes).expect("a font");
            let fonts = [family("Roboto", std::slice::from_ref(&path))];
            let content = move |_: &str| {
                loaded.then(|| LoadedContent {
                    bytes: ROBOTO.len() as u64,
                    families: vec!["Roboto".into()],
                    faces: Vec::new(),
                })
            };
            let verified = faces.verified_files(dir);
            let verified_here = |path: &str| verified.contains(path);
            let none = HashSet::new();
            let plan = ReadPlan {
                board_verified: &verified_here,
                ..ReadPlan::new(&fonts, &none, &content)
            };
            let read = read_font_files(dir, &plan, &nothing_reserved);
            faces.keep_read(dir, &read.board_faces, board_listing(&fonts, &read));
        };
        let root = tempfile::tempdir().expect("a folder");
        let (a, b, c) = (
            root.path().join("a"),
            root.path().join("b"),
            root.path().join("c"),
        );
        read_into(&mut faces, &a, ROBOTO, false);
        read_into(&mut faces, &b, &variant(1), true);
        read_into(&mut faces, &c, ROBOTO, true);
        let wanted = pcb_geom::FaceWanted {
            family: "roboto".into(),
            bold: false,
            italic: false,
        };
        let draws = |dir: &Path| {
            matches!(
                faces.lookup(Some(dir), &wanted),
                pcb_geom::FaceLookup::Ready(_)
            )
        };
        assert!(draws(&a), "the project that loaded it");
        assert!(!draws(&b), "a tampered file under the loaded name");
        assert!(draws(&c), "a genuine copy under the loaded name");
        // The genuine copy read in that pass is verified, though the fonts
        // tab keeps it, so its next read trusts it instead of reading again.
        let path = hashed(ROBOTO);
        assert!(faces.verified_files(&a).contains(&path));
        assert!(faces.verified_files(&c).contains(&path));
        assert!(!faces.verified_files(&b).contains(&path));
    }
}
