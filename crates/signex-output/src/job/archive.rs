//! The zip of a run's files (#3636): bytes in, bytes out, with a fixed date so
//! two runs of the same files give the same archive. The app's Package and
//! `signex-batch` both build it here; where the archive is written is theirs.

use std::io::Write as _;

/// `entries` (`name`, `bytes`) as one zip, each entry stored under its name
/// and stamped with the zip format's earliest date.
pub fn zip_files<'a>(
    entries: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Result<Vec<u8>, String> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
    for (name, bytes) in entries {
        writer
            .start_file(name, options)
            .map_err(|e| e.to_string())?;
        writer.write_all(bytes).map_err(|e| e.to_string())?;
    }
    writer
        .finish()
        .map(std::io::Cursor::into_inner)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::zip_files;

    #[test]
    fn the_same_files_give_the_same_bytes() {
        let files: [(&str, &[u8]); 2] = [("a.txt", b"one"), ("Reports/b.txt", b"two")];
        let first = zip_files(files).expect("a zip builds");
        let second = zip_files(files).expect("a zip builds");
        assert_eq!(first, second);
        assert!(first.starts_with(b"PK"));
    }

    #[test]
    fn every_entry_is_read_back_under_its_name() {
        let files: [(&str, &[u8]); 2] = [("a.txt", b"one"), ("Reports/b.txt", b"two")];
        let bytes = zip_files(files).expect("a zip builds");
        let mut archive =
            zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("the zip reads back");
        let mut names: Vec<String> = archive
            .file_names()
            .map(|name| name.expect("an entry name").into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["Reports/b.txt", "a.txt"]);
        let mut text = String::new();
        std::io::Read::read_to_string(&mut archive.by_name("a.txt").expect("entry"), &mut text)
            .expect("entry reads");
        assert_eq!(text, "one");
    }
}
