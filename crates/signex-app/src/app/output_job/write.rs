//! The task of a PNG export: draw the pages off the UI thread,
//! then write every file crash-safely. Nothing is written when a page cannot
//! be drawn.

// The report of a run is shared code (`signex_types::output_job`).
pub use signex_types::output_job::{CheckCounts, JobReport, WrittenOutput};

use crate::app::folder_export::{FolderFile, FolderTarget};
use crate::app::handlers::menu::export::job_outputs::JobWork;

/// Build `work` on a worker and write its files into `target`.
pub(super) async fn build_and_write(
    target: FolderTarget,
    work: JobWork,
) -> Result<(Vec<WrittenOutput>, Vec<String>), String> {
    let (built, warnings) = crate::io_ports::worker::run_job(move || work.render())
        .await
        .map_err(|e| format!("the export did not finish: {e}"))??;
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
    let landed = target.write(files).await;
    landed.map_err(|stopped| stopped.said())?;
    Ok((written, warnings))
}
