//! Whether a font file read from the project's folder may load (#3358):
//! its names, the names the project lists it under, and its file name. The
//! app's fonts tab and `signex-batch` take one verdict from here (#4480), so
//! a headless export draws from the files the app would. Nothing here reads
//! a file. Rules: `docs/PROJECT_TAB.md`, "Fonts".

pub mod collection;

use std::collections::HashSet;

use signex_i18n_ids::{Translatable, ids};
use signex_types::project::{MAX_PROJECT_FONT_BYTES, ProjectFontFamily};

use collection::{
    FaceFile, faces_to_load, is_listed, listed_face_names, names_listed, registered_families,
};

/// The listed font files, each once, in the order the list first names
/// them: the order a read takes them in, so the caps cut at the same file.
pub fn listed_paths(fonts: &[ProjectFontFamily]) -> Vec<String> {
    let mut seen = HashSet::new();
    fonts
        .iter()
        .flat_map(|family| family.files.iter())
        .filter(|file| seen.insert(file.path.clone()))
        .map(|file| file.path.clone())
        .collect()
}

/// The families the list gives `path`.
pub fn families_listing<'a>(fonts: &'a [ProjectFontFamily], path: &str) -> Vec<&'a str> {
    fonts
        .iter()
        .filter(|family| family.files.iter().any(|file| file.path == path))
        .map(|family| family.family.as_str())
        .collect()
}

/// Why each family of `listed` is not registered from a file whose faces
/// register `names`: the file does not hold it.
pub fn absent_families(listed: &[&str], names: &[String]) -> Vec<Translatable> {
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    (listed.iter())
        .filter(|family| !is_listed(&names, family))
        .map(|family| {
            Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_FAMILY_ABSENT)
                .arg("family", (*family).to_string())
        })
        .collect()
}

/// The line that says the file at `path` was not loaded, and `why`: the
/// app's Messages line, which `signex-batch` says too.
pub fn not_loaded(path: &str, why: Translatable) -> Translatable {
    Translatable::new(ids::PROJECT_FONTS_NOT_LOADED)
        .arg("file", path.to_string())
        .arg("why", why)
}

/// What a read knows of a listed file's size when it asks [`cap_step`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListedSize {
    /// Not known yet: only the file cap is asked. `signex-batch` asks so
    /// before it reads, as its file port gives no size without reading.
    NotRead,
    /// The file's size in bytes.
    Bytes(u64),
    /// Over [`MAX_PROJECT_FONT_BYTES`], by how much not known: the batch's
    /// port stops reading one byte past it.
    PastFileCap,
}

/// Why [`cap_step`] stops a file.
#[derive(Debug, Clone, PartialEq)]
pub enum CapStop {
    /// Past the project's file or byte cap: it is said, and no later file
    /// is read.
    Capped(Translatable),
    /// Larger than one project font may be: it is refused, and reading
    /// goes on.
    TooLarge(Translatable),
}

/// The caps one project font read keeps, asked for the listed file at
/// `path` of `size` when `count` files and `total` bytes are spent: first
/// the file cap (`max_files`), then the byte cap (`max_total`), then the
/// size of one file ([`MAX_PROJECT_FONT_BYTES`]). The app's read and
/// `signex-batch` ask in this order (#4480). A file past the file cap when
/// its size is not known is past the byte cap when even the file cap plus
/// one byte would be.
pub fn cap_step(
    path: &str,
    size: ListedSize,
    count: usize,
    total: u64,
    max_files: usize,
    max_total: u64,
) -> Option<CapStop> {
    if count >= max_files {
        return Some(CapStop::Capped(
            Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_TOO_MANY).arg("max", max_files),
        ));
    }
    let least = match size {
        ListedSize::NotRead => return None,
        ListedSize::Bytes(bytes) => bytes,
        ListedSize::PastFileCap => MAX_PROJECT_FONT_BYTES.saturating_add(1),
    };
    if total.saturating_add(least) > max_total {
        return Some(CapStop::Capped(
            Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_TOO_BIG)
                .arg("mib", max_total / (1024 * 1024)),
        ));
    }
    (least > MAX_PROJECT_FONT_BYTES).then(|| {
        CapStop::TooLarge(
            Translatable::new(ids::PROJECT_FONTS_TOO_LARGE)
                .arg("file", path.to_string())
                .arg("mib", MAX_PROJECT_FONT_BYTES / (1024 * 1024)),
        )
    })
}

/// Why a font whose faces register `faces` may not load for a file the
/// project lists under `listed`, if it may not. Any reserved name refuses it,
/// wherever in the name table it sits, in every face. At least one face must
/// name a family the project lists (a face may carry a style-qualified name
/// besides its family): a single-face file must name one, and a collection
/// listed under some of its families loads for those faces only, the others
/// skipped ([`listed_face_names`]; Caner, 2026-12-02, #3401 Q12).
pub fn judge(
    faces: &[Vec<String>],
    listed: &[&str],
    is_reserved: &dyn Fn(&str) -> bool,
) -> Option<Translatable> {
    if faces.is_empty() {
        return Some(Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_UNREADABLE));
    }
    if let Some(name) = faces.iter().flatten().find(|name| is_reserved(name)) {
        return Some(
            Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_RESERVED)
                .arg("family", name.trim().to_string()),
        );
    }
    if faces.iter().any(|face| names_listed(face, listed)) {
        return None;
    }
    Some(
        Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_WRONG_FAMILY)
            .arg("found", faces[0].first().cloned().unwrap_or_default()),
    )
}

/// Why a file whose family name records go past the bounds is refused: the
/// font system would register names the read never saw (#4393).
pub fn names_cut_refusal() -> Translatable {
    Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_NAMES_CUT)
        .arg("names", pcb_geom::MAX_FAMILY_NAMES)
        .arg("records", pcb_geom::MAX_NAME_RECORDS)
        .arg("bytes", pcb_geom::MAX_NAME_RECORD_BYTES)
}

/// Whether the file name of `path` is the SHA-256 of `bytes`.
pub fn is_named_by_hash(path: &str, bytes: &[u8]) -> bool {
    signex_types::project::is_named_by_content_hash(path, bytes)
}

/// One font file read from the project's folder, to be judged.
pub struct FileToJudge<'a> {
    /// The path the project lists it under, relative to the project.
    pub path: &'a str,
    /// Its bytes, as read.
    pub bytes: Vec<u8>,
    /// The families the project lists it under.
    pub listed: &'a [&'a str],
    /// Whether a family name may not be taken: a bundled family, and in
    /// the app also an installed one or one another project holds.
    pub is_reserved: &'a dyn Fn(&str) -> bool,
    /// The indices of the file's faces already in the font system.
    pub loaded: &'a [usize],
    /// The bytes the faces cut out of a collection may still add up to.
    pub budget: u64,
    /// The project's whole font byte cap, as the refusal states it.
    pub max_total_bytes: u64,
}

/// What loads from a file the verdict accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileVerdict {
    /// The faces to hand to the font system: the file whole, or the faces
    /// cut out of a collection; none when all are loaded already.
    pub cut: Vec<FaceFile>,
    /// The families registered for the file ([`listed_face_names`]).
    pub families: Vec<String>,
}

/// The verdict on `file`, or the Messages words for why it is refused. A
/// file must be named by its hash, its name walk must stay within the
/// bounds, only the faces the project lists are judged ([`judge`], #3453),
/// and a collection's faces must cut within [`FileToJudge::budget`].
pub fn judge_font_file(file: FileToJudge<'_>) -> Result<FileVerdict, Translatable> {
    let (faces, names_cut) = match registered_families(&file.bytes) {
        Ok(faces) => (faces, false),
        Err(pcb_geom::NamesCut) => (Vec::new(), true),
    };
    let names: Vec<Vec<String>> = faces.iter().map(|(_, names)| names.clone()).collect();
    let judged: Vec<Vec<String>> = (names.iter())
        .filter(|face| names_listed(face, file.listed))
        .cloned()
        .collect();
    let why = if !is_named_by_hash(file.path, &file.bytes) {
        Some(Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_NOT_HASHED))
    } else if names_cut {
        Some(names_cut_refusal())
    } else {
        let judged = if judged.is_empty() { &names } else { &judged };
        judge(judged, file.listed, file.is_reserved)
    };
    if let Some(why) = why {
        return Err(why);
    }
    let listed = file.listed;
    let cut = faces_to_load(
        file.bytes,
        &faces,
        &|names| names_listed(names, listed),
        file.loaded,
        file.budget,
    )
    .map_err(|refusal| refusal.why(file.max_total_bytes))?;
    Ok(FileVerdict {
        cut,
        families: listed_face_names(names, listed),
    })
}

#[cfg(test)]
mod cap_step_tests {
    use super::*;

    const MIB: u64 = 1024 * 1024;

    fn step(size: ListedSize, count: usize, total: u64) -> Option<CapStop> {
        cap_step("assets/fonts/a.ttf", size, count, total, 2, 64 * MIB)
    }

    fn id_of(stop: Option<CapStop>) -> Option<&'static str> {
        match stop? {
            CapStop::Capped(why) | CapStop::TooLarge(why) => Some(why.id()?.as_str()),
        }
    }

    #[test]
    fn the_file_cap_comes_first_then_the_byte_cap_then_the_file_size() {
        let too_many = Some(ids::PROJECT_FONTS_NOT_LOADED_TOO_MANY.as_str());
        let too_big = Some(ids::PROJECT_FONTS_NOT_LOADED_TOO_BIG.as_str());
        let too_large = Some(ids::PROJECT_FONTS_TOO_LARGE.as_str());
        assert_eq!(
            id_of(step(ListedSize::Bytes(40 * MIB), 2, 30 * MIB)),
            too_many
        );
        assert_eq!(
            id_of(step(ListedSize::Bytes(40 * MIB), 1, 30 * MIB)),
            too_big
        );
        assert_eq!(id_of(step(ListedSize::Bytes(40 * MIB), 0, 0)), too_large);
        assert_eq!(step(ListedSize::Bytes(MIB), 1, 30 * MIB), None);
    }

    #[test]
    fn a_size_not_known_asks_the_file_cap_only() {
        let too_many = Some(ids::PROJECT_FONTS_NOT_LOADED_TOO_MANY.as_str());
        assert_eq!(id_of(step(ListedSize::NotRead, 2, 0)), too_many);
        assert_eq!(step(ListedSize::NotRead, 1, 64 * MIB), None);
    }

    #[test]
    fn a_file_past_the_file_cap_is_past_the_byte_cap_only_when_the_cap_would_be() {
        let too_big = Some(ids::PROJECT_FONTS_NOT_LOADED_TOO_BIG.as_str());
        let too_large = Some(ids::PROJECT_FONTS_TOO_LARGE.as_str());
        assert_eq!(id_of(step(ListedSize::PastFileCap, 0, 32 * MIB)), too_big);
        assert_eq!(id_of(step(ListedSize::PastFileCap, 0, 31 * MIB)), too_large);
    }
}
