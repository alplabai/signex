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

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use sha2::{Digest, Sha256};
use signex_i18n::{Translatable, ids};
use signex_types::font::BUNDLED_DEFAULT_FAMILY;
use signex_types::project::{
    MAX_PROJECT_FONT_BYTES, MAX_PROJECT_FONT_FILES, MAX_PROJECT_FONT_TOTAL_BYTES,
    ProjectFontFamily, is_project_font_asset_path,
};

use crate::app::state::untrusted_file::read_regular_file;
use crate::fonts::catalog::FontCatalog;
use crate::fonts::project_fonts::LoadedContent;

use super::collection;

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
    /// Listed paths that could not be read: gone, not a regular file, too
    /// large, or not a path this build reads.
    pub missing: Vec<String>,
    /// Files refused now or by an earlier read; never loaded.
    pub refused: Vec<String>,
    /// The files refused by this read, for the Messages lines.
    pub warnings: Vec<RefusedFont>,
    /// Per accepted or kept path, the family names the file contains: only
    /// these can be registered for it.
    pub names: HashMap<String, Vec<String>>,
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
    pub max_files: usize,
    pub max_total_bytes: u64,
}

fn never_held(_: &str, _: Option<&str>) -> bool {
    false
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
            max_files: MAX_PROJECT_FONT_FILES,
            max_total_bytes: MAX_PROJECT_FONT_TOTAL_BYTES,
        }
    }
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

/// The family names the font database registers, per face of `bytes`: the
/// same `fontdb` parse the font system uses, every name record of every
/// platform and language, not one name per face. No face at all means the
/// bytes are not a font. Each face comes with its index in the file.
pub(super) fn registered_faces(bytes: &[u8]) -> Vec<(usize, Vec<String>)> {
    let mut db = fontdb::Database::new();
    db.load_font_data(bytes.to_vec());
    db.faces()
        .map(|face| {
            let names = face.families.iter().map(|(name, _)| name.clone());
            (face.index as usize, names.collect())
        })
        .collect()
}

/// Whether `path` is a collection already in the font system that lacks a
/// face for a family the project lists: another project loaded it for other
/// families, so it is read again and the missing faces are loaded (#3453).
fn lacks_listed_face(path: &str, listed: &[&str], content: &LoadedContent) -> bool {
    collection::is_collection_path(path)
        && listed
            .iter()
            .any(|family| !content.families.iter().any(|name| is_listed(&[*family], name)))
}

fn is_listed(listed: &[&str], family: &str) -> bool {
    listed
        .iter()
        .any(|name| name.trim().eq_ignore_ascii_case(family.trim()))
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

/// Whether one face's names include a family the project lists.
fn names_listed(face: &[String], listed: &[&str]) -> bool {
    face.iter().any(|name| is_listed(listed, name))
}

/// The names registered for a file: those of its faces that name a family
/// the project lists for it, each once, sorted. A collection's other faces
/// are skipped, so no family resolves from a file it was not listed under.
fn listed_face_names(faces: Vec<Vec<String>>, listed: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = (faces.into_iter())
        .filter(|face| names_listed(face, listed))
        .flatten()
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Whether the file name of `path` is the SHA-256 of `bytes`.
fn is_named_by_hash(path: &str, bytes: &[u8]) -> bool {
    let stem = path
        .rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(stem, _)| stem);
    stem.is_some_and(|stem| stem.eq_ignore_ascii_case(&format!("{:x}", Sha256::digest(bytes))))
}

/// Read the listed files under `project_dir`. Blocking. A path that is not a
/// font file of `assets/fonts/` is never opened. A file already in the font
/// system is only checked to still be there, and counts toward the caps. A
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
            .filter(|content| !lacks_listed_face(&path, &families_listing(plan.fonts, &path), content))
        {
            if !std::fs::metadata(&target).is_ok_and(|meta| meta.is_file()) {
                read.missing.push(path);
                continue;
            }
            let listed = families_listing(plan.fonts, &path);
            if !content.families.iter().any(|name| is_listed(&listed, name)) {
                let why = Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_WRONG_FAMILY).arg(
                    "found",
                    content.families.first().cloned().unwrap_or_default(),
                );
                read.refused.push(path.clone());
                read.warnings.push(RefusedFont { path, why });
                continue;
            }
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
            total = total.saturating_add(content.bytes);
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
            let Ok(bytes) = read_regular_file(&target, MAX_PROJECT_FONT_BYTES) else {
                read.missing.push(path);
                continue;
            };
            // What was read is spent, accepted or not.
            count += 1;
            total = total.saturating_add(bytes.len() as u64);
            let indexed = registered_faces(&bytes);
            let faces: Vec<Vec<String>> = indexed.iter().map(|(_, names)| names.clone()).collect();
            let listed = families_listing(plan.fonts, &path);
            // A collection some project loaded for other families: the
            // faces already in the font system are not loaded again, and
            // the same file under the same name is not shadowing.
            let prior = (plan.loaded)(&path);
            let content = prior.is_some().then_some(path.as_str());
            // Only the faces the project lists reach the font system, so
            // only their names are judged (#3453).
            let judged: Vec<Vec<String>> = (faces.iter())
                .filter(|face| names_listed(face, &listed))
                .cloned()
                .collect();
            let why = if is_named_by_hash(&path, &bytes) {
                let judged = if judged.is_empty() { &faces } else { &judged };
                judge(judged, &listed, &|name| {
                    is_reserved(name) || (plan.held_elsewhere)(name, content)
                })
            } else {
                Some(Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_NOT_HASHED))
            };
            let file_bytes = bytes.len() as u64;
            let loaded_names = prior.map(|prior| prior.families).unwrap_or_default();
            let cut = match why {
                Some(_) => None,
                None => collection::faces_to_load(
                    bytes,
                    &indexed,
                    &|names| names_listed(names, &listed),
                    &loaded_names,
                ),
            };
            match (why, cut) {
                (Some(why), _) => {
                    read.refused.push(path.clone());
                    read.warnings.push(RefusedFont { path, why });
                }
                (None, None) => {
                    let why = Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_UNREADABLE);
                    read.refused.push(path.clone());
                    read.warnings.push(RefusedFont { path, why });
                }
                (None, Some(cut)) => {
                    let families = listed_face_names(faces, &listed);
                    warn_absent_families(&mut read, &path, &listed, &families);
                    read.names.insert(path.clone(), families);
                    if cut.is_empty() {
                        read.kept.push(path);
                    }
                    for face in cut {
                        read.files.push(ReadFontFile {
                            path: path.clone(),
                            bytes: Arc::new(face.bytes),
                            families: face.families,
                            file_bytes,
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
}
