//! The committed stock library is the source of truth (#1892): maintainers
//! edit it in Signex with `SIGNEX_EDIT_STOCK=1`, so these tests check the
//! committed files, not that they still match the seed generator.
//!
//! What protects existing designs is identity: designs reference stock
//! primitives and rows by `PrimitiveRef { library_id, uuid }` and row id,
//! so every pinned id must survive any edit (#323), and the wrapper must
//! still open through the real adapter (#324). The seed generator itself
//! must stay idempotent, so a `--force` reseed writes identical bytes, and
//! it must reproduce the committed library (#3472), so a reseed changes no
//! file.

#[path = "../../examples/build_stock_library/main.rs"]
mod stock_gen;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use signex_library::adapter::LibraryAdapter;
use signex_library::adapters::local_git::LocalGitAdapter;
use signex_library::manifest::WorkflowMode;
use signex_library::primitive::symbol::{PinDirection, SymbolFile};
use signex_library::{LibraryFile, LibraryMode};

/// Pinned stock library id, spelled out here so editing the constant
/// in the generator fails this test instead of passing silently.
const EXPECTED_LIBRARY_ID: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae";

fn stock_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/stock-library")
}

fn stock_dir() -> PathBuf {
    stock_root().join("footprints")
}

fn symbols_dir() -> PathBuf {
    stock_root().join("symbols")
}

fn read_lf(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .replace("\r\n", "\n")
}

/// Every file under `root` with its bytes, sorted by path.
fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for entry in std::fs::read_dir(dir).expect("read dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                let bytes = std::fs::read(&path).expect("read file");
                out.push((path, bytes));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, &mut out);
    out.sort();
    out
}

/// Every committed stock symbol file, parsed, with its file name.
fn committed_symbols() -> Vec<(String, SymbolFile)> {
    let mut out: Vec<(String, SymbolFile)> = std::fs::read_dir(symbols_dir())
        .expect("read symbols dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "snxsym"))
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            let file = SymbolFile::from_toml_str(&read_lf(&p))
                .unwrap_or_else(|e| panic!("parse {name}: {e}"));
            (name, file)
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(!out.is_empty(), "the stock library ships no symbols");
    out
}

fn committed_library() -> LibraryFile {
    LibraryFile::parse(&read_lf(
        &stock_root().join(stock_gen::manifest::SNXLIB_FILE_NAME),
    ))
    .expect("parse committed Stock.snxlib")
}

// ── The seed generator ───────────────────────────────────────────────

#[test]
fn generating_twice_is_byte_identical() {
    let first = stock_gen::render_all().expect("first render");
    let second = stock_gen::render_all().expect("second render");
    for (a, b) in first.iter().zip(&second) {
        assert_eq!(a.file_name, b.file_name);
        assert_eq!(
            a.text, b.text,
            "{} differs between two generator runs: an identity field is minted per run",
            a.file_name
        );
    }
}

#[test]
fn writing_the_library_twice_is_byte_identical_and_never_inits_git() {
    let dir = tempfile::tempdir().expect("temp dir");
    stock_gen::write_library(dir.path()).expect("first write");
    let first = snapshot(dir.path());
    stock_gen::write_library(dir.path()).expect("second write");
    assert_eq!(first, snapshot(dir.path()), "second run changed bytes");
    assert!(!dir.path().join(".git").exists(), "no git init in the tree");
    assert!(dir.path().join("symbols").is_dir());
}

/// #3575 item 15: the writer says which files it wrote, so a rerun over its
/// own output reports every symbol and the manifest unchanged.
#[test]
fn a_rerun_reports_every_file_unchanged() {
    let dir = tempfile::tempdir().expect("temp dir");
    let first = stock_gen::write_library(dir.path()).expect("first write");
    assert!(first.manifest_written, "an empty folder gets the manifest");
    assert!(
        first.symbols.iter().all(|s| s.written),
        "every symbol is new"
    );
    assert!(first.footprints.iter().all(|f| !f.kept_committed));
    let second = stock_gen::write_library(dir.path()).expect("second write");
    assert!(!second.manifest_written, "the manifest is unchanged");
    let rewritten: Vec<&str> = second
        .symbols
        .iter()
        .filter(|s| s.written)
        .map(|s| s.file_name.as_str())
        .collect();
    assert_eq!(rewritten, Vec::<&str>::new(), "no symbol is written again");
    assert!(second.footprints.iter().all(|f| f.kept_committed));
}

// ── Identity of the committed library ────────────────────────────────

#[test]
fn library_id_is_the_pinned_constant() {
    let committed = committed_library();
    assert_eq!(
        committed.manifest.library_id.to_string(),
        EXPECTED_LIBRARY_ID
    );
    assert_eq!(
        stock_gen::ids::STOCK_LIBRARY_ID,
        EXPECTED_LIBRARY_ID,
        "the generator's pin and the test's pin agree"
    );
    assert_eq!(
        signex_app::library::state::STOCK_LIBRARY_ID.to_string(),
        EXPECTED_LIBRARY_ID,
        "the app's STOCK_LIBRARY_ID is the committed manifest's id"
    );
}

#[test]
fn every_pinned_footprint_id_is_still_committed() {
    for row in stock_gen::ids::STOCK_IDS {
        let path = stock_dir().join(row.file_name());
        let committed = read_lf(&path);
        for id in row.all_ids() {
            assert!(
                committed.contains(&id.to_string()),
                "{} no longer carries pinned id {id}: designs placed with it would dangle",
                row.file_name()
            );
        }
    }
}

#[test]
fn every_pinned_symbol_id_is_still_committed() {
    let all: Vec<uuid::Uuid> = committed_symbols()
        .iter()
        .flat_map(|(_, f)| f.symbols.iter().map(|s| s.uuid))
        .collect();
    for (name, _, symbol) in stock_gen::ids::STOCK_SYMBOL_IDS {
        let id = uuid::Uuid::parse_str(symbol).expect("pinned symbol id");
        assert!(
            all.contains(&id),
            "stock symbol {name} ({id}) is gone: designs placed with it would dangle"
        );
    }
}

#[test]
fn every_pinned_row_id_is_still_committed() {
    let adapter = LocalGitAdapter::open(stock_root().join(stock_gen::manifest::SNXLIB_FILE_NAME))
        .expect("Stock.snxlib opens");
    let rows: Vec<uuid::Uuid> = adapter
        .iter_rows()
        .expect("read rows")
        .into_iter()
        .map(|(_, r)| r.row_id)
        .collect();
    for id in stock_gen::rows::pinned_row_ids() {
        assert!(rows.contains(&id), "stock row {id} is gone");
    }
}

// ── Shape of the committed library ───────────────────────────────────

#[test]
fn manifest_declares_local_git_personal_schema_classes_and_rows() {
    let lf = committed_library();
    assert_eq!(lf.manifest.mode, LibraryMode::LocalGit);
    assert_eq!(lf.manifest.workflow.mode, WorkflowMode::Personal);
    assert!(!lf.manifest.classes.is_empty(), "class registry is seeded");
    assert_eq!(lf.tables.len(), 1);
    let table = lf.tables.values().next().expect("one table");
    assert!(!table.columns.is_empty(), "schema is declared");
    assert!(
        table.rows.len() >= stock_gen::rows::pinned_row_ids().len(),
        "rows may be added, never removed"
    );
}

#[test]
fn committed_stock_library_opens_and_keeps_the_shipped_footprints() {
    let adapter = LocalGitAdapter::open(stock_root().join(stock_gen::manifest::SNXLIB_FILE_NAME))
        .expect("Stock.snxlib opens without a .git/");
    let names: Vec<String> = adapter
        .list_footprints()
        .expect("list footprints")
        .into_iter()
        .map(|s| s.name)
        .collect();
    for shipped in [
        "Chip-0805",
        "Chip-0805-Polarised",
        "Fiducial-1mm",
        "MountingHole-3.2mm",
        "QFN-16",
        "SOIC-8",
    ] {
        assert!(names.iter().any(|n| n == shipped), "{shipped} is gone");
    }
    for row in stock_gen::ids::STOCK_IDS {
        adapter
            .get_footprint(row.footprint_uuid())
            .unwrap_or_else(|e| panic!("load {}: {e}", row.file_name()));
    }
}

#[test]
fn every_committed_symbol_round_trips_byte_identical() {
    for (name, file) in committed_symbols() {
        let text = read_lf(&symbols_dir().join(&name));
        assert_eq!(
            file.to_toml_string().expect("write"),
            text,
            "{name} does not round-trip"
        );
    }
}

#[test]
fn every_stock_symbol_pin_is_on_the_schematic_grid_and_converts() {
    let grid = stock_gen::symbols::GRID_MM;
    for (_, file) in committed_symbols() {
        for symbol in &file.symbols {
            assert!(!symbol.pins.is_empty(), "{} has no pins", symbol.name);
            for pin in &symbol.pins {
                for v in pin.position {
                    let steps = v / grid;
                    assert!(
                        (steps - steps.round()).abs() < 1e-6,
                        "{} pin {} at {:?} is off the {grid} mm grid",
                        symbol.name,
                        pin.number,
                        pin.position
                    );
                }
            }
            let lib = symbol.to_lib_symbol(symbol.name.clone());
            assert_eq!(
                lib.pins.len(),
                symbol.pins.len(),
                "{} pins lost",
                symbol.name
            );
            assert!(!lib.graphics.is_empty(), "{} has no body", symbol.name);
            if symbol.designator == "#PWR?" {
                assert_eq!(symbol.pins.len(), 1);
                assert_eq!(symbol.pins[0].electrical, PinDirection::PowerInput);
            }
        }
    }
}

/// A wire saved on trunk ends on these tips; the reshaped R and L (#2101)
/// keep them, so no saved wire is left short of its pin.
#[test]
fn stock_r_and_l_keep_their_pin_tips() {
    for name in ["R", "L"] {
        let file =
            SymbolFile::from_toml_str(&read_lf(&symbols_dir().join(format!("{name}.snxsym"))))
                .expect("parse");
        let tips: Vec<[f64; 2]> = file.symbols[0].pins.iter().map(|p| p.position).collect();
        assert_eq!(
            tips,
            vec![[0.0, 3.81], [0.0, -3.81]],
            "{name}: a saved wire ends on these"
        );
    }
}

#[test]
fn logic_packages_are_14_pin_with_power_on_7_and_14() {
    let mut seen = 0;
    for (_, file) in committed_symbols() {
        for symbol in &file.symbols {
            if !symbol.name.starts_with("74HC") {
                continue;
            }
            seen += 1;
            let pins = &symbol.pins;
            let mut numbers: Vec<u32> = pins.iter().map(|p| p.number.parse().unwrap()).collect();
            numbers.sort();
            assert_eq!(numbers, (1..=14).collect::<Vec<_>>(), "{}", symbol.name);
            let find = |n: &str| pins.iter().find(|p| p.number == n).unwrap();
            assert_eq!(find("7").name, "GND");
            assert_eq!(find("7").electrical, PinDirection::PowerInput);
            assert_eq!(find("14").name, "VCC");
            assert_eq!(find("14").electrical, PinDirection::PowerInput);
            assert_eq!(symbol.designator, "U?");
        }
    }
    assert!(seen >= 7, "the seven shipped 74HC parts are present");
}

#[test]
fn connector_pin_count_matches_name() {
    let mut seen = 0;
    for (_, file) in committed_symbols() {
        for symbol in &file.symbols {
            let Some((kind, dims)) = symbol.name.split_once('_') else {
                continue;
            };
            if kind != "Conn" && kind != "Screw" {
                continue;
            }
            seen += 1;
            let (rows, cols) = dims.split_once('x').unwrap();
            let expected = rows.parse::<usize>().unwrap() * cols.parse::<usize>().unwrap();
            assert_eq!(symbol.pins.len(), expected, "{}", symbol.name);
            assert_eq!(symbol.designator, "J?");
            assert!(
                symbol
                    .pins
                    .iter()
                    .all(|p| p.electrical == PinDirection::Passive)
            );
        }
    }
    assert!(seen >= 11, "the eleven shipped connectors are present");
}

/// The 14 committed chip footprints (`Chip-*`, plain and `-Polarised`) are
/// what the generator renders: pads, silk, courtyard, fab outline and body
/// height all match, so a generator change that skipped the regenerate
/// fails here. Limited to the chip lands: the rest of the stock library may
/// be edited in the app (`SIGNEX_EDIT_STOCK=1`, #1892).
#[test]
fn committed_footprints_equal_the_generator_output() {
    let rendered = stock_gen::render_all().expect("render");
    let chips: Vec<_> = rendered
        .iter()
        .filter(|f| f.footprint_name.starts_with("Chip-"))
        .collect();
    assert_eq!(chips.len(), 14, "seven sizes, plain and polarised");
    for file in chips {
        // The committed files stay `snxfpt/1`, which is still read; the
        // generator saves the current token (#2242).
        let committed = read_lf(&stock_dir().join(&file.file_name)).replacen(
            "format = \"snxfpt/1\"\n",
            "format = \"snxfpt/1.1\"\n",
            1,
        );
        assert_eq!(
            committed,
            file.text.replace("\r\n", "\n"),
            "{} differs from the generator output",
            file.file_name
        );
    }
}

// ── The generator against the committed library (#3472) ──────────────

/// Every file under `root`, keyed by its path relative to `root`.
fn relative_snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    snapshot(root)
        .into_iter()
        .map(|(path, bytes)| {
            let rel = path.strip_prefix(root).expect("under root");
            (rel.to_string_lossy().replace('\\', "/"), bytes)
        })
        .collect()
}

/// Copy the committed library into `dest`, folders and all.
fn copy_committed_into(dest: &Path) {
    for (rel, bytes) in relative_snapshot(&stock_root()) {
        let target = dest.join(&rel);
        std::fs::create_dir_all(target.parent().expect("parent")).expect("mkdir");
        std::fs::write(&target, bytes).expect("copy committed file");
    }
}

/// The `format = "…"` line of a file.
fn format_line(text: &str) -> &str {
    text.lines()
        .find(|l| l.starts_with("format = "))
        .unwrap_or_else(|| panic!("no format line"))
}

/// What `build_stock_library --force` does to the checkout: run over a copy
/// of the committed library, it changes no file. Fails when a generator
/// change was not reseeded, or a committed edit was not carried into the
/// generator (docs/STOCK_LIBRARY.md, "Adding a part").
#[test]
fn reseeding_the_committed_library_changes_no_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    copy_committed_into(dir.path());
    let before = relative_snapshot(dir.path());
    let rendered = stock_gen::write_library(dir.path()).expect("reseed");
    let after = relative_snapshot(dir.path());
    for (rel, bytes) in &before {
        assert!(
            after.get(rel) == Some(bytes),
            "--force would change {rel}: bring the generator in line with the committed file"
        );
    }
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        after.keys().collect::<Vec<_>>(),
        "--force would add or remove a file"
    );
    for file in rendered.footprints {
        assert!(
            file.kept_committed,
            "{} was rewritten over a committed copy",
            file.file_name
        );
    }
}

/// The generator's output, written into an empty folder, is the committed
/// library: the same files with the same bytes. One documented
/// normalisation: a footprint committed under the older token `snxfpt/1`
/// is generated under `snxfpt/1.1` (the lowest token holding its content,
/// `FootprintFile::format_token`); the two read the same, so the format line
/// is the only line allowed to differ, and only by that pair of tokens.
#[test]
fn generator_output_pins_the_committed_library() {
    let dir = tempfile::tempdir().expect("temp dir");
    stock_gen::write_library(dir.path()).expect("generate");
    let generated = relative_snapshot(dir.path());
    let committed = relative_snapshot(&stock_root());
    assert_eq!(
        committed.keys().collect::<Vec<_>>(),
        generated.keys().collect::<Vec<_>>(),
        "the generator and the committed library list different files"
    );
    for (rel, committed_bytes) in &committed {
        let committed_text = String::from_utf8_lossy(committed_bytes).replace("\r\n", "\n");
        let generated_text = String::from_utf8_lossy(&generated[rel]).replace("\r\n", "\n");
        if !rel.starts_with("footprints/") {
            assert_eq!(committed_text, generated_text, "{rel} drifted");
            continue;
        }
        assert_eq!(
            stock_gen::write::without_format_line(&committed_text),
            stock_gen::write::without_format_line(&generated_text),
            "{rel} drifted"
        );
        let (old, new) = (format_line(&committed_text), format_line(&generated_text));
        assert!(
            old == new || (old == "format = \"snxfpt/1\"" && new == "format = \"snxfpt/1.1\""),
            "{rel}: committed token `{old}` against generated `{new}`"
        );
    }
}

/// A footprint whose content changed is rewritten whole, with the token its
/// new content needs; the untouched ones stay as committed.
#[test]
fn a_changed_footprint_is_rewritten_and_the_rest_are_kept() {
    let dir = tempfile::tempdir().expect("temp dir");
    copy_committed_into(dir.path());
    let row = &stock_gen::ids::STOCK_IDS[0];
    let path = dir.path().join("footprints").join(row.file_name());
    let mut edited = std::fs::read_to_string(&path).expect("read");
    edited.push_str("# edited by hand\n");
    std::fs::write(&path, &edited).expect("edit");
    let rendered = stock_gen::write_library(dir.path()).expect("reseed");
    let this = rendered
        .footprints
        .iter()
        .find(|f| f.file_name == row.file_name())
        .expect("rendered");
    assert!(!this.kept_committed);
    assert_eq!(std::fs::read_to_string(&path).expect("read"), this.text);
    assert!(
        rendered
            .footprints
            .iter()
            .filter(|f| f.file_name != row.file_name())
            .all(|f| f.kept_committed)
    );
}

// ── Datasheet-derived lands (#3285, #2479) ───────────────────────────

/// Every land released by #3285 is generated and names, in its
/// description, the maker data sheet it is taken from.
#[test]
fn datasheet_derived_lands_are_generated_and_name_their_source() {
    let lands = stock_gen::build_all();
    let mut derived = 0;
    for row in stock_gen::ids::STOCK_IDS {
        let Some(source) = stock_gen::land::source(row.kind) else {
            continue;
        };
        derived += 1;
        let fp = lands
            .iter()
            .find(|fp| fp.uuid == row.footprint_uuid())
            .expect("every id row is built");
        assert!(
            fp.description.contains(&source.label()),
            "{} does not name its data sheet",
            fp.name
        );
        assert!(source.url.starts_with("https://"), "{}", fp.name);
    }
    // SOIC-14/16, eleven headers, two screw terminals, two crystals.
    assert_eq!(derived, 17);
}

/// The datasheet-derived lands carry the makers' numbers, as tabulated in
/// docs/STOCK_LIBRARY.md ("Datasheet-derived lands").
#[test]
fn datasheet_derived_lands_follow_the_makers_numbers() {
    use signex_library::PadKind;
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let lands = stock_gen::build_all();
    let land = |name: &str| {
        lands
            .iter()
            .find(|fp| fp.name == name)
            .unwrap_or_else(|| panic!("land {name}"))
    };
    // SOIC: (name, pins, pad along the lead, pad across, row centre half).
    for (name, pins, w, h, x) in [
        ("SOIC-14", 14, 1.55, 0.6, 2.7),
        ("SOIC-16", 16, 1.12, 0.58, 2.64),
    ] {
        let fp = land(name);
        assert_eq!(fp.pads.len(), pins, "{name}");
        for pad in &fp.pads {
            assert_eq!(pad.kind, PadKind::Smd, "{name}");
            assert!(near(pad.size[0], w) && near(pad.size[1], h), "{name}");
            assert!(near(pad.position[0].abs(), x), "{name} row spacing");
        }
        let top = ((pins / 2) as f64 - 1.0) / 2.0 * 1.27;
        let y1 = fp.pads.iter().find(|p| p.number == "1").expect("pin 1");
        // Top is -y: the footprint frame is y down (LIBRARY_FORMAT.md §4).
        assert!(near(y1.position[1], -top), "{name} pin 1 is top left");
    }
    let mut headers = 0;
    for fp in lands.iter().filter(|fp| fp.name.starts_with("PinHeader-")) {
        headers += 1;
        let dual = fp.name.starts_with("PinHeader-2x");
        let rows: usize = fp.name[12..14].parse().expect("row count in the name");
        assert_eq!(
            fp.pads.len(),
            rows * if dual { 2 } else { 1 },
            "{}",
            fp.name
        );
        for pad in &fp.pads {
            assert_eq!(pad.kind, PadKind::Tht, "{}", fp.name);
            assert!(
                near(pad.size[0], 1.7) && near(pad.size[1], 1.7),
                "{}",
                fp.name
            );
            let drill = pad.drill.as_ref().expect("drilled");
            assert!(near(drill.diameter, 1.02), "{}", fp.name);
        }
    }
    assert_eq!(headers, 11, "1x02 to 1x10 and 2x05, 2x10");
    for (name, ways) in [
        ("TerminalBlock-1x02-P5.08mm", 2),
        ("TerminalBlock-1x03-P5.08mm", 3),
    ] {
        let fp = land(name);
        assert_eq!(fp.pads.len(), ways, "{name}");
        let first = (ways as f64 - 1.0) / 2.0 * 5.08;
        for pad in &fp.pads {
            assert_eq!(pad.kind, PadKind::Tht, "{name}");
            assert!(near(pad.size[0], 2.2) && near(pad.size[1], 2.2), "{name}");
            let drill = pad.drill.as_ref().expect("drilled");
            assert!(near(drill.diameter, 1.6), "{name}");
            assert!(
                near(pad.position[1], 0.225),
                "{name}: row 4.90 from the rear"
            );
        }
        let p1 = fp.pads.iter().find(|p| p.number == "1").expect("pin 1");
        assert!(near(p1.position[0], -first), "{name}: pin 1 on the left");
    }
    let hc49 = land("Crystal-HC49-SMD");
    assert_eq!(hc49.pads.len(), 2);
    for pad in &hc49.pads {
        assert!(near(pad.size[0], 5.6) && near(pad.size[1], 2.1));
        assert!(near(pad.position[0].abs(), 4.75), "9.5 centre to centre");
    }
    let c3225 = land("Crystal-3225-4Pad");
    assert_eq!(c3225.pads.len(), 4);
    for pad in &c3225.pads {
        assert!(near(pad.size[0], 1.3) && near(pad.size[1], 1.05));
        assert!(near(pad.position[0].abs(), 1.15) && near(pad.position[1].abs(), 0.875));
    }
    let p1 = c3225.pads.iter().find(|p| p.number == "1").expect("pad 1");
    let p3 = c3225.pads.iter().find(|p| p.number == "3").expect("pad 3");
    // Bottom is +y: the footprint frame is y down (LIBRARY_FORMAT.md §4).
    assert!(
        p1.position[0] < 0.0 && p1.position[1] > 0.0,
        "pad 1 bottom left"
    );
    // Top is -y: the footprint frame is y down (LIBRARY_FORMAT.md §4).
    assert!(
        p3.position[0] > 0.0 && p3.position[1] < 0.0,
        "pad 3 top right"
    );
}
