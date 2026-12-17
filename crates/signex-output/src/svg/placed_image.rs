//! The pure rules for reading a placed image's file, shared by the GUI's
//! `read_placed_image` and `signex-batch pdf`: where the file is, and whether
//! the bytes read are the picture the sheet placed. The reads stay with the
//! callers.

use std::path::{Path, PathBuf};

use signex_types::image_asset::{self, ImageFormat, ImageReadError, ImageRefusal};

/// The reason a placed image's file is absent, the same on every platform and
/// in the app and in `signex-batch`, so a job names it in one way (#3650).
pub const FILE_NOT_THERE: &str = "the file is not there";

/// The path of the image `file` in the project at `root`; refused when `file`
/// is absolute, steps out of the project or is not a path the project may
/// hold. A link in the path is the caller's to check.
pub fn placed_image_path(root: &Path, file: &str) -> Result<PathBuf, ImageRefusal> {
    image_asset::checked_asset_path(file).map(|relative| root.join(relative))
}

/// The format of `bytes` when they pass the image checks and hold the
/// content `hash` names. A file of other content is
/// [`ImageReadError::Changed`]: drawn as missing, never as another picture.
pub fn verify_placed_image(bytes: &[u8], hash: &str) -> Result<ImageFormat, ImageReadError> {
    let facts = image_asset::check_image(bytes).map_err(ImageReadError::Refused)?;
    if facts.hash != hash {
        return Err(ImageReadError::Changed);
    }
    Ok(facts.format)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use signex_types::image_asset::{ImageFormat, ImageReadError, ImageRefusal, content_hash};

    use super::{placed_image_path, verify_placed_image};

    fn png() -> Vec<u8> {
        let mut pixmap = tiny_skia::Pixmap::new(4, 2).unwrap();
        pixmap.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        pixmap.encode_png().unwrap()
    }

    #[test]
    fn a_path_inside_the_project_joins_its_root() {
        assert_eq!(
            placed_image_path(Path::new("/p"), "assets/images/a.png"),
            Ok(Path::new("/p").join("assets/images/a.png"))
        );
    }

    #[test]
    fn a_path_outside_the_project_is_refused() {
        assert!(matches!(
            placed_image_path(Path::new("/p"), "/etc/passwd"),
            Err(ImageRefusal::AbsolutePath(_))
        ));
        assert!(matches!(
            placed_image_path(Path::new("/p"), "../secret.png"),
            Err(ImageRefusal::LeavesProject(_))
        ));
    }

    #[test]
    fn bytes_of_the_placed_content_give_their_format() {
        let bytes = png();
        assert_eq!(
            verify_placed_image(&bytes, &content_hash(&bytes)),
            Ok(ImageFormat::Png)
        );
    }

    #[test]
    fn bytes_of_other_content_are_changed() {
        assert_eq!(
            verify_placed_image(&png(), "not-the-hash"),
            Err(ImageReadError::Changed)
        );
    }

    #[test]
    fn bytes_that_fail_the_checks_are_refused() {
        let junk = b"not an image";
        assert!(matches!(
            verify_placed_image(junk, &content_hash(junk)),
            Err(ImageReadError::Refused(_))
        ));
    }
}
