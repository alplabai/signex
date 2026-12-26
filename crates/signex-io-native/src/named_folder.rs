//! The project folder a command line names, resolved for the configurator
//! before it binds it (`signex-cli agent-log`, IO grant series S5a): the
//! folder itself, or for a project file the folder it is named in.

use std::path::{Path, PathBuf};

/// The folder of the project `named` on a command line, as the file system
/// names it: `named` when it is a folder; for a project file, the folder it
/// is named in (the path as given, so a linked `.snxprj` gives the folder
/// beside the link, not its target's; the current folder for a bare file
/// name). A path that does not exist is an error naming it, never its
/// parent.
///
/// # Errors
///
/// The path, or the folder it is named in, does not resolve.
pub fn named_project_folder(named: &Path) -> Result<PathBuf, String> {
    let real = resolved(named)?;
    if real.is_dir() {
        return Ok(real);
    }
    let named_in = named
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    resolved(named_in)
}

/// `path` resolved, links followed, without the `\\?\` prefix Windows adds
/// to a plain drive path, so the key built from it matches the app's own.
fn resolved(path: &Path) -> Result<PathBuf, String> {
    let real =
        std::fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))?;
    #[cfg(windows)]
    if let Some(plain) = real.to_str().and_then(|text| text.strip_prefix(r"\\?\"))
        && plain.as_bytes().get(1) == Some(&b':')
    {
        return Ok(PathBuf::from(plain));
    }
    Ok(real)
}

#[cfg(test)]
mod tests {
    use super::{named_project_folder, resolved};

    #[test]
    fn a_folder_a_project_file_and_a_missing_path() {
        let dir = tempfile::tempdir().expect("a folder");
        let real = resolved(dir.path()).expect("resolves");
        #[cfg(windows)]
        assert!(!real.display().to_string().starts_with(r"\\?\"));
        let project = dir.path().join("p.snxprj");
        std::fs::write(&project, "").expect("a project file");

        assert_eq!(named_project_folder(dir.path()), Ok(real.clone()));
        assert_eq!(named_project_folder(&project), Ok(real));
        let missing = dir.path().join("gone.snxprj");
        let error = named_project_folder(&missing).expect_err("never its parent");
        assert!(error.starts_with(&missing.display().to_string()), "{error}");
    }
}
