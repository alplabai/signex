//! Paths as the worker finds them: the CPython home inside the runtime
//! folder, and the filesystem as the sandbox policy may ask it about a
//! path already inside one of its folders (`FileProbe`). The policy
//! decides by text first; nothing here is asked about a path outside.

use std::path::{Path, PathBuf};

use signex_notebook::cell::FileProbe;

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

/// The real filesystem. A resolved path that is not exact text (not
/// UTF-8) is not given back, so it is never judged by a lossy copy.
pub(crate) struct RealProbe;

impl FileProbe for RealProbe {
    fn canonical(&self, path: &str) -> Option<String> {
        let real = std::fs::canonicalize(path).ok()?;
        real.to_str().map(str::to_string)
    }

    fn is_folder(&self, path: &str) -> bool {
        std::fs::metadata(path).is_ok_and(|meta| meta.is_dir())
    }
}
