//! Which placed images an ERC run must look for on disk, and the
//! `image_file_missing` input built from what the look found (#3641).
//!
//! Run ERC (the app) and `signex-batch erc` both read the image files, each
//! through its own IO, and answer the same question for every
//! [`ImageKey`]: is the file gone, refused or changed? This module holds the
//! rest, so the two cannot drift: the folder each image is read from, the
//! picks that wait for a save, the one read per `(root, file, hash)` and the
//! per-sheet map [`crate::ProjectErcInput::missing_images`] takes. It reads
//! nothing.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_types::image_asset_report::ImageUse;

/// One read to make: the folder an image is read from, its project-relative
/// file and the content hash it names.
pub type ImageKey = (PathBuf, String, String);

/// What `image_file_missing` takes per sheet: `(file, hash)` pairs.
pub type MissingImages = HashMap<PathBuf, BTreeSet<(String, String)>>;

/// Where each image of a run is read from and what is left to read.
#[derive(Debug, Clone, Default)]
pub struct PlacedImages {
    /// Every image not waiting for a save: its sheet and its read.
    uses: Vec<(PathBuf, ImageKey)>,
    /// The distinct reads of `uses`, in first-use order.
    reads: Vec<ImageKey>,
}

/// Which reads the images of `uses` need. An open sheet reads against its
/// root in `roots`; a closed sheet of the run's project (`project_sheets`)
/// against `project_dir`; any other against its own folder. A pick in
/// `pending` (`(root, file, hash)`) waits only in its own root and is never
/// read (#3249).
pub fn placed_images(
    project_dir: Option<&Path>,
    project_sheets: &HashSet<PathBuf>,
    uses: &[ImageUse],
    roots: &HashMap<PathBuf, PathBuf>,
    pending: &[ImageKey],
) -> PlacedImages {
    let mut placed = PlacedImages::default();
    let mut seen: HashSet<ImageKey> = HashSet::new();
    for used in uses {
        let root = match (roots.get(&used.sheet), project_dir) {
            (Some(root), _) => root.clone(),
            (None, Some(dir)) if project_sheets.contains(&used.sheet) => dir.to_path_buf(),
            (None, _) => used
                .sheet
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default(),
        };
        let waiting = pending
            .iter()
            .any(|(at, file, hash)| *at == root && *file == used.file && *hash == used.hash);
        if waiting {
            continue;
        }
        let key = (root, used.file.clone(), used.hash.clone());
        if seen.insert(key.clone()) {
            placed.reads.push(key.clone());
        }
        placed.uses.push((used.sheet.clone(), key));
    }
    placed
}

impl PlacedImages {
    /// The reads to make, each once.
    pub fn to_read(&self) -> &[ImageKey] {
        &self.reads
    }

    /// Per sheet, the `(file, hash)` its images name whose read is in `gone`.
    /// A sheet with nothing missing has no entry.
    pub fn missing_by_sheet(&self, gone: &HashSet<ImageKey>) -> MissingImages {
        let mut missing = MissingImages::new();
        for (sheet, key) in &self.uses {
            if gone.contains(key) {
                missing
                    .entry(sheet.clone())
                    .or_default()
                    .insert((key.1.clone(), key.2.clone()));
            }
        }
        missing
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn used(sheet: &str, file: &str, hash: &str) -> ImageUse {
        ImageUse {
            sheet: PathBuf::from(sheet),
            image: Uuid::from_u128(1),
            file: file.to_string(),
            hash: hash.to_string(),
        }
    }

    fn key(root: &str, file: &str, hash: &str) -> ImageKey {
        (PathBuf::from(root), file.to_string(), hash.to_string())
    }

    fn pair(file: &str, hash: &str) -> (String, String) {
        (file.to_string(), hash.to_string())
    }

    fn project_of(sheets: &[&str]) -> HashSet<PathBuf> {
        sheets.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn a_project_sheet_reads_from_the_project_folder() {
        let uses = [used("/p/main.snxsch", "assets/images/a.png", "aa")];

        let placed = placed_images(
            Some(Path::new("/p")),
            &project_of(&["/p/main.snxsch"]),
            &uses,
            &HashMap::new(),
            &[],
        );

        assert_eq!(placed.to_read(), [key("/p", "assets/images/a.png", "aa")]);
    }

    #[test]
    fn a_sheet_outside_the_project_reads_from_its_own_folder() {
        let uses = [used("/elsewhere/loose.snxsch", "assets/images/a.png", "aa")];

        let placed = placed_images(
            Some(Path::new("/p")),
            &HashSet::new(),
            &uses,
            &HashMap::new(),
            &[],
        );

        assert_eq!(
            placed.to_read(),
            [key("/elsewhere", "assets/images/a.png", "aa")]
        );
    }

    #[test]
    fn an_open_sheet_reads_from_its_own_root_before_the_project_folder() {
        let uses = [used(
            "/other/sub/nested.snxsch",
            "assets/images/a.png",
            "aa",
        )];
        let roots: HashMap<PathBuf, PathBuf> = [(
            PathBuf::from("/other/sub/nested.snxsch"),
            PathBuf::from("/other"),
        )]
        .into_iter()
        .collect();

        let placed = placed_images(Some(Path::new("/p")), &HashSet::new(), &uses, &roots, &[]);

        assert_eq!(
            placed.to_read(),
            [key("/other", "assets/images/a.png", "aa")]
        );
    }

    #[test]
    fn a_pick_waiting_in_the_same_root_is_not_read_and_not_missing() {
        let uses = [used("/p/main.snxsch", "assets/images/a.png", "aa")];
        let pending = [key("/p", "assets/images/a.png", "aa")];

        let placed = placed_images(
            Some(Path::new("/p")),
            &project_of(&["/p/main.snxsch"]),
            &uses,
            &HashMap::new(),
            &pending,
        );

        assert!(placed.to_read().is_empty());
        let gone: HashSet<ImageKey> = [key("/p", "assets/images/a.png", "aa")].into();
        assert!(placed.missing_by_sheet(&gone).is_empty());
    }

    #[test]
    fn a_pick_waiting_in_another_root_hides_nothing() {
        let uses = [used("/p/main.snxsch", "assets/images/a.png", "aa")];
        let pending = [key("/other", "assets/images/a.png", "aa")];

        let placed = placed_images(
            Some(Path::new("/p")),
            &project_of(&["/p/main.snxsch"]),
            &uses,
            &HashMap::new(),
            &pending,
        );

        assert_eq!(placed.to_read().len(), 1);
    }

    #[test]
    fn a_file_named_by_two_sheets_is_read_once_and_missing_on_both() {
        let uses = [
            used("/p/a.snxsch", "assets/images/a.png", "aa"),
            used("/p/b.snxsch", "assets/images/a.png", "aa"),
        ];
        let placed = placed_images(
            Some(Path::new("/p")),
            &project_of(&["/p/a.snxsch", "/p/b.snxsch"]),
            &uses,
            &HashMap::new(),
            &[],
        );
        assert_eq!(placed.to_read().len(), 1);

        let gone: HashSet<ImageKey> = [key("/p", "assets/images/a.png", "aa")].into();
        let missing = placed.missing_by_sheet(&gone);

        assert_eq!(missing.len(), 2);
        assert!(
            missing[&PathBuf::from("/p/a.snxsch")].contains(&pair("assets/images/a.png", "aa"))
        );
        assert!(
            missing[&PathBuf::from("/p/b.snxsch")].contains(&pair("assets/images/a.png", "aa"))
        );
    }

    #[test]
    fn the_same_file_with_another_hash_is_missing_on_its_own() {
        let uses = [
            used("/p/main.snxsch", "assets/images/a.png", "aa"),
            used("/p/main.snxsch", "assets/images/a.png", "stale"),
        ];
        let placed = placed_images(
            Some(Path::new("/p")),
            &project_of(&["/p/main.snxsch"]),
            &uses,
            &HashMap::new(),
            &[],
        );
        assert_eq!(placed.to_read().len(), 2);

        let gone: HashSet<ImageKey> = [key("/p", "assets/images/a.png", "stale")].into();
        let missing = placed.missing_by_sheet(&gone);

        let on_sheet = &missing[&PathBuf::from("/p/main.snxsch")];
        assert!(on_sheet.contains(&pair("assets/images/a.png", "stale")));
        assert!(!on_sheet.contains(&pair("assets/images/a.png", "aa")));
    }

    #[test]
    fn nothing_gone_is_an_empty_map() {
        let uses = [used("/p/main.snxsch", "assets/images/a.png", "aa")];
        let placed = placed_images(
            Some(Path::new("/p")),
            &project_of(&["/p/main.snxsch"]),
            &uses,
            &HashMap::new(),
            &[],
        );

        assert!(placed.missing_by_sheet(&HashSet::new()).is_empty());
    }
}
