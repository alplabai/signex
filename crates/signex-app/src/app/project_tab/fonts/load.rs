//! Loading the project's font files so its families draw and can be picked
//! (#3358). The files are read on a worker (`read_font_files`, blocking IO,
//! never in `update`); `update` then registers the family names
//! (`fonts::project_fonts`) and hands the bytes to iced's font system.
//! Which listed files are gone from disk comes back with the read, so the
//! tab can mark them without touching the disk in `view`.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use signex_types::project::{
    MAX_PROJECT_FONT_BYTES, ProjectFontFamily, is_project_font_asset_path,
};

use crate::app::state::untrusted_file::read_regular_file;

/// One font file read from the project's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadFontFile {
    /// Relative to the project folder, as the font list stores it.
    pub path: String,
    pub bytes: Arc<Vec<u8>>,
}

/// What reading the listed font files found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectFontRead {
    /// Files read now: not loaded into the font system yet.
    pub files: Vec<ReadFontFile>,
    /// Files loaded by an earlier read and still on disk; not read again.
    pub kept: Vec<String>,
    /// Listed paths that could not be read: gone, not a regular file, too
    /// large, or not a path this build reads.
    pub missing: Vec<String>,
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

/// Read `paths` under `project_dir`; a path in `loaded` is only checked to
/// still be there. Blocking. A path that is not a font file of
/// `assets/fonts/` is never opened: the project may come from someone else.
pub(super) fn read_font_files(
    project_dir: &Path,
    paths: &[String],
    loaded: &HashSet<String>,
) -> ProjectFontRead {
    let mut read = ProjectFontRead::default();
    for path in paths {
        let target = project_dir.join(path);
        if !is_project_font_asset_path(path) {
            read.missing.push(path.clone());
        } else if loaded.contains(path) {
            if std::fs::metadata(&target).is_ok_and(|meta| meta.is_file()) {
                read.kept.push(path.clone());
            } else {
                read.missing.push(path.clone());
            }
        } else {
            match read_regular_file(&target, MAX_PROJECT_FONT_BYTES) {
                Ok(bytes) => read.files.push(ReadFontFile {
                    path: path.clone(),
                    bytes: Arc::new(bytes),
                }),
                Err(_) => read.missing.push(path.clone()),
            }
        }
    }
    read
}

/// The families with at least one file on disk: the ones that can draw.
/// Each once, as the list spells it.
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
    use signex_types::project::{FontEmbedding, ProjectFontFile};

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
        let dir = tempfile::tempdir().expect("a folder");
        std::fs::create_dir_all(dir.path().join("assets/fonts")).expect("fonts folder");
        std::fs::write(dir.path().join("assets/fonts/here.ttf"), b"bytes").expect("a file");
        std::fs::write(dir.path().join("assets/fonts/again.ttf"), b"more").expect("a file");
        std::fs::write(dir.path().join("secret.ttf"), b"secret").expect("a file");

        let paths = [
            "assets/fonts/here.ttf".to_string(),
            "assets/fonts/again.ttf".to_string(),
            "assets/fonts/gone.ttf".to_string(),
            "../secret.ttf".to_string(),
        ];
        let loaded = HashSet::from(["assets/fonts/again.ttf".to_string()]);
        let read = read_font_files(dir.path(), &paths, &loaded);

        assert_eq!(read.files.len(), 1);
        assert_eq!(read.files[0].path, "assets/fonts/here.ttf");
        assert_eq!(*read.files[0].bytes, b"bytes".to_vec());
        assert_eq!(read.kept, ["assets/fonts/again.ttf"], "not read twice");
        assert_eq!(read.missing, ["assets/fonts/gone.ttf", "../secret.ttf"]);
    }

    #[test]
    fn a_family_draws_while_any_file_is_on_disk_and_is_marked_when_one_is_gone() {
        let fonts = [
            family("Both", &["assets/fonts/a.ttf", "assets/fonts/b.ttf"]),
            family("None", &["assets/fonts/c.ttf"]),
        ];
        let read = ProjectFontRead {
            files: Vec::new(),
            kept: vec!["assets/fonts/a.ttf".into()],
            missing: vec!["assets/fonts/b.ttf".into(), "assets/fonts/c.ttf".into()],
        };
        assert_eq!(present_families(&fonts, &read), ["Both"]);
        assert!(family_file_missing(&fonts[0], &read.missing));
        assert!(family_file_missing(&fonts[1], &read.missing));
        assert!(!family_file_missing(&fonts[0], &[]));
    }
}
