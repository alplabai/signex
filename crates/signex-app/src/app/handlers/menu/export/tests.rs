//! Export scope regressions (#406) — asserted on the *emitted page set*.
//!
//! These drive [`super::build_export_scope`] itself rather than the scope
//! helper it calls, because the shipped artifact is the page list: the earlier
//! round of this fix tested only that a new helper returned what it was written
//! to return, which cannot go red on a revert.
//!
//! The wrong-deliverable failures covered:
//!
//! 1. a loose schematic focused while a project is loaded must export *itself*,
//!    not the sticky `active_project`'s sheet list;
//! 2. a hierarchical child sheet — opened by descending into a sheet symbol,
//!    which never adds it to the project's persisted `sheets` list — must
//!    still resolve to its owning project and export the project's pages, not
//!    ship a one-page PDF of the child alone;
//! 3. …and the netlist that ships with it must not quietly omit that child's
//!    subtree — the netlist input set is the child-sheet graph, not the
//!    printed page set, so a `MissingChild` means *missing*, and when one is
//!    genuine the `.net` export refuses while the PDF degrades loudly;
//! 4. a project directory recorded in `data.dir` that no longer matches the
//!    `.snxprj` on disk must not resolve ownership and sheet paths differently;
//! 5. the loose page set is sorted, not `HashMap`-ordered.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::state::{DocumentState, LoadedProject};
use signex_types::project::{ProjectData, SheetEntry};

fn child_ref(filename: &str) -> ChildSheet {
    ChildSheet {
        uuid: Uuid::nil(),
        name: String::new(),
        filename: filename.to_string(),
        position: Point::ZERO,
        size: (0.0, 0.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    }
}

fn schematic(children: &[&str]) -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        root_sheet_page: String::new(),
        child_sheets: children.iter().map(|f| child_ref(f)).collect(),
        ..Default::default()
    }
}

/// A sheet with one component pin sitting on a wire named by a `Global` label.
///
/// Both halves matter: a net only exists where a terminal lands, so the pin is
/// what makes the net real, and the reference is what a dropped subtree costs
/// you on the board — missing components. `net_name` is unqualified in the
/// project netlist because the label is `Global`.
pub(crate) fn sheet_with_net(reference: &str, net_name: &str, children: &[&str]) -> SchematicSheet {
    use signex_types::schematic::{
        HAlign, Label, LabelType, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Symbol,
        VAlign, Wire,
    };
    let mut sheet = schematic(children);
    let origin = Point::new(0.0, 0.0);
    sheet.wires.push(Wire {
        uuid: Uuid::now_v7(),
        start: origin,
        end: Point::new(10.0, 0.0),
        ..Default::default()
    });
    sheet.labels.push(Label {
        justify: HAlign::default(),
        justify_v: VAlign::default(),
        ..Label::new(net_name, origin, LabelType::Global)
    });
    sheet.lib_symbols.insert(
        "Device:R".to_string(),
        LibSymbol {
            id: "Device:R".to_string(),
            reference: "R".to_string(),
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
                    number: "1".to_string(),
                    visible: true,
                    name_visible: true,
                    number_visible: true,
                },
            }],
            show_pin_numbers: true,
            show_pin_names: true,
            pin_name_offset: 0.0,
        },
    );
    sheet.symbols.push(Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        position: origin,
        ..Default::default()
    });
    sheet
}

fn net_names(ctx: &signex_output::ExportContext) -> Vec<String> {
    ctx.netlist
        .as_ref()
        .map(|n| n.nets.iter().map(|net| net.name.clone()).collect())
        .unwrap_or_default()
}

/// Every component reference the exported netlist carries a terminal for —
/// what a dropped subtree costs on the board.
fn netlist_references(ctx: &signex_output::ExportContext) -> Vec<String> {
    let mut refs: Vec<String> = ctx
        .netlist
        .iter()
        .flat_map(|n| n.nets.iter())
        .flat_map(|net| net.terminals.iter().map(|t| t.reference.clone()))
        .collect();
    refs.sort();
    refs.dedup();
    refs
}

/// Install the native ports and bind every open project's folder, as opening
/// a project does: a command's export into one goes through the sink.
pub(crate) fn bind_projects(app: &mut Signex) {
    app.configure_ports(crate::configure::native::native_ports())
        .expect("the set has every required port");
    let projects = app.document_state.projects.iter();
    let folders: Vec<_> = projects.map(|p| (p.id, p.dir().to_path_buf())).collect();
    for (project, folder) in folders {
        let bind = app.bind_project_root(project, &folder);
        super::settle(app, bind);
    }
}

/// Targets no export command writes, each with a word of its reason: `design`
/// (`<name>.snx*`, in the project folder), a file in the `.git` folder made
/// beside it, and on Windows `design` spelled with a trailing dot.
pub(crate) fn protected_targets(design: &std::path::Path) -> Vec<(PathBuf, &'static str)> {
    let git = design.with_file_name(".git");
    std::fs::create_dir(&git).expect("a .git folder");
    let mut targets = vec![
        (design.to_path_buf(), "document"),
        (git.join("out"), ".git folder"),
    ];
    if cfg!(windows) {
        let dotted = format!("{}.", design.display());
        targets.push((PathBuf::from(dotted), "trailing dot"));
    }
    targets
}

/// Folders in `dir` no export command writes into, each with a word of its
/// reason: one in the `.git` folder made there, and on Windows a name with a
/// trailing dot.
pub(crate) fn reserved_folders(dir: &std::path::Path) -> Vec<(PathBuf, &'static str)> {
    let git = dir.join(".git");
    std::fs::create_dir(&git).expect("a .git folder");
    let mut folders = vec![(git.join("out"), ".git folder")];
    if cfg!(windows) {
        folders.push((dir.join("out."), "trailing dot"));
    }
    folders
}

/// Folders no folder export writes into (#4287), made in `dir`, each with a
/// word of its reason: a library folder named `parts.SNXLIB` holding one
/// file, a folder below it and one below a board file's name. The file
/// `parts.SNXLIB/R.snxsym` is the one whose bytes must stay.
pub(crate) fn document_folders(dir: &std::path::Path) -> Vec<(PathBuf, &'static str)> {
    let library = dir.join("parts.SNXLIB");
    std::fs::create_dir_all(&library).expect("a library folder");
    std::fs::write(library.join("R.snxsym"), b"a symbol").expect("a symbol");
    vec![
        (library.clone(), "Signex document"),
        (library.join("out"), "inside a Signex document"),
        (
            dir.join("board.snxpcb").join("out"),
            "inside a Signex document",
        ),
    ]
}

/// Open a library whose `.snxlib` file is `<dir>/Lib.snxlib`, as the
/// Libraries panel does, without reading it: what a folder export checks
/// is that the library is open (#4287).
pub(crate) fn open_library_in(app: &mut Signex, dir: &std::path::Path) {
    use crate::library::state::{LibraryDisplaySettings, OpenLibrary};
    std::fs::create_dir_all(dir).expect("the library's folder");
    std::fs::write(dir.join("Lib.snxlib"), b"").expect("the library file");
    app.library.open_libraries.push(OpenLibrary {
        root: dir.join("Lib.snxlib"),
        display_name: "Lib".into(),
        library_id: Uuid::now_v7(),
        tables: HashMap::new(),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        provenance: Default::default(),
    });
}

/// The names in `dir`, sorted; none when it is not there.
pub(crate) fn names_in(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            (entries.filter_map(Result::ok))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// A `Signex` with one loaded, *active* project whose persisted sheet list is
/// `listed`. Sheets are not opened here — callers add the engines they need
/// with [`open`].
pub(crate) fn app_workspace(dir: &str, listed: &[&str]) -> Signex {
    let (mut app, _task) = Signex::new();
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: PathBuf::from(dir).join("ProjectA.snxprj"),
        data: ProjectData {
            document_id: None,
            description: None,
            name: "ProjectA".to_string(),
            dir: dir.to_string(),
            schematic_root: listed.first().map(|f| (*f).to_string()),
            pcb_file: None,
            sheets: listed
                .iter()
                .map(|f| SheetEntry {
                    name: (*f).to_string(),
                    filename: (*f).to_string(),
                    symbols_count: 0,
                    wires_count: 0,
                    labels_count: 0,
                    unknown: Default::default(),
                })
                .collect(),
            variant_definitions: Vec::new(),
            active_variant: None,
            variant_settings: Default::default(),
            libraries: Vec::new(),
            enable_git: false,
            net_classes: Vec::new(),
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
            lib_symbols: Default::default(),
            extensions: Default::default(),
            requirements: Default::default(),
            parameters: Default::default(),
            unknown: Default::default(),
        },
        pending_libraries: HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    // The sticky pointer every one of these regressions is about.
    app.document_state.active_project = Some(id);
    app
}

fn workspace(dir: &str, listed: &[&str]) -> DocumentState {
    app_workspace(dir, listed).document_state
}

/// Open `path` as a live engine whose sheet references `children`.
fn open(ds: &mut DocumentState, path: &Path, children: &[&str]) {
    open_with(ds, path, schematic(children));
}

pub(crate) fn open_with(ds: &mut DocumentState, path: &Path, sheet: SchematicSheet) {
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    ds.engines.insert(path.to_path_buf(), engine);
}

fn page_paths(ctx: &signex_output::ExportContext) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = ctx.sheets.iter().map(|s| s.path.clone()).collect();
    paths.sort();
    paths
}

/// The context alone, for the cases that do not care about stitch issues.
fn context(ds: &DocumentState) -> signex_output::ExportContext {
    super::build_export_scope(ds).expect("context").0
}

#[test]
fn loose_schematic_exports_itself_not_the_sticky_projects_sheets() {
    // #406 verbatim: ProjectA is loaded and still the active project; the user
    // has File > Open'd an unrelated schematic and is looking at it. Exporting
    // must emit that one document.
    let mut ds = workspace("/w/a", &["top.snxsch", "power.snxsch"]);
    let top = PathBuf::from("/w/a").join("top.snxsch");
    let power = PathBuf::from("/w/a").join("power.snxsch");
    let loose = PathBuf::from("/w/loose").join("scratch.snxsch");
    open(&mut ds, &top, &[]);
    open(&mut ds, &power, &[]);
    open(&mut ds, &loose, &[]);
    ds.active_path = Some(loose.clone());

    let ctx = context(&ds);

    assert_eq!(
        page_paths(&ctx),
        vec![loose],
        "a loose schematic must export as a standalone sheet — ProjectA's \
         open tabs must not ride along as extra pages"
    );
    assert!(
        ctx.netlist.is_some(),
        "netlist roots at the loose document itself"
    );
}

/// #109 — "Current page" must name the sheet in the active tab, not whichever
/// sheet the project lists first.
#[test]
fn the_export_context_names_the_active_sheet_as_current() {
    let mut ds = workspace("/w/a", &["top.snxsch", "power.snxsch"]);
    let top = PathBuf::from("/w/a").join("top.snxsch");
    let power = PathBuf::from("/w/a").join("power.snxsch");
    open(&mut ds, &top, &[]);
    open(&mut ds, &power, &[]);
    ds.active_path = Some(power.clone());

    let ctx = context(&ds);

    assert_eq!(ctx.sheets[ctx.current_sheet_index()].path, power);
}

#[test]
fn hierarchical_child_sheet_exports_its_owning_project() {
    // The critical one. `top.snxsch` is the only entry in ProjectA's persisted
    // sheet list; `child.snxsch` was opened by double-clicking a sheet symbol,
    // which opens the tab without registering it. Treating "absent from
    // data.sheets" as "loose" ships a one-page PDF of the child alone, with a
    // netlist derived from the child only — silently, to fab.
    let mut ds = workspace("/w/a", &["top.snxsch"]);
    let top = PathBuf::from("/w/a").join("top.snxsch");
    let child = PathBuf::from("/w/a").join("child.snxsch");
    open(&mut ds, &top, &["child.snxsch"]);
    open(&mut ds, &child, &[]);
    ds.active_path = Some(child.clone());

    let (ctx, issues) = super::build_export_scope(&ds).expect("context");

    assert_eq!(
        page_paths(&ctx),
        vec![top],
        "descending into a hierarchical child must still export the owning \
         project's page set, not the child on its own"
    );
    assert!(
        ctx.netlist.is_some(),
        "the active path is below the exported set, so the netlist falls back \
         to the project's own root sheet rather than resolving to None"
    );
    // Round 3 asserted a `MissingChild` here and called that correct. It was
    // not: the child is open as a live engine, so nothing is missing — the
    // export was simply refusing to look at anything outside `data.sheets`.
    // The fix is completeness, not a better apology.
    assert!(
        issues.messages().is_empty(),
        "an open hierarchical child is in memory; no stitch issue is warranted: {:?}",
        issues.messages()
    );
}

// -- Definition of done (a): the netlist input set is complete -------------

#[test]
fn root_active_netlist_contains_a_child_absent_from_data_sheets() {
    // The routine state, and the worst path: the root sheet is active and
    // `child.snxsch` is a hierarchical child that was never added to
    // `data.sheets` (descending into one never appends to that list). Deriving
    // the netlist from the *page* set alone drops the child's whole subtree
    // and exports a plausible-looking netlist missing it.
    let mut ds = workspace("/w/a", &["top.snxsch"]);
    let top = PathBuf::from("/w/a").join("top.snxsch");
    let child = PathBuf::from("/w/a").join("child.snxsch");
    open_with(
        &mut ds,
        &top,
        sheet_with_net("R_TOP", "TOP_NET", &["child.snxsch"]),
    );
    open_with(&mut ds, &child, sheet_with_net("R_CHILD", "CHILD_NET", &[]));
    ds.active_path = Some(top.clone());

    let (ctx, issues) = super::build_export_scope(&ds).expect("context");

    assert_eq!(
        page_paths(&ctx),
        vec![top],
        "the child is not a printed page"
    );
    let names = net_names(&ctx);
    assert!(
        names.iter().any(|n| n == "CHILD_NET"),
        "the child subtree must be in the exported netlist, {names:?}"
    );
    assert_eq!(
        netlist_references(&ctx),
        vec!["R_CHILD".to_string(), "R_TOP".to_string()],
        "a dropped subtree is missing components on the board"
    );
    assert!(
        issues.messages().is_empty(),
        "nothing is missing, so no stitch issue may be manufactured: {:?}",
        issues.messages()
    );
}

#[test]
fn a_child_only_on_disk_is_stitched_without_being_opened() {
    // Same completeness requirement one step further out: the child is neither
    // in `data.sheets` nor open as a tab, but it is sitting next to its parent
    // on disk. `MissingChild` must mean *missing*, not merely *unopened*.
    let dir = std::env::temp_dir().join(format!("signex-export-disk-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).expect("tempdir");
    let child_text =
        signex_types::format::SnxSchematic::new(sheet_with_net("R_DISK", "ON_DISK_NET", &[]))
            .write_string()
            .expect("serialize child");
    std::fs::write(dir.join("child.snxsch"), child_text).expect("write child");

    let dir_str = dir.to_string_lossy().to_string();
    let mut ds = workspace(&dir_str, &["top.snxsch"]);
    let top = dir.join("top.snxsch");
    open_with(
        &mut ds,
        &top,
        sheet_with_net("R_TOP", "TOP_NET", &["child.snxsch"]),
    );
    ds.active_path = Some(top);

    let (ctx, issues) = super::build_export_scope(&ds).expect("context");
    let names = net_names(&ctx);
    std::fs::remove_dir_all(&dir).ok();

    assert!(
        names.iter().any(|n| n == "ON_DISK_NET"),
        "an unopened child on disk must be stitched in, {names:?}"
    );
    assert!(
        issues.messages().is_empty(),
        "nothing is missing: {:?}",
        issues.messages()
    );
}

#[test]
fn a_project_export_roots_at_the_project_root_not_the_active_child() {
    // BEHAVIOURAL CHANGE. Rooting at `active_path` when it happened to be
    // listed made one File > Export Netlist yield either the project netlist
    // or a subtree-only netlist depending on whether the sheet in focus had
    // ever been added to `data.sheets`. An owned project-wide export roots at
    // the project root, always.
    let mut ds = workspace("/w/a", &["top.snxsch", "power.snxsch"]);
    let top = PathBuf::from("/w/a").join("top.snxsch");
    let power = PathBuf::from("/w/a").join("power.snxsch");
    open_with(
        &mut ds,
        &top,
        sheet_with_net("R_TOP", "TOP_NET", &["power.snxsch"]),
    );
    open_with(&mut ds, &power, sheet_with_net("R_POWER", "POWER_NET", &[]));
    ds.active_path = Some(power);

    let names = net_names(&context(&ds));
    assert!(
        names.iter().any(|n| n == "TOP_NET"),
        "a project export is rooted at the project root even with a child \
         sheet focused, so the root's own nets are present: {names:?}"
    );
}

#[test]
fn grandchild_resolves_through_two_hops_to_the_project() {
    let mut ds = workspace("/w/a", &["top.snxsch"]);
    let top = PathBuf::from("/w/a").join("top.snxsch");
    let mid = PathBuf::from("/w/a").join("mid.snxsch");
    let leaf = PathBuf::from("/w/a").join("leaf.snxsch");
    open(&mut ds, &top, &["mid.snxsch"]);
    open(&mut ds, &mid, &["leaf.snxsch"]);
    open(&mut ds, &leaf, &[]);
    ds.active_path = Some(leaf);

    let ctx = context(&ds);
    assert_eq!(page_paths(&ctx), vec![top]);
}

#[test]
fn listed_project_sheet_exports_the_whole_project() {
    // The path that already worked — kept so a scope change that over-corrects
    // into "everything is loose" is caught too.
    let mut ds = workspace("/w/a", &["top.snxsch", "power.snxsch"]);
    let top = PathBuf::from("/w/a").join("top.snxsch");
    let power = PathBuf::from("/w/a").join("power.snxsch");
    open(&mut ds, &top, &[]);
    open(&mut ds, &power, &[]);
    ds.active_path = Some(power);

    let ctx = context(&ds);
    let mut expected = vec![top, PathBuf::from("/w/a").join("power.snxsch")];
    expected.sort();
    assert_eq!(page_paths(&ctx), expected);
}

#[test]
fn schematic_inside_the_project_directory_but_unlisted_stays_loose() {
    // Weaker desync: parent-directory matching would claim this file for
    // ProjectA and drag its sheet list into the export. Nothing references it
    // as a child either, so the hierarchy walk finds no parent.
    let mut ds = workspace("/w/a", &["top.snxsch"]);
    let top = PathBuf::from("/w/a").join("top.snxsch");
    let stray = PathBuf::from("/w/a").join("stray.snxsch");
    open(&mut ds, &top, &[]);
    open(&mut ds, &stray, &[]);
    ds.active_path = Some(stray.clone());

    assert!(
        ds.project_for_path(&stray).is_some(),
        "precondition: parent-dir matching does claim this file"
    );
    let ctx = context(&ds);
    assert_eq!(page_paths(&ctx), vec![stray]);
}

#[test]
fn loose_export_page_order_is_stable_across_rebuilds() {
    // `engines` is a `HashMap`. The loose page set is fed straight into
    // `PreviewState.sheet_files`, which the print preview re-seeds on every
    // rerasterize — hash-iteration order makes the Settings-tab file-picker
    // rows visibly reshuffle between rerasterizes. Only the active page's
    // position is pinned by the export; the rest must be deterministic.
    let mut ds = workspace("/w/a", &["top.snxsch"]);
    let active = PathBuf::from("/w/loose").join("m.snxsch");
    // Eight loose sheets, not two: an unsorted `HashMap` walk has a 1-in-5040
    // chance of coming out sorted by luck, so a thinner fixture would let the
    // regression through green on most runs.
    for name in [
        "z.snxsch", "a.snxsch", "k.snxsch", "b.snxsch", "q.snxsch", "c.snxsch", "t.snxsch",
        "d.snxsch",
    ] {
        open(&mut ds, &PathBuf::from("/w/loose").join(name), &[]);
    }
    open(&mut ds, &active, &[]);
    ds.active_path = Some(active.clone());

    let order: Vec<PathBuf> = context(&ds).sheets.iter().map(|s| s.path.clone()).collect();
    assert_eq!(order.first(), Some(&active), "active page stays first");
    let mut sorted_tail = order[1..].to_vec();
    sorted_tail.sort();
    assert_eq!(
        order[1..],
        sorted_tail[..],
        "remaining pages must be sorted"
    );
    for _ in 0..8 {
        let again: Vec<PathBuf> = context(&ds).sheets.iter().map(|s| s.path.clone()).collect();
        assert_eq!(again, order, "page order must not depend on hash iteration");
    }
}

#[test]
fn a_stale_persisted_dir_does_not_desync_ownership_from_the_sheet_paths() {
    // `data.dir` is a persisted string; `path` is where the `.snxprj` actually
    // is. A project file moved on disk (or one recording an absolute `dir`
    // that no longer matches) makes the two disagree. If ownership resolves
    // off one and the sheet paths off the other, ownership succeeds while
    // every page resolves to a non-existent path and the export silently
    // emits nothing.
    let mut ds = workspace("/w/a", &["top.snxsch"]);
    ds.projects[0].data.dir = "/w/somewhere-else".to_string();
    let top = PathBuf::from("/w/a").join("top.snxsch");
    open(&mut ds, &top, &[]);
    ds.active_path = Some(top.clone());

    let ctx = context(&ds);
    assert_eq!(
        page_paths(&ctx),
        vec![top],
        "one convention only: the sheet path must be the one ownership matched"
    );
}

// -- Definition of done (b): per-deliverable severity policy ---------------

/// Count the diagnostics mentioning `marker`. The panel buffer is global, so
/// every test that asserts on it uses a filename unique to itself.
fn diagnostic_count(marker: &str) -> usize {
    let _ = crate::diagnostics::init_logging();
    crate::diagnostics::recent_entries()
        .iter()
        .filter(|e| e.message.contains(marker))
        .count()
}

/// Whether the Messages panel holds a warning from an "Export anyway" write
/// that also names `marker`.
fn export_anyway_warning_reached_the_panel(marker: &str) -> bool {
    crate::diagnostics::recent_entries().iter().any(|e| {
        e.level == crate::diagnostics::DiagnosticLevel::Warning
            && e.message.contains("Export: INCOMPLETE")
            && e.message.contains(marker)
    })
}

/// A project whose root references `missing` — a child that is neither open
/// nor on disk. The one case that is a *genuine* `MissingChild`.
fn app_with_missing_child(missing: &str) -> Signex {
    // The Messages-panel buffer only fills once the logger is installed.
    let _ = crate::diagnostics::init_logging();
    let dir = std::env::temp_dir().join(format!("signex-export-missing-{}", Uuid::now_v7()));
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    let top = dir.join("top.snxsch");
    open_with(
        &mut app.document_state,
        &top,
        sheet_with_net("R_TOP", "TOP_NET", &[missing]),
    );
    app.document_state.active_path = Some(top);
    app
}

#[test]
fn netlist_export_refuses_to_write_an_incomplete_netlist() {
    // The .net file is machine-consumed: a PCB imports it and a missing
    // subtree becomes missing components on the board, plus nets that stayed
    // split where they should have merged through the missing sheet's ports.
    // Nothing downstream reads a warning, so refuse-by-default: #431 replaces
    // the dead-end error with the "Export anyway (incomplete)?" prompt, but
    // the refusal is still the default — NOTHING reaches disk until the user
    // acts, and the prompt (not a silent write) is what the default raises.
    let mut app = app_with_missing_child("gone-net.snxsch");
    let out = std::env::temp_dir().join(format!("signex-refuse-{}.net", Uuid::now_v7()));

    let task = app.handle_export_netlist_finished(
        app.document_state.active_path.clone().expect("active"),
        Ok(crate::io_ports::SavePick::for_test(out.clone())),
    );
    crate::app::handlers::menu::export::settle(&mut app, task);

    assert!(
        !out.exists(),
        "an incomplete netlist must not reach disk by default: {}",
        out.display()
    );
    let prompt = app
        .document_view
        .netlist_incomplete_prompt
        .clone()
        .expect("the refusal must be raised through the incomplete-export prompt");
    assert!(
        prompt
            .messages
            .iter()
            .any(|m| m.contains("gone-net.snxsch")),
        "the prompt must name what is missing: {:?}",
        prompt.messages
    );
    assert!(
        app.document_view.error_notice.is_none(),
        "the default path raises the prompt, not a dead-end error: {:?}",
        app.document_view.error_notice
    );
    std::fs::remove_file(&out).ok();
}

#[test]
fn export_anyway_writes_a_clean_netlist_and_warns_in_the_messages_panel() {
    // #431 Option 2: the user chose "Export anyway (incomplete)". The partial
    // .net is written as a clean, valid `.NET` netlist (the format has no
    // comment syntax, so no header), and the omission reaches the user through
    // the Messages panel, not only the dismissed dialog.
    let mut app = app_with_missing_child("gone-anyway.snxsch");
    let out = std::env::temp_dir().join(format!("signex-anyway-{}.net", Uuid::now_v7()));

    // Default path raises the prompt; nothing is written yet.
    let task = app.handle_export_netlist_finished(
        app.document_state.active_path.clone().expect("active"),
        Ok(crate::io_ports::SavePick::for_test(out.clone())),
    );
    crate::app::handlers::menu::export::settle(&mut app, task);
    assert!(!out.exists(), "nothing is written until the user acts");
    assert!(
        app.document_view.netlist_incomplete_prompt.is_some(),
        "the prompt must be up before the user chooses"
    );

    // The user explicitly opts into the partial export.
    let task = app.handle_netlist_export_anyway();
    crate::app::handlers::menu::export::settle(&mut app, task);

    assert!(
        app.document_view.netlist_incomplete_prompt.is_none(),
        "the prompt is cleared once the choice is made"
    );
    assert!(out.exists(), "Export anyway writes the partial .net");
    let bytes = std::fs::read_to_string(&out).expect("read written netlist");
    assert!(
        bytes.starts_with("[\r\n") || bytes.starts_with("(\r\n"),
        "the file must open with a component or net block, no header: {bytes}"
    );
    assert!(
        !bytes.contains("INCOMPLETE") && !bytes.contains('#'),
        "the .NET format has no comment syntax: {bytes}"
    );
    assert!(
        export_anyway_warning_reached_the_panel("gone-anyway.snxsch"),
        "the omission must be reported to the Messages panel naming the page"
    );
    std::fs::remove_file(&out).ok();
}

#[test]
fn export_anyway_writes_from_the_prompt_snapshot_not_a_fresh_re_derivation() {
    // #431 review (CRITICAL): the warning names the pages omitted when the
    // prompt was RAISED, so the written bytes must come from that same
    // prompt-time derivation — never a fresh one at click time. The document can
    // change while the modal is up (no modal-aware input gating exists), and a
    // warning describing a different state than the bytes is the exact fab
    // hazard #431 exists to prevent.
    //
    // Guard it by making a fresh derivation IMPOSSIBLE: drop the active engine
    // after the prompt is raised. With the snapshot, Export anyway still writes
    // the partial .net and its warning; a re-derivation would find no active
    // schematic and write nothing.
    let mut app = app_with_missing_child("gone-snapshot.snxsch");
    let out = std::env::temp_dir().join(format!("signex-snapshot-{}.net", Uuid::now_v7()));

    let task = app.handle_export_netlist_finished(
        app.document_state.active_path.clone().expect("active"),
        Ok(crate::io_ports::SavePick::for_test(out.clone())),
    );
    crate::app::handlers::menu::export::settle(&mut app, task);
    assert!(
        app.document_view.netlist_incomplete_prompt.is_some(),
        "the prompt must be raised on the default path"
    );

    // Make `build_export_scope()` return None: no active schematic to re-derive.
    app.document_state.engines.clear();
    app.document_state.active_path = None;

    let task = app.handle_netlist_export_anyway();
    crate::app::handlers::menu::export::settle(&mut app, task);

    assert!(
        out.exists(),
        "Export anyway must write from the prompt-time snapshot even when the \
         active schematic is gone by click time: {}",
        out.display()
    );
    let bytes = std::fs::read_to_string(&out).expect("read written netlist");
    assert!(
        bytes.starts_with("[\r\n") || bytes.starts_with("(\r\n"),
        "the snapshot writes a clean netlist: {bytes}"
    );
    assert!(
        export_anyway_warning_reached_the_panel("gone-snapshot.snxsch"),
        "the warning names the page omitted at prompt time"
    );
    assert!(
        app.document_view.error_notice.is_none(),
        "the snapshot made the write succeed — no re-derivation error: {:?}",
        app.document_view.error_notice
    );
    std::fs::remove_file(&out).ok();
}

#[test]
fn cancel_on_the_incomplete_prompt_writes_nothing() {
    // #431: "Cancel" clears the prompt and leaves the disk untouched — the
    // refuse-by-default guarantee.
    let mut app = app_with_missing_child("gone-cancel.snxsch");
    let out = std::env::temp_dir().join(format!("signex-cancel-{}.net", Uuid::now_v7()));

    let task = app.handle_export_netlist_finished(
        app.document_state.active_path.clone().expect("active"),
        Ok(crate::io_ports::SavePick::for_test(out.clone())),
    );
    crate::app::handlers::menu::export::settle(&mut app, task);
    assert!(
        app.document_view.netlist_incomplete_prompt.is_some(),
        "precondition: the prompt is up"
    );

    app.handle_netlist_cancel_incomplete();

    assert!(
        app.document_view.netlist_incomplete_prompt.is_none(),
        "Cancel clears the prompt"
    );
    assert!(!out.exists(), "Cancel writes nothing: {}", out.display());
    std::fs::remove_file(&out).ok();
}

/// A PDF request for `source` with default options and every sheet of its
/// scope picked — what an untouched preview modal would capture.
pub(super) fn pdf_request_all_sheets(
    app: &Signex,
    source: &std::path::Path,
) -> crate::app::state::PdfExportRequest {
    let templates = app.ui_state.sheet_templates.set();
    let scope = super::build_export_scope_for_source(&app.document_state, source, templates);
    let (ctx, _) = scope.expect("source is open");
    crate::app::state::PdfExportRequest {
        source: source.to_path_buf(),
        options: Default::default(),
        descended_placement: app.document_view.tab_placements.get(source).cloned(),
        files: ctx
            .sheets
            .iter()
            .map(|s| (s.path.clone(), s.placement.clone()))
            .collect(),
    }
}

#[test]
fn pdf_export_proceeds_and_warns_once_per_user_action() {
    // The PDF is human-consumed: printing or reviewing mid-refactor with a
    // child genuinely absent from disk is a real workflow, so it degrades
    // rather than refuses — but the warning must reach the Messages panel, and
    // exactly once per user action.
    let marker = format!("gone-pdf-{}.snxsch", Uuid::now_v7());
    let _ = crate::diagnostics::init_logging();
    let before = diagnostic_count(&marker);
    let mut app = app_with_missing_child(&marker);
    let out = std::env::temp_dir().join(format!("signex-partial-{}.pdf", Uuid::now_v7()));

    let source = app.document_state.active_path.clone().expect("active path");
    let request = Box::new(pdf_request_all_sheets(&app, &source));
    let task = app.handle_export_pdf_finished(
        request,
        Ok(crate::io_ports::SavePick::for_test(out.clone())),
    );
    crate::app::handlers::menu::export::settle(&mut app, task);

    assert!(
        app.document_view.error_notice.is_none(),
        "a partial PDF proceeds: {:?}",
        app.document_view.error_notice
    );
    assert!(out.exists(), "the PDF must still be written");
    assert_eq!(
        diagnostic_count(&marker) - before,
        1,
        "the stitch warning must reach the user exactly once per user action"
    );
    std::fs::remove_file(&out).ok();
}

#[test]
fn rerasterizing_the_preview_does_not_flood_the_messages_panel() {
    // Round 3 logged each stitch issue inside the shared context builder,
    // which `rerasterize_print_preview` calls unconditionally — from eleven
    // call sites including a text-input handler that fires per keystroke. The
    // panel keeps 200 entries with no dedupe, so the warnings evicted the
    // user's ERC results and then their own earliest copies.
    let marker = format!("gone-rerender-{}.snxsch", Uuid::now_v7());
    let _ = crate::diagnostics::init_logging();
    let app = app_with_missing_child(&marker);
    let before = diagnostic_count(&marker);

    for _ in 0..25 {
        let _ = super::build_export_context(&app.document_state);
    }

    assert_eq!(
        diagnostic_count(&marker),
        before,
        "the shared context builder must not log — surfacing belongs to the \
         three user-action entry points"
    );
}

// -- Definition of done (c): no listed page vanishes from the .net ---------

/// A flat two-page project: both pages are listed, neither references the
/// other as a child sheet. `project_navigation::add` appends to `data.sheets`
/// with no requirement that anything reference the sheet, so this is routine,
/// not pathological.
fn app_flat_project() -> Signex {
    let mut app = app_workspace("/w/flat", &["a.snxsch", "b.snxsch"]);
    let a = PathBuf::from("/w/flat").join("a.snxsch");
    let b = PathBuf::from("/w/flat").join("b.snxsch");
    open_with(
        &mut app.document_state,
        &a,
        sheet_with_net("R_A", "NET_A", &[]),
    );
    open_with(
        &mut app.document_state,
        &b,
        sheet_with_net("R_B", "NET_B", &[]),
    );
    app.document_state.active_path = Some(b);
    app
}

#[test]
fn a_flat_projects_second_page_no_longer_vanishes_from_the_netlist() {
    // #406 made the shortfall loud (refuse rather than silently ship a .net
    // covering only the reachable page). #430 fixes the shortfall itself: the
    // stitcher's multi-root / flat-stitch traversal now visits a page nothing
    // references as its own independent top-level page, so both of this
    // flat project's pages contribute and the export goes ahead.
    let mut app = app_flat_project();

    let (ctx, issues) = super::build_export_scope(&app.document_state).expect("context");

    assert_eq!(
        netlist_references(&ctx),
        vec!["R_A".to_string(), "R_B".to_string()],
        "both pages of the flat project contribute to the netlist"
    );
    assert!(
        issues.stitch.is_empty(),
        "a flat sibling is routine, not a structural stitch problem: {:?}",
        issues.messages()
    );
    assert!(
        !issues.netlist_is_incomplete(),
        "both declared pages are in the netlist: {:?}",
        issues.messages()
    );

    // …and the machine-consumed deliverable is therefore written, not held
    // behind the incomplete-export prompt.
    let out = std::env::temp_dir().join(format!("signex-flat-{}.net", Uuid::now_v7()));
    let task = app.handle_export_netlist_finished(
        app.document_state.active_path.clone().expect("active"),
        Ok(crate::io_ports::SavePick::for_test(out.clone())),
    );
    crate::app::handlers::menu::export::settle(&mut app, task);

    assert!(
        out.exists(),
        "a complete flat-project .net must reach disk without the user having to \
         click through an incomplete-export prompt: {}",
        out.display()
    );
    assert!(
        app.document_view.netlist_incomplete_prompt.is_none(),
        "nothing is incomplete, so the prompt must not be raised"
    );
    let bytes = std::fs::read_to_string(&out).expect("read exported netlist");
    assert!(bytes.contains("R_A"), "R_A is in the exported file");
    assert!(bytes.contains("R_B"), "R_B is in the exported file");
    std::fs::remove_file(&out).ok();
}

#[test]
fn netlist_export_writes_the_net_text_format_the_dialog_promises() {
    // #354: the save dialog offers "Netlist (.NET)", so the bytes the
    // handler writes must be the `.NET` component + net blocks with CRLF line
    // endings — not the `# Signex netlist` debug listing.
    let mut app = app_flat_project();
    let out = std::env::temp_dir().join(format!("signex-netlist-{}.NET", Uuid::now_v7()));

    let task = app.handle_export_netlist_finished(
        app.document_state.active_path.clone().expect("active"),
        Ok(crate::io_ports::SavePick::for_test(out.clone())),
    );
    crate::app::handlers::menu::export::settle(&mut app, task);

    let bytes = std::fs::read_to_string(&out).expect("read exported netlist");
    assert!(
        bytes.starts_with("[\r\n"),
        "a complete export opens with a component block: {bytes:?}"
    );
    assert!(
        bytes.contains("[\r\nR_A\r\n"),
        "R_A component block: {bytes:?}"
    );
    assert!(
        bytes.contains("[\r\nR_B\r\n"),
        "R_B component block: {bytes:?}"
    );
    assert!(bytes.contains("(\r\n"), "at least one net block: {bytes:?}");
    assert!(
        !bytes.contains("# Signex netlist"),
        "the debug listing must not be what ships: {bytes:?}"
    );
    std::fs::remove_file(&out).ok();
}

#[test]
fn a_page_the_root_does_reach_is_not_reported_as_a_shortfall() {
    // The other side of the same rule — the coverage check must not refuse a
    // perfectly good hierarchical export.
    let mut ds = workspace("/w/a", &["top.snxsch", "power.snxsch"]);
    let top = PathBuf::from("/w/a").join("top.snxsch");
    let power = PathBuf::from("/w/a").join("power.snxsch");
    open_with(
        &mut ds,
        &top,
        sheet_with_net("R_TOP", "TOP_NET", &["power.snxsch"]),
    );
    open_with(&mut ds, &power, sheet_with_net("R_POWER", "POWER_NET", &[]));
    ds.active_path = Some(power);

    let (_ctx, issues) = super::build_export_scope(&ds).expect("context");

    assert!(
        !issues.netlist_is_incomplete(),
        "both pages are in the netlist: {:?}",
        issues.messages()
    );
}

#[test]
fn a_child_that_exists_but_will_not_parse_is_not_called_missing() {
    // "could not be found" sends the user hunting for a file that is sitting
    // right where it should be. The refusal is correct; the diagnosis was not.
    let dir = std::env::temp_dir().join(format!("signex-export-corrupt-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).expect("tempdir");
    std::fs::write(dir.join("child.snxsch"), "(this is not a schematic").expect("write child");

    let dir_str = dir.to_string_lossy().to_string();
    let mut ds = workspace(&dir_str, &["top.snxsch"]);
    let top = dir.join("top.snxsch");
    open_with(
        &mut ds,
        &top,
        sheet_with_net("R_TOP", "TOP_NET", &["child.snxsch"]),
    );
    ds.active_path = Some(top);

    let (_ctx, issues) = super::build_export_scope(&ds).expect("context");
    let messages = issues.messages().join("\n");
    std::fs::remove_dir_all(&dir).ok();

    assert!(
        messages.contains("could not be parsed"),
        "a corrupt child must be diagnosed as unreadable, not absent: {messages}"
    );
    assert!(
        messages.contains("child.snxsch"),
        "the message must name the file: {messages}"
    );
    assert!(
        issues.netlist_is_incomplete(),
        "its subtree is still out of the netlist, so the .net still refuses"
    );
}

mod diagnosis;
mod omitted_pages;

#[test]
fn uncovered_pdf_characters_are_named_in_the_export_warning() {
    let marker = signex_types::object_id::short_id(&Uuid::now_v7());
    let chars: Vec<char> = format!("\u{4E2D}\u{6587}{marker}").chars().collect();
    let warning = super::uncovered_chars_warning(&chars).expect("a warning");
    assert!(warning.contains(&marker), "{warning}");
    assert!(warning.contains("have no glyph"), "{warning}");
    assert_eq!(super::uncovered_chars_warning(&[]), None, "nothing to say");
}

/// #4410: a family the export could not draw from its project file is
/// named once, with why.
#[test]
fn an_undrawn_project_family_is_named_in_the_export_warnings() {
    use signex_output::UndrawnFont;
    let undrawn = [("dejavu sans mono".to_string(), UndrawnFont::NotEmbeddable)];
    let warnings: Vec<String> = super::undrawn_fonts_warnings(&undrawn).collect();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("dejavu sans mono"), "{}", warnings[0]);
    assert!(
        warnings[0].contains("does not allow embedding"),
        "{}",
        warnings[0]
    );
    assert_eq!(super::undrawn_fonts_warnings(&[]).count(), 0);
}

mod base_variant;
mod batch_parity;
mod case_probe;
mod class_assign;
mod class_picker;
mod class_picker_sync;
mod class_shared;
mod class_styles;
mod cross_refs;
mod directive_toggles;
mod net_text_hierarchy;

mod bom_hierarchy;
mod channel_outputs;
pub(crate) mod current_placement;
mod exit_fixture_classes;
pub(crate) mod exit_fixtures;
mod exit_fixtures_not_fitted;

mod export_status;
mod lazy_preview;
mod not_fitted;
mod pages_field;
mod pdf_command;
mod sheet_numbering;
mod stitch_once;
mod tree_nesting_pins;
mod variant_bom;
mod variant_pdf;

/// Append a second loaded project (`listed` sheets under `dir`) to `app`.
pub(crate) fn add_project(app: &mut Signex, dir: &str, listed: &[&str]) {
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: PathBuf::from(dir).join("Other.snxprj"),
        data: ProjectData {
            document_id: None,
            description: None,
            name: "Other".to_string(),
            dir: dir.to_string(),
            schematic_root: listed.first().map(|f| (*f).to_string()),
            pcb_file: None,
            sheets: listed
                .iter()
                .map(|f| SheetEntry {
                    name: (*f).to_string(),
                    filename: (*f).to_string(),
                    symbols_count: 0,
                    wires_count: 0,
                    labels_count: 0,
                    unknown: Default::default(),
                })
                .collect(),
            variant_definitions: Vec::new(),
            active_variant: None,
            variant_settings: Default::default(),
            libraries: Vec::new(),
            enable_git: false,
            net_classes: Vec::new(),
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
            lib_symbols: Default::default(),
            extensions: Default::default(),
            requirements: Default::default(),
            parameters: Default::default(),
            unknown: Default::default(),
        },
        pending_libraries: std::collections::HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
}

/// #1080 — the title block's sign-off and document-number fields reach the
/// export, where `${DRAWNBY}`, `${DOCUMENTNUMBER}`, … read them.
#[test]
fn the_export_carries_the_title_blocks_sign_off_fields() {
    let mut ds = workspace("/w/a", &["top.snxsch"]);
    let loose = PathBuf::from("/w/loose").join("scratch.snxsch");
    let mut sheet = schematic(&[]);
    for (k, v) in [
        ("drawn_by", "A. Engineer"),
        ("checked_by", "B. Reviewer"),
        ("approved_by", "C. Lead"),
        ("document_number", "DOC-0042"),
    ] {
        sheet.title_block.insert(k.into(), v.into());
    }
    open_with(&mut ds, &loose, sheet);
    ds.active_path = Some(loose);

    let fields = context(&ds).metadata.custom_fields;
    assert_eq!(
        fields.get("drawn_by").map(String::as_str),
        Some("A. Engineer")
    );
    assert_eq!(
        fields.get("checked_by").map(String::as_str),
        Some("B. Reviewer")
    );
    assert_eq!(
        fields.get("approved_by").map(String::as_str),
        Some("C. Lead")
    );
    assert_eq!(
        fields.get("document_number").map(String::as_str),
        Some("DOC-0042")
    );
}

/// #1416: under EN IEC 81346-2 full class codes every output prints `-QAC1`
/// (pages, the netlist's sheets and its terminals) while the document keeps
/// the stored `QAC1`.
#[test]
fn full_class_codes_export_with_the_product_aspect_sign() {
    use signex_types::designator::DesignatorStandard;
    let mut ds = workspace("/w/a", &["top.snxsch"]);
    let top = PathBuf::from("/w/a").join("top.snxsch");
    open_with(&mut ds, &top, sheet_with_net("QAC1", "N1", &[]));
    ds.active_path = Some(top.clone());
    ds.projects[0]
        .data
        .set_designator_standard(Some(DesignatorStandard::Iec81346_2Full));

    let ctx = context(&ds);
    let pages: Vec<&str> = ctx
        .sheets
        .iter()
        .flat_map(|page| page.schematic.symbols.iter())
        .map(|symbol| symbol.reference.as_str())
        .collect();
    assert_eq!(pages, ["-QAC1"]);
    let netlist_sheets: Vec<&str> = ctx
        .netlist_sheets
        .iter()
        .flat_map(|sheet| sheet.symbols.iter())
        .map(|symbol| symbol.reference.as_str())
        .collect();
    assert_eq!(netlist_sheets, ["-QAC1"]);
    assert_eq!(netlist_references(&ctx), ["-QAC1"]);
    assert_eq!(ds.engines[&top].document().symbols[0].reference, "QAC1");
}
