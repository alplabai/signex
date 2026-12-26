//! Reading the Export Job and planning its run: what a headless Run of the
//! app asks of it, with nobody to ask.
//!
//! The plan is `OutputJob::run_plan` with the request a command or an agent
//! makes (the default profile, no single output), the stem and revision of the
//! project, the profile's naming, and the variant by `printed_variant_name`,
//! the functions the app's run calls. What this run does not write is refused
//! here, before anything is read for an output or written.

use std::path::{Path, PathBuf};

use signex_library::writer::is_library_place;
use signex_output::context::{UnknownVariant, printed_variant_name};
use signex_types::lexical_path::lexically_normalize;
use signex_types::output_job::{
    DocumentFolder, MAX_OUTPUT_JOB_BYTES, OUTPUT_JOB_EXTENSION, OutputJob, OutputKind, RunPlan,
    RunRequest, SkippedOutput, document_folder, expand_naming, folder_below, is_plain_name,
    parse_output_job, project_revision, release_folder_name,
};

use crate::args::OutjobArgs;
use crate::files::{FileError, ProjectFiles};
use crate::outcome::Outcome;
use crate::project::Project;

/// The Export Job and what one run of it does.
pub(super) struct Job {
    /// The job file, absolute and lexically normalised.
    pub(super) path: PathBuf,
    /// The folder of the job file.
    pub(super) dir: PathBuf,
    pub(super) run: RunPlan,
    /// The variant the outputs show, as the project spells it.
    pub(super) variant: String,
    /// The release folder's name, when the profile writes one.
    pub(super) release: Option<String>,
    /// The folder the files go to before a release folder is added: the
    /// job's own, or `--out`.
    pub(super) target: PathBuf,
    /// The enabled outputs `run` skips for a kind this build does not
    /// know, with their kinds: each is a gap of the run (#4014).
    pub(super) skipped_kinds: Vec<SkippedOutput>,
}

/// Read the job `args.job` names and plan its run over `project`. `date` is
/// today as `YYYY-MM-DD` (the release folder's date).
pub(super) fn load(
    files: &dyn ProjectFiles,
    project: &Project,
    args: &OutjobArgs,
    date: &str,
) -> Result<Job, Outcome> {
    let path = job_path(files, project, &args.job)?;
    let data = read_job(files, &path)?;
    let stem = project_stem(files, project, &args.project)?;
    let rev = project_revision(&project.data.parameters);
    let request = RunRequest::default();
    let problem =
        |why: &dyn std::fmt::Display| Outcome::usage(format!("{}: {why}", path.display()));
    // An enabled output of a kind this build does not know is a gap of the
    // run (#4014), so a job of such outputs alone plans nothing to write.
    let first = data
        .run_plan_listing_unknown(&stem, &request)
        .map_err(|e| problem(&e))?;
    let variant = printed_variant_name(Some(&project.data), first.variant.as_deref()).map_err(
        |UnknownVariant { asked, known }| {
            problem(&format!(
                "the project has no variant named {asked:?}; its variants are: {}",
                known.join(", ")
            ))
        },
    )?;
    // A profile's naming pattern renames the default files.
    let named = match first.naming.as_deref() {
        Some(pattern) => expand_naming(pattern, &stem, &rev, &variant),
        None => stem.clone(),
    };
    let run = match named == stem {
        true => first,
        false => data
            .run_plan_listing_unknown(&named, &request)
            .map_err(|e| problem(&e))?,
    };
    let skipped_kinds = skipped_kinds(&data, &run);
    let dir = path
        .parent()
        .map_or_else(|| project.dir.clone(), Path::to_path_buf);
    let target = target_folder(files, &dir, &run, args.out.as_deref())?;
    refuse_place_of_another(project, &target)?;
    // A folder below the job file's has the zip beside it, in its parent
    // (`package::build_zip`); any other has it inside.
    let beside = target != dir && target.starts_with(&dir);
    if let (true, Some(parent)) = (
        beside && run.packaging.zips_beside_folder(),
        target.parent(),
    ) {
        refuse_place_of_another(project, parent)?;
    }
    let release = match run.packaging.release_folder {
        true => Some(release_name(&named, &rev, date)?),
        false => None,
    };
    Ok(Job {
        path,
        dir,
        run,
        variant,
        release,
        target,
        skipped_kinds,
    })
}

/// Each output `run` skips for its unknown kind, with the kind the job file
/// gives it (the plan lists names alone).
fn skipped_kinds(data: &OutputJob, run: &RunPlan) -> Vec<SkippedOutput> {
    (run.plan.skipped.iter())
        .map(|name| SkippedOutput {
            name: name.clone(),
            kind: (data.outputs.iter())
                .find(|output| output.name.trim() == name)
                .map(|output| output.kind.clone())
                .unwrap_or_default(),
        })
        .collect()
}

/// `job` as an Export Job file inside the project folder: `.snxout`, in the
/// folder of the project (or below it), and not reached through a link out.
fn job_path(files: &dyn ProjectFiles, project: &Project, job: &Path) -> Result<PathBuf, Outcome> {
    let path = files
        .absolute(job)
        .map(|absolute| lexically_normalize(&absolute))
        .map_err(|why| Outcome::usage(format!("cannot use {}: {why}", job.display())))?;
    let is_job = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(OUTPUT_JOB_EXTENSION));
    if !is_job {
        return Err(Outcome::usage(format!(
            "{} is not an Export Job (.{OUTPUT_JOB_EXTENSION}) file",
            path.display()
        )));
    }
    if !path.starts_with(&project.dir) || files.escapes_through_symlink(&project.dir, &path) {
        return Err(Outcome::usage(format!(
            "{} is not in the project's folder {}",
            path.display(),
            project.dir.display()
        )));
    }
    Ok(path)
}

/// The job file's content: read through the port under the size an Export Job
/// reads, and parsed. The file is never written.
fn read_job(files: &dyn ProjectFiles, path: &Path) -> Result<OutputJob, Outcome> {
    let bytes = files
        .read_capped(path, MAX_OUTPUT_JOB_BYTES)
        .map_err(|why| {
            Outcome::usage(match why {
                FileError::NotFound => format!("the Export Job {} was not found", path.display()),
                FileError::TooLarge { .. } => format!(
                    "{} is larger than the {MAX_OUTPUT_JOB_BYTES} bytes an Export Job reads",
                    path.display()
                ),
                why @ (FileError::AlreadyExists | FileError::Other(_)) => {
                    format!("the Export Job {} cannot be read: {why}", path.display())
                }
            })
        })?;
    let text = String::from_utf8(bytes)
        .map_err(|e| Outcome::usage(format!("{} is not UTF-8 text ({e})", path.display())))?;
    parse_output_job(&text).map_err(|e| {
        Outcome::usage(format!(
            "cannot read the Export Job {}: {e}",
            path.display()
        ))
    })
}

/// The project's file name without its extension, which names the default
/// files (the app's `JobScope::stem`).
fn project_stem(
    files: &dyn ProjectFiles,
    project: &Project,
    file: &Path,
) -> Result<String, Outcome> {
    let absolute = files
        .absolute(file)
        .map_err(|why| Outcome::usage(format!("cannot use {}: {why}", file.display())))?;
    Ok(lexically_normalize(&absolute).file_stem().map_or_else(
        || project.data.name.clone(),
        |stem| stem.to_string_lossy().into_owned(),
    ))
}

/// The folder the run writes into before a release folder: `--out`, else the
/// run's folder below the job file's.
fn target_folder(
    files: &dyn ProjectFiles,
    job_dir: &Path,
    run: &RunPlan,
    out: Option<&Path>,
) -> Result<PathBuf, Outcome> {
    if let Some(out) = out {
        let absolute = files
            .absolute(out)
            .map_err(|why| Outcome::usage(format!("cannot use --out {}: {why}", out.display())))?;
        return Ok(lexically_normalize(&absolute));
    }
    let relative = folder_below(&run.folder).ok_or_else(|| {
        Outcome::usage(format!(
            "the folder {:?} must be a folder beside the job file, with no `..` and no drive",
            run.folder
        ))
    })?;
    Ok(job_dir.join(relative))
}

/// Refuse a target folder that is another thing's place, as the app's Output
/// Job refuses it (#4315): named as a Signex document or below such a name
/// (`document_folder`), or a place of a library the project file lists
/// (`is_library_place`, under the project's key rules; the project's own
/// folder is never a library's own folder). Only the path and
/// the project file's list are read. The app also knows its open, global,
/// installed and stock libraries, which a headless run has no list of.
fn refuse_place_of_another(project: &Project, folder: &Path) -> Result<(), Outcome> {
    let folder = lexically_normalize(folder);
    let shown = folder.display();
    match document_folder(&folder) {
        Some(DocumentFolder::Named) => {
            return Err(Outcome::usage(format!(
                "the folder {shown} is a Signex document; pick another place"
            )));
        }
        Some(DocumentFolder::Below) => {
            return Err(Outcome::usage(format!(
                "the folder {shown} is inside a Signex document; pick another place"
            )));
        }
        None => {}
    }
    let data = &project.data;
    let mut listed = (data.libraries.iter()).map(|entry| data.resolve_library_path(entry));
    // The project's folder stays the project's, as in the app.
    let others = [project.dir.as_path()];
    match listed.find(|file| is_library_place(file, &folder, &others, project.fold)) {
        Some(file) => Err(Outcome::usage(format!(
            "the folder {shown} is a place of the library {}; pick another place",
            file.file_stem()
                .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
        ))),
        None => Ok(()),
    }
}

/// The release folder's name, one plain folder name: a revision or a naming
/// pattern from the job file can hold `..` or a separator (#3247).
fn release_name(stem: &str, rev: &str, date: &str) -> Result<String, Outcome> {
    let name = release_folder_name(stem, rev, date);
    match is_plain_name(&name) {
        true => Ok(name),
        false => Err(Outcome::usage(format!(
            "the release folder name {name:?} is not one plain folder name; check the project's revision and the profile's naming"
        ))),
    }
}

/// The refusals before anything is made: `clear_folder` (exit 2: it needs the
/// app's written-list, and this run deletes nothing) and every output of a
/// kind this run does not write (exit 1), each named: the STEP model and the
/// assembly PDF, which need the app's 3D and print code.
pub(super) fn refuse_unsupported(job: &Job) -> Result<(), Outcome> {
    if job.run.packaging.clear_folder {
        return Err(Outcome::usage(
            "clear_folder needs the app's written-list; signex-batch deletes nothing".to_string(),
        ));
    }
    let mut lines: Vec<String> = job
        .run
        .plan
        .outputs
        .iter()
        .filter(|output| matches!(output.kind, OutputKind::Step | OutputKind::AssemblyPdf))
        .map(|output| {
            format!(
                "signex-batch: output '{}' ({}) is not written by signex-batch yet: it needs the app's 3D and print code",
                output.name,
                output.kind.id()
            )
        })
        .collect();
    if lines.is_empty() {
        return Ok(());
    }
    lines.push("signex-batch: nothing was written".to_string());
    Err(Outcome::refused(lines))
}
