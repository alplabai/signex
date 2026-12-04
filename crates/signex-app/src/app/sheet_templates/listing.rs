//! The read of the frame template folders (#3510): every `.snxsht` in
//! `templates/frames` of each root, not recursive, parsed on the worker. A
//! file that cannot be read or parsed is a problem and never stops the
//! others. Each id is kept once, from the first root (the project, then the
//! libraries in open order), ahead of the built-ins.
//!
//! The folder is listed by `signex_types::reuse::list` and a file read by
//! `project_sheets::read_confined`, the reads the template and sheet
//! listings already use (`docs/architecture/io-census.md`).

use std::path::{Path, PathBuf};

use signex_output::template::{Template, load_builtin, parse_template};
use signex_types::reuse::{ReuseKind, ReuseScope};

use super::{TemplateOrigin, UserTemplate};
use crate::app::project_sheets::read_confined;

/// A folder frame templates are read under: a project's or a library's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameRoot {
    pub origin: TemplateOrigin,
    /// The project or library folder; the templates are in its
    /// `templates/frames`.
    pub dir: PathBuf,
}

/// Something a listing could not use, said once in Messages.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FrameProblem {
    /// A folder could not be listed; the text names it and why.
    Folder(String),
    /// A file could not be read or parsed: the error's own words.
    Unreadable { file: PathBuf, error: String },
    /// A template not listed because `kept` has the same `id` and comes
    /// first. `hidden` is the hidden file's path, or a built-in's name.
    Shadowed {
        hidden: String,
        kept: PathBuf,
        id: String,
    },
}

/// What a read of the folders found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrameListing {
    /// Each id once, in root order.
    pub templates: Vec<UserTemplate>,
    pub problems: Vec<FrameProblem>,
}

/// One file read: its template, `None` when it went away since it was
/// listed, or why it could not be used.
struct ReadFile {
    origin: TemplateOrigin,
    file: PathBuf,
    read: Result<Option<Template>, String>,
}

/// Blocking: the frame templates under `roots`, in root order. A folder
/// that two roots share is read once.
pub fn read_frame_templates(roots: &[FrameRoot]) -> FrameListing {
    let mut files = Vec::new();
    let mut problems = Vec::new();
    let mut seen: Vec<&Path> = Vec::new();
    for root in roots {
        if seen.contains(&root.dir.as_path()) {
            continue;
        }
        seen.push(&root.dir);
        let scope = match root.origin {
            TemplateOrigin::Project => ReuseScope::Project,
            TemplateOrigin::Library(_) => ReuseScope::Library,
        };
        let folder = [(scope, root.dir.clone())];
        let listing = signex_types::reuse::list(&folder, &[ReuseKind::FrameTemplate]);
        problems.extend(listing.unreadable.into_iter().map(FrameProblem::Folder));
        for entry in listing.entries {
            let read = template_in(&entry.file, &entry.name);
            files.push(ReadFile {
                origin: root.origin.clone(),
                file: entry.file,
                read,
            });
        }
    }
    merged(files, problems)
}

/// The template in `file`, its id the file's `id` or else `stem`.
fn template_in(file: &Path, stem: &str) -> Result<Option<Template>, String> {
    match read_confined(None, file) {
        Ok(Some(text)) => parse_template(&text, stem)
            .map(Some)
            .map_err(|error| error.to_string()),
        Ok(None) => Ok(None),
        Err(unreadable) => Err(unreadable.to_string()),
    }
}

/// Keep the first template of each id, in `files` order; a later one, and a
/// built-in of a kept id, are named as shadowed.
fn merged(files: Vec<ReadFile>, mut problems: Vec<FrameProblem>) -> FrameListing {
    let mut templates: Vec<UserTemplate> = Vec::new();
    for ReadFile { origin, file, read } in files {
        let template = match read {
            Ok(Some(template)) => template,
            Ok(None) => continue,
            Err(error) => {
                problems.push(FrameProblem::Unreadable { file, error });
                continue;
            }
        };
        let id = &template.id;
        if let Some(kept) = templates.iter().find(|kept| &kept.template.id == id) {
            problems.push(FrameProblem::Shadowed {
                hidden: file.display().to_string(),
                kept: kept.file.clone(),
                id: id.0.clone(),
            });
            continue;
        }
        if let Some(builtin) = load_builtin(id) {
            problems.push(FrameProblem::Shadowed {
                hidden: builtin.display_name,
                kept: file.clone(),
                id: id.0.clone(),
            });
        }
        templates.push(UserTemplate {
            origin,
            file,
            template,
        });
    }
    FrameListing {
        templates,
        problems,
    }
}
