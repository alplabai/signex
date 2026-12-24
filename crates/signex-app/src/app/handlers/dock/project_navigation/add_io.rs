//! Blocking file work behind the Add Existing / Add New flows. Each function
//! runs on a `spawn_blocking` worker (never inside `update`) and reports a
//! failure as text, which the completion handler sends to the Messages panel.

use std::path::{Path, PathBuf};

use crate::app::handlers::document_files::store_create::{NotCreated, StoreFiles};
use crate::app::project_entry_disk::EntryPatch;
use crate::app::state::library_entry::is_inside_project;
use crate::app::state::scope::CaseFold;
use crate::app::state::untrusted_file::UntrustedRead;
use crate::io_ports::{LocalRegularFiles, RegularFileRead};
use crate::persist::SaveClaim;

/// Run `work` on the blocking pool; a worker that died becomes the error.
pub(crate) async fn on_blocking_pool<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    crate::io_ports::worker::run_job(work)
        .await
        .and_then(|done| done)
}

/// [`on_blocking_pool`] for a write that holds `claim` while it runs.
pub(crate) async fn on_blocking_pool_holding<T: Send + 'static>(
    claim: SaveClaim,
    write: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    on_blocking_pool(move || claim.hold(write)).await
}

/// One picked file of an Add Existing batch, planned in `update` (pure path
/// maths) and carried out on the worker.
pub(crate) enum ExistingPlan {
    /// Already inside the project directory — register as is.
    InProject(PathBuf),
    /// A `.snxlib` outside the project: registered where it is, copying
    /// nothing. A library is a directory (`symbols/`, `footprints/`, `sims/`
    /// and any version-control setup sit beside the `.snxlib`), so copying
    /// the one file would leave its rows dangling (#1214).
    InPlace(PathBuf),
    /// Outside — copy to `dest` first.
    Copy { src: PathBuf, dest: PathBuf },
    /// The pick has no file name.
    Unnamed(PathBuf),
}

/// Inside-the-project is the same fold-aware call the registration makes, so
/// copy-or-in-place and the stored kind cannot disagree.
pub(crate) fn plan_existing(project_dir: &Path, picked: PathBuf, fold: CaseFold) -> ExistingPlan {
    if is_inside_project(project_dir, &picked, fold) {
        return ExistingPlan::InProject(picked);
    }
    if is_snxlib(&picked) {
        return ExistingPlan::InPlace(picked);
    }
    match picked.file_name() {
        Some(name) => ExistingPlan::Copy {
            dest: project_dir.join(name),
            src: picked,
        },
        None => ExistingPlan::Unnamed(picked),
    }
}

pub(crate) fn is_snxlib(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("snxlib"))
}

/// Carry out one plan; `Ok` is the path to register.
pub(crate) fn run_existing(plan: ExistingPlan) -> Result<PathBuf, String> {
    match plan {
        ExistingPlan::InProject(path) | ExistingPlan::InPlace(path) => Ok(path),
        ExistingPlan::Unnamed(path) => Err(format!("{} has no file name", path.display())),
        ExistingPlan::Copy { src, dest } => {
            let mut from = std::fs::File::open(&src)
                .map_err(|e| format!("copy of {} failed: {e}", src.display()))?;
            create_noclobber(&dest, |tmp| std::io::copy(&mut from, tmp).map(|_| ()))
                .map_err(|e| format!("copy of {} failed: {e}", src.display()))?;
            Ok(dest)
        }
    }
}

/// Copy the picked file `src` to `dest` through the document store.
pub(crate) fn copy_picked_in(
    files: &mut StoreFiles,
    src: &Path,
    dest: PathBuf,
) -> Result<PathBuf, String> {
    let failed = |why: String| format!("copy of {} failed: {why}", src.display());
    let disk: &dyn RegularFileRead = &LocalRegularFiles;
    let bytes = disk.read_capped(src, u64::MAX).map_err(|why| {
        failed(match why {
            UntrustedRead::Io(error) => error.to_string(),
            UntrustedRead::NotARegularFile => "not a regular file".to_string(),
            UntrustedRead::TooLarge { bytes } => format!("too large ({bytes} bytes)"),
        })
    })?;
    files
        .create(&dest, &bytes)
        .map_err(|why| failed(why.to_string()))?;
    Ok(dest)
}

impl crate::app::Signex {
    /// The worker body of an Add Existing copy, exposed so a regression test
    /// can run what the spawned task runs without an async runtime.
    #[doc(hidden)]
    pub fn copy_into_project_blocking(src: PathBuf, dest: PathBuf) -> Result<PathBuf, String> {
        run_existing(ExistingPlan::Copy { src, dest })
    }

    /// The worker body of Add New Schematic, exposed for the same reason.
    #[doc(hidden)]
    pub fn write_blank_schematic_blocking(path: &Path) -> Result<(), String> {
        write_blank_schematic(path)
    }
}

/// The no-clobber publish of a filled temp file, its new name flushed with
/// its folder (#3750).
pub(crate) use crate::io_ports::create_noclobber;

/// Write a blank schematic at `path`, refusing to overwrite.
pub(crate) fn write_blank_schematic(path: &Path) -> Result<(), String> {
    write_blank_schematic_with(path, None, None)
}

/// A sheet template for a new sheet and the highest designator numbers of
/// its project, which the template's parts number on from (#3456).
pub(crate) type SheetTemplateUse<'a> = (&'a Path, &'a mut std::collections::HashMap<String, u32>);

/// A new sheet of a project: blank, with the project's sheet defaults when
/// it has them (#2232), then the sheet template's frame and circuit when one
/// is named (#1283, #3456). Blocking: reads the template.
pub(crate) fn new_project_sheet(
    defaults: Option<&signex_types::project::SheetDefaults>,
    template: Option<SheetTemplateUse<'_>>,
) -> Result<signex_types::schematic::SchematicSheet, String> {
    let mut sheet = crate::app::handlers::document_files::blank_schematic_sheet_for_new_doc();
    if let Some(defaults) = defaults {
        defaults.apply(&mut sheet);
    }
    if let Some((template, counters)) = template {
        sheet = crate::app::design_reuse::sheet_from_template(sheet, template, counters)?;
    }
    Ok(sheet)
}

/// [`write_blank_schematic`] for a sheet added to a project: the sheet
/// [`new_project_sheet`] makes.
pub(crate) fn write_blank_schematic_with(
    path: &Path,
    defaults: Option<&signex_types::project::SheetDefaults>,
    template: Option<SheetTemplateUse<'_>>,
) -> Result<(), String> {
    let text = new_sheet_text(defaults, template)?;
    create_noclobber(path, |f| std::io::Write::write_all(f, text.as_bytes()))
        .map_err(|e| format!("write blank sheet to {}: {e}", path.display()))
}

/// What the file of the sheet [`new_project_sheet`] makes holds.
pub(crate) fn new_sheet_text(
    defaults: Option<&signex_types::project::SheetDefaults>,
    template: Option<SheetTemplateUse<'_>>,
) -> Result<String, String> {
    let sheet = new_project_sheet(defaults, template)?;
    signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .map_err(|e| format!("serialise blank sheet: {e}"))
}

/// Create a blank schematic at `path` and list it in the saved `.snxprj` at
/// `project_file` as `entry`, so the file and its project entry commit
/// together (#1821). Only that row is added to the saved project; unsaved
/// edits the app holds are not written. When the project cannot be updated the
/// new sheet is removed again (it was created by this call, which refuses to
/// overwrite), so no orphan sheet is left behind.
pub(crate) fn create_sheet_with_entry(
    path: &Path,
    project_file: &Path,
    entry: &str,
    fold: crate::app::state::scope::CaseFold,
    defaults: Option<&signex_types::project::SheetDefaults>,
    template: Option<SheetTemplateUse<'_>>,
) -> Result<EntryPatch, String> {
    write_blank_schematic_with(path, defaults, template)?;
    crate::app::project_entry_disk::add_sheet_entry(project_file, entry, fold).map_err(|e| {
        // The Messages panel clips a record, so the reason goes first and
        // only the file name follows.
        match std::fs::remove_file(path) {
            Ok(()) => {
                format!("the project file could not be written, so {entry} was not kept ({e})")
            }
            Err(rm) => format!(
                "the project file could not be written and {} could not be removed ({rm}); \
                 delete it by hand ({e})",
                path.display()
            ),
        }
    })
}

pub(crate) use crate::app::contracts::ChildSheetWriteError;

/// Write `sheet` as a new schematic at `path`, refusing to overwrite: the
/// child sheet created from a sheet symbol. Same temp + fsync + no-clobber
/// rename as every new document.
pub(crate) fn write_new_schematic(
    path: &Path,
    sheet: signex_types::schematic::SchematicSheet,
) -> Result<(), ChildSheetWriteError> {
    let text = signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .map_err(|e| ChildSheetWriteError::Failed(format!("serialise sheet: {e}")))?;
    // The path was checked to sit inside the project; a sub-folder it names
    // may not exist yet.
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| {
            ChildSheetWriteError::Failed(format!("create folder {}: {e}", dir.display()))
        })?;
    }
    create_noclobber(path, |f| std::io::Write::write_all(f, text.as_bytes())).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            ChildSheetWriteError::AlreadyExists
        } else {
            ChildSheetWriteError::Failed(format!("write sheet to {}: {e}", path.display()))
        }
    })
}

/// [`write_new_schematic`] through the document store: a folder it made for a
/// sheet it could not write is taken back.
pub(crate) fn create_schematic_in(
    files: &mut StoreFiles,
    path: &Path,
    sheet: signex_types::schematic::SchematicSheet,
) -> Result<(), ChildSheetWriteError> {
    let text = signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .map_err(|e| ChildSheetWriteError::Failed(format!("serialise sheet: {e}")))?;
    match files.create_with_folders(path, text.as_bytes()) {
        Ok(()) => Ok(()),
        Err(NotCreated::Exists) => Err(ChildSheetWriteError::AlreadyExists),
        Err(NotCreated::Failed(why)) => {
            let why = format!("write sheet to {}: {why}", path.display());
            Err(ChildSheetWriteError::Failed(files.undone(why)))
        }
    }
}

/// [`write_new_schematic`] on the blocking pool; a worker that died is a failure.
pub(crate) async fn write_new_schematic_off_thread(
    path: PathBuf,
    sheet: signex_types::schematic::SchematicSheet,
) -> Result<(), ChildSheetWriteError> {
    // ast-grep-ignore: no-raw-blocking-spawn (write_new_schematic does file IO itself; census edit rule)
    tokio::task::spawn_blocking(move || write_new_schematic(&path, sheet))
        .await
        .unwrap_or_else(|e| {
            Err(ChildSheetWriteError::Failed(format!(
                "worker thread failed: {e}"
            )))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_copy_to_the_same_dest_fails_and_keeps_the_first() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a.txt"), d.path().join("b.txt"));
        std::fs::write(&a, "first").unwrap();
        std::fs::write(&b, "second").unwrap();
        let proj = d.path().join("proj");
        std::fs::create_dir(&proj).unwrap();
        let dest = proj.join("x.txt");
        let plan = |src| ExistingPlan::Copy {
            src,
            dest: dest.clone(),
        };
        run_existing(plan(a)).unwrap();
        let err = run_existing(plan(b)).unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "first");
        assert_eq!(std::fs::read_dir(&proj).unwrap().count(), 1);
    }

    #[test]
    fn an_outside_snxlib_is_planned_in_place_and_copies_nothing() {
        let d = tempfile::tempdir().unwrap();
        let proj = d.path().join("proj");
        std::fs::create_dir(&proj).unwrap();
        let lib = d.path().join("Lib.snxlib");
        std::fs::write(&lib, "x").unwrap();
        let plan = plan_existing(&proj, lib.clone(), CaseFold::default());
        assert!(matches!(plan, ExistingPlan::InPlace(_)));
        assert_eq!(run_existing(plan).unwrap(), lib);
        assert_eq!(std::fs::read_dir(&proj).unwrap().count(), 0);
    }

    #[test]
    fn a_failed_copy_leaves_no_dest_file() {
        let d = tempfile::tempdir().unwrap();
        let proj = d.path().join("proj");
        std::fs::create_dir(&proj).unwrap();
        let dest = proj.join("x.txt");
        let plan = ExistingPlan::Copy {
            src: d.path().join("missing.txt"),
            dest: dest.clone(),
        };
        assert!(run_existing(plan).is_err());
        assert!(!dest.exists());
        assert_eq!(std::fs::read_dir(&proj).unwrap().count(), 0);
    }

    #[test]
    fn a_second_blank_schematic_is_refused_and_the_first_is_intact() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.snxsch");
        write_blank_schematic(&p).unwrap();
        let first = std::fs::read_to_string(&p).unwrap();
        let err = write_blank_schematic(&p).unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), first);
    }
}
