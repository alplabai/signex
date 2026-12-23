//! The blocking half of a PNG export: draw the pages off the UI thread,
//! then write every file crash-safely. Nothing is written when a page cannot
//! be drawn. Also the checks that keep a job's Clear inside its project.

use std::path::{Path, PathBuf};

// The report of a run is shared code (`signex_types::output_job`).
pub use signex_types::output_job::{CheckCounts, JobReport, WrittenOutput};

use crate::app::folder_export::{FolderFile, FolderTarget};
use crate::app::handlers::menu::export::job_outputs::JobWork;

/// Build `work` and write its files into `target`. Blocking IO: run it off
/// the UI thread.
pub(super) fn build_and_write(
    target: FolderTarget,
    work: JobWork,
) -> Result<(Vec<WrittenOutput>, Vec<String>), String> {
    let (built, warnings) = work.render()?;
    let mut written: Vec<WrittenOutput> = Vec::new();
    let mut files = Vec::with_capacity(built.len());
    for file in built {
        match written.iter_mut().find(|entry| entry.name == file.output) {
            Some(entry) => entry.files.push(file.file.clone()),
            None => written.push(WrittenOutput {
                name: file.output,
                files: vec![file.file.clone()],
            }),
        }
        files.push(FolderFile {
            name: file.file,
            bytes: file.bytes,
        });
    }
    target.write(files).map_err(|stopped| stopped.to_string())?;
    Ok((written, warnings))
}

/// `path` with links followed: its nearest part on disk resolved, the parts
/// not made yet after it. `None` when that part does not resolve (a link to
/// nothing) or a part after it is not a plain name.
pub(super) fn resolved(path: &Path) -> Option<PathBuf> {
    let nearest = path
        .ancestors()
        .find(|ancestor| std::fs::symlink_metadata(ancestor).is_ok())?;
    let mut at = std::fs::canonicalize(nearest).ok()?;
    for part in path.strip_prefix(nearest).ok()?.components() {
        match part {
            std::path::Component::Normal(name) => at.push(name),
            _ => return None,
        }
    }
    Some(at)
}

/// `Err` unless `folder`, links followed ([`resolved`]), is inside
/// `project`.
pub(super) fn confined(folder: &Path, project: &Path) -> Result<(), String> {
    let outside = || {
        format!(
            "the folder {} is not inside the project folder {}",
            folder.display(),
            project.display()
        )
    };
    let project = std::fs::canonicalize(project).map_err(|_| outside())?;
    match resolved(folder) {
        Some(at) if at.starts_with(&project) => Ok(()),
        _ => Err(outside()),
    }
}
