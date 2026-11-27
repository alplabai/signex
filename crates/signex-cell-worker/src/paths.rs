//! Paths as the sandbox reads them: the CPython home inside the runtime
//! folder, and an audit event's path argument with its links resolved and
//! taken from the real working folder.

use std::path::{Path, PathBuf};

/// The runtime layout: `<runtime>/bin/signex-cell-worker` beside
/// `<runtime>/python`, CPython's home.
pub(crate) fn python_home() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|error| format!("the worker could not find itself: {error}"))?;
    let runtime = exe
        .parent()
        .and_then(Path::parent)
        .ok_or("the worker is not inside a runtime folder")?;
    Ok(runtime.join("python"))
}

/// `path` as the sandbox checks it: absolute from the working folder, with
/// every link resolved; a file not there yet has its folder resolved.
pub(crate) fn resolve(path: &str) -> String {
    let given = Path::new(path);
    let absolute = if given.is_absolute() {
        given.to_path_buf()
    } else {
        match std::env::current_dir() {
            Ok(dir) => dir.join(given),
            // No working folder: nothing relative can be judged.
            Err(_) => return "/<no working folder>".to_string(),
        }
    };
    if let Ok(real) = std::fs::canonicalize(&absolute) {
        return text(&real);
    }
    if let (Some(parent), Some(name)) = (absolute.parent(), absolute.file_name())
        && let Ok(real) = std::fs::canonicalize(parent)
    {
        return text(&real.join(name));
    }
    text(&absolute)
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
