//! [`build`]: the export context from plain data (#1304).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_types::path_key::CaseFold;
use signex_types::project::{ProjectData, SheetEntry};
use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet};
use uuid::Uuid;

use super::*;

pub(super) fn child_ref(filename: &str) -> ChildSheet {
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

fn sheet(uuid: u128, children: &[&str]) -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::from_u128(uuid),
        child_sheets: children.iter().map(|f| child_ref(f)).collect(),
        ..SchematicSheet::default()
    }
}

/// A project named `P` in `dir` listing `pages` as `(entry name, file)`,
/// rooted at the first.
fn project(dir: &str, pages: &[(&str, &str)]) -> ProjectData {
    ProjectData {
        document_id: None,
        description: None,
        name: "P".to_string(),
        dir: dir.to_string(),
        schematic_root: pages.first().map(|(_, file)| (*file).to_string()),
        pcb_file: None,
        sheets: pages
            .iter()
            .map(|(name, file)| SheetEntry {
                name: (*name).to_string(),
                filename: (*file).to_string(),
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
    }
}

/// The plain data one scope reads, owned by the test.
struct Scope {
    data: Option<ProjectData>,
    dir: PathBuf,
    pages: Vec<PathBuf>,
    loose_pages: Vec<SheetSnapshot>,
    sheets: HashMap<PathBuf, SchematicSheet>,
    root: Option<PathBuf>,
    outside: Vec<PathBuf>,
    unreadable: Vec<(PathBuf, String)>,
    current: PathBuf,
    title_block: HashMap<String, String>,
}

impl Scope {
    /// A project scope over `data`, every declared page read from `sheets`.
    fn of_project(dir: &str, data: ProjectData, sheets: &[(&str, SchematicSheet)]) -> Self {
        let dir = PathBuf::from(dir);
        let pages: Vec<PathBuf> = data.sheets.iter().map(|s| dir.join(&s.filename)).collect();
        let root = data.schematic_root.as_ref().map(|file| dir.join(file));
        Self {
            current: pages[0].clone(),
            data: Some(data),
            pages,
            loose_pages: Vec::new(),
            sheets: sheets
                .iter()
                .map(|(file, sheet)| (dir.join(file), sheet.clone()))
                .collect(),
            root,
            outside: Vec::new(),
            unreadable: Vec::new(),
            title_block: HashMap::new(),
            dir,
        }
    }

    fn build(&self) -> (ExportContext, ContextIssues) {
        build(ContextInput {
            project: self.data.as_ref().map(|data| ProjectInput {
                data,
                dir: &self.dir,
                pages: &self.pages,
            }),
            loose_pages: self.loose_pages.clone(),
            sheets: &self.sheets,
            root: self.root.as_deref(),
            pages_outside_the_hierarchy: &self.outside,
            unreadable: &self.unreadable,
            fold: CaseFold::default(),
            current: &self.current,
            title_block: &self.title_block,
            document_facts: DocumentFacts::default(),
            templates: &BuiltinTemplates,
        })
    }
}

fn page_shape(ctx: &ExportContext) -> Vec<(String, usize, usize)> {
    ctx.sheets
        .iter()
        .map(|page| (page.sheet_name.clone(), page.sheet_number, page.sheet_count))
        .collect()
}

#[test]
fn a_flat_project_prints_every_page_and_stitches_one_netlist() {
    let data = project("/p", &[("A", "a.snxsch"), ("B", "b.snxsch")]);
    let mut scope = Scope::of_project(
        "/p",
        data,
        &[("a.snxsch", sheet(1, &[])), ("b.snxsch", sheet(2, &[]))],
    );
    // Nothing references the second page: it is a root of its own (#430).
    scope.outside = vec![PathBuf::from("/p/b.snxsch")];
    scope.current = PathBuf::from("/p/b.snxsch");
    let (ctx, issues) = scope.build();

    assert_eq!(
        page_shape(&ctx),
        [("A".to_string(), 1, 2), ("B".to_string(), 2, 2)]
    );
    assert!(ctx.netlist.is_some());
    assert_eq!(ctx.netlist_sheets.len(), 2);
    assert_eq!(ctx.netlist_placements.len(), 2);
    assert_eq!(ctx.current_sheet, Some(PathBuf::from("/p/b.snxsch")));
    assert_eq!(
        ctx.metadata
            .custom_fields
            .get("project_name")
            .map(String::as_str),
        Some("P")
    );
    assert!(!issues.netlist_is_incomplete());
    assert!(issues.missing_pages.is_empty());
    assert!(issues.root_not_assembled.is_none());
    assert!(issues.sheet_numbering.is_some());
    assert!(issues.walk.keying.is_some());
}

#[test]
fn a_sheet_placed_twice_prints_two_copies_and_gets_two_placements() {
    let data = project("/p", &[("Top", "top.snxsch"), ("Child", "child.snxsch")]);
    let mut top = sheet(1, &["child.snxsch", "child.snxsch"]);
    for (n, (cs, name)) in top.child_sheets.iter_mut().zip(["A", "B"]).enumerate() {
        cs.uuid = Uuid::from_u128(10 + n as u128);
        cs.name = name.to_string();
    }
    let scope = Scope::of_project(
        "/p",
        data,
        &[("top.snxsch", top), ("child.snxsch", sheet(2, &[]))],
    );
    let (ctx, issues) = scope.build();

    let mut names: Vec<String> = ctx.sheets.iter().map(|p| p.sheet_name.clone()).collect();
    names.sort();
    assert_eq!(names, ["Child (A)", "Child (B)", "Top"]);
    assert!(ctx.sheets.iter().all(|p| p.sheet_count == 3));
    let mut numbers: Vec<usize> = ctx.sheets.iter().map(|p| p.sheet_number).collect();
    numbers.sort();
    assert_eq!(numbers, [1, 2, 3]);
    let child_copies: Vec<_> = ctx
        .sheets
        .iter()
        .filter(|p| p.path == Path::new("/p/child.snxsch"))
        .map(|p| p.placement.clone())
        .collect();
    assert_eq!(child_copies.len(), 2);
    assert_ne!(child_copies[0], child_copies[1]);

    // Keys sort `child.snxsch` before `top.snxsch`: the child is sheet 0.
    assert_eq!(ctx.netlist_sheets.len(), 2);
    assert_eq!(ctx.netlist_placements.len(), 3);
    let child_placements = ctx
        .netlist_placements
        .iter()
        .filter(|p| p.sheet_index == 0)
        .count();
    assert_eq!(child_placements, 2);
    assert_eq!(issues.walk.occurrences.len(), 3);
    assert!(!issues.netlist_is_incomplete());
}

#[test]
fn the_project_variant_is_printed_until_the_dialog_picks_another() {
    let mut data = project("/p", &[("A", "a.snxsch")]);
    data.active_variant = Some("V1".to_string());
    let scope = Scope::of_project("/p", data, &[("a.snxsch", sheet(1, &[]))]);
    let (ctx, _) = scope.build();
    let variant_of =
        |metadata: &crate::ProjectMetadata| metadata.custom_fields.get("active_variant").cloned();
    assert_eq!(variant_of(&ctx.metadata).as_deref(), Some("V1"));

    let mut metadata = ctx.metadata.clone();
    let mut chosen = Some("V2".to_string());
    apply_printed_variant(&mut metadata, &mut chosen);
    assert_eq!(variant_of(&metadata).as_deref(), Some("V2"));
    assert_eq!(chosen.as_deref(), Some("V2"));

    let mut base = Some("Base".to_string());
    apply_printed_variant(&mut metadata, &mut base);
    assert_eq!(variant_of(&metadata), None);
    assert_eq!(base, None);
}

#[test]
fn a_loose_document_prints_its_own_pages_with_no_project_numbering() {
    let path = PathBuf::from("/l/a.snxsch");
    let page = SheetSnapshot {
        path: path.clone(),
        schematic: sheet(1, &[]),
        sheet_name: "a".to_string(),
        sheet_number: 1,
        sheet_count: 1,
        placement: Default::default(),
    };
    let scope = Scope {
        data: None,
        dir: PathBuf::new(),
        pages: Vec::new(),
        loose_pages: vec![page],
        sheets: HashMap::from([(path.clone(), sheet(1, &[]))]),
        root: Some(path.clone()),
        outside: Vec::new(),
        unreadable: Vec::new(),
        current: path.clone(),
        title_block: HashMap::new(),
    };
    let (ctx, issues) = scope.build();

    assert_eq!(page_shape(&ctx), [("a".to_string(), 1, 1)]);
    assert!(ctx.netlist.is_some());
    assert_eq!(ctx.current_sheet, Some(path));
    assert!(!ctx.metadata.custom_fields.contains_key("project_name"));
    assert!(issues.sheet_numbering.is_none());
    assert!(!issues.channel_naming_unreadable);
}

#[test]
fn a_root_that_never_loaded_derives_no_netlist_and_says_so() {
    let data = project("/p", &[("Top", "top.snxsch")]);
    let mut scope = Scope::of_project("/p", data, &[]);
    let top = PathBuf::from("/p/top.snxsch");
    scope.unreadable = vec![(top.clone(), "is not a schematic".to_string())];
    let (ctx, issues) = scope.build();

    assert!(ctx.netlist.is_none());
    assert!(ctx.netlist_sheets.is_empty());
    assert!(ctx.netlist_placements.is_empty());
    assert!(ctx.sheets.is_empty());
    assert_eq!(issues.root_not_assembled, Some(top.clone()));
    assert_eq!(issues.skipped_pages, [("Top".to_string(), top)]);
    assert!(issues.netlist_is_incomplete());
    assert!(issues.sheet_numbering.is_none());
    assert!(issues.walk.keying.is_none());
}
