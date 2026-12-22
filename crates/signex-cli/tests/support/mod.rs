//! Shared by the end-to-end tests: a fixture project on disk and a way to run
//! the real `signex-cli` binary on it.

#![allow(
    clippy::disallowed_methods,
    reason = "the tests run the signex-cli binary as a child process"
)]
#![allow(
    dead_code,
    reason = "each test binary uses a different part of this shared module"
)]

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use signex_library::{
    ComponentClass, ComponentRow, DatasheetRef, InternalPn, LibraryAdapter, LifecycleState,
    ManufacturerPart, ParamMap, PlmReserved, PrimitiveRef,
};
use signex_types::net_class::NetClass;
use signex_types::project::{
    LibraryEntry, LibraryEntryKind, ProjectData, SheetEntry, write_project,
};
use signex_types::schematic::{
    Label, LabelType, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, SchematicSheet,
    Symbol, Wire,
};

pub struct Fixture {
    pub dir: PathBuf,
    pub project: PathBuf,
    pub sheet: PathBuf,
}

/// A project with one sheet: a wire from (0,0) to (10,0), a resistor pin and
/// a global label GND at the origin (so the net GND exists), and a net class
/// `Power`. `root` must be a canonical folder that exists.
pub fn fixture(root: &Path) -> Fixture {
    let dir = root.join("proj");
    std::fs::create_dir_all(&dir).expect("project dir");
    let (project, sheet) = (dir.join("demo.snxprj"), dir.join("main.snxsch"));
    let origin = Point::new(0.0, 0.0);
    let wire = Wire {
        color: None,
        uuid: uuid::Uuid::now_v7(),
        start: origin,
        end: Point::new(10.0, 0.0),
        stroke_width: 0.0,
        unknown_columns: Default::default(),
        locked: false,
    };
    let lib = LibSymbol {
        id: "Device:R".into(),
        reference: "R".into(),
        value: String::new(),
        footprint: String::new(),
        datasheet: String::new(),
        description: String::new(),
        keywords: String::new(),
        fp_filters: String::new(),
        in_bom: true,
        on_board: true,
        in_pos_files: true,
        duplicate_pin_numbers_are_jumpers: false,
        graphics: Vec::new(),
        pins: vec![LibPin {
            unit: 0,
            body_style: 1,
            pin: Pin {
                direction: PinDirection::Passive,
                shape_style: PinShapeStyle::Plain,
                inside_mark: None,
                position: origin,
                rotation: 0.0,
                length: 0.0,
                name: String::new(),
                number: "1".into(),
                visible: true,
                name_visible: true,
                number_visible: true,
            },
        }],
        show_pin_numbers: true,
        show_pin_names: true,
        pin_name_offset: 0.0,
    };
    let content = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        wires: vec![wire],
        labels: vec![Label::new("GND", origin, LabelType::Global)],
        symbols: vec![Symbol {
            uuid: uuid::Uuid::now_v7(),
            lib_id: "Device:R".into(),
            reference: "R1".into(),
            position: origin,
            ..Default::default()
        }],
        lib_symbols: [("Device:R".to_string(), lib)].into_iter().collect(),
        ..Default::default()
    };
    signex_engine::Engine::new_with_path(content, Some(sheet.clone()))
        .expect("engine")
        .save()
        .expect("seed sheet");
    write_project(&project, &project_data(&dir, Vec::new())).expect("seed project");
    Fixture {
        dir,
        project,
        sheet,
    }
}

/// A project with one sheet and two bare parts, R1 at (12.7, 12.7) and C1 at
/// (38.1, 12.7), each with pins 1 and 2 at x -3.81 and +3.81 and no wire,
/// label or body.
pub fn pins_fixture(root: &Path) -> Fixture {
    let dir = root.join("proj");
    std::fs::create_dir_all(&dir).expect("project dir");
    let (project, sheet) = (dir.join("demo.snxprj"), dir.join("main.snxsch"));
    let pin = |number: &str, x: f64| LibPin {
        unit: 0,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Passive,
            shape_style: PinShapeStyle::Plain,
            inside_mark: None,
            position: Point::new(x, 0.0),
            rotation: 0.0,
            length: 2.54,
            name: String::new(),
            number: number.into(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    };
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "Device:R" })).expect("a library symbol");
    lib.pins = vec![pin("1", -3.81), pin("2", 3.81)];
    let part = |reference: &str, x: f64| Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "Device:R".into(),
        reference: reference.into(),
        position: Point::new(x, 12.7),
        unit: 1,
        ..Default::default()
    };
    let content = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        symbols: vec![part("R1", 12.7), part("C1", 38.1)],
        lib_symbols: [("Device:R".to_string(), lib)].into_iter().collect(),
        ..Default::default()
    };
    signex_engine::Engine::new_with_path(content, Some(sheet.clone()))
        .expect("engine")
        .save()
        .expect("seed sheet");
    write_project(&project, &project_data(&dir, Vec::new())).expect("seed project");
    Fixture {
        dir,
        project,
        sheet,
    }
}

fn project_data(dir: &Path, libraries: Vec<LibraryEntry>) -> ProjectData {
    ProjectData {
        document_id: None,
        description: None,
        name: "demo".into(),
        dir: dir.to_string_lossy().into_owned(),
        schematic_root: Some("main.snxsch".into()),
        pcb_file: None,
        sheets: vec![SheetEntry {
            name: "Main".into(),
            filename: "main.snxsch".into(),
            symbols_count: 0,
            wires_count: 1,
            labels_count: 1,
            unknown: Default::default(),
        }],
        variant_definitions: Vec::new(),
        active_variant: None,
        variant_settings: Default::default(),
        libraries,
        enable_git: false,
        net_classes: vec![NetClass::named("Power")],
        rules: None,
        annotation: None,
        schematic_defaults: Default::default(),
        project_defaults: Default::default(),
        agent_journal: Default::default(),
        schematic_design: Default::default(),
        fab_outputs: None,
        router_tool_diameter: None,
        bom_alternates: Vec::new(),
        layout: None,
        extensions: Default::default(),
        lib_symbols: Default::default(),
        requirements: Default::default(),
        parameters: Default::default(),
        unknown: Default::default(),
    }
}

/// Rewrite the fixture's project file with git versioning enabled.
pub fn enable_git(fx: &Fixture) {
    let data = ProjectData {
        document_id: None,
        enable_git: true,
        ..project_data(&fx.dir, Vec::new())
    };
    write_project(&fx.project, &data).expect("rewrite project");
}

/// A two-layer board with nothing on it, written at `path`.
pub fn write_empty_board(path: &Path) {
    let board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encode");
    std::fs::write(path, text).expect("write board");
}

/// List `filename` as the board of the project file `project`.
pub fn set_board(project: &Path, filename: &str) {
    let mut data = signex_types::project::parse_project(project).expect("project");
    data.pcb_file = Some(filename.into());
    write_project(project, &data).expect("project");
}

/// Rewrite the fixture's project file listing `paths` as shared libraries.
pub fn list_libraries(fx: &Fixture, paths: &[&Path]) {
    let libraries = paths
        .iter()
        .map(|path| LibraryEntry {
            path: path.to_path_buf(),
            kind: LibraryEntryKind::Shared,
            library_id: None,
            unknown: Default::default(),
        })
        .collect();
    write_project(&fx.project, &project_data(&fx.dir, libraries)).expect("rewrite project");
}

/// A library file at `path`, named `parts`, holding the row `R-1` in table
/// `R`; its library id and the row's id.
pub fn library_at(path: &Path) -> (uuid::Uuid, uuid::Uuid) {
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: uuid::Uuid::now_v7(),
        library: LibrarySection {
            name: "parts".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    let adapter = LocalGitAdapter::init(path, manifest, options).expect("init library");
    let now = chrono::Utc::now();
    let row_id = uuid::Uuid::now_v7();
    let row = ComponentRow {
        row_id,
        internal_pn: InternalPn::new("R-1"),
        class: ComponentClass::generic(),
        datasheet: DatasheetRef::default(),
        datasheet_label: String::new(),
        description: String::new(),
        more_datasheets: Vec::new(),
        state: LifecycleState::Draft,
        symbol_ref: PrimitiveRef::new(adapter.library_id(), uuid::Uuid::now_v7()),
        alternate_symbols: Vec::new(),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft("Acme", "RC0603"),
        alternates: Vec::new(),
        supply: Vec::new(),
        parameters: ParamMap::new(),
        plm: PlmReserved::default(),
        version: "0.0.1".into(),
        released: false,
        symbol_version: "0.0.1".into(),
        footprint_version: String::new(),
        sim_version: String::new(),
        created: now,
        updated: now,
        content_hash: [0u8; 32],
        server_revision: None,
    };
    adapter.insert_row("R", row, "seed").expect("insert row");
    (adapter.library_id(), row_id)
}

/// Rewrite the fixture's project file listing `paths` as sheets after its
/// own `main.snxsch`, each by the path as given.
pub fn list_sheets(fx: &Fixture, paths: &[&Path]) {
    let mut data = project_data(&fx.dir, Vec::new());
    data.sheets.extend(paths.iter().map(|path| SheetEntry {
        name: "Other".into(),
        filename: path.to_string_lossy().into_owned(),
        symbols_count: 0,
        wires_count: 0,
        labels_count: 0,
        unknown: Default::default(),
    }));
    write_project(&fx.project, &data).expect("rewrite project");
}

/// A running `signex-cli run`: send a line, read its result line, repeat.
pub struct Live {
    child: std::process::Child,
    lines: std::io::BufReader<std::process::ChildStdout>,
    /// The agent registry the run holds its project in, when `start` made
    /// one: not the user's.
    _runtime: Option<tempfile::TempDir>,
    /// The run's `HOME` and config folders: empty, not the user's.
    _home: tempfile::TempDir,
}

impl Live {
    pub fn start(args: &[&str]) -> Self {
        let runtime = tempfile::tempdir().expect("runtime dir");
        let mut live = Self::start_in(runtime.path(), args);
        live._runtime = Some(runtime);
        live
    }

    /// [`Live::start`] with the agent registry under `runtime`. The user's
    /// config is an empty folder of the run's own, as in [`run_cli_env`].
    pub fn start_in(runtime: &Path, args: &[&str]) -> Self {
        let home = tempfile::tempdir().expect("home dir");
        let mut child = cli_command(runtime, home.path())
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn signex-cli");
        let lines = std::io::BufReader::new(child.stdout.take().expect("stdout"));
        Self {
            child,
            lines,
            _runtime: None,
            _home: home,
        }
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Send one command line and return its result line.
    pub fn send(&mut self, command: &Value) -> Value {
        use std::io::BufRead;
        let stdin = self.child.stdin.as_mut().expect("stdin");
        writeln!(stdin, "{command}").expect("write command");
        stdin.flush().expect("flush");
        let mut line = String::new();
        self.lines.read_line(&mut line).expect("read result");
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("result line `{line}`: {e}"))
    }

    pub fn finish(mut self) {
        drop(self.child.stdin.take());
        self.child.wait().expect("signex-cli ends");
    }

    /// End the run the way a signal does: no cleanup runs.
    pub fn kill(mut self) {
        self.child.kill().expect("kill signex-cli");
        self.child.wait().expect("signex-cli ends");
    }
}

/// Every file under `dir` with its bytes.
pub fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(&folder).expect("read dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(path.clone(), std::fs::read(&path).expect("read"));
            }
        }
    }
    out
}

/// The files a run that may save writes under `.signex/` (#2253; the
/// admission journal, ADR-0008 D7).
pub const JOURNAL_FILES: [&str; 4] = [
    "agent-edits.jsonl",
    "agent-access.jsonl",
    "agent-admission.jsonl",
    "agent-journal.lock",
];

/// `snapshot` without those files: only they are ignored, so any other
/// file a run leaves under `.signex/` (or anywhere) still shows.
pub fn without_journals(mut files: BTreeMap<PathBuf, Vec<u8>>) -> BTreeMap<PathBuf, Vec<u8>> {
    files.retain(|path, _| {
        let in_signex = path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|dir| dir == ".signex");
        let known = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| JOURNAL_FILES.contains(&name));
        !(in_signex && known)
    });
    files
}

pub struct Output {
    pub code: Option<i32>,
    pub lines: Vec<Value>,
    pub stdout: String,
    pub stderr: String,
}

/// `command` with `HOME`, `XDG_CONFIG_HOME` and the test user config root in
/// the empty folder `home`, so the child never reads the developer's own
/// config (such as their `User Default` rule profile, #3600, #3628).
fn with_empty_config<'a>(command: &'a mut Command, home: &Path) -> &'a mut Command {
    command
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env(
            signex_app::config_root::TEST_USER_CONFIG_ROOT_ENV,
            home.join("user-config"),
        )
}

/// The `signex-cli` binary with its agent registry under `runtime` and an
/// empty config under `home` (see [`with_empty_config`]). For a test that
/// spawns the child itself; `run_cli_env` and `Live` use it too (#3925).
pub fn cli_command(runtime: &Path, home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_signex-cli"));
    command.env("XDG_RUNTIME_DIR", runtime);
    with_empty_config(&mut command, home);
    command
}

/// Run `signex-cli <args>` with `stdin` and parse every output line as JSON.
pub fn run_cli(args: &[&str], stdin: impl AsRef<[u8]>) -> Output {
    run_cli_env(args, stdin, &[])
}

/// [`run_cli`] with environment variables set for the child. Unless `env`
/// names `XDG_RUNTIME_DIR`, the child's agent registry is a folder of its own;
/// unless it names `HOME`, `XDG_CONFIG_HOME` or the test user config root,
/// they are an empty folder too, so the child never reads the developer's
/// own config (such as their `User Default` rule profile, #3600).
/// Windows runs of `-p signex-cli` stay non-hermetic: its config folder comes
/// from the Known Folder API, not the environment.
pub fn run_cli_env(args: &[&str], stdin: impl AsRef<[u8]>, env: &[(&str, &Path)]) -> Output {
    let runtime = tempfile::tempdir().expect("runtime dir");
    let home = tempfile::tempdir().expect("home dir");
    let mut child = cli_command(runtime.path(), home.path())
        .args(args)
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn signex-cli");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(stdin.as_ref())
        .expect("write stdin");
    let output = child.wait_with_output().expect("signex-cli runs");
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    let lines = stdout
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    Output {
        code: output.status.code(),
        lines,
        stdout,
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// `{"id": .., "args": ..}` lines, one per command.
pub fn jsonl(commands: &[Value]) -> String {
    commands.iter().map(|c| format!("{c}\n")).collect()
}

/// A canonical temp folder (macOS temp dirs are symlinks).
pub fn temp_root() -> (tempfile::TempDir, PathBuf) {
    let guard = tempfile::tempdir().expect("temp dir");
    let root = signex_cli::confine::canonical(guard.path()).expect("canonical temp dir");
    (guard, root)
}
