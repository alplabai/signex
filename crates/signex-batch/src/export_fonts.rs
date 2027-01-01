//! The project faces a schematic PDF or PNG draws its texts in (#4480), as
//! the app's export takes them: the project's listed font files read
//! through the file port in the app's order and within its caps, each judged
//! by the verdict the app's fonts tab gives (`signex_output::
//! project_font_check`), and each face drawn as its export check says. A
//! headless run has no installed fonts and no other project open, so only
//! the bundled families are reserved. What the app says in Messages of a
//! file it does not load is said here once per run, and so is a listed file
//! that is not there (the fonts tab marks it missing) or that is reached
//! through a link out of the project folder (not read here; the app follows
//! it). A family the export could not draw is warned of in the app's words.
//! Rules:
//! `docs/PROJECT_TAB.md`, "Fonts".

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use pcb_geom::ProjectFace;
use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_output::project_font_check::collection::{is_collection, is_listed};
use signex_output::project_font_check::{
    CapStop, FileToJudge, FileVerdict, ListedSize, absent_families, cap_step, families_listing,
    judge_font_file, listed_paths, not_loaded,
};
use signex_output::{FaceChecks, ProjectFaces, UndrawnFont, check_export_face};
use signex_types::font::is_bundled_family;
use signex_types::project::{
    MAX_PROJECT_FONT_BYTES, MAX_PROJECT_FONT_FILES, MAX_PROJECT_FONT_TOTAL_BYTES,
    ProjectFontFamily, is_project_font_asset_path,
};
use signex_types::schematic::{FontUses, SchematicSheet};

use crate::files::{FileError, ProjectFiles};
use crate::project::Project;

#[cfg(test)]
#[path = "export_fonts_tests.rs"]
mod tests;

/// What a run read of the project's fonts for its schematic exports.
#[derive(Debug, Default)]
pub(crate) struct ExportFonts {
    /// Per accepted file, its faces and the families (lower case) it was
    /// accepted for, by path.
    files: BTreeMap<String, (Vec<ProjectFace>, Vec<String>)>,
    /// Each face's export check.
    checks: FaceChecks,
    /// Each listed family (lower case) as the project spells it.
    spelled: BTreeMap<String, String>,
    /// What the read says of the files it did not load, in the app's
    /// Messages words, each once.
    pub(crate) notes: Vec<String>,
}

impl ExportFonts {
    /// The faces an export of `sheets` draws in: those of the families its
    /// texts are in first, as the app's export orders them.
    pub(crate) fn faces<'a>(
        &self,
        sheets: impl IntoIterator<Item = &'a SchematicSheet>,
    ) -> ProjectFaces {
        if self.files.is_empty() {
            return ProjectFaces::default();
        }
        let mut uses = FontUses::default();
        for sheet in sheets {
            uses.add_sheet(sheet);
        }
        let files = self.files.values().cloned().collect();
        ProjectFaces::new(files, &self.checks, |family| uses.texts_in(family) > 0)
    }

    /// One warning per family and reason an export reported `undrawn`
    /// (`PdfOutput::undrawn_fonts`), the family as the project spells it:
    /// the app's words.
    pub(crate) fn warnings(&self, undrawn: &[(String, UndrawnFont)]) -> Vec<String> {
        (undrawn.iter())
            .map(|(family, why)| {
                let shown = self.spelled.get(family).unwrap_or(family);
                terminal_safe(&why.warning(shown).render_en_us())
            })
            .collect()
    }
}

/// Read the project's listed font files through `files` and judge each as
/// the app's fonts tab does.
pub(crate) fn read_export_fonts(files: &dyn ProjectFiles, project: &Project) -> ExportFonts {
    let fonts = project.data.project_fonts().unwrap_or_default();
    let mut read = ExportFonts {
        spelled: spellings(&fonts),
        ..ExportFonts::default()
    };
    let mut said: Vec<Translatable> = Vec::new();
    let (mut count, mut total) = (0usize, 0u64);
    for path in listed_paths(&fonts) {
        let target = project.dir.join(&path);
        // A file outside the project through a link is not read, as the
        // board strings' read leaves it; the app follows the link.
        if is_project_font_asset_path(&path) && files.escapes_through_symlink(&project.dir, &target)
        {
            let why = Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_LINK_OUT);
            say(&mut said, not_loaded(&path, why));
            continue;
        }
        let bytes = match read_listed(files, &target, &path, count, total) {
            Listed::Bytes(bytes) => bytes,
            // The fonts tab marks such a file missing.
            Listed::Missing => {
                let why = Translatable::new(ids::PROJECT_FONTS_FILE_MISSING);
                say(&mut said, not_loaded(&clipped(&path), why));
                continue;
            }
            Listed::Refused(why) => {
                say(&mut said, not_loaded(&path, why));
                continue;
            }
            // The port does not give the size first, so the bytes it read
            // to learn the file is too large count toward both caps: a
            // project cannot make a run read without bound. The app, which
            // knows the size unread, charges nothing here.
            Listed::TooLarge(why) => {
                say(&mut said, not_loaded(&path, why));
                count += 1;
                total = total.saturating_add(MAX_PROJECT_FONT_BYTES + 1);
                continue;
            }
            // The first file past a cap is named once and reading stops.
            Listed::Capped(why) => {
                say(&mut said, not_loaded(&path, why));
                break;
            }
        };
        // What was read is spent, accepted or not.
        count += 1;
        total = total.saturating_add(bytes.len() as u64);
        let listed = families_listing(&fonts, &path);
        match judge_file(&path, bytes, &listed, &mut total) {
            Ok((faces, families)) => {
                for why in absent_families(&listed, &families) {
                    say(&mut said, not_loaded(&path, why));
                }
                keep_file(&mut read, path, faces, &listed, &families);
            }
            Err(why) => say(&mut said, not_loaded(&path, why)),
        }
    }
    read.notes = (said.iter())
        .map(|line| format!("signex-batch: {}", terminal_safe(&line.render_en_us())))
        .collect();
    read
}

/// The most characters of a listed path that is not a font asset path a
/// line shows: such a path is whatever the project file holds.
const MAX_SHOWN_PATH_CHARS: usize = 120;

/// `path` as a line shows it: a font asset path whole (its name is letters,
/// digits, `-` and `_`), any other cut to [`MAX_SHOWN_PATH_CHARS`].
fn clipped(path: &str) -> String {
    if is_project_font_asset_path(path) || path.chars().count() <= MAX_SHOWN_PATH_CHARS {
        return path.to_string();
    }
    let kept: String = path.chars().take(MAX_SHOWN_PATH_CHARS).collect();
    format!("{kept}...")
}

/// `line` with each control character written as its escape, so a name
/// from the project file or a font file cannot drive the terminal the run
/// prints to.
fn terminal_safe(line: &str) -> String {
    let mut safe = String::with_capacity(line.len());
    for ch in line.chars() {
        if ch.is_control() {
            safe.extend(ch.escape_default());
        } else {
            safe.push(ch);
        }
    }
    safe
}

/// What reading one listed file gave.
enum Listed {
    Bytes(Vec<u8>),
    /// Not a font asset path, gone, or a folder in its place: the fonts tab
    /// marks it missing.
    Missing,
    /// Not read, for this reason.
    Refused(Translatable),
    /// Larger than a project font may be, for this reason. The port read
    /// one byte past the file cap to learn so, and that read is charged.
    TooLarge(Translatable),
    /// Past a project cap, for this reason: no later file is read.
    Capped(Translatable),
}

/// Read the listed file `path` at `target`, `count` files and `total`
/// bytes having been read, within the caps the app's read keeps
/// ([`cap_step`]: asked before the read with the size not known, then with
/// what the read found).
fn read_listed(
    files: &dyn ProjectFiles,
    target: &Path,
    path: &str,
    count: usize,
    total: u64,
) -> Listed {
    let is_file = || files.has_entry(target) && !files.is_folder(target);
    if !is_project_font_asset_path(path) || !is_file() {
        return Listed::Missing;
    }
    let (max_files, max_total) = (MAX_PROJECT_FONT_FILES, MAX_PROJECT_FONT_TOTAL_BYTES);
    let step = |size| match cap_step(path, size, count, total, max_files, max_total)? {
        CapStop::Capped(why) => Some(Listed::Capped(why)),
        CapStop::TooLarge(why) => Some(Listed::TooLarge(why)),
    };
    if let Some(stop) = step(ListedSize::NotRead) {
        return stop;
    }
    match files.read_capped(target, MAX_PROJECT_FONT_BYTES) {
        Ok(bytes) => step(ListedSize::Bytes(bytes.len() as u64)).unwrap_or(Listed::Bytes(bytes)),
        Err(FileError::NotFound) => Listed::Missing,
        Err(_) if !is_file() => Listed::Missing,
        Err(FileError::TooLarge { .. }) => {
            step(ListedSize::PastFileCap).unwrap_or(Listed::Refused(unread(path)))
        }
        Err(_) => Listed::Refused(unread(path)),
    }
}

/// Why a listed file that is there was not read.
fn unread(path: &str) -> Translatable {
    Translatable::new(ids::PROJECT_FONTS_UNREAD).arg("file", path.to_string())
}

/// The faces of the file at `path` listed under `listed` and the family
/// names it registers, if the fonts tab's verdict accepts it; the faces cut
/// out of a collection are charged to `total`.
fn judge_file(
    path: &str,
    bytes: Vec<u8>,
    listed: &[&str],
    total: &mut u64,
) -> Result<(Vec<ProjectFace>, Vec<String>), Translatable> {
    let faces = pcb_geom::project_faces(path, Arc::new(bytes.clone()));
    let is_cut = is_collection(&bytes);
    let FileVerdict { cut, families } = judge_font_file(FileToJudge {
        path,
        bytes,
        listed,
        is_reserved: &is_bundled_family,
        loaded: &[],
        budget: MAX_PROJECT_FONT_TOTAL_BYTES.saturating_sub(*total),
        max_total_bytes: MAX_PROJECT_FONT_TOTAL_BYTES,
    })?;
    if is_cut {
        let cut_bytes: u64 = cut.iter().map(|face| face.bytes.len() as u64).sum();
        *total = total.saturating_add(cut_bytes);
    }
    Ok((faces, families))
}

/// Keep the faces of the accepted file at `path` for the families of
/// `listed` its faces register (`families`), with each face's export check.
fn keep_file(
    read: &mut ExportFonts,
    path: String,
    faces: Vec<ProjectFace>,
    listed: &[&str],
    families: &[String],
) {
    let names: Vec<&str> = families.iter().map(String::as_str).collect();
    let accepted: Vec<String> = (listed.iter())
        .filter(|family| is_listed(&names, family))
        .map(|family| pcb_geom::listed_family(family))
        .collect();
    if faces.is_empty() || accepted.is_empty() {
        return;
    }
    for face in &faces {
        (read.checks).insert(face.face.id().clone(), check_export_face(&face.face));
    }
    read.files.insert(path, (faces, accepted));
}

/// Say `line` unless it was said already.
fn say(said: &mut Vec<Translatable>, line: Translatable) {
    if !said.contains(&line) {
        said.push(line);
    }
}

/// Each listed family (lower case) as the list first spells it.
fn spellings(fonts: &[ProjectFontFamily]) -> BTreeMap<String, String> {
    let mut spelled = BTreeMap::new();
    for family in fonts {
        (spelled.entry(pcb_geom::listed_family(&family.family)))
            .or_insert_with(|| family.family.trim().to_string());
    }
    spelled
}
