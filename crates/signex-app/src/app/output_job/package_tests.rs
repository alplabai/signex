//! #3247: a job file arrives with a cloned project, so Package confines
//! everything it names. The zip of the job's own folder lands inside it, a
//! group folder that links out of the project is refused, Clear never runs
//! in `.git`, `assets` or a folder that holds a repository, a release
//! folder's name is checked before the folder is made, and an auto run
//! (on save) meets the same guard.

use std::path::Path;

use signex_types::output_job::{JobOutput, JobProfile, OutputJob, OutputKind};

#[cfg(unix)]
use super::pipeline_tests::profile_job;
use super::pipeline_tests::{tree, write_job};
use super::tests::{headless, project_app, refusal};
use crate::app::command::CommandOutcome;
use crate::app::handlers::menu::export::settle;

pub(super) fn run(app: &mut crate::app::Signex, job: &Path) -> CommandOutcome {
    let operand = format!("path={}", job.display());
    headless(app, "run_output_job", &[&operand])
}

/// Profile `Release` writing the PDF into `folder`, with nothing else on.
pub(super) fn pdf_into(folder: &str, set: impl FnOnce(&mut JobProfile)) -> OutputJob {
    let mut release = JobProfile::new("Release", vec!["PDF".into()]);
    release.validate = false;
    release.folder = Some(folder.into());
    set(&mut release);
    OutputJob {
        default_profile: Some("Release".into()),
        outputs: vec![JobOutput::new("PDF", OutputKind::SchematicPdf)],
        profiles: vec![release],
        ..OutputJob::default()
    }
}

/// An empty folder is the job's own: its zip goes inside it, never beside
/// the project folder over a file of that name.
#[test]
fn the_zip_of_the_job_folder_lands_inside_it_not_beside_the_project() {
    let root = tempfile::tempdir().unwrap();
    let project = root.path().join("proj");
    std::fs::create_dir(&project).unwrap();
    let mut app = project_app(&project);
    let job = write_job(&project, &pdf_into("", |p| p.zip = true));
    let outcome = run(&mut app, &job);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert!(
        !root.path().join("proj.zip").exists(),
        "nothing is written outside the project"
    );
    assert!(project.join("proj.zip").is_file(), "the zip is inside");
}

/// A group folder that is a link out of the project: the run is refused
/// and nothing is written, there or in the project.
#[cfg(unix)]
#[test]
fn a_group_folder_that_links_out_of_the_project_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    let rel = dir.path().join("out").join("rel");
    std::fs::create_dir_all(&rel).unwrap();
    std::os::unix::fs::symlink(outside.path(), rel.join("Documentation")).unwrap();
    let outcome = run(&mut app, &job);
    assert!(
        refusal(&outcome).contains("not inside the project folder"),
        "{outcome:?}"
    );
    assert!(tree(outside.path()).is_empty(), "nothing written outside");
    assert!(!rel.join("Reports").exists(), "nothing written inside");
    assert!(!dir.path().join("out").join("rel.zip").exists());
}

/// Lay out a project's own files: git internals, placed images and fonts.
fn project_files(dir: &Path) {
    for (file, text) in [
        (".git/HEAD", "ref: refs/heads/trunk\n"),
        (".git/config", "[core]\n"),
        (".git/refs/heads/trunk", "0000\n"),
        ("assets/images/logo.png", "png"),
        ("assets/fonts/body.ttf", "ttf"),
    ] {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn assert_project_files(dir: &Path) {
    for file in [
        ".git/HEAD",
        ".git/config",
        ".git/refs/heads/trunk",
        "assets/images/logo.png",
        "assets/fonts/body.ttf",
    ] {
        assert!(dir.join(file).is_file(), "{file} is kept");
    }
}

/// Clear in `.git` or in `assets` is refused before anything is written:
/// the repository and the project's images and fonts stay. A `.git` folder
/// is refused as a place to write at all, as the fabrication outputs refuse
/// it.
#[test]
fn clear_refuses_the_git_folder_and_the_assets_and_deletes_nothing() {
    for (folder, why) in [
        (".git", ".git"),
        (".git/refs", ".git"),
        (".signex", "Clear the folder is refused"),
        ("assets", "Clear the folder is refused"),
        ("assets/images", "Clear the folder is refused"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        project_files(dir.path());
        let mut app = project_app(dir.path());
        let job = write_job(dir.path(), &pdf_into(folder, |p| p.clear_folder = true));
        let outcome = run(&mut app, &job);
        let said = refusal(&outcome);
        assert!(said.contains(why), "{folder}: {said}");
        assert_project_files(dir.path());
        assert!(!dir.path().join(folder).join("ProjectA.pdf").exists());
    }
}

/// A folder that is a link to the project folder is the project folder:
/// Clear there is refused.
#[cfg(unix)]
#[test]
fn clear_through_a_link_to_the_project_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    project_files(dir.path());
    std::fs::write(dir.path().join("readme.md"), "kept").unwrap();
    std::os::unix::fs::symlink(dir.path(), dir.path().join("out")).unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &pdf_into("out", |p| p.clear_folder = true));
    let outcome = run(&mut app, &job);
    assert!(
        refusal(&outcome).contains("it is the project folder"),
        "{outcome:?}"
    );
    assert!(dir.path().join("readme.md").is_file());
    assert_project_files(dir.path());
}

/// Clear in a folder that holds a repository is refused; in a plain output
/// folder it deletes the old files an earlier run of the job wrote and keeps
/// dot files, documents and files the job never wrote (#3275).
#[test]
fn clear_keeps_a_repository_and_dot_files_and_deletes_old_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    let mut app = project_app(dir.path());
    let mut earlier = pdf_into("out", |_| {});
    earlier.outputs[0].file = Some("old.pdf".into());
    let job = write_job(dir.path(), &earlier);
    let outcome = run(&mut app, &job);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert!(out.join("old.pdf").is_file(), "an earlier run wrote it");
    std::fs::write(out.join("main.c"), "int main;").unwrap();
    std::fs::create_dir_all(out.join(".git")).unwrap();
    std::fs::write(out.join(".git").join("HEAD"), "ref").unwrap();
    let job = write_job(dir.path(), &pdf_into("out", |p| p.clear_folder = true));
    let outcome = run(&mut app, &job);
    assert!(
        refusal(&outcome).contains("holds a repository"),
        "{outcome:?}"
    );
    assert!(out.join("old.pdf").is_file());

    std::fs::remove_dir_all(out.join(".git")).unwrap();
    std::fs::write(out.join(".gitignore"), "*.zip\n").unwrap();
    std::fs::write(out.join("notes.snxsch"), "sheet").unwrap();
    let outcome = run(&mut app, &job);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let files: Vec<String> = tree(&out).into_keys().collect();
    assert_eq!(
        files,
        [".gitignore", "ProjectA.pdf", "main.c", "notes.snxsch"]
    );
}

/// Save `main.snxsch` of a project whose job runs on save into `folder`,
/// with Clear on; the project's folder.
fn saved_with_on_save_into(folder: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    project_files(dir.path());
    let mut app = project_app(dir.path());
    let _job = write_job(
        dir.path(),
        &pdf_into(folder, |p| {
            p.clear_folder = true;
            p.triggers.on_save = true;
            p.triggers.wait_seconds = 0;
        }),
    );
    let task =
        app.auto_runs_after_save(&dir.path().join("main.snxsch"), Some(app.window_subject()));
    settle(&mut app, task);
    dir
}

/// A run on save meets the same guard: its Clear in `.git` deletes nothing.
/// The same save with the folder `out` writes the PDF, so the save does
/// start a run here and the guard is what keeps `.git`.
#[test]
fn a_run_on_save_never_clears_the_git_folder() {
    let control = saved_with_on_save_into("out");
    assert!(
        control.path().join("out").join("ProjectA.pdf").is_file(),
        "a save runs the profile"
    );
    let dir = saved_with_on_save_into(".git");
    assert_project_files(dir.path());
    assert!(!dir.path().join(".git").join("ProjectA.pdf").exists());
}

/// A folder that is a link into `.git` is `.git`: an output named `HEAD`
/// there would replace the repository's HEAD, so the run is refused and
/// `.git` is left as it was.
#[cfg(unix)]
#[test]
fn a_folder_that_links_into_the_git_folder_is_refused_and_head_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    project_files(dir.path());
    std::os::unix::fs::symlink(dir.path().join(".git"), dir.path().join("out")).unwrap();
    let mut app = project_app(dir.path());
    let mut content = pdf_into("out", |_| {});
    content.outputs[0].file = Some("HEAD".into());
    let job = write_job(dir.path(), &content);
    let outcome = run(&mut app, &job);
    assert!(refusal(&outcome).contains("dot folder"), "{outcome:?}");
    let head = std::fs::read_to_string(dir.path().join(".git").join("HEAD")).unwrap();
    assert_eq!(head, "ref: refs/heads/trunk\n");
    assert_project_files(dir.path());
}

/// A folder that is a link to the job file's own folder is that folder:
/// Clear there is refused, and the files beside the job file stay.
#[cfg(unix)]
#[test]
fn clear_through_a_link_to_the_job_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let jobs = dir.path().join("jobs");
    std::fs::create_dir(&jobs).unwrap();
    std::fs::write(jobs.join("notes.txt"), "kept").unwrap();
    std::os::unix::fs::symlink(&jobs, jobs.join("out")).unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(&jobs, &pdf_into("out", |p| p.clear_folder = true));
    let outcome = run(&mut app, &job);
    assert!(
        refusal(&outcome).contains("the job file's own folder"),
        "{outcome:?}"
    );
    assert!(jobs.join("notes.txt").is_file());
    assert!(!jobs.join("ProjectA.pdf").exists());
}

/// The zip of the job's own folder goes inside it, so an output whose file
/// has the zip's name would be replaced by the zip: refused before anything
/// is written.
#[test]
fn an_output_with_the_name_of_the_zip_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let project = root.path().join("proj");
    std::fs::create_dir(&project).unwrap();
    let mut app = project_app(&project);
    let mut content = pdf_into("", |p| p.zip = true);
    content.outputs[0].file = Some("proj.zip".into());
    let job = write_job(&project, &content);
    let outcome = run(&mut app, &job);
    assert!(
        refusal(&outcome).contains("an output and the zip"),
        "{outcome:?}"
    );
    assert!(!project.join("proj.zip").exists(), "nothing is written");
}

/// A revision that climbs out of the project, or a naming pattern that is
/// a path, makes no folder anywhere: the release folder's name is checked
/// before it is made.
#[test]
fn a_release_folder_name_that_is_a_path_makes_no_folder() {
    let root = tempfile::tempdir().unwrap();
    let project = root.path().join("proj");
    std::fs::create_dir(&project).unwrap();
    let mut app = project_app(&project);
    let mut content = pdf_into("out", |p| {
        p.release_folder = true;
        p.naming = Some("../../escape".into());
    });
    // The PDF names its own file, so only the release folder takes the stem.
    content.outputs[0].file = Some("schematic.pdf".into());
    let job = write_job(&project, &content);
    let outcome = run(&mut app, &job);
    assert!(refusal(&outcome).contains("release folder"), "{outcome:?}");
    let beside: Vec<String> = std::fs::read_dir(root.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(beside, ["proj"], "no folder is made outside the project");
    let inside: Vec<String> = std::fs::read_dir(&project)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(inside, ["fab.snxout"], "nor inside it");
}

/// The release folder and its zip are named with the day of the host clock
/// (`IoPorts::clock`), so a test pins them.
#[test]
fn the_release_folder_is_named_with_the_day_of_the_host_clock() {
    use crate::app::handlers::menu::export::tests::exit_fixtures::fixture_noon;
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    app.ui_state.io.clock = crate::io_ports::Clock::Fixed(fixture_noon((2026, 1, 15)));
    let job = write_job(
        dir.path(),
        &pdf_into("out", |p| {
            p.release_folder = true;
            p.zip = true;
        }),
    );
    let CommandOutcome::Answered(answer) = run(&mut app, &job) else {
        panic!("not answered");
    };
    let folder = dir.path().join("out").join("ProjectA-2026-01-15");
    assert_eq!(answer["folder"], folder.display().to_string());
    assert_eq!(answer["zip"], "ProjectA-2026-01-15.zip");
    assert!(folder.join("ProjectA.pdf").is_file());
}

/// Write a PDF output named `file` into `folder` of a project that holds
/// `kept` (path, text); the refusal said.
fn refused_output(folder: &str, file: &str, kept: &[(&str, &str)]) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in kept {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let mut app = project_app(dir.path());
    let mut content = pdf_into(folder, |_| {});
    content.outputs[0].file = Some(file.into());
    let job = write_job(dir.path(), &content);
    let said = refusal(&run(&mut app, &job));
    for (path, text) in kept {
        let now = std::fs::read_to_string(dir.path().join(path)).unwrap();
        assert_eq!(now, *text, "{file}: {path} is kept");
    }
    (dir, said)
}

/// An output named as a Signex document in the job's own folder would
/// replace the project, a sheet, a board or the job file with a PDF: the
/// run is refused before anything is written.
#[test]
fn an_output_named_as_a_design_file_is_refused_and_the_file_is_kept() {
    let design = [
        ("ProjectA.snxprj", "{\"project\":1}"),
        ("other.snxsch", "sheet"),
        ("board.SNXPCB", "board"),
    ];
    for (file, _) in design {
        let (_dir, said) = refused_output("", file, &design);
        assert!(said.contains("Signex document"), "{file}: {said}");
    }
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let mut content = pdf_into("", |_| {});
    content.outputs[0].file = Some("fab.snxout".into());
    let job = write_job(dir.path(), &content);
    let said = refusal(&run(&mut app, &job));
    assert!(said.contains("Signex document"), "{said}");
    let now = std::fs::read(&job).unwrap();
    assert!(!now.starts_with(b"%PDF"), "the job file is not replaced");
}

/// In a worktree `.git` is a file (a gitfile): an output named `.git` would
/// replace it, and git would no longer see the repository.
#[test]
fn an_output_named_git_is_refused_and_the_gitfile_is_kept() {
    let gitfile = [(".git", "gitdir: /repo/.git/worktrees/proj\n")];
    let (_dir, said) = refused_output("", ".git", &gitfile);
    assert!(said.contains("dot name"), "{said}");
}

/// Windows drops a trailing dot, so `ProjectA.snxprj.` would replace the
/// project file with a PDF: the job is refused before it runs.
#[test]
fn an_output_named_as_a_design_file_with_a_trailing_dot_is_refused() {
    let design = [
        ("ProjectA.snxprj", "{\"project\":1}"),
        ("main.snxsch", "sheet"),
    ];
    for file in ["ProjectA.snxprj.", "main.snxsch."] {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in design {
            std::fs::write(dir.path().join(path), text).unwrap();
        }
        let mut app = project_app(dir.path());
        let mut content = pdf_into("", |_| {});
        content.outputs[0].file = Some("PLACEHOLDER.pdf".into());
        let job = write_job(dir.path(), &content);
        // The encoder refuses the name, so the hostile file is written by hand.
        let text = std::fs::read_to_string(&job).unwrap();
        std::fs::write(&job, text.replace("PLACEHOLDER.pdf", file)).unwrap();
        let said = refusal(&run(&mut app, &job));
        assert!(!said.is_empty(), "{file}");
        for (path, text) in design {
            let now = std::fs::read_to_string(dir.path().join(path)).unwrap();
            assert_eq!(now, text, "{file}: {path} is kept");
        }
        // Read the folder, not `exists()`: Windows resolves `main.snxsch.`
        // to `main.snxsch`, which is there by design.
        let written = std::fs::read_dir(dir.path())
            .unwrap()
            .any(|entry| entry.unwrap().file_name() == file);
        assert!(!written, "{file}: nothing written");
    }
}

/// `assets` holds the project's placed images: an output named as one of
/// them would replace it, so the run writes nothing there.
#[test]
fn an_output_into_the_assets_folder_is_refused_and_the_image_is_kept() {
    for folder in ["assets", "assets/images", "Notebook"] {
        let image = format!("{folder}/logo.png");
        let (dir, said) = refused_output(folder, "logo.png", &[(&image, "png")]);
        assert!(said.contains("folder of its own files"), "{folder}: {said}");
        assert!(!dir.path().join(folder).join("ProjectA.pdf").exists());
    }
}
