//! #3646: the folders and names an Export Job may write are refused alike by
//! the app's Package and by `signex-batch outjob`. The pure name rules are
//! shared code (`signex_types::output_job::placement`); the probes that read
//! the disk are written twice (the app's, and the `ProjectFiles` port the batch
//! fills), so one table runs every case through both and asserts that both
//! accept or both refuse, and that this is what the table says.
//!
//! The app side is what the app does for a job: the plan (`run_plan`), the
//! folder (`folder_below`, `Signex::refuse_job_folder` over the project as
//! loaded, #4315) and `write_package` over a real
//! temporary project. The batch side is `signex_batch::run` over a second real
//! temporary project laid out the same way, through the real file-system
//! adapter (`disk::DiskPort`, what `main.rs` builds), so the probes of both
//! sides are the disk's own. The batch also refuses a folder that already holds
//! files (it writes only into an empty or new one), so no case writes into one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use signex_batch::{Command, ExitStatus, OutjobArgs, OutjobFormat, run};
use signex_types::output_job::{OutputGroup, RunRequest, folder_below, parse_output_job};

use super::cli::{MemFiles, noon};
use super::disk::DiskPort;
use super::{DAY, Fixture};
use crate::app::handlers::menu::export::job_outputs::JobFile;
use crate::app::output_job::{Layout, package_for_parity};

/// Where a link made in the project leads.
#[derive(Clone, Copy)]
enum LinkTo {
    /// A folder outside the project.
    Outside,
    /// A folder inside the project, by its path below it.
    Inside(&'static str),
}

/// One case: what the job holds, what exists beforehand, and the verdict.
struct Case {
    name: &'static str,
    /// The job's `folder`.
    folder: &'static str,
    /// The file the output writes.
    file: &'static str,
    group_folders: bool,
    release_folder: bool,
    zip: bool,
    /// How many release folders of the run's name exist: `name`, `name-2`...
    taken_releases: usize,
    /// `--out` (the app's Layout folder) is a folder outside the project.
    outside: bool,
    /// A link `name` in the project folder leading `to`.
    link: Option<(&'static str, LinkTo)>,
    /// Folders in the project beforehand, by path below it.
    folders: &'static [&'static str],
    /// The project file lists the project library [`LIBRARY`].
    library: bool,
    accept: bool,
}

/// The project library a case may list, below the project folder.
const LIBRARY: &str = "Lib/Lib.snxlib";

impl Case {
    fn new(name: &'static str, accept: bool) -> Self {
        Self {
            name,
            folder: "out",
            file: "flat.NET",
            group_folders: false,
            release_folder: false,
            zip: false,
            taken_releases: 0,
            outside: false,
            link: None,
            folders: &[],
            library: false,
            accept,
        }
    }

    fn with_library(mut self) -> Self {
        self.library = true;
        self
    }

    fn folder(mut self, folder: &'static str) -> Self {
        self.folder = folder;
        self
    }

    fn file(mut self, file: &'static str) -> Self {
        self.file = file;
        self
    }

    fn grouped(mut self) -> Self {
        self.group_folders = true;
        self
    }

    fn zipped(mut self) -> Self {
        self.zip = true;
        self
    }

    fn release(mut self, taken: usize) -> Self {
        self.release_folder = true;
        self.taken_releases = taken;
        self
    }

    fn outside(mut self) -> Self {
        self.outside = true;
        self
    }

    fn linked(mut self, name: &'static str, to: LinkTo) -> Self {
        self.link = Some((name, to));
        self
    }

    fn with_folders(mut self, folders: &'static [&'static str]) -> Self {
        self.folders = folders;
        self
    }
}

/// The release folder's name of a run of the flat fixture on [`DAY`].
fn release_name() -> String {
    let (year, month, day) = DAY;
    format!("flat-{year:04}-{month:02}-{day:02}")
}

/// The `n`th release folder of the day: `name`, `name-2`, ...
fn release_folder_of(n: usize) -> String {
    match n {
        1 => release_name(),
        _ => format!("{}-{n}", release_name()),
    }
}

/// The job file of `case`: one netlist output in the default profile.
fn job_text(case: &Case) -> String {
    format!(
        "format = \"snxout/1\"\nfolder = \"{}\"\ndefault_profile = \"p\"\n\
         [[outputs]]\nname = \"Nets\"\nkind = \"netlist\"\nfile = \"{}\"\n\
         [[profiles]]\nname = \"p\"\noutputs = [\"Nets\"]\nvalidate = false\n\
         group_folders = {}\nrelease_folder = {}\nzip = {}\n",
        case.folder, case.file, case.group_folders, case.release_folder, case.zip
    )
}

/// The table.
fn cases() -> Vec<Case> {
    let mut cases = vec![
        Case::new("an ordinary folder", true),
        Case::new("a nested folder", true).folder("build/fab"),
        Case::new("a folder named like an owned one but longer", true).folder("assets2"),
        Case::new("group folders", true).grouped(),
        Case::new("a release folder", true).release(0),
        Case::new("the day's first release folder is taken", true).release(1),
        Case::new("the first two are taken", true).release(2),
        Case::new("the last suffix, -99, is free", true).release(98),
        Case::new("every release suffix is taken", false).release(99),
        Case::new("a release folder with groups", true)
            .release(0)
            .grouped(),
        Case::new(".git", false).folder(".git"),
        Case::new(".GIT in any case", false).folder(".GIT"),
        Case::new(".git below a folder", false).folder("out/.git"),
        Case::new("a dot folder", false).folder(".signex"),
        Case::new("assets", false).folder("assets"),
        Case::new("Assets in any case", false).folder("Assets"),
        Case::new("below assets", false).folder("assets/images"),
        Case::new("notebook", false).folder("notebook"),
        Case::new("NOTEBOOK in any case", false).folder("NOTEBOOK"),
        Case::new("library", false).folder("library"),
        Case::new("libraries", false).folder("libraries"),
        Case::new("reuse-blocks", false).folder("reuse-blocks"),
        Case::new("Reuse-Blocks in any case", false).folder("Reuse-Blocks"),
        Case::new("a dot file name", false).file(".gitignore"),
        Case::new("a dot name that is a document", false).file(".hidden.csv"),
        Case::new("the project file's name", false).file("flat.snxprj"),
        Case::new("a sheet's name", false).file("main.snxsch"),
        Case::new("a job file's name in any case", false).file("fab.SNXOUT"),
        Case::new("a board file's name", false).file("board.snxpcb"),
        Case::new("the project file in the job's own folder", false)
            .folder("")
            .file("flat.snxprj"),
        Case::new("a folder with `..`", false).folder("../x"),
        Case::new("a folder that steps out in the middle", false).folder("a/../b"),
        Case::new("an absolute folder", false).folder("/tmp"),
        Case::new("a file name with a separator", false).file("a/b.NET"),
        Case::new("a file name ending in a dot", false).file("flat."),
        Case::new("a file name ending in a space", false).file("flat "),
        Case::new("a folder outside the project", false).outside(),
        Case::new("a folder outside with release folders", false)
            .outside()
            .release(0),
        Case::new("a folder named as a document", false).folder("Board.snxpcb"),
        Case::new("a folder below a document's name", false).folder("Board.snxpcb/out"),
        Case::new("a folder only named like a document", true).folder("out.snx_backup"),
        Case::new("a folder in a listed library's kind folder", false)
            .folder("Lib/footprints/gerbers")
            .with_library(),
        Case::new("a listed library's own folder", false)
            .folder("Lib")
            .with_library(),
        Case::new("a folder beside a listed library", true)
            .folder("Lib/Outputs")
            .with_library(),
        Case::new(
            "a zip beside the folder in a listed library's own folder",
            false,
        )
        .folder("Lib/Outputs")
        .zipped()
        .with_library(),
        Case::new(
            "a zip inside a release folder beside a listed library",
            true,
        )
        .folder("Lib/Outputs")
        .release(0)
        .zipped()
        .with_library(),
        Case::new("a zip beside an ordinary folder", true).zipped(),
    ];
    // Links need the platform's symlinks; the app side makes real ones.
    if cfg!(unix) {
        cases.extend([
            Case::new("a link out of the project", false).linked("out", LinkTo::Outside),
            Case::new("a link into .git", false)
                .linked("out", LinkTo::Inside(".git"))
                .with_folders(&[".git"]),
            Case::new("a link into assets", false)
                .linked("out", LinkTo::Inside("assets/images"))
                .with_folders(&["assets/images"]),
            Case::new("a link to another folder of the project", true)
                .linked("out", LinkTo::Inside("real"))
                .with_folders(&["real"]),
        ]);
    }
    cases
}

/// A link `from` to `to` on disk.
#[cfg(unix)]
fn symlink(from: &Path, to: &Path) {
    std::os::unix::fs::symlink(to, from).expect("a link");
}

#[cfg(not(unix))]
fn symlink(_from: &Path, _to: &Path) {
    unreachable!("the table holds no link case without symlinks");
}

/// What exists beforehand in the project folder `root` (and `outside`, the
/// folder away from it): the case's folders, the taken release folders and its
/// link, on disk. Both sides run over a tree laid out by this.
fn lay_out(case: &Case, root: &Path, outside: &Path) {
    for folder in case.folders {
        std::fs::create_dir_all(root.join(folder)).expect("a folder");
    }
    if case.library {
        let file = root.join(LIBRARY);
        std::fs::create_dir_all(file.parent().expect("its folder")).expect("a folder");
        std::fs::write(file, b"").expect("the library file");
    }
    for n in 1..=case.taken_releases {
        std::fs::create_dir_all(root.join("out").join(release_folder_of(n))).expect("a folder");
    }
    if let Some((name, to)) = case.link {
        let target = match to {
            LinkTo::Outside => outside.to_path_buf(),
            LinkTo::Inside(inside) => root.join(inside),
        };
        std::fs::create_dir_all(&target).expect("a folder");
        symlink(&root.join(name), &target);
    }
}

/// Whether the app writes the files of `case`: the plan, the folder, and
/// Package, over a real temporary project.
fn app_accepts(case: &Case) -> bool {
    let project = tempfile::Builder::new()
        .prefix("proj")
        .tempdir()
        .expect("a project folder");
    let outside = tempfile::Builder::new()
        .prefix("away")
        .tempdir()
        .expect("a folder outside");
    let root = project.path();
    lay_out(case, root, outside.path());

    // What the app does when a run starts.
    let Ok(job) = parse_output_job(&job_text(case)) else {
        return false;
    };
    let Ok(plan) = job.run_plan("flat", &RunRequest::default()) else {
        return false;
    };
    let Some(relative) = folder_below(&plan.folder) else {
        return false;
    };
    if job_app(case, root)
        .refuse_job_folder(root, &relative, &plan.packaging)
        .is_err()
    {
        return false;
    }
    let folder = match case.outside {
        true => outside.path().join("out"),
        false => root.join(relative),
    };
    let groups: BTreeMap<String, OutputGroup> = plan
        .plan
        .outputs
        .iter()
        .map(|output| (output.name.clone(), output.kind.group()))
        .collect();
    let layout = Layout {
        project_dir: root.to_path_buf(),
        job_dir: root.to_path_buf(),
        folder,
        release: plan.packaging.release_folder.then(release_name),
        groups: plan.packaging.group_folders.then_some(groups),
        zip: plan.packaging.zip,
        clear: false,
        job: root.join("fab.snxout"),
        written_lists: None,
    };
    let files = plan
        .plan
        .outputs
        .iter()
        .map(|output| JobFile {
            output: output.name.clone(),
            file: output.file.clone(),
            bytes: b"net".to_vec(),
        })
        .collect();
    package_for_parity(&layout, files).is_ok()
}

/// The app with the project of `root` loaded, listing [`LIBRARY`] when
/// `case` does: what the run's folder check reads.
fn job_app(case: &Case, root: &Path) -> crate::app::Signex {
    use signex_types::project::{LibraryEntry, LibraryEntryKind};
    let mut app = super::super::app_workspace(&root.to_string_lossy(), &[]);
    if case.library {
        app.document_state.projects[0]
            .data
            .libraries
            .push(LibraryEntry {
                path: PathBuf::from(LIBRARY),
                kind: LibraryEntryKind::ProjectLocal,
                library_id: None,
                unknown: Default::default(),
            });
    }
    app
}

/// The project file of the flat fixture, listing [`LIBRARY`] when `case`
/// does.
fn project_file(case: &Case, bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8(bytes.to_vec()).expect("the fixture is text");
    let none = r#""libraries": []"#;
    assert!(text.contains(none), "the fixture lists no library");
    let listed = format!(r#""libraries": [{{ "path": "{LIBRARY}", "kind": "project_local" }}]"#);
    match case.library {
        true => text.replace(none, &listed).into_bytes(),
        false => text.into_bytes(),
    }
}

/// Whether `signex-batch outjob` writes the files of `case`, over a real copy
/// of the flat fixture in its own temporary folder, through the real
/// file-system adapter ([`DiskPort`]), the tree laid out as the app's is.
fn batch_accepts(case: &Case) -> bool {
    let project = tempfile::Builder::new()
        .prefix("proj")
        .tempdir()
        .expect("a project folder");
    let outside = tempfile::Builder::new()
        .prefix("away")
        .tempdir()
        .expect("a folder outside");
    let root = project.path();
    for (name, bytes) in Fixture::Flat.files() {
        let bytes = match name.ends_with(".snxprj") {
            true => project_file(case, bytes),
            false => bytes.to_vec(),
        };
        std::fs::write(root.join(name), bytes).expect("a project file");
    }
    std::fs::write(root.join(JOB_FILE), job_text(case)).expect("the job file");
    lay_out(case, root, outside.path());
    let command = Command::Outjob(OutjobArgs {
        project: root.join("flat.snxprj"),
        job: root.join(JOB_FILE),
        out: case.outside.then(|| outside.path().join("out")),
        format: OutjobFormat::Json,
    });
    let port = DiskPort { now: noon() };
    run(&command, &port).status == ExitStatus::Clean
}

/// The job's file name in the project folder.
const JOB_FILE: &str = "job.snxout";

/// The same refusal cases through the app's Package and through the batch's:
/// both accept or both refuse, as the table says.
#[test]
fn the_app_and_the_batch_refuse_the_same_folders_and_names() {
    let mut wrong: Vec<String> = Vec::new();
    for case in cases() {
        let app = app_accepts(&case);
        let batch = batch_accepts(&case);
        if app != case.accept || batch != case.accept {
            wrong.push(format!(
                "{}: the table says {}, the app {}, the batch {}",
                case.name,
                verdict(case.accept),
                verdict(app),
                verdict(batch)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn verdict(accepted: bool) -> &'static str {
    match accepted {
        true => "writes",
        false => "refuses",
    }
}

/// The one rule the batch adds to the app's: it writes only into an empty or
/// new folder, so a folder the app would fill is refused, and nothing in it
/// is touched.
#[test]
fn the_batch_alone_refuses_a_folder_that_already_holds_files() {
    let case = Case::new("a folder with a file in it", true);
    let files = {
        let files = MemFiles::of(Fixture::Flat);
        files.put(
            &format!("{}/job.snxout", Fixture::DIR),
            job_text(&case).as_bytes(),
        );
        files.put(&format!("{}/out/old.txt", Fixture::DIR), b"old");
        files
    };
    let command = Command::Outjob(OutjobArgs {
        project: Fixture::Flat.project_path(),
        job: PathBuf::from(format!("{}/job.snxout", Fixture::DIR)),
        out: None,
        format: OutjobFormat::Json,
    });

    let status = run(&command, &files).status;

    assert_eq!(status, ExitStatus::Usage);
    assert_eq!(
        files.file(&format!("{}/out/old.txt", Fixture::DIR)),
        Some(b"old".to_vec())
    );
    assert!(
        files
            .file(&format!("{}/out/flat.NET", Fixture::DIR))
            .is_none()
    );
}
