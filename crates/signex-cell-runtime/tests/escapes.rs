//! Every way out of the sandbox, tried by a cell against the real runtime
//! (DECISIONS 2026-11-27, Q60-Q65): one test per escape route.
//!
//! These need an installed runtime. Point `SIGNEX_TEST_PYTHON_RUNTIME` at
//! the data folder that holds its `python-runtime/` folder; without it each
//! test prints why it skipped and passes. CI runs them in the job that
//! builds the runtime download (`docs/NOTEBOOK_CELLS.md`, "Testing the
//! sandbox").

use std::path::{Path, PathBuf};

use signex_cell_runtime::{CellLimits, InstalledRuntime, ProcessRunner, StopFlag, open_runtime};
use signex_notebook::cell::{
    CellError, CellRun, CellRunner, Field, InputValue, Quantity, RefusalKind, RunOutput,
    SandboxPolicy, Unit, cells_in,
};

const RUNTIME_VAR: &str = "SIGNEX_TEST_PYTHON_RUNTIME";

/// The installed runtime, or `None` with the reason printed.
fn runtime(test: &str) -> Option<InstalledRuntime> {
    let Some(data) = std::env::var_os(RUNTIME_VAR) else {
        eprintln!("skipped {test}: no Python runtime; set {RUNTIME_VAR} to its data folder");
        return None;
    };
    match open_runtime(Path::new(&data)) {
        Ok(runtime) => Some(runtime),
        Err(problem) => {
            eprintln!("skipped {test}: the runtime in {RUNTIME_VAR} did not open: {problem}");
            None
        }
    }
}

/// A project folder with a `notebook/` folder, links resolved.
struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("notebook")).unwrap();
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
    let marker = project.path("notebook/escaped.txt");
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
    let source = format!("import os\nos.rename({file:?}, 'notebook/stolen.txt')");
    let rename = run(rt, &project, &source);
    assert_refused(&rename, RefusalKind::OutsideProject);
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep me");
}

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
    assert_eq!(
        std::fs::read_to_string(project.path("power.snxsch")).unwrap(),
        "schematic\n"
    );
    let allowed = run(
        rt,
        &project,
        "open('notebook/ripple.csv', 'w').write('t,v\\n')",
    );
    assert_eq!(allowed.error, None, "{allowed:?}");
    assert!(project.path("notebook/ripple.csv").exists());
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
