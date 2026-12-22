//! End to end: a headless run's command client reads no component library
//! outside the run's folders (the project folder and each `--allow-path`),
//! while the project's own BOM, checks and exports still read it. A refusal
//! gives the folder to allow only when the client has the library's path
//! already; else it names the library and tells no path (`docs/CLI.md`,
//! "Only this run's folders are shown").

use crate::support;

use std::path::PathBuf;

use serde_json::{Value, json};
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::{Footprint, Point};
use support::{
    fixture, jsonl, library_at, list_libraries, run_cli, run_cli_env, set_board, temp_root,
    write_empty_board,
};

const OUTSIDE: &str = "is outside the folders this run was given";

/// A library `parts` (row `R-1`) in a folder outside the run's: the folder's
/// guard and path, the `.snxlib` file and the library and row ids.
struct OutsideLibrary {
    _guard: tempfile::TempDir,
    folder: PathBuf,
    file: PathBuf,
    id: uuid::Uuid,
    row: uuid::Uuid,
}

fn outside_library() -> OutsideLibrary {
    let (guard, folder) = temp_root();
    let file = folder.join("parts.snxlib");
    let (id, row) = library_at(&file);
    OutsideLibrary {
        _guard: guard,
        folder,
        file,
        id,
        row,
    }
}

/// A run on `fx` with `flags` and `--keep-going`: the answer lines.
fn run_lines(fx: &support::Fixture, flags: &[&str], commands: &[Value]) -> Vec<Value> {
    run_out(fx, flags, commands).lines
}

/// [`run_lines`], with the whole output.
fn run_out(fx: &support::Fixture, flags: &[&str], commands: &[Value]) -> support::Output {
    let mut args = vec!["run", fx.project.to_str().unwrap(), "--keep-going"];
    args.extend_from_slice(flags);
    let out = run_cli(&args, jsonl(commands));
    let shown = format!("{}\n{}", out.stdout, out.stderr);
    assert_eq!(out.lines.len(), commands.len(), "{shown}");
    out
}

/// `line` is refused as naming `lib`, outside the run's folders, by its
/// name and id, giving its folder to allow.
fn assert_refused_with_its_folder(line: &Value, lib: &OutsideLibrary) {
    assert_eq!(line["status"], "refused", "{line}");
    let reason = line["reason"].as_str().unwrap_or_default();
    let named = format!("library `parts` ({}) {OUTSIDE}", lib.id);
    assert!(reason.contains(&named), "{line}");
    let allow = format!("`--allow-path {}`", lib.folder.display());
    assert!(reason.contains(&allow), "{line}");
}

fn query_library(named: &str) -> Value {
    json!({"id": "query_library", "args": {"library": named}})
}

fn search_parts(query: &str) -> Value {
    json!({"id": "search_parts", "args": {"query": query}})
}

/// Whether a `search_parts` answer has a match from the library `id`.
fn found_in(line: &Value, id: uuid::Uuid) -> bool {
    let matches = line["data"]["matches"].as_array();
    let matches = matches.unwrap_or_else(|| panic!("matches: {line}"));
    let id = id.to_string();
    matches.iter().any(|m| m["library"] == id)
}

/// The ids of the libraries a `search_parts` answer says it left out.
fn skipped(line: &Value) -> Vec<String> {
    let skipped = line["data"]["skipped_libraries"].as_array();
    let skipped = skipped.into_iter().flatten();
    let ids = skipped.filter_map(|s| s["id"].as_str());
    ids.map(str::to_string).collect()
}

/// A library the project file lists, by its path, outside the run's folders
/// stays mounted, but the command client reads none of it: its rows by id,
/// path and name, its parts in a search, its symbols placed and its
/// footprints assigned are refused, each giving the folder the project file
/// already tells. The search names it among the libraries it left out.
#[test]
fn an_outside_librarys_rows_symbols_and_footprints_are_refused() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let lib = outside_library();
    list_libraries(&fx, &[lib.file.as_path()]);
    let (id, path) = (lib.id.to_string(), lib.file.display().to_string());

    let lines = run_lines(
        &fx,
        &[],
        &[
            json!({"id": "open_document", "args": {"path": "main.snxsch"}}),
            query_library(&id),
            query_library(&path),
            query_library("parts"),
            json!({"id": "place_component", "args": {
                "library": id, "part": "R-1", "at": "63.5,63.5", "document": "main.snxsch"
            }}),
            json!({"id": "assign_footprint", "args": {
                "document": "main.snxsch", "designator": "R1",
                "footprint": format!("{path}:R_0603")
            }}),
            search_parts("R-1"),
        ],
    );

    for line in &lines[1..6] {
        assert_refused_with_its_folder(line, &lib);
    }
    assert_eq!(lines[6]["status"], "answered", "{}", lines[6]);
    assert!(!found_in(&lines[6], lib.id), "{}", lines[6]);
    assert_eq!(skipped(&lines[6]), [id], "{}", lines[6]);
}

/// A link inside the project folder to an outside library is judged where
/// it leads, as an answer's path is, and the folder it leads to is told
/// nowhere: not in an answer, not on standard error.
#[cfg(unix)]
#[test]
fn a_link_in_the_folder_to_an_outside_library_is_refused_without_its_target() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let lib = outside_library();
    let link = fx.dir.join("linked");
    let target = &lib.folder;
    std::os::unix::fs::symlink(target, &link).expect("link");
    let linked = link.join("parts.snxlib");
    list_libraries(&fx, &[linked.as_path()]);

    let out = run_out(
        &fx,
        &[],
        &[
            query_library(&lib.id.to_string()),
            query_library("parts"),
            search_parts("R-1"),
        ],
    );

    for line in &out.lines[..2] {
        assert_eq!(line["status"], "refused", "{line}");
        let reason = line["reason"].as_str().unwrap_or_default();
        assert!(reason.contains(OUTSIDE), "{line}");
        assert!(reason.contains(&lib.id.to_string()), "{line}");
    }
    assert!(!found_in(&out.lines[2], lib.id), "{}", out.lines[2]);
    let target = lib.folder.display().to_string();
    assert!(!out.stdout.contains(&target), "{}", out.stdout);
    assert!(!out.stderr.contains(&target), "{}", out.stderr);
}

/// A library the person added for all their projects (the app's global
/// list) is never mounted in a headless run, which reads no config of the
/// person's: its rows are not found, and its path is told nowhere, not in
/// an answer and not on standard error.
#[test]
fn a_global_librarys_path_is_told_nowhere_in_a_run() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let lib = outside_library();
    let (_home, home) = temp_root();
    let listed = format!(
        "[[libraries]]\npath = {:?}\n",
        lib.file.display().to_string()
    );
    for config in [
        home.join("user-config"),
        home.join(".config").join("signex"),
    ] {
        std::fs::create_dir_all(&config).expect("a config folder");
        let list = config.join("global_libraries.toml");
        std::fs::write(list, &listed).expect("the list");
    }
    let user_config = home.join("user-config");
    let config_home = home.join(".config");
    let env = [
        ("HOME", home.as_path()),
        ("XDG_CONFIG_HOME", config_home.as_path()),
        (
            signex_app::config_root::TEST_USER_CONFIG_ROOT_ENV,
            user_config.as_path(),
        ),
    ];
    let commands = [
        query_library(&lib.id.to_string()),
        query_library("parts"),
        search_parts("R-1"),
    ];
    let project = fx.project.to_str().unwrap();

    let out = run_cli_env(&["run", project, "--keep-going"], jsonl(&commands), &env);

    assert_eq!(out.lines.len(), commands.len(), "{}", out.stderr);
    for line in &out.lines[..2] {
        assert_ne!(line["status"], "answered", "{line}");
    }
    assert!(!found_in(&out.lines[2], lib.id), "{}", out.lines[2]);
    let file = lib.file.display().to_string();
    let folder = lib.folder.display().to_string();
    for told in [&out.stdout, &out.stderr] {
        assert!(!told.contains(&file) && !told.contains(&folder), "{told}");
    }
}

/// The same library is read once its folder is allowed.
#[test]
fn an_outside_library_is_read_with_its_folder_allowed() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let lib = outside_library();
    list_libraries(&fx, &[lib.file.as_path()]);
    let folder = lib.folder.display().to_string();

    let lines = run_lines(
        &fx,
        &["--allow-path", &folder],
        &[
            query_library(&lib.id.to_string()),
            query_library("parts"),
            search_parts("R-1"),
        ],
    );

    for line in &lines[..2] {
        assert_eq!(line["status"], "answered", "{line}");
        assert!(line["data"].to_string().contains("R-1"), "{line}");
    }
    assert!(found_in(&lines[2], lib.id), "{}", lines[2]);
    assert!(skipped(&lines[2]).is_empty(), "{}", lines[2]);
}

/// R1 of `fx`'s sheet as `fx` holds it on disk.
fn sheet_r1(fx: &support::Fixture) -> (signex_types::schematic::SchematicSheet, usize) {
    use signex_types::format::SnxSchematic;
    let text = std::fs::read_to_string(&fx.sheet).expect("the sheet");
    let sheet = SnxSchematic::parse(&text).expect("the sheet reads").sheet;
    let at = sheet.symbols.iter().position(|s| s.reference == "R1");
    (sheet, at.expect("R1"))
}

/// R1 of `fx`'s sheet made the row `row` of the library `id`, with the
/// maker and part number a placement from that row stamps (`R-1` of
/// [`library_at`]: Acme, RC0603).
fn link_r1(fx: &support::Fixture, id: uuid::Uuid, row: uuid::Uuid) {
    let (mut sheet, at) = sheet_r1(fx);
    let r1 = &mut sheet.symbols[at];
    r1.library_id = Some(id);
    r1.row_id = Some(row);
    r1.fields.insert("Manufacturer".into(), "Acme".into());
    r1.fields.insert("MPN".into(), "RC0603".into());
    signex_engine::Engine::new_with_path(sheet, Some(fx.sheet.clone()))
        .expect("engine")
        .save()
        .expect("the linked sheet");
}

/// Give `lib`'s row a DigiKey listing and a cached price of 0.25 USD,
/// fetched two days ago: what only the mounted library gives a BOM.
fn price_row(lib: &OutsideLibrary) {
    use signex_library::adapter::LibraryAdapter;
    use signex_library::adapters::local_git::LocalGitAdapter;
    use signex_library::distributor::PriceBreak;
    use signex_library::{CachedPricing, DistributorListing, PricingUpdate, RowId};
    let adapter = LocalGitAdapter::open(&lib.file).expect("the library");
    let mut row = adapter
        .read_row("R", RowId::from_uuid(lib.row))
        .expect("the row");
    row.supply = vec![DistributorListing::new("DigiKey", "RC0603-ND")];
    adapter
        .update_row("R", row, "listing")
        .expect("the listing");
    let price = PricingUpdate {
        table: "R".into(),
        row_id: lib.row,
        distributor: "DigiKey".into(),
        pricing: CachedPricing {
            sku: "RC0603-ND".into(),
            currency: "USD".into(),
            stock: Some(500),
            breaks: vec![PriceBreak {
                qty: 1,
                unit_price: 0.25,
            }],
            fetched_at: chrono::Utc::now() - chrono::Duration::days(2),
        },
    };
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let stored = adapter.store_pricing(vec![price], &cancel, "price");
    assert_eq!(stored.expect("the price").stored, 1);
}

/// The project's own outputs still read the outside library: its BOM (with
/// the part number R1 carries and the row's cached price, which only the
/// mounted library gives), its rule checks and its BOM export are the same
/// whether the run was given the library's folder or not.
#[test]
fn an_outside_librarys_project_answers_its_bom_and_checks_unchanged() {
    use signex_types::output_job::{JobOutput, OutputJob, OutputKind, encode_output_job};
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let lib = outside_library();
    list_libraries(&fx, &[lib.file.as_path()]);
    write_empty_board(&fx.dir.join("demo.snxpcb"));
    set_board(&fx.project, "demo.snxpcb");
    link_r1(&fx, lib.id, lib.row);
    price_row(&lib);
    let job = OutputJob {
        outputs: vec![JobOutput::new("BOM", OutputKind::Bom)],
        ..OutputJob::default()
    };
    let job = encode_output_job(&job).expect("the job");
    let path = fx.dir.join("fab.snxout");
    std::fs::write(path, job).expect("the job file");
    let commands = [
        json!({"id": "query_bom", "args": {"document": "demo.snxprj"}}),
        json!({"id": "check_erc", "args": {"document": "main.snxsch"}}),
        json!({"id": "check_drc", "args": {"document": "demo.snxpcb"}}),
        json!({"id": "open_document", "args": {"path": "main.snxsch"}}),
        json!({"id": "run_output_job", "args": {"path": "fab.snxout"}}),
    ];
    let csv = fx.dir.join("out").join("demo-bom.csv");
    let folder = lib.folder.display().to_string();

    let limited = run_lines(&fx, &["--allow", "export"], &commands);
    let limited_csv = std::fs::read(&csv).expect("the BOM export");
    // The allowed run must write its own export, not leave the limited one.
    std::fs::remove_file(&csv).expect("the limited run's export removed");
    let allowed = run_lines(
        &fx,
        &["--allow", "export", "--allow-path", &folder],
        &commands,
    );
    let allowed_csv = std::fs::read(&csv).expect("the BOM export");

    for line in limited.iter().chain(&allowed) {
        assert_ne!(line["status"], "refused", "{line}");
    }
    // query_bom, check_erc, check_drc and run_output_job answer in each run.
    for run in [&limited, &allowed] {
        for at in [0, 1, 2, 4] {
            assert_eq!(run[at]["status"], "answered", "{}", run[at]);
        }
    }
    let (sheet, r1) = sheet_r1(&fx);
    let maker = sheet.symbols[r1].fields.get("Manufacturer");
    assert_eq!(maker.map(String::as_str), Some("Acme"), "R1's maker");
    for run in [&limited, &allowed] {
        let line = &run[0]["data"]["lines"][0];
        assert_eq!(line["mpn"], "RC0603", "{line}");
        assert_eq!(line["price"]["distributor"], "DigiKey", "{line}");
        assert_eq!(line["price"]["currency"], "USD", "{line}");
        assert_eq!(line["price"]["unit_price"], 0.25, "{line}");
    }
    assert_eq!(limited[0]["data"], allowed[0]["data"], "the BOM");
    let findings = |lines: &[Value], at: usize| lines[at]["data"]["findings"].clone();
    assert_eq!(findings(&limited, 1), findings(&allowed, 1), "the ERC");
    assert_eq!(findings(&limited, 2), findings(&allowed, 2), "the DRC");
    // R1 has no name or footprint: its row shows the designator and the
    // LibRef, its symbol's `Device:R`.
    for csv in [&limited_csv, &allowed_csv] {
        let exported = String::from_utf8_lossy(csv);
        let r1 = exported.lines().find(|row| row.contains("R1"));
        assert!(r1.is_some_and(|row| row.contains("Device:R")), "{exported}");
    }
    assert_eq!(limited_csv, allowed_csv, "the BOM export");
}

/// Put in `lib` a footprint whose 3D Body is 9 mm tall; its source.
fn tall_footprint(lib: &OutsideLibrary) -> FootprintSourceRef {
    let mut footprint = signex_library::Footprint::empty("TALL");
    footprint.body_3d.height_mm = 9.0;
    let uuid = footprint.uuid;
    let folder = lib.folder.join("footprints");
    std::fs::create_dir_all(&folder).expect("footprints folder");
    let file = signex_library::FootprintFile::from_footprint(footprint);
    let text = file.to_toml_string().expect("encode footprint");
    std::fs::write(folder.join(format!("{uuid}.snxfpt")), text).expect("write footprint");
    FootprintSourceRef {
        library: lib.id,
        footprint: uuid,
        version: "1.0.0".into(),
    }
}

/// Write at `path` a board whose one part, U1, comes from `source` and
/// stores a 2 mm Height.
fn write_board_of(path: &std::path::Path, source: FootprintSourceRef) {
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    let component = signex_types::pcb::ComponentAttributes {
        height_mm: 2.0,
        ..Default::default()
    };
    board.footprints.push(Footprint {
        uuid: uuid::Uuid::now_v7(),
        reference: "U1".into(),
        value: String::new(),
        footprint_id: String::new(),
        position: Point::new(25.0, 25.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        cutouts: Vec::new(),
        schematic_link: None,
        library_ref: Some(source),
        component: Box::new(component),
        pads: Vec::new(),
        graphics: Vec::new(),
        properties: Vec::new(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    });
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encode");
    std::fs::write(path, text).expect("write board");
}

/// `query_part_heights` answers no height from an outside library: U1
/// keeps its stored 2 mm Height, not its library footprint's 9 mm body, and
/// `unread` says which library it left out and the folder to allow. A
/// `libraries` operand naming that library is refused. With the folder
/// allowed both read the 9 mm body.
#[test]
fn query_part_heights_reads_no_outside_library() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let lib = outside_library();
    list_libraries(&fx, &[lib.file.as_path()]);
    let source = tall_footprint(&lib);
    write_board_of(&fx.dir.join("demo.snxpcb"), source);
    set_board(&fx.project, "demo.snxpcb");
    let heights = |extra: Value| {
        let mut args = json!({"document": "demo.snxpcb"});
        if let Some(map) = extra.as_object() {
            for (key, value) in map {
                args[key] = value.clone();
            }
        }
        json!({"id": "query_part_heights", "args": args})
    };
    let file = lib.file.display().to_string();
    let commands = [
        json!({"id": "open_document", "args": {"path": "demo.snxpcb"}}),
        heights(json!({})),
        heights(json!({"libraries": file})),
    ];
    let folder = lib.folder.display().to_string();

    let limited = run_lines(&fx, &[], &commands);
    let allowed = run_lines(&fx, &["--allow-path", &folder], &commands);

    assert_eq!(limited[1]["status"], "answered", "{}", limited[1]);
    let u1 = &limited[1]["data"]["parts"][0];
    assert_eq!(u1["designator"], "U1", "{}", limited[1]);
    assert_eq!(u1["source"], "stored", "{}", limited[1]);
    assert_eq!(u1["height_mm"], 2.0, "{}", limited[1]);
    let unread = limited[1]["data"]["unread"].to_string();
    let named = format!("library `parts` ({}) {OUTSIDE}", lib.id);
    assert!(unread.contains(&named), "{unread}");
    assert!(
        unread.contains(&format!("--allow-path {folder}")),
        "{unread}"
    );
    assert_eq!(limited[2]["status"], "refused", "{}", limited[2]);
    for line in &allowed[1..] {
        assert_eq!(line["status"], "answered", "{line}");
        assert!(
            !line["data"]["unread"].to_string().contains(OUTSIDE),
            "{line}"
        );
        let u1 = &line["data"]["parts"][0];
        assert_eq!(u1["source"], "body", "{line}");
        assert_eq!(u1["height_mm"], 9.0, "{line}");
    }
}

/// `unread` names only an outside library the board's parts come from:
/// a board with no part from it is answered with none.
#[test]
fn query_part_heights_names_only_the_outside_libraries_the_board_uses() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let lib = outside_library();
    list_libraries(&fx, &[lib.file.as_path()]);
    write_empty_board(&fx.dir.join("demo.snxpcb"));
    set_board(&fx.project, "demo.snxpcb");
    let commands = [
        json!({"id": "open_document", "args": {"path": "demo.snxpcb"}}),
        json!({"id": "query_part_heights", "args": {"document": "demo.snxpcb"}}),
    ];

    let lines = run_lines(&fx, &[], &commands);

    assert_eq!(lines[1]["status"], "answered", "{}", lines[1]);
    assert_eq!(lines[1]["data"]["unread"], json!([]), "{}", lines[1]);
}

/// `check_board_against_schematic` on a project whose R1 comes from an
/// outside library is refused whole with that library's reason, naming no
/// part: a report without R1 would show its footprint as one to remove.
/// With the folder allowed it is answered.
#[test]
fn check_board_against_schematic_refuses_a_part_of_an_outside_library() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let lib = outside_library();
    list_libraries(&fx, &[lib.file.as_path()]);
    write_empty_board(&fx.dir.join("demo.snxpcb"));
    set_board(&fx.project, "demo.snxpcb");
    link_r1(&fx, lib.id, lib.row);
    let commands = [
        json!({"id": "open_document", "args": {"path": "demo.snxpcb"}}),
        json!({"id": "check_board_against_schematic", "args": {"document": "demo.snxpcb"}}),
    ];
    let folder = lib.folder.display().to_string();

    let limited = run_lines(&fx, &[], &commands);
    let allowed = run_lines(&fx, &["--allow-path", &folder], &commands);

    assert_refused_with_its_folder(&limited[1], &lib);
    let reason = limited[1]["reason"].as_str().unwrap_or_default();
    let told = reason.replace(&folder, "");
    assert!(
        !told.contains("R1") && !told.contains(&lib.row.to_string()),
        "{reason}"
    );
    assert!(limited[1]["data"].is_null(), "{}", limited[1]);
    assert_eq!(allowed[1]["status"], "answered", "{}", allowed[1]);
}
