//! Loading the project's font files so its families draw and can be picked
//! (#3358). The files are read on a worker (`read_font_files`, blocking IO,
//! never in `update`); `update` then registers the family names
//! (`fonts::project_fonts`) and hands the bytes to iced's font system.
//! Which listed files are gone from disk comes back with the read, so the
//! tab can mark them without touching the disk in `view`.
//!
//! A project arrives from someone else and a face cannot be unloaded, so a
//! file is only accepted when the family its font names is one the project
//! lists for that file and is not a bundled or installed family (else a
//! project could change how text draws in every other project), and a
//! project loads at most [`MAX_PROJECT_FONT_FILES`] files and
//! [`MAX_PROJECT_FONT_TOTAL_BYTES`] bytes.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use signex_i18n::{Translatable, ids};
use signex_output::font_file::inspect_font_file;
use signex_types::font::BUNDLED_DEFAULT_FAMILY;
use signex_types::project::{
    MAX_PROJECT_FONT_BYTES, MAX_PROJECT_FONT_FILES, MAX_PROJECT_FONT_TOTAL_BYTES,
    ProjectFontFamily, is_project_font_asset_path,
};

use crate::app::state::untrusted_file::read_regular_file;
use crate::fonts::catalog::FontCatalog;

/// One font file read from the project's folder and accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadFontFile {
    /// Relative to the project folder, as the font list stores it.
    pub path: String,
    pub bytes: Arc<Vec<u8>>,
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
    /// Files loaded by an earlier read and still on disk; not read again.
    pub kept: Vec<String>,
    /// Listed paths that could not be read: gone, not a regular file, too
    /// large, or not a path this build reads.
    pub missing: Vec<String>,
    /// Files refused now or by an earlier read; never loaded.
    pub refused: Vec<String>,
    /// The files refused by this read, for the Messages lines.
    pub warnings: Vec<RefusedFont>,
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
    /// Paths an earlier read loaded.
    pub loaded: &'a HashSet<String>,
    /// Paths an earlier read refused: named by their hash, so the verdict
    /// holds.
    pub rejected: &'a HashSet<String>,
    pub max_files: usize,
    pub max_total_bytes: u64,
}

impl<'a> ReadPlan<'a> {
    pub(super) fn new(
        fonts: &'a [ProjectFontFamily],
        loaded: &'a HashSet<String>,
        rejected: &'a HashSet<String>,
    ) -> Self {
        Self {
            fonts,
            loaded,
            rejected,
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

/// Why the font in `bytes` may not load, if it may not.
fn refusal(
    bytes: &[u8],
    listed: &[&str],
    is_reserved: &dyn Fn(&str) -> bool,
) -> Option<Translatable> {
    let Ok(info) = inspect_font_file(bytes) else {
        return Some(Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_UNREADABLE));
    };
    for face in &info.faces {
        let family = face.family.trim();
        if !listed
            .iter()
            .any(|name| name.trim().eq_ignore_ascii_case(family))
        {
            return Some(
                Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_WRONG_FAMILY)
                    .arg("found", family.to_string()),
            );
        }
        if is_reserved(family) {
            return Some(
                Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_RESERVED)
                    .arg("family", family.to_string()),
            );
        }
    }
    None
}

/// Read the listed files under `project_dir`. Blocking. A path in
/// `plan.loaded` is only checked to still be there. A path that is not a
/// font file of `assets/fonts/` is never opened. A new file is accepted only
/// when its font's family is one the project lists for it and is not
/// `is_reserved`, and only while the file and byte caps hold; the first file
/// past a cap is named once and reading new files stops.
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
        } else if plan.loaded.contains(&path) {
            match std::fs::metadata(&target) {
                Ok(meta) if meta.is_file() => {
                    count += 1;
                    total = total.saturating_add(meta.len());
                    read.kept.push(path);
                }
                _ => read.missing.push(path),
            }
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
            let listed = families_listing(plan.fonts, &path);
            match refusal(&bytes, &listed, is_reserved) {
                Some(why) => {
                    read.refused.push(path.clone());
                    read.warnings.push(RefusedFont { path, why });
                }
                None => {
                    count += 1;
                    total = total.saturating_add(bytes.len() as u64);
                    read.files.push(ReadFontFile {
                        path,
                        bytes: Arc::new(bytes),
                    });
                }
            }
        }
    }
    read
}

/// The families with at least one file on disk and accepted: the ones that
/// can draw. Each once, as the list spells it.
pub(super) fn present_families(fonts: &[ProjectFontFamily], read: &ProjectFontRead) -> Vec<String> {
    let present = read.loaded_paths();
    fonts
        .iter()
        .filter(|family| family.files.iter().any(|file| present.contains(&file.path)))
        .map(|family| family.family.clone())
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

    fn family(name: &str, paths: &[&str]) -> ProjectFontFamily {
        ProjectFontFamily {
            family: name.into(),
            files: paths
                .iter()
                .map(|path| ProjectFontFile {
                    path: (*path).into(),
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

    /// A project folder holding `names` (each a Roboto file) under
    /// `assets/fonts`.
    fn folder_with(names: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a folder");
        std::fs::create_dir_all(dir.path().join("assets/fonts")).expect("fonts folder");
        for name in names {
            std::fs::write(dir.path().join("assets/fonts").join(name), ROBOTO).expect("a font");
        }
        dir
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
            ..ReadPlan::new(fonts, &none, &none)
        };
        read_font_files(dir, &plan, is_reserved)
    }

    #[test]
    fn a_file_listed_under_two_families_is_read_once() {
        let fonts = [
            family("A", &["assets/fonts/one.ttf", "assets/fonts/two.ttf"]),
            family("B", &["assets/fonts/one.ttf"]),
        ];
        assert_eq!(
            listed_paths(&fonts),
            ["assets/fonts/one.ttf", "assets/fonts/two.ttf"]
        );
    }

    #[test]
    fn reading_keeps_the_present_files_and_names_the_gone_and_unsafe_ones() {
        let dir = folder_with(&["here.ttf", "again.ttf"]);
        std::fs::write(dir.path().join("secret.ttf"), b"secret").expect("a file");
        let fonts = [family(
            "Roboto",
            &[
                "assets/fonts/here.ttf",
                "assets/fonts/again.ttf",
                "assets/fonts/gone.ttf",
                "../secret.ttf",
            ],
        )];
        let loaded = HashSet::from(["assets/fonts/again.ttf".to_string()]);
        let none = HashSet::new();
        let plan = ReadPlan::new(&fonts, &loaded, &none);
        let read = read_font_files(dir.path(), &plan, &nothing_reserved);

        assert_eq!(read.files.len(), 1);
        assert_eq!(read.files[0].path, "assets/fonts/here.ttf");
        assert_eq!(*read.files[0].bytes, ROBOTO.to_vec());
        assert_eq!(read.kept, ["assets/fonts/again.ttf"], "not read twice");
        assert_eq!(read.missing, ["assets/fonts/gone.ttf", "../secret.ttf"]);
        assert!(read.warnings.is_empty());
    }

    /// A project font may not take the name of a bundled or installed
    /// family: faces cannot be unloaded, so it would restyle every project.
    #[test]
    fn a_face_named_like_a_bundled_or_installed_family_is_refused_with_a_warning() {
        let dir = folder_with(&["a.ttf"]);
        let fonts = [family("Roboto", &["assets/fonts/a.ttf"])];
        let read = read_with(dir.path(), &fonts, 64, u64::MAX, &|name| name == "Roboto");

        assert!(read.files.is_empty(), "nothing reaches the font system");
        assert_eq!(read.refused, ["assets/fonts/a.ttf"]);
        assert_eq!(read.warnings.len(), 1);
        assert_eq!(read.warnings[0].path, "assets/fonts/a.ttf");
        let why = read.warnings[0].why.render_en_us();
        assert!(why.contains("bundled or installed"), "{why}");
        assert!(present_families(&fonts, &read).is_empty());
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
        let dir = folder_with(&["a.ttf"]);
        let fonts = [family("Some Other Family", &["assets/fonts/a.ttf"])];
        let read = read_with(dir.path(), &fonts, 64, u64::MAX, &nothing_reserved);

        assert!(read.files.is_empty());
        assert_eq!(read.refused, ["assets/fonts/a.ttf"]);
        let why = read.warnings[0].why.render_en_us();
        assert!(why.contains("Roboto"), "{why}");
        assert!(why.contains("not a family the project lists"), "{why}");
    }

    #[test]
    fn a_file_that_is_not_a_font_is_refused_not_loaded() {
        let dir = folder_with(&[]);
        std::fs::write(dir.path().join("assets/fonts/a.ttf"), b"not a font").expect("a file");
        let fonts = [family("Roboto", &["assets/fonts/a.ttf"])];
        let read = read_with(dir.path(), &fonts, 64, u64::MAX, &nothing_reserved);
        assert!(read.files.is_empty());
        assert_eq!(read.refused, ["assets/fonts/a.ttf"]);
    }

    #[test]
    fn the_file_cap_stops_new_files_and_warns_once() {
        let dir = folder_with(&["a.ttf", "b.ttf", "c.ttf", "d.ttf"]);
        let fonts = [family(
            "Roboto",
            &[
                "assets/fonts/a.ttf",
                "assets/fonts/b.ttf",
                "assets/fonts/c.ttf",
                "assets/fonts/d.ttf",
            ],
        )];
        let read = read_with(dir.path(), &fonts, 2, u64::MAX, &nothing_reserved);

        assert_eq!(read.files.len(), 2);
        assert_eq!(read.warnings.len(), 1, "one warning, then reading stops");
        assert_eq!(read.warnings[0].path, "assets/fonts/c.ttf");
        let why = read.warnings[0].why.render_en_us();
        assert!(why.contains("at most 2 font files"), "{why}");
    }

    #[test]
    fn the_byte_cap_stops_new_files_before_they_are_read() {
        let dir = folder_with(&["a.ttf", "b.ttf"]);
        let fonts = [family(
            "Roboto",
            &["assets/fonts/a.ttf", "assets/fonts/b.ttf"],
        )];
        let one_and_a_bit = ROBOTO.len() as u64 + 1;
        let read = read_with(dir.path(), &fonts, 64, one_and_a_bit, &nothing_reserved);

        assert_eq!(read.files.len(), 1);
        assert_eq!(read.warnings.len(), 1);
        assert_eq!(read.warnings[0].path, "assets/fonts/b.ttf");
        assert!(read.warnings[0].why.render_en_us().contains("MiB"));
    }

    #[test]
    fn a_family_draws_while_any_file_is_on_disk_and_is_marked_when_one_is_gone() {
        let fonts = [
            family("Both", &["assets/fonts/a.ttf", "assets/fonts/b.ttf"]),
            family("None", &["assets/fonts/c.ttf"]),
        ];
        let read = ProjectFontRead {
            kept: vec!["assets/fonts/a.ttf".into()],
            missing: vec!["assets/fonts/b.ttf".into(), "assets/fonts/c.ttf".into()],
            ..Default::default()
        };
        assert_eq!(present_families(&fonts, &read), ["Both"]);
        assert!(family_file_missing(&fonts[0], &read.missing));
        assert!(family_file_missing(&fonts[1], &read.missing));
        assert!(!family_file_missing(&fonts[0], &[]));
    }
}
