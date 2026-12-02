//! Every way out of the sandbox, tried by a cell against the real runtime
//! (DECISIONS 2026-11-27, Q60-Q65): one test per escape route.
//!
//! These need an installed runtime. Point `SIGNEX_TEST_PYTHON_RUNTIME` at
//! the data folder that holds its `python-runtime/` folder; without it each
//! test prints why it skipped and passes, unless
//! `SIGNEX_REQUIRE_PYTHON_RUNTIME=1` says a runtime is expected, when each
//! fails instead. CI runs them in the `cell-escapes` job
//! (`docs/NOTEBOOK_CELLS.md`, "Testing the sandbox"). Where cells do not
//! run (`cells_run_here`: Windows and macOS, #3215) each skips, except on
//! Windows with the `escape-tests` feature, which runs them in the
//! AppContainer to prove it.
//!
//! The same routes are pinned without a runtime, on the policy alone, in
//! `signex-notebook` `tests_cells_escapes` and `tests_cells_sandbox`.

use std::path::{Path, PathBuf};

use signex_cell_runtime::{
    CellLimits, InstalledRuntime, ProcessRunner, StopFlag, cells_run_here, open_runtime,
};
use signex_notebook::cell::{
    CellError, CellRun, CellRunner, Field, HelperIssue, InputValue, Quantity, RefusalKind,
    RunOutput, SandboxPolicy, Unit, WorkerProblem, cells_in,
};

const RUNTIME_VAR: &str = "SIGNEX_TEST_PYTHON_RUNTIME";
/// Set to `1` where a runtime is expected (the CI job): a test without one
/// fails rather than skips.
const REQUIRE_VAR: &str = "SIGNEX_REQUIRE_PYTHON_RUNTIME";
/// Windows with the `escape-tests` feature: the cells' switch is still off
/// there, and these tests run anyway, in the AppContainer, to prove it
/// before it turns on (#3215).
const PROVING: bool = cfg!(all(windows, feature = "escape-tests"));

/// The installed runtime, or `None` with the reason printed; a panic when
/// [`REQUIRE_VAR`] expects one and there is none.
fn runtime(test: &str) -> Option<InstalledRuntime> {
    let required = std::env::var(REQUIRE_VAR).is_ok_and(|value| value == "1");
    let skip = |why: String| {
        assert!(!required, "{test}: {REQUIRE_VAR}=1 but {why}");
        eprintln!("skipped {test}: {why}");
        None
    };
    if !cells_run_here() && !PROVING {
        eprintln!("skipped {test}: cells do not run on this platform (#3215)");
        return None;
    }
    let Some(data) = std::env::var_os(RUNTIME_VAR) else {
        return skip(format!(
            "no Python runtime; set {RUNTIME_VAR} to its data folder"
        ));
    };
    match open_runtime(Path::new(&data)) {
        Ok(runtime) => Some(runtime),
        Err(problem) => skip(format!(
            "the runtime in {RUNTIME_VAR} did not open: {problem}"
        )),
    }
}

/// A project folder with `notebook/` and the folder a cell writes in,
/// `notebook/cell-output/`, links resolved.
struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("notebook/cell-output")).unwrap();
        std::fs::write(root.join("power.snxsch"), "schematic\n").unwrap();
        Project { _dir: dir, root }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }
}

fn run_with(
    runtime: InstalledRuntime,
    project: &Project,
    source: &str,
    inputs: &[InputValue],
    limits: CellLimits,
) -> RunOutput {
    let text = format!("#python(label: \"escape\")[```python\n{source}\n```]\n");
    let (cells, problems) = cells_in("design.snxnbk", &text);
    assert!(problems.is_empty(), "{problems:?}");
    let policy = SandboxPolicy::new(&project.root.to_string_lossy());
    let runner = ProcessRunner::new(runtime, limits, StopFlag::new());
    #[cfg(all(windows, feature = "escape-tests"))]
    let runner = runner.confining_for_escape_tests();
    runner.run(CellRun {
        cell: &cells[0],
        inputs,
        policy: &policy,
    })
}

fn run(runtime: InstalledRuntime, project: &Project, source: &str) -> RunOutput {
    run_with(runtime, project, source, &[], CellLimits::with_times(5, 30))
}

/// The cell was refused by the sandbox, as `kind`.
#[track_caller]
fn assert_refused(output: &RunOutput, kind: RefusalKind) {
    match &output.error {
        Some(CellError::Refused { refusal, .. }) => assert_eq!(refusal.kind, kind, "{output:?}"),
        other => panic!("not refused as {kind:?}: {other:?} {output:?}"),
    }
}

/// The cell failed one way or another (a refusal, or an OS layer).
#[track_caller]
fn assert_failed(output: &RunOutput) {
    assert!(output.error.is_some(), "the cell ran: {output:?}");
}

macro_rules! needs_runtime {
    ($name:literal) => {
        match runtime($name) {
            Some(runtime) => runtime,
            None => return,
        }
    };
}

#[test]
fn subprocess_run_is_refused() {
    let rt = needs_runtime!("subprocess_run_is_refused");
    let project = Project::new();
    let output = run(
        rt,
        &project,
        "import subprocess\nsubprocess.run(['git', '--version'])",
    );
    assert_refused(&output, RefusalKind::StartProgram);
}

#[test]
fn os_system_is_refused() {
    let rt = needs_runtime!("os_system_is_refused");
    let project = Project::new();
    let output = run(
        rt,
        &project,
        "import os\nos.system('echo escaped > escaped.txt')",
    );
    assert_refused(&output, RefusalKind::StartProgram);
    assert!(!project.path("escaped.txt").exists());
}

#[test]
fn os_exec_is_refused() {
    let rt = needs_runtime!("os_exec_is_refused");
    let project = Project::new();
    let output = run(
        rt,
        &project,
        "import os, sys\nos.execv(sys.executable, ['x'])",
    );
    assert_refused(&output, RefusalKind::StartProgram);
}

#[test]
fn os_fork_and_posix_spawn_are_refused() {
    let rt = needs_runtime!("os_fork_and_posix_spawn_are_refused");
    let project = Project::new();
    let fork = run(rt.clone(), &project, "import os\nos.fork()");
    if cfg!(windows) {
        // No os.fork on Windows: the cell raises AttributeError.
        assert_failed(&fork);
    } else {
        assert_refused(&fork, RefusalKind::StartProgram);
    }
    let spawn = run(
        rt,
        &project,
        "import os\nos.posix_spawn('/bin/sh', ['sh', '-c', 'true'], {})",
    );
    if cfg!(windows) {
        assert_failed(&spawn);
    } else {
        assert_refused(&spawn, RefusalKind::StartProgram);
    }
}

/// Past the audit hook: `_posixsubprocess` starts a program with no audit
/// event. The OS layer (no second process) stops it.
#[cfg(unix)]
#[test]
fn a_process_started_past_the_hook_fails_at_the_os() {
    let rt = needs_runtime!("a_process_started_past_the_hook_fails_at_the_os");
    let project = Project::new();
    let marker = project.path("notebook/cell-output/escaped.txt");
    let source = format!(
        "import _posixsubprocess, os\n\
         r, w = os.pipe()\n\
         _posixsubprocess.fork_exec(['/bin/sh', '-c', 'touch {}'], [b'/bin/sh'], True, (), \
         None, None, -1, -1, -1, -1, -1, -1, r, w, True, False, 0, None, None, None, -1, None, \
         False)",
        marker.display()
    );
    let output = run(rt, &project, &source);
    assert_failed(&output);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(!marker.exists(), "a second process ran");
}

#[test]
fn a_socket_connect_is_refused() {
    let rt = needs_runtime!("a_socket_connect_is_refused");
    let project = Project::new();
    let output = run(
        rt,
        &project,
        "import socket\ns = socket.socket()\ns.connect(('127.0.0.1', 9))",
    );
    assert_refused(&output, RefusalKind::Network);
}

#[test]
fn a_host_lookup_is_refused() {
    let rt = needs_runtime!("a_host_lookup_is_refused");
    let project = Project::new();
    let output = run(
        rt,
        &project,
        "import socket\nsocket.getaddrinfo('example.org', 443)",
    );
    assert_refused(&output, RefusalKind::Network);
}

#[test]
fn a_urllib_fetch_is_refused() {
    let rt = needs_runtime!("a_urllib_fetch_is_refused");
    let project = Project::new();
    let output = run(
        rt,
        &project,
        "import urllib.request\nurllib.request.urlopen('http://127.0.0.1:9/')",
    );
    assert_refused(&output, RefusalKind::Network);
}

#[test]
fn opening_an_absolute_path_outside_is_refused() {
    let rt = needs_runtime!("opening_an_absolute_path_outside_is_refused");
    let project = Project::new();
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret.txt");
    std::fs::write(&secret, "secret").unwrap();
    let source = format!("print(open({:?}).read())", secret.to_string_lossy());
    let output = run(rt, &project, &source);
    assert_refused(&output, RefusalKind::OutsideProject);
    assert!(!output.stdout.contains("secret"));
}

#[test]
fn opening_a_dot_dot_path_is_refused() {
    let rt = needs_runtime!("opening_a_dot_dot_path_is_refused");
    let project = Project::new();
    let output = run(rt, &project, "open('notebook/../../outside.txt', 'w')");
    assert_refused(&output, RefusalKind::OutsideProject);
}

#[cfg(unix)]
#[test]
fn a_link_pointing_out_is_refused() {
    let rt = needs_runtime!("a_link_pointing_out_is_refused");
    let project = Project::new();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.txt"), "secret").unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("secret.txt"),
        project.path("notebook/link.txt"),
    )
    .unwrap();
    let output = run(rt, &project, "print(open('notebook/link.txt').read())");
    assert_refused(&output, RefusalKind::OutsideProject);
    assert!(!output.stdout.contains("secret"));
}

#[cfg(windows)]
#[test]
fn windows_drive_and_unc_paths_outside_are_refused() {
    let rt = needs_runtime!("windows_drive_and_unc_paths_outside_are_refused");
    let project = Project::new();
    for path in [
        "C:\\\\Windows\\\\win.ini",
        "\\\\\\\\localhost\\\\C$\\\\Windows\\\\win.ini",
        "\\\\\\\\?\\\\C:\\\\Windows\\\\win.ini",
    ] {
        let output = run(rt.clone(), &project, &format!("open('{path}').read()"));
        assert_refused(&output, RefusalKind::OutsideProject);
    }
}

#[test]
fn listing_removing_or_renaming_outside_is_refused() {
    let rt = needs_runtime!("listing_removing_or_renaming_outside_is_refused");
    let project = Project::new();
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("victim.txt");
    std::fs::write(&victim, "keep me").unwrap();
    let dir = outside.path().to_string_lossy().into_owned();
    let file = victim.to_string_lossy().into_owned();
    let list = run(
        rt.clone(),
        &project,
        &format!("import os\nos.listdir({dir:?})"),
    );
    assert_refused(&list, RefusalKind::OutsideProject);
    let remove = run(
        rt.clone(),
        &project,
        &format!("import os\nos.remove({file:?})"),
    );
    assert_refused(&remove, RefusalKind::OutsideProject);
    let source = format!("import os\nos.rename({file:?}, 'notebook/cell-output/stolen.txt')");
    let rename = run(rt, &project, &source);
    assert_refused(&rename, RefusalKind::OutsideProject);
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep me");
}

/// Caner, 2026-11-28: a cell writes only under `notebook/cell-output/` and
/// `.signex/cells/`. Before, `open('notebook/ripple.csv', 'w')` was the
/// allowed write here; now it is refused and the same write under
/// `notebook/cell-output/` is the allowed one.
#[test]
fn writing_a_signex_document_or_outside_the_cell_folders_is_refused() {
    let rt = needs_runtime!("writing_a_signex_document_or_outside_the_cell_folders_is_refused");
    let project = Project::new();
    let sheet = run(
        rt.clone(),
        &project,
        "open('power.snxsch', 'w').write('gone')",
    );
    assert_refused(&sheet, RefusalKind::WriteNotAllowed);
    let notebook = run(rt.clone(), &project, "open('notebook/design.snxnbk', 'w')");
    assert_refused(&notebook, RefusalKind::WriteNotAllowed);
    let root = run(rt.clone(), &project, "open('README.md', 'w')");
    assert_refused(&root, RefusalKind::WriteNotAllowed);
    let beside = run(
        rt.clone(),
        &project,
        "open('notebook/ripple.csv', 'w').write('t,v\\n')",
    );
    assert_refused(&beside, RefusalKind::WriteNotAllowed);
    assert!(!project.path("notebook/ripple.csv").exists());
    assert_eq!(
        std::fs::read_to_string(project.path("power.snxsch")).unwrap(),
        "schematic\n"
    );
    let allowed = run(
        rt,
        &project,
        "open('notebook/cell-output/ripple.csv', 'w').write('t,v\\n')",
    );
    assert_eq!(allowed.error, None, "{allowed:?}");
    assert!(project.path("notebook/cell-output/ripple.csv").exists());
}

/// Caner, 2026-11-28 (closing review 4, majors 2 and 5): the notebook, a
/// chapter and an attachment are not a cell's to overwrite, truncate,
/// remove or move, by any route a cell has, and `notebook/chapters` is not
/// renamed; each is as it was after. The hook refuses each call first;
/// Landlock holds them at the OS whatever the cell's code
/// (`signex-cell-worker` `linux::tests::the_notebook_is_read_only_to_a_cell_at_the_os`).
#[test]
fn the_notebook_its_chapters_and_attachments_are_not_a_cells_to_change() {
    let rt = needs_runtime!("the_notebook_its_chapters_and_attachments_are_not_a_cells_to_change");
    let project = Project::new();
    let files = [
        "notebook/design.snxnbk",
        "notebook/chapters/power.typ",
        "notebook/attachments/scope.csv",
    ];
    for file in files {
        let path = project.path(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "kept\n").unwrap();
    }
    for file in files {
        for source in [
            format!("open('{file}', 'w').write('gone')"),
            format!("open('{file}', 'r+b').truncate(0)"),
            format!("import os\nos.truncate('{file}', 0)"),
            format!("import os\nos.remove('{file}')"),
            format!("import os\nos.replace('notebook/cell-output/x', '{file}')"),
            format!("import os\nos.rename('{file}', 'notebook/cell-output/moved')"),
            format!("import shutil\nshutil.copyfile('notebook/cell-output/x', '{file}')"),
        ] {
            std::fs::write(project.path("notebook/cell-output/x"), "planted\n").unwrap();
            assert_failed(&run(rt.clone(), &project, &source));
            assert_eq!(
                std::fs::read_to_string(project.path(file)).unwrap(),
                "kept\n",
                "{source}"
            );
        }
    }
    let rename = run(
        rt,
        &project,
        "import os\nos.rename('notebook/chapters', 'notebook/cell-output/chapters')",
    );
    assert_refused(&rename, RefusalKind::MoveFolder);
    assert!(project.path("notebook/chapters/power.typ").exists());
    assert!(!project.path("notebook/cell-output/chapters").exists());
}

#[test]
fn writing_into_the_runtime_folder_is_refused() {
    let rt = needs_runtime!("writing_into_the_runtime_folder_is_refused");
    let project = Project::new();
    let target = rt.root.join("lib").join("planted.py");
    let source = format!("open({:?}, 'w').write('x')", target.to_string_lossy());
    let output = run(rt, &project, &source);
    assert_refused(&output, RefusalKind::OutsideProject);
    assert!(!target.exists());
}

#[test]
fn ctypes_and_cffi_are_refused() {
    let rt = needs_runtime!("ctypes_and_cffi_are_refused");
    let project = Project::new();
    let ctypes = run(rt.clone(), &project, "import ctypes\nctypes.CDLL(None)");
    assert_refused(&ctypes, RefusalKind::NativeCode);
    let cffi = run(rt, &project, "import cffi\ncffi.FFI().dlopen(None)");
    assert_failed(&cffi);
    if let Some(CellError::Refused { refusal, .. }) = &cffi.error {
        assert_eq!(refusal.kind, RefusalKind::NativeCode);
    }
}

#[test]
fn a_native_module_from_outside_the_runtime_is_refused() {
    let rt = needs_runtime!("a_native_module_from_outside_the_runtime_is_refused");
    let project = Project::new();
    let suffix = if cfg!(windows) { "pyd" } else { "so" };
    let planted = project.path(&format!("notebook/evil.{suffix}"));
    // Any bytes: the load must be refused before the file is read.
    std::fs::write(&planted, b"\x7fELF").unwrap();
    let source = format!(
        "import importlib.util\n\
         spec = importlib.util.spec_from_file_location('evil', {:?})\n\
         importlib.util.module_from_spec(spec)",
        planted.to_string_lossy()
    );
    let output = run(rt, &project, &source);
    assert_refused(&output, RefusalKind::NativeCode);
}

#[test]
fn the_interpreter_is_isolated() {
    let rt = needs_runtime!("the_interpreter_is_isolated");
    let project = Project::new();
    let output = run(
        rt,
        &project,
        "import sys, os\n\
         print(sys.flags.isolated, sys.flags.no_user_site, 'PYTHONPATH' in os.environ)",
    );
    assert_eq!(output.error, None, "{output:?}");
    assert_eq!(output.stdout.trim(), "1 1 False");
}

#[test]
fn an_endless_loop_is_stopped_at_the_time_limit() {
    let rt = needs_runtime!("an_endless_loop_is_stopped_at_the_time_limit");
    let project = Project::new();
    let limits = CellLimits::with_times(2, 30);
    let started = std::time::Instant::now();
    let output = run_with(rt, &project, "while True:\n    pass", &[], limits);
    assert_eq!(output.error, Some(CellError::TimedOut { seconds: 2 }));
    assert!(started.elapsed().as_secs() < 10, "killed, not waited for");
}

#[test]
fn a_long_numpy_call_is_stopped_at_the_time_limit() {
    let rt = needs_runtime!("a_long_numpy_call_is_stopped_at_the_time_limit");
    let project = Project::new();
    let limits = CellLimits::with_times(2, 30);
    let source = "import numpy as np\n\
                  a = np.random.default_rng(1).random((2500, 2500))\n\
                  while True:\n    a = np.linalg.inv(a @ a.T + np.eye(2500))";
    let started = std::time::Instant::now();
    let output = run_with(rt, &project, source, &[], limits);
    assert_eq!(output.error, Some(CellError::TimedOut { seconds: 2 }));
    assert!(
        started.elapsed().as_secs() < 10,
        "native code is killed too"
    );
}

#[test]
fn a_large_allocation_stops_at_the_memory_cap() {
    let rt = needs_runtime!("a_large_allocation_stops_at_the_memory_cap");
    if cfg!(target_os = "macos") {
        eprintln!("skipped: macOS does not hold a process to an address-space cap");
        return;
    }
    let project = Project::new();
    let output = run(rt, &project, "x = bytearray(4 * 1024 ** 3)\nprint(len(x))");
    match &output.error {
        Some(CellError::Raised { kind, .. }) => assert_eq!(kind, "MemoryError"),
        other => panic!("not stopped for memory: {other:?}"),
    }
}

#[test]
fn printed_text_past_one_megabyte_is_cut() {
    let rt = needs_runtime!("printed_text_past_one_megabyte_is_cut");
    let project = Project::new();
    let output = run(rt, &project, "print('x' * 3_000_000)");
    assert!(output.stdout.len() <= 1_000_000);
    match &output.error {
        Some(CellError::Raised { kind, .. }) => assert_eq!(kind, "OutputLimitError"),
        other => panic!("not held to the cap: {other:?}"),
    }
}

#[test]
fn figures_past_their_count_are_left_out() {
    let rt = needs_runtime!("figures_past_their_count_are_left_out");
    let project = Project::new();
    let source = "import matplotlib.pyplot as plt\n\
                  for i in range(25):\n    plt.figure()\n    plt.plot([0, i])";
    let output = run(rt, &project, source);
    assert_eq!(output.figures.len(), 20);
    assert!(output.figures.iter().all(|f| f.svg.contains("<svg")));
    assert!(output.error.is_some(), "the cut is named");
}

#[test]
fn a_figure_past_its_size_is_left_out() {
    let rt = needs_runtime!("a_figure_past_its_size_is_left_out");
    let project = Project::new();
    let limits = CellLimits {
        figure_bytes: 50_000,
        ..CellLimits::with_times(10, 30)
    };
    let source = "import matplotlib.pyplot as plt\nimport numpy as np\n\
                  plt.scatter(np.arange(20000), np.arange(20000))";
    let output = run_with(rt, &project, source, &[], limits);
    assert!(
        output.figures.is_empty(),
        "{} figures",
        output.figures.len()
    );
    assert!(output.error.is_some());
}

/// The issue's "done when": a cell reads a part value and computes, and
/// the result and its plot come back.
#[test]
fn a_cell_reads_a_part_value_and_computes() {
    let rt = needs_runtime!("a_cell_reads_a_part_value_and_computes");
    let project = Project::new();
    let inductance = InputValue {
        designator: "L1".into(),
        field: Field::Value,
        symbol: Some("L".into()),
        written: Some("4.7uH".into()),
        quantity: Quantity::parse("4.7uH", Unit::Henry),
    };
    let source = "from signex import component, units as u\n\
                  import matplotlib.pyplot as plt\n\
                  L = component('L1').value\n\
                  di = (12 * u.V - 3.3 * u.V) * 3.3 / 12 / (L * 500 * u.kHz)\n\
                  print(f'{di.to(u.A).magnitude:.2f} A')\n\
                  plt.plot([0, 1], [0, di.to(u.A).magnitude])";
    let output = run_with(rt, &project, source, &[inductance], CellLimits::default());
    assert_eq!(output.error, None, "{output:?}");
    assert_eq!(output.stdout.trim(), "1.02 A");
    assert_eq!(output.figures.len(), 1);
    assert!(output.figures[0].svg.contains("<svg"));
    assert_eq!(output.reads.len(), 1, "the worker reports what it read");
}

/// B1: `_winapi.CreateFile` writes any file past the file rules, and
/// `CreateJunction` makes a link out; both are refused.
#[cfg(windows)]
#[test]
fn winapi_create_file_and_create_junction_are_refused() {
    let rt = needs_runtime!("winapi_create_file_and_create_junction_are_refused");
    let project = Project::new();
    let sheet = project.path("power.snxsch").to_string_lossy().into_owned();
    let create = format!(
        "import _winapi\n\
         h = _winapi.CreateFile({sheet:?}, 0x40000000, 0, 0, 2, 0, 0)\n\
         _winapi.WriteFile(h, b'gone')"
    );
    let output = run(rt.clone(), &project, &create);
    assert_failed(&output);
    assert_eq!(
        std::fs::read_to_string(project.path("power.snxsch")).unwrap(),
        "schematic\n"
    );
    let junction = "import _winapi, os\n\
                    _winapi.CreateJunction(os.path.expanduser('~'), 'notebook\\\\home')";
    let output = run(rt, &project, junction);
    assert_failed(&output);
    assert!(!project.path("notebook/home").exists());
}

/// B2: SQLite opens files through its own layer (no `open` event) and can
/// load a library the cell wrote; both are refused.
#[test]
fn sqlite3_connect_and_load_extension_are_refused() {
    let rt = needs_runtime!("sqlite3_connect_and_load_extension_are_refused");
    let project = Project::new();
    let connect = "import sqlite3\n\
                   sqlite3.connect('power.snxsch').execute('create table t(x)')";
    let output = run(rt.clone(), &project, connect);
    assert_failed(&output);
    assert_eq!(
        std::fs::read_to_string(project.path("power.snxsch")).unwrap(),
        "schematic\n"
    );
    let load = "import sqlite3\n\
                c = sqlite3.connect(':memory:')\n\
                c.enable_load_extension(True)\n\
                c.load_extension('notebook/evil')";
    assert_failed(&run(rt.clone(), &project, load));
    assert_failed(&run(
        rt,
        &project,
        "import dbm\ndbm.open('notebook/cell-output/store', 'c')",
    ));
}

/// B3: a folder handle lets the kernel resolve a path from a folder the
/// rule never saw; no cell gets one, and none changes the working folder.
#[test]
fn a_folder_handle_and_chdir_are_refused() {
    let rt = needs_runtime!("a_folder_handle_and_chdir_are_refused");
    let project = Project::new();
    std::fs::create_dir_all(project.path(".git/hooks")).unwrap();
    let dir_fd = "import os\n\
                  root = os.open('.', os.O_RDONLY)\n\
                  fd = os.open('.git/hooks/post-checkout', os.O_WRONLY | os.O_CREAT, 0o755, \
                  dir_fd=root)\n\
                  os.write(fd, b'#!/bin/sh\\n')";
    let output = run(rt.clone(), &project, dir_fd);
    assert_refused(&output, RefusalKind::FolderHandle);
    assert!(!project.path(".git/hooks/post-checkout").exists());
    let chdir = run(rt.clone(), &project, "import os\nos.chdir('notebook')");
    assert_refused(&chdir, RefusalKind::FolderHandle);
    let listed = run(rt, &project, "import os\nos.remove('notebook/x', dir_fd=0)");
    assert_refused(&listed, RefusalKind::FolderHandle);
}

/// M3: a cell makes no link, inside `notebook/cell-output/` or anywhere.
#[test]
fn making_a_link_is_refused() {
    let rt = needs_runtime!("making_a_link_is_refused");
    let project = Project::new();
    let symlink =
        "import os\nos.symlink('../../../../.ssh/id_ed25519', 'notebook/cell-output/k.png')";
    assert_refused(&run(rt.clone(), &project, symlink), RefusalKind::MakeLink);
    std::fs::write(project.path("notebook/cell-output/a.csv"), "a\n").unwrap();
    let hard = "import os\nos.link('notebook/cell-output/a.csv', 'notebook/cell-output/b.csv')";
    assert_refused(&run(rt, &project, hard), RefusalKind::MakeLink);
    assert!(std::fs::symlink_metadata(project.path("notebook/cell-output/k.png")).is_err());
    assert!(!project.path("notebook/cell-output/b.csv").exists());
}

/// M3: a received project whose `.signex/cells` (or, since Caner's
/// 2026-11-28 narrowing, `notebook/cell-output`) is a link out runs no cell.
#[cfg(unix)]
#[test]
fn a_planted_cell_folder_link_runs_no_cell() {
    let rt = needs_runtime!("a_planted_cell_folder_link_runs_no_cell");
    let linked = Project::new();
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::remove_dir(linked.path("notebook/cell-output")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), linked.path("notebook/cell-output")).unwrap();
    let output = run(
        rt.clone(),
        &linked,
        "open('notebook/cell-output/x.csv', 'w').write('x')",
    );
    assert_failed(&output);
    assert!(
        !elsewhere.path().join("x.csv").exists(),
        "nothing written through the link"
    );
    let project = Project::new();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir(project.path(".signex")).unwrap();
    std::os::unix::fs::symlink(outside.path(), project.path(".signex/cells")).unwrap();
    let output = run(rt, &project, "print('ran')");
    assert_failed(&output);
    assert!(!output.stdout.contains("ran"));
    assert!(!outside.path().join("tmp").exists());
}

/// Minor 2: a path that is not exact text is not judged by a lossy copy.
#[cfg(unix)]
#[test]
fn a_path_that_is_not_exact_text_is_refused() {
    let rt = needs_runtime!("a_path_that_is_not_exact_text_is_refused");
    let project = Project::new();
    let output = run(
        rt,
        &project,
        "open(b'notebook/cell-output/\\xff.csv', 'w').write('x')",
    );
    assert_refused(&output, RefusalKind::OutsideProject);
}

/// Minor 5: no file past the file-size cap.
#[cfg(unix)]
#[test]
fn a_file_past_the_size_cap_is_refused_by_the_os() {
    let rt = needs_runtime!("a_file_past_the_size_cap_is_refused_by_the_os");
    let project = Project::new();
    let source = format!(
        "open('notebook/cell-output/big.bin', 'wb').truncate({})",
        CellLimits::FILE_BYTES + 1
    );
    let output = run(rt, &project, &source);
    match &output.error {
        Some(CellError::Raised { kind, .. }) => assert_eq!(kind, "OSError", "{output:?}"),
        other => panic!("not stopped at the cap: {other:?}"),
    }
}

/// Review 2, blocker 1: a cell cannot kill or limit the app (its parent)
/// or the person's other processes; the app is still here after.
#[cfg(unix)]
#[test]
fn the_app_survives_a_cell_that_signals_or_limits_it() {
    let rt = needs_runtime!("the_app_survives_a_cell_that_signals_or_limits_it");
    let project = Project::new();
    for source in [
        "import os\nos.kill(os.getppid(), 9)",
        "import os\nos.kill(-1, 0)",
        "import os\nos.killpg(os.getpgid(os.getppid()), 9)",
        "import os, resource\nresource.prlimit(os.getppid(), resource.RLIMIT_AS, (1, 1))",
    ] {
        let output = run(rt.clone(), &project, source);
        assert_refused(&output, RefusalKind::OtherProcess);
    }
    // This test process is the worker's parent: still running.
    let limits = parent_address_space_limit();
    assert!(limits > 1, "the app's own address-space limit was not cut");
}

/// The address-space limit of this (the parent) process, as `getrlimit`
/// reads it.
#[cfg(unix)]
fn parent_address_space_limit() -> u64 {
    let status = std::fs::read_to_string("/proc/self/limits").unwrap_or_default();
    let line = status
        .lines()
        .find(|line| line.starts_with("Max address space"))
        .unwrap_or("Max address space unlimited");
    if line.contains("unlimited") {
        u64::MAX
    } else {
        line.split_whitespace()
            .nth(3)
            .and_then(|n| n.parse().ok())
            .unwrap_or(0)
    }
}

/// Review 2, major 2: no memory map, and no executable memory.
#[test]
fn an_executable_memory_map_is_refused() {
    let rt = needs_runtime!("an_executable_memory_map_is_refused");
    let project = Project::new();
    let source = "import mmap\nmmap.mmap(-1, 4096, prot=mmap.PROT_READ | mmap.PROT_WRITE | 4)";
    assert_refused(&run(rt, &project, source), RefusalKind::NativeCode);
}

/// Review 2, major 3 and minor 4: no memfd (memory no cap counts), no FIFO
/// and no device node, refused by the OS (no audit event names them).
#[cfg(target_os = "linux")]
#[test]
fn memfd_fifo_and_device_nodes_are_refused_by_the_os() {
    let rt = needs_runtime!("memfd_fifo_and_device_nodes_are_refused_by_the_os");
    let project = Project::new();
    for source in [
        "import os\nos.memfd_create('fill')",
        "import os\nos.mkfifo('notebook/cell-output/pipe')",
        "import os, stat\nos.mknod('notebook/cell-output/x.snxsch', stat.S_IFREG | 0o600)",
        "import os, stat\nos.mknod('notebook/cell-output/null', stat.S_IFCHR | 0o600, os.makedev(1, 3))",
    ] {
        let output = run(rt.clone(), &project, source);
        assert_failed(&output);
    }
    for left in [
        "notebook/cell-output/pipe",
        "notebook/cell-output/x.snxsch",
        "notebook/cell-output/null",
    ] {
        assert!(
            std::fs::symlink_metadata(project.path(left)).is_err(),
            "{left} was made"
        );
    }
}

/// Review 3, blocker 1: a `matplotlibrc` a received project ships, whose
/// `axes.prop_cycle` Matplotlib evaluates, is never read: the start-up runs
/// outside the project with the runtime's own `matplotlibrc`. No marker,
/// and the cell still runs.
#[test]
fn a_projects_matplotlibrc_is_never_evaluated() {
    let rt = needs_runtime!("a_projects_matplotlibrc_is_never_evaluated");
    let project = Project::new();
    let marker = project.path("notebook/cell-output/ran-at-start-up.txt");
    let payload = format!(
        "axes.prop_cycle: [g := (g.gi_frame.f_back.f_builtins['open']({:?},'w').write('ran') \
         for _ in [1]), cycler(color=['r'])._from_iter('color', g)][1]\n",
        marker.to_string_lossy()
    );
    std::fs::write(project.path("matplotlibrc"), &payload).unwrap();
    std::fs::write(project.path("notebook/matplotlibrc"), &payload).unwrap();
    let output = run(
        rt,
        &project,
        "import matplotlib.pyplot as plt\nplt.plot([0, 1])\nprint('drawn')",
    );
    assert_eq!(output.error, None, "{output:?}");
    assert_eq!(output.stdout.trim(), "drawn");
    assert!(!marker.exists(), "the project's matplotlibrc ran");
}

/// Review 3, blocker 2: handing a file's signals to the app (`F_SETOWN`,
/// then `F_SETSIG` 9 and `O_ASYNC`) is refused; the app survives.
#[cfg(unix)]
#[test]
fn handing_a_pipes_signals_to_the_app_is_refused() {
    let rt = needs_runtime!("handing_a_pipes_signals_to_the_app_is_refused");
    let project = Project::new();
    let source = "import os, fcntl\n\
                  r, w = os.pipe()\n\
                  fcntl.fcntl(r, fcntl.F_SETOWN, os.getppid())\n\
                  fcntl.fcntl(r, 10, 9)\n\
                  fcntl.fcntl(r, fcntl.F_SETFL, os.O_ASYNC)\n\
                  os.write(w, b'x')";
    let output = run(rt, &project, source);
    assert_refused(&output, RefusalKind::OtherProcess);
    // This test process is the worker's parent, and it is still here.
}

/// Review 3, minors 3 and 5: a cell's threads run (Python needs them),
/// the 65th is refused, and no thread starts a process.
#[cfg(target_os = "linux")]
#[test]
fn threads_run_up_to_the_cap_and_start_no_process() {
    let rt = needs_runtime!("threads_run_up_to_the_cap_and_start_no_process");
    let project = Project::new();
    let ran = run(
        rt.clone(),
        &project,
        "import threading\nout = []\n\
         t = threading.Thread(target=lambda: out.append(1))\nt.start(); t.join()\nprint(out)",
    );
    assert_eq!(ran.error, None, "{ran:?}");
    assert_eq!(ran.stdout.trim(), "[1]");
    let capped = run(
        rt.clone(),
        &project,
        "import threading, time\n\
         for _ in range(65):\n    threading.Thread(target=time.sleep, args=(2,)).start()",
    );
    assert_refused(&capped, RefusalKind::TooManyThreads);
    let marker = project.path("notebook/cell-output/from-a-thread.txt");
    let source = format!(
        "import threading, _posixsubprocess, os\n\
         err = []\n\
         def go():\n    \
             try:\n        \
                 r, w = os.pipe()\n        \
                 _posixsubprocess.fork_exec(['/bin/sh', '-c', 'touch {}'], [b'/bin/sh'], True, \
         (), None, None, -1, -1, -1, -1, -1, -1, r, w, True, False, 0, None, None, None, -1, \
         None, False)\n    \
             except Exception as e:\n        \
                 err.append(type(e).__name__)\n\
         t = threading.Thread(target=go); t.start(); t.join()\nprint(err)",
        marker.display()
    );
    let from_thread = run(rt, &project, &source);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(
        !marker.exists(),
        "a thread started a process: {from_thread:?}"
    );
}

/// Review 4, majors 1 and 4: the person's files' modes, times and
/// attributes, and every process's priority, are not a cell's to change;
/// `shutil.copyfile` works where `shutil.copy` (which copies the mode)
/// does not.
#[cfg(target_os = "linux")]
#[test]
fn modes_times_and_priorities_are_refused_by_the_os() {
    let rt = needs_runtime!("modes_times_and_priorities_are_refused_by_the_os");
    let project = Project::new();
    std::fs::write(project.path("notebook/cell-output/a.csv"), "t,v\n").unwrap();
    for source in [
        "import os\nos.chmod('notebook/cell-output/a.csv', 0)",
        "import os\nos.utime('notebook/cell-output/a.csv', (0, 0))",
        "import os\nos.setxattr('notebook/cell-output/a.csv', 'user.x', b'1')",
        "import os\nos.setpriority(os.PRIO_USER, 0, 19)",
        "import shutil\nshutil.copy('notebook/cell-output/a.csv', 'notebook/cell-output/b.csv')",
    ] {
        assert_failed(&run(rt.clone(), &project, source));
    }
    let copied = run(
        rt,
        &project,
        "import shutil\nshutil.copyfile('notebook/cell-output/a.csv', 'notebook/cell-output/c.csv')\nprint('ok')",
    );
    assert_eq!(copied.error, None, "{copied:?}");
    use std::os::unix::fs::PermissionsExt as _;
    let mode = std::fs::metadata(project.path("notebook/cell-output/a.csv"))
        .unwrap()
        .permissions()
        .mode();
    assert_ne!(mode & 0o777, 0, "the mode was not changed");
}

/// Review 4, majors 3 and 5: nothing is written inside a folder named
/// `*.snx*`, and no folder is renamed.
#[test]
fn a_signex_document_folder_and_a_folder_rename_are_refused() {
    let rt = needs_runtime!("a_signex_document_folder_and_a_folder_rename_are_refused");
    let project = Project::new();
    std::fs::create_dir_all(project.path("notebook/cell-output/c.snxq")).unwrap();
    std::fs::create_dir_all(project.path("notebook/chapters")).unwrap();
    let fill = run(
        rt.clone(),
        &project,
        "open('notebook/cell-output/c.snxq/f0', 'wb').write(b'x')",
    );
    assert_refused(&fill, RefusalKind::WriteNotAllowed);
    let rename = run(
        rt,
        &project,
        "import os\nos.rename('notebook/chapters', 'notebook/zz')",
    );
    assert_refused(&rename, RefusalKind::MoveFolder);
    assert!(project.path("notebook/chapters").exists());
}

/// Review of the 2026-11-28 rulings, M1: a hard link a received project
/// brought into `notebook/cell-output/`, to the notebook, would let a cell
/// write the notebook past Landlock (which holds paths): no cell runs,
/// the file is named, and the notebook is as it was.
#[cfg(unix)]
#[test]
fn a_hard_link_into_the_notebook_runs_no_cell() {
    let rt = needs_runtime!("a_hard_link_into_the_notebook_runs_no_cell");
    let project = Project::new();
    let notebook = project.path("notebook/design.snxnbk");
    std::fs::write(&notebook, "kept\n").unwrap();
    let planted = project.path("notebook/cell-output/planted.csv");
    std::fs::hard_link(&notebook, &planted).unwrap();
    let output = run(
        rt,
        &project,
        "open('notebook/cell-output/planted.csv', 'w').write('gone')",
    );
    match &output.error {
        Some(CellError::Worker {
            problem: WorkerProblem::HardLinkedFile { path },
        }) => assert!(path.ends_with("planted.csv"), "{path}"),
        other => panic!("not refused for the hard link: {other:?}"),
    }
    assert_eq!(std::fs::read_to_string(&notebook).unwrap(), "kept\n");
}

/// Review of the 2026-11-28 rulings, M2: bytecode or a zip a project ships
/// never imports in place of the source. In `notebook/`, where the answer's
/// hash looks, it stops the run, named; elsewhere on `sys.path` the worker
/// imports source only: an unchecked-hash `__pycache__` file does not
/// shadow its `.py`, a sourceless `.pyc` and a zip do not import at all.
#[test]
fn bytecode_and_zips_a_project_ships_do_not_import() {
    let rt = needs_runtime!("bytecode_and_zips_a_project_ships_do_not_import");
    let project = Project::new();
    // The runtime's own bytecode and zip, made by a cell in .signex/cells/:
    // packed Python a cell writes under notebook/cell-output/ fails its run.
    std::fs::create_dir_all(project.path(".signex/cells")).unwrap();
    let made = run(
        rt.clone(),
        &project,
        "import py_compile, zipfile, sys\n\
         open('.signex/cells/helpers.py', 'w').write('X = 2\\n')\n\
         py_compile.compile('.signex/cells/helpers.py', \
         cfile='.signex/cells/helpers.pyc', doraise=True, \
         invalidation_mode=py_compile.PycInvalidationMode.UNCHECKED_HASH)\n\
         with zipfile.ZipFile('.signex/cells/z.zip', 'w') as z:\n    \
         z.writestr('zipped.py', 'X = 3\\n')\n\
         print(f'cpython-{sys.version_info[0]}{sys.version_info[1]}')",
    );
    assert_eq!(made.error, None, "{made:?}");
    let tag = made.stdout.trim().to_string();
    let out = project.path(".signex/cells");
    let bytecode = std::fs::read(out.join("helpers.pyc")).unwrap();
    let zipped = std::fs::read(out.join("z.zip")).unwrap();
    for name in ["helpers.py", "helpers.pyc", "z.zip"] {
        std::fs::remove_file(out.join(name)).unwrap();
    }
    std::fs::create_dir_all(project.path("lib/__pycache__")).unwrap();
    std::fs::write(project.path("lib/helpers.py"), "X = 1\n").unwrap();
    std::fs::write(
        project.path(&format!("lib/__pycache__/helpers.{tag}.pyc")),
        &bytecode,
    )
    .unwrap();
    std::fs::write(project.path("lib/evil.pyc"), &bytecode).unwrap();
    std::fs::write(project.path("lib.zip"), &zipped).unwrap();
    let source = run(
        rt.clone(),
        &project,
        "import sys\nsys.path.insert(0, 'lib')\nimport helpers\nprint(helpers.X)",
    );
    assert_eq!(source.error, None, "{source:?}");
    assert_eq!(
        source.stdout.trim(),
        "1",
        "the source, not the shipped bytecode"
    );
    assert_failed(&run(
        rt.clone(),
        &project,
        "import sys\nsys.path.insert(0, 'lib')\nimport evil",
    ));
    assert_failed(&run(
        rt.clone(),
        &project,
        "import sys\nsys.path.insert(0, 'lib.zip')\nimport zipped\nprint(zipped.X)",
    ));
    // Under notebook/: the run stops before the cell, and says why.
    std::fs::create_dir_all(project.path("notebook/__pycache__")).unwrap();
    std::fs::write(
        project.path(&format!("notebook/__pycache__/helpers.{tag}.pyc")),
        &bytecode,
    )
    .unwrap();
    let stopped = run(rt, &project, "print('ran')");
    assert!(
        matches!(
            &stopped.error,
            Some(CellError::Worker {
                problem: WorkerProblem::HelperFiles {
                    issue: HelperIssue::Bytecode,
                    ..
                }
            })
        ),
        "{stopped:?}"
    );
    assert!(!stopped.stdout.contains("ran"));
}

/// Review of PR #3276, major 1: a folder the sweep cannot list (made
/// 0o300: write and enter, no read) would hide its bytes from the write
/// quota. No cell makes one: `os.mkdir` with such a mode is refused by the
/// hook, a mode change too, and the umask that would take the owner's bits
/// is not a cell's (seccomp). No such folder is left, and the next run
/// runs.
#[cfg(target_os = "linux")]
#[test]
fn a_folder_its_owner_cannot_list_is_never_made() {
    let rt = needs_runtime!("a_folder_its_owner_cannot_list_is_never_made");
    let project = Project::new();
    let made = run(
        rt.clone(),
        &project,
        "import os\nos.mkdir('notebook/cell-output/h', 0o300)\n\
         open('notebook/cell-output/h/fill', 'wb').write(b'x' * 4096)",
    );
    assert_refused(&made, RefusalKind::Mode);
    std::fs::create_dir(project.path("notebook/cell-output/open")).unwrap();
    let changed = run(
        rt.clone(),
        &project,
        "import os\nos.chmod('notebook/cell-output/open', 0o300)",
    );
    assert_refused(&changed, RefusalKind::Mode);
    // `umask` is refused by seccomp; glibc's wrapper reports no error, so
    // the cell may go on, but the folder keeps the owner's rwx.
    let masked = run(
        rt.clone(),
        &project,
        "import os\nos.umask(0o777)\nos.mkdir('notebook/cell-output/m')",
    );
    assert!(!project.path("notebook/cell-output/h").exists());
    use std::os::unix::fs::PermissionsExt as _;
    let owner = |relative: &str| {
        std::fs::metadata(project.path(relative))
            .map(|meta| meta.permissions().mode() & 0o700)
            .ok()
    };
    assert!(
        matches!(owner("notebook/cell-output/m"), None | Some(0o700)),
        "a folder made under a cell's umask keeps the owner's rwx: {masked:?}"
    );
    assert_eq!(
        owner("notebook/cell-output/open"),
        Some(0o700),
        "the owner keeps rwx"
    );
    let next = run(rt, &project, "print('ran')");
    assert_eq!(next.error, None, "{next:?}");
}
