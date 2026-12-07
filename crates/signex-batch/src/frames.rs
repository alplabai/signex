//! The sheet frame templates a PDF draws with: the project's own `.snxsht`
//! files, read through the port, then the built-ins.
//!
//! The GUI's `TemplateSet` reads the same `templates/frames` folder of the
//! project and of every open library. A headless run has no open libraries,
//! so only the project's folder is read (see the gaps in `pdf.rs`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_output::context::FrameTemplates;
use signex_output::template::{Template, TemplateId, load_builtin, parse_template};
use signex_types::reuse::{FRAME_EXTENSION, ReuseKind, checked_name};
use signex_types::schematic::SchematicSheet;

use crate::files::{FileError, MAX_FILE_BYTES, ProjectFiles};

/// The project's frame templates, each id once. Without any, a sheet's
/// template is a built-in or [`Template::standard`], as in
/// `signex_output::context::BuiltinTemplates`.
#[derive(Debug, Default)]
pub(crate) struct ProjectFrames {
    user: Vec<Template>,
}

impl ProjectFrames {
    /// The templates in `<project dir>/templates/frames`, read only when a
    /// sheet names a template at all. A file that cannot be used is a note
    /// and never stops the others; the first file of an id wins.
    pub(crate) fn read(
        files: &dyn ProjectFiles,
        dir: &Path,
        sheets: &HashMap<PathBuf, SchematicSheet>,
        notes: &mut Vec<String>,
    ) -> Self {
        let mut frames = Self::default();
        if !sheets.values().any(|sheet| sheet.page_template.is_some()) {
            return frames;
        }
        let folder = ReuseKind::FrameTemplate.folder(dir);
        let entries = match files.list(&folder) {
            Ok(entries) => entries,
            Err(FileError::NotFound) => return frames,
            Err(why) => {
                notes.push(format!(
                    "PDF: frame templates in {} cannot be listed: {why}",
                    folder.display()
                ));
                return frames;
            }
        };
        let mut seen: HashSet<TemplateId> = HashSet::new();
        for (path, stem) in entries.iter().filter_map(|entry| template_file(entry)) {
            match read_template(files, path, stem) {
                Ok(Some(template)) => {
                    if seen.insert(template.id.clone()) {
                        frames.user.push(template);
                    } else {
                        notes.push(format!(
                            "PDF: frame template {} has the id `{}` of an earlier file and is not used",
                            path.display(),
                            template.id.0
                        ));
                    }
                }
                Ok(None) => {}
                Err(why) => notes.push(format!(
                    "PDF: frame template {} cannot be used: {why}",
                    path.display()
                )),
            }
        }
        frames
    }

    /// The frame template of every sheet that names one, by sheet path: what
    /// the PDF options carry as `sheet_templates`.
    pub(crate) fn for_pages<'a>(
        &self,
        sheets: impl Iterator<Item = (&'a Path, &'a SchematicSheet)>,
    ) -> HashMap<PathBuf, Template> {
        sheets
            .filter(|(_, sheet)| sheet.page_template.is_some())
            .map(|(path, sheet)| (path.to_path_buf(), self.for_sheet(sheet).into_owned()))
            .collect()
    }
}

impl FrameTemplates for ProjectFrames {
    fn for_sheet(&self, sheet: &SchematicSheet) -> Cow<'_, Template> {
        let Some(id) = sheet.page_template.as_deref() else {
            return Cow::Owned(Template::standard());
        };
        if let Some(user) = self.user.iter().find(|template| template.id.0 == id) {
            return Cow::Borrowed(user);
        }
        Cow::Owned(load_builtin(&TemplateId::from(id)).unwrap_or_else(Template::standard))
    }
}

/// `path` and its stem when it is a frame template file name: the
/// `.snxsht` extension in any case, and a name the project may hold.
fn template_file(path: &Path) -> Option<(&Path, &str)> {
    let is_frame = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(FRAME_EXTENSION));
    let stem = path.file_stem()?.to_str()?;
    let named_ok = checked_name(stem).is_ok_and(|checked| checked == stem);
    (is_frame && named_ok).then_some((path, stem))
}

/// The template in `path`, its id the file's own or else `stem`; `None` when
/// the file went away since it was listed.
fn read_template(
    files: &dyn ProjectFiles,
    path: &Path,
    stem: &str,
) -> Result<Option<Template>, String> {
    let bytes = match files.read_capped(path, MAX_FILE_BYTES) {
        Ok(bytes) => bytes,
        Err(FileError::NotFound) => return Ok(None),
        Err(why) => return Err(why.to_string()),
    };
    let text = String::from_utf8(bytes).map_err(|_| "it is not UTF-8 text".to_string())?;
    parse_template(&text, stem)
        .map(Some)
        .map_err(|error| error.to_string())
}
