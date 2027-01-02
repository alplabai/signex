//! The files of snippets and templates (#1283, #3456). Every function here
//! blocks: run it off the update thread.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use crate::app::engine_ids::app_ids;
use signex_i18n::{Arg, I18n, MessageId, ids};
use signex_types::project::{ProjectData, SheetEntry};
use signex_types::reuse::template::{apply_project_template, apply_sheet_template_content};
use signex_types::schematic::SchematicSheet;

use crate::app::handlers::dock::project_navigation::add_io::create_noclobber;
use crate::app::project_sheets::load_sheet_file;
use crate::app::state::CaseFold;
use crate::app::state::scope::path_key_with;

/// Write `text` as the snippet file `file`, its folder made if missing. An
/// existing snippet of that name is replaced only when `overwrite`; else the
/// write is refused and the file left as it is.
pub(crate) fn write_snippet(file: &Path, text: &str, overwrite: bool) -> Result<(), String> {
    if overwrite {
        return signex_types::atomic_io::atomic_write(file, text.as_bytes())
            .map_err(|error| error.to_string());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    }
    create_noclobber(file, |out| out.write_all(text.as_bytes())).map_err(|error| {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            "a snippet of that name exists; give `overwrite=true` to replace it".to_string()
        } else {
            error.to_string()
        }
    })
}

/// `sheet` with the sheet template at `template` on it: its frame and its
/// circuit, the parts numbered on from `counters` (#3456).
pub(crate) fn sheet_from_template(
    mut sheet: SchematicSheet,
    template: &Path,
    counters: &mut HashMap<String, u32>,
) -> Result<SchematicSheet, String> {
    let source = load_sheet_file(template)?
        .ok_or_else(|| said_of(ids::SETUP_TEMPLATE_NO_SHEET, template))?;
    apply_sheet_template_content(&source, &mut sheet, &mut app_ids(), counters);
    Ok(sheet)
}

/// What a project template gives a new project, read before the project is
/// made: its settings, the sheet it starts at, its other sheets and its
/// board (#3456).
#[derive(Debug, Clone)]
pub(crate) struct ProjectTemplate {
    data: ProjectData,
    sheet: Option<SchematicSheet>,
    /// The other listed sheets, by the file name the template lists.
    others: Vec<(SheetEntry, SchematicSheet)>,
    /// The board file's bytes, when the template names one.
    board: Option<Vec<u8>>,
}

/// A file name a template lists, as a path inside the template folder:
/// relative and never above it.
pub(super) fn inside(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let relative = Path::new(name);
    let stays = relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if name.trim().is_empty() || !stays {
        return Err(said(
            ids::SETUP_TEMPLATE_NOT_INSIDE,
            &[("folder", shown(folder)), ("name", Arg::from(name))],
        ));
    }
    Ok(folder.join(relative))
}

/// The refusal `id` of this path in the catalog's en-US words. It is worked
/// out off the update thread, where no UI language is at hand, and goes on
/// inside an error text, as the new project's other refusals do.
fn said(id: MessageId, args: &[(&str, Arg)]) -> String {
    I18n::en_us().message_plain(id, args)
}

/// [`said`] of a refusal whose one argument is the file or folder `path`.
fn said_of(id: MessageId, path: &Path) -> String {
    said(id, &[("path", shown(path))])
}

/// `path` as a message shows it.
fn shown(path: &Path) -> Arg {
    Arg::from(path.display().to_string())
}

/// Read the project template in `folder`: its one `.snxprj`, the sheet it
/// starts at (its root, else its first listed sheet), its other sheets and
/// its board. A listed file that cannot be read refuses the template.
pub(crate) fn read_project_template(folder: &Path) -> Result<ProjectTemplate, String> {
    if !folder.is_dir() {
        return Err(said_of(ids::SETUP_TEMPLATE_NO_PROJECT, folder));
    }
    let file = signex_types::reuse::project_template_file(folder)?;
    let data = signex_types::project::parse_project(&file)
        .map_err(|error| format!("{}: {error}", file.display()))?;
    let first = data
        .schematic_root
        .clone()
        .or_else(|| data.sheets.first().map(|sheet| sheet.filename.clone()));
    let sheet = match &first {
        Some(name) => load_sheet_file(&inside(folder, name)?)?,
        None => None,
    };
    let mut others = Vec::new();
    for entry in data
        .sheets
        .iter()
        .filter(|e| Some(&e.filename) != first.as_ref())
    {
        let path = inside(folder, &entry.filename)?;
        let other = load_sheet_file(&path)?
            .ok_or_else(|| said_of(ids::SETUP_TEMPLATE_LISTED_MISSING, &path))?;
        others.push((entry.clone(), other));
    }
    let board = match &data.pcb_file {
        Some(name) => {
            let path = inside(folder, name)?;
            signex_types::listed_files::may_read_as_board(&path)
                .map_err(|why| format!("{} {why}", path.display()))?;
            Some(std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?)
        }
        None => None,
    };
    Ok(ProjectTemplate {
        data,
        sheet,
        others,
        board,
    })
}

/// Put `template` on the project just made at `project_file` and on its
/// first sheet `sheet_file`: its settings, the content of the sheet it
/// starts at, its other sheets copied under their names, and its board as
/// `<project>.snxpcb`. Each file written is new (never over another) and is
/// recorded in `created` with the folder it asked for, so a failed creation
/// takes both back.
pub(crate) fn apply_project_template_to(
    template: &ProjectTemplate,
    project_file: &Path,
    sheet_file: &Path,
    created: &mut Made,
) -> Result<(), String> {
    let mut data = signex_types::project::parse_project(project_file)
        .map_err(|error| format!("{}: {error}", project_file.display()))?;
    for (path, bytes) in put_project_template(template, project_file, sheet_file, &mut data)? {
        write_new(&path, &bytes, created)?;
    }
    signex_types::project::write_project(project_file, &data)
        .map_err(|error| format!("{}: {error}", project_file.display()))?;
    if template.sheet.is_none() {
        return Ok(());
    }
    let made = load_sheet_file(sheet_file)?
        .ok_or_else(|| said_of(ids::SETUP_TEMPLATE_NOT_WRITTEN, sheet_file))?;
    let Some(root) = template.first_sheet(made.uuid) else {
        return Ok(());
    };
    let text = encode(root, sheet_file)?;
    signex_types::atomic_io::atomic_write(sheet_file, text.as_bytes())
        .map_err(|error| format!("{}: {error}", sheet_file.display()))
}

impl ProjectTemplate {
    /// The sheet the template starts at, as the new project's own sheet
    /// `id`. The whole sheet, numbered as the template numbers it: the other
    /// sheets keep their designators too.
    pub(crate) fn first_sheet(&self, id: uuid::Uuid) -> Option<SchematicSheet> {
        let mut root = self.sheet.clone()?;
        root.uuid = id;
        Some(root)
    }
}

/// Put `template` on `data`, the new project at `project_file` whose own
/// sheet is `sheet_file`; the other files it brings, each to be written new.
pub(crate) fn put_project_template(
    template: &ProjectTemplate,
    project_file: &Path,
    sheet_file: &Path,
    data: &mut ProjectData,
) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let dir = project_file
        .parent()
        .ok_or_else(|| said_of(ids::SETUP_TEMPLATE_NO_FOLDER, project_file))?;
    refuse_sheet_named_as_root(template, dir, sheet_file)?;
    apply_project_template(&template.data, data);
    let mut files = Vec::new();
    for (entry, sheet) in &template.others {
        let path = inside(dir, &entry.filename)?;
        let mut copy = sheet.clone();
        copy.uuid = crate::app::engine_ids::next_app_id();
        let text = encode(copy, &path)?;
        files.push((path, text.into_bytes()));
        let listed = data
            .sheets
            .iter()
            .any(|e| e.filename.eq_ignore_ascii_case(&entry.filename));
        if !listed {
            data.sheets.push(entry.clone());
        }
    }
    if let Some(board) = &template.board {
        let stem = project_file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("board");
        let name = format!("{stem}.snxpcb");
        files.push((dir.join(&name), board.clone()));
        data.pcb_file = Some(name);
    }
    Ok(files)
}

/// A template sheet listed under the name the new project's own sheet
/// takes (`<project>.snxsch`, in any case: the new folder's volume is not
/// probed) would land on that sheet: the template is refused, with the
/// reason, before any of its files is written (#3519).
fn refuse_sheet_named_as_root(
    template: &ProjectTemplate,
    dir: &Path,
    sheet_file: &Path,
) -> Result<(), String> {
    let fold = CaseFold::from_probe(true);
    let root = path_key_with(sheet_file, fold);
    for (entry, _) in &template.others {
        if path_key_with(&inside(dir, &entry.filename)?, fold) == root {
            let project = sheet_file.file_stem().unwrap_or_default().to_string_lossy();
            return Err(said(
                ids::SETUP_TEMPLATE_SHEET_NAMED_AS_ROOT,
                &[
                    ("sheet", Arg::from(entry.filename.as_str())),
                    ("project", Arg::from(project.into_owned())),
                ],
            ));
        }
    }
    Ok(())
}

fn encode(sheet: SchematicSheet, path: &Path) -> Result<String, String> {
    signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Write `bytes` as the new file `path`, its folder made when missing;
/// refused when a file is there. Each folder level made for it is recorded
/// in `created` as it is made, so a write that fails after making it still
/// takes it back, and a folder that was there is never taken (#3581).
fn write_new(path: &Path, bytes: &[u8], created: &mut Made) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        created
            .make_folder(parent)
            .map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    create_noclobber(path, |out| out.write_all(bytes))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    created.push(path.to_path_buf());
    Ok(())
}

/// What a creation put on disk, so a failure can take it back: the files it
/// wrote, and the folders it made for them, each recorded as it is made
/// (#3580, #3581).
#[derive(Debug, Default)]
pub(crate) struct Made {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}

impl Made {
    /// A file this creation wrote.
    pub(crate) fn push(&mut self, file: PathBuf) {
        self.files.push(file);
    }

    /// Blocking: make `dir` and any missing folder above it through the
    /// interim io_ports helper (not yet an ADR-0006 port; #3581 stays open
    /// for it), recording each level this call made, also when a deeper
    /// level then fails.
    pub(crate) fn make_folder(&mut self, dir: &Path) -> std::io::Result<()> {
        crate::io_ports::create_folders(dir, &mut self.dirs)
    }

    pub(crate) fn files(&self) -> &[PathBuf] {
        &self.files
    }

    /// The folders strictly inside the new folder `root`, deepest first:
    /// those it made and those its files are in. Only for a `root` this
    /// creation made, where every folder inside is its own.
    pub(crate) fn subfolders_within(&self, root: &Path) -> Vec<PathBuf> {
        let parents = self.files.iter().filter_map(|file| file.parent());
        let made = self.dirs.iter().map(PathBuf::as_path);
        subfolders_within(parents.chain(made), root)
    }

    /// The folders strictly inside `root` this creation made, deepest first:
    /// what it takes back in a folder that was already there, where a
    /// subfolder it did not make is never its own (#3581). Pure.
    pub(crate) fn made_within(&self, root: &Path) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = self
            .dirs
            .iter()
            .filter(|dir| dir.starts_with(root) && dir.as_path() != root)
            .cloned()
            .collect();
        sort_deepest_first(&mut found);
        found
    }
}

/// The folders strictly inside `root` that hold `dirs` (each of `dirs` and
/// its parents up to `root`), deepest first: what a failed write takes back
/// after its files, so no folder it made is left to block a retry (#3519).
/// Pure: nothing is probed.
pub(crate) fn subfolders_within<'a>(
    dirs: impl IntoIterator<Item = &'a Path>,
    root: &Path,
) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = dirs
        .into_iter()
        .flat_map(Path::ancestors)
        .filter(|dir| dir.starts_with(root) && *dir != root)
        .map(Path::to_path_buf)
        .collect();
    sort_deepest_first(&mut found);
    found
}

/// Deepest first, each folder once.
fn sort_deepest_first(dirs: &mut Vec<PathBuf>) {
    let depth = |dir: &PathBuf| dir.components().count();
    dirs.sort_by(|a, b| depth(b).cmp(&depth(a)).then_with(|| a.cmp(b)));
    dirs.dedup();
}
