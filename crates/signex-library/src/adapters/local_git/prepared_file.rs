//! Staging a file hashed before `index.lock` was taken (#3757); the hashing
//! itself is the `WorkingFiles` port in `crate::io_ports`.

use crate::io_ports::PreparedFile;

/// Put `file`'s entry into `index` (held under `index.lock`).
pub(super) fn stage(index: &mut git2::Index, file: &PreparedFile) -> Result<(), git2::Error> {
    let Some(entry) = &file.entry else {
        // The index could not be opened when the file was hashed.
        index.add_path(&file.path)?;
        if let Some(mut entry) = index.get_path(&file.path, 0)
            && entry.id != file.blob
        {
            entry.id = file.blob;
            index.add(&entry)?;
        }
        return Ok(());
    };
    super::index_lock::resolve_conflict(index, &file.path)?;
    index.add(entry)
}
