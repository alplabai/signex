//! What the template pickers show of each template beyond its name (#3456,
//! mockup row 216): where it comes from (the user's library or an open
//! library, by name), the files it brings, its part count and a thumbnail
//! of the sheet it starts at. Read with the listing, off the update thread.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_types::reuse::summary::{SnippetThumbnail, summarize};
use signex_types::reuse::{ReuseKind, ReuseListing, ReuseScope};

use crate::app::project_sheets::load_sheet_file;

/// A folder templates are read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TemplateRoot {
    pub(crate) scope: ReuseScope,
    pub(crate) root: PathBuf,
    /// The open library the folder belongs to, by its name; `None` for the
    /// project's folder and the user's library.
    pub(crate) library: Option<String>,
}

/// One template's facts. A file that could not be read has none (zero
/// counts, no thumbnail).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TemplateFacts {
    /// The open library it comes from, by name.
    pub library: Option<String>,
    /// The sheet files a project template brings, the one it starts at
    /// first; a sheet template's own file name.
    pub sheets: Vec<String>,
    /// The board file a project template brings.
    pub board: Option<String>,
    /// Parts on the sheet it starts at, power ports left out.
    pub parts: usize,
    /// The paper size of the sheet it starts at.
    pub paper: Option<String>,
    pub thumbnail: Arc<SnippetThumbnail>,
}

/// A listing with the facts of each entry, by its file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TemplateRead {
    pub listing: ReuseListing,
    pub facts: HashMap<PathBuf, TemplateFacts>,
}

/// List the `kind` templates under every root and read each one's facts.
/// Blocking.
pub(crate) fn read_templates(roots: &[TemplateRoot], kind: ReuseKind) -> TemplateRead {
    let mut read = TemplateRead::default();
    let mut seen: Vec<&Path> = Vec::new();
    for root in roots {
        // An open library kept in the user's library folder is read once.
        if seen.contains(&root.root.as_path()) {
            continue;
        }
        seen.push(&root.root);
        let listing = signex_types::reuse::list(&[(root.scope, root.root.clone())], &[kind]);
        for entry in &listing.entries {
            let mut facts = facts_of(kind, &entry.file);
            facts.library = root.library.clone();
            read.facts.insert(entry.file.clone(), facts);
        }
        read.listing.entries.extend(listing.entries);
        read.listing.unreadable.extend(listing.unreadable);
    }
    read.listing
        .entries
        .sort_by(|a, b| (a.kind, a.scope, &a.name).cmp(&(b.kind, b.scope, &b.name)));
    read
}

fn facts_of(kind: ReuseKind, file: &Path) -> TemplateFacts {
    match kind {
        ReuseKind::ProjectTemplate => project_facts(file),
        ReuseKind::SheetTemplate | ReuseKind::Snippet | ReuseKind::DeviceSheet => {
            let name = file
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string);
            let mut facts = sheet_facts(file);
            facts.sheets = name.into_iter().collect();
            facts
        }
        // A frame template is no circuit template: this picker never lists it.
        ReuseKind::FrameTemplate => TemplateFacts::default(),
    }
}

/// The part count, paper and thumbnail of the sheet at `file`.
fn sheet_facts(file: &Path) -> TemplateFacts {
    let Ok(Some(sheet)) = load_sheet_file(file) else {
        return TemplateFacts::default();
    };
    let summary = summarize(&sheet);
    TemplateFacts {
        parts: summary.parts,
        paper: Some(sheet.paper_size.clone()),
        thumbnail: Arc::new(summary.thumbnail),
        ..TemplateFacts::default()
    }
}

/// A project template folder's sheets and board, and the facts of the sheet
/// it starts at.
fn project_facts(folder: &Path) -> TemplateFacts {
    let Ok(file) = signex_types::reuse::project_template_file(folder) else {
        return TemplateFacts::default();
    };
    let Ok(data) = signex_types::project::parse_project(&file) else {
        return TemplateFacts::default();
    };
    let first = data
        .schematic_root
        .clone()
        .or_else(|| data.sheets.first().map(|sheet| sheet.filename.clone()));
    // Only a sheet inside the folder is read, as Create reads it (#3519).
    let mut facts = first
        .as_ref()
        .filter(|name| super::store::inside(folder, name).is_ok())
        .map(|name| sheet_facts(&folder.join(name)))
        .unwrap_or_default();
    facts.sheets = first.iter().cloned().collect();
    facts.sheets.extend(
        data.sheets
            .iter()
            .map(|sheet| sheet.filename.clone())
            .filter(|name| Some(name) != first.as_ref()),
    );
    facts.board = data.pcb_file.clone();
    facts
}
