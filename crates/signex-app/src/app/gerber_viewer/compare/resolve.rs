//! Which board a package is compared with (mockup row 193d). The files say
//! it twice: the job file's `ProjectId.Name` and the X2 `.ProjectId` of each
//! image (`name,guid,revision`). The open projects know their board, so the
//! board is, in order: the board of the project the Export Job run belongs
//! to, the board of the project named in the files, the board of the project
//! whose folder holds the package, then `<name>.snxpcb` beside the package
//! and in the folders above it. No candidate: the bar asks for a board
//! (Pick a board). Nothing here reads the disk; the compare task takes the
//! first candidate that is there.

use std::path::{Path, PathBuf};

use signex_gerber::Package;

/// How many folders above the package are searched for `<name>.snxpcb`.
const FOLDERS_ABOVE: usize = 3;

/// What the resolver needs of an open project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFacts {
    pub dir: PathBuf,
    pub name: String,
    /// The board file, relative to `dir`.
    pub pcb_file: Option<String>,
}

impl ProjectFacts {
    fn board(&self) -> Option<PathBuf> {
        let file = self.pcb_file.as_deref()?.trim();
        (!file.is_empty()).then(|| self.dir.join(file))
    }

    /// Whether the project is the one called `name`: by its name, or by
    /// its board's file stem.
    fn is_named(&self, name: &str) -> bool {
        let stem = self
            .pcb_file
            .as_deref()
            .and_then(|file| Path::new(file).file_stem())
            .and_then(|stem| stem.to_str());
        self.name.eq_ignore_ascii_case(name) || stem.is_some_and(|s| s.eq_ignore_ascii_case(name))
    }
}

/// The board name the package's files give: the job file's, else the first
/// image's X2 `.ProjectId` name.
pub fn name_in(package: &Package) -> Option<String> {
    let from_job = package
        .job
        .as_ref()
        .and_then(|job| job.project_name.clone());
    let from_x2 = || {
        package
            .layers
            .iter()
            .find_map(|layer| layer.image.project_id.as_deref())
            .and_then(|id| id.split(',').next())
            .map(|name| name.trim().to_string())
    };
    from_job
        .or_else(from_x2)
        .filter(|name| !name.trim().is_empty())
}

/// The boards to try, best first, each once.
pub fn candidates(
    projects: &[ProjectFacts],
    run_job: Option<&Path>,
    package_paths: &[PathBuf],
    name: Option<&str>,
) -> Vec<PathBuf> {
    let name = name.map(str::trim).filter(|name| !name.is_empty());
    let holding = |path: &Path| projects.iter().find(|p| path.starts_with(&p.dir));
    let mut found: Vec<PathBuf> = Vec::new();
    let mut add = |board: Option<PathBuf>| {
        if let Some(board) = board.filter(|board| !found.contains(board)) {
            found.push(board);
        }
    };
    add(run_job.and_then(holding).and_then(ProjectFacts::board));
    add(name
        .and_then(|name| projects.iter().find(|p| p.is_named(name)))
        .and_then(ProjectFacts::board));
    add(package_paths
        .first()
        .and_then(|path| holding(path))
        .and_then(ProjectFacts::board));
    // The package's files are untrusted: only a bare file stem is joined
    // onto a folder, so a name like `../x` or `a/b` finds nothing there.
    let stem = name.filter(|name| is_bare_stem(name));
    if let (Some(name), Some(first)) = (stem, package_paths.first()) {
        // The first path itself is a folder, or a file whose own place
        // holds no board: its candidate is simply not there.
        for dir in first.ancestors().take(FOLDERS_ABOVE + 2) {
            add(Some(dir.join(format!("{name}.snxpcb"))));
        }
    }
    found
}

/// Whether `name` is one plain file-name component: no separator, drive,
/// parent step or NUL.
fn is_bare_stem(name: &str) -> bool {
    !name.contains(['/', '\\', ':', '\0'])
        && name != "."
        && name != ".."
        && matches!(
            Path::new(name).components().collect::<Vec<_>>().as_slice(),
            [std::path::Component::Normal(_)]
        )
}

#[cfg(test)]
mod stem_tests {
    use super::*;

    #[test]
    fn only_a_bare_stem_is_searched_beside_the_package() {
        let package = vec![PathBuf::from("/w/out/gerbers/top.gbr")];
        let near = candidates(&[], None, &package, Some("board"));
        assert!(near.contains(&PathBuf::from("/w/out/gerbers/board.snxpcb")));
        for bad in ["../secret", "a/b", "..", "c:\\x", "x\0y"] {
            assert!(
                candidates(&[], None, &package, Some(bad)).is_empty(),
                "{bad:?}"
            );
        }
    }
}
