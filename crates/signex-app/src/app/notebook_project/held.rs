//! What a headless or agent run may take from the notebook files the
//! notebook tab holds (#3080). The person's read is not confined, so a held
//! file may have come through a link out of the project: a confined run
//! uses it only when its place resolves inside the project folder now.

use std::path::Path;

use signex_notebook::NotebookSources;

use crate::app::document_ids::{NotReadable, inside_or_not_there, resolves_inside};

/// Whether the held file `path` of the notebook in `folder` may be used by
/// a run confined to the project folder `dir`. The notebook file `main`
/// may not be on disk yet (a new notebook is written only on Save); any
/// other held file was read from disk, so it must resolve inside `dir`.
pub(crate) fn held_inside(dir: &Path, folder: &Path, main: &str, path: &str) -> Result<(), String> {
    let place = folder.join(path);
    if path == main {
        return inside_or_not_there(dir, &place);
    }
    resolves_inside(dir, &place).map_err(|why| match why {
        // With the folder gone, the file in it is gone too.
        NotReadable::NoFolder(_) => NotReadable::NotThere(place.clone()).to_string(),
        why => why.to_string(),
    })
}

/// Blocking: the held `sources` of the notebook in `folder` as a read
/// confined to the project folder `dir` would hold them. Refused when the
/// notebook file's place is outside the project (or a link out of it); a
/// chapter or attachment whose place is, or is gone, is left out, so the
/// compile reports it where it is included.
pub(crate) fn confined_held(
    sources: &NotebookSources,
    folder: &Path,
    dir: &Path,
) -> Result<NotebookSources, String> {
    let main = sources.main();
    held_inside(dir, folder, main, main)?;
    let held = |path: &str| -> std::io::Result<Vec<u8>> {
        held_inside(dir, folder, main, path).map_err(std::io::Error::other)?;
        (sources.get(path).map(<[u8]>::to_vec))
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
    };
    let (mut confined, _problems) = NotebookSources::load(main, held);
    for path in confined.missing_attachments() {
        if let Ok(bytes) = held(&path) {
            let _held = confined.insert(&path, bytes);
        }
    }
    confined.set_design_values(sources.design_values().clone());
    Ok(confined)
}
