//! Sheet keys, child-reference resolution and the project graph (#466,
//! #536, #541). Moved with the code from the app's `project_sheets` (#1304).

use signex_types::schematic::{ChildSheet, FillType, Point};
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

/// A [`SheetKey`] from a literal already in the normalized form `sheet_key`
/// produces — for asserting against an assembled graph.
fn key(k: &str) -> SheetKey {
    SheetKey::new(k)
}

pub(super) fn sheet(uuid: u128, children: &[&str]) -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::from_u128(uuid),
        root_sheet_page: String::new(),
        child_sheets: children.iter().map(|f| child_ref(f)).collect(),
        ..Default::default()
    }
}

/// [`sheet_key_with`] under the host-default rules.
fn sheet_key(path: &Path, base: Option<&Path>) -> SheetKey {
    sheet_key_with(path, base, CaseFold::host_default())
}

/// [`super::project_graph`] under `fold`, refusals ignored.
fn project_graph_with(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    base_dir: Option<&Path>,
    root: Option<&Path>,
    fold: CaseFold,
) -> AssembledGraph {
    super::project_graph(sheets, base_dir, root, fold, |_| {})
}

/// [`super::project_graph`] under the host-default rules, refusals ignored.
fn project_graph(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    base_dir: Option<&Path>,
    root: Option<&Path>,
) -> AssembledGraph {
    project_graph_with(sheets, base_dir, root, CaseFold::host_default())
}

#[test]
fn same_basename_children_in_different_dirs_do_not_collide() {
    // A root references two children that share a basename but live in
    // different directories, via distinct relative filenames. Keyed by
    // resolved path, both are distinct entries.
    let mut sheets = HashMap::new();
    sheets.insert(
        PathBuf::from("/proj/root.snxsch"),
        sheet(1, &["a/power.snxsch", "b/power.snxsch"]),
    );
    sheets.insert(PathBuf::from("/proj/a/power.snxsch"), sheet(0xA, &[]));
    sheets.insert(PathBuf::from("/proj/b/power.snxsch"), sheet(0xB, &[]));

    let graph = project_graph(&sheets, Some(Path::new("/proj")), None);

    assert_eq!(graph.sheets.len(), 3, "root + both same-basename children");
    assert_eq!(
        graph.sheets[&key("a/power.snxsch")].uuid,
        Uuid::from_u128(0xA)
    );
    assert_eq!(
        graph.sheets[&key("b/power.snxsch")].uuid,
        Uuid::from_u128(0xB)
    );
    assert!(
        graph.issues.is_empty(),
        "distinct resolved paths, no collision"
    );
    let root_key = sheet_key(Path::new("/proj/root.snxsch"), Some(Path::new("/proj")));
    assert_eq!(
        graph.resolved[&root_key]["a/power.snxsch"],
        key("a/power.snxsch")
    );
    assert_eq!(
        graph.resolved[&root_key]["b/power.snxsch"],
        key("b/power.snxsch")
    );
}

#[test]
fn same_reference_string_across_different_parent_dirs_stitches_each_from_its_own_file() {
    // #466 — the bug this replaces: two parents in *different*
    // directories both reference a child by the SAME relative filename
    // string ("power.snxsch"). The old bare-filename map had one slot
    // for that string, so one parent's subtree was silently stitched
    // from the wrong file. Keyed by resolved path, each parent's OWN
    // submap resolves the string against its OWN directory, landing on
    // its OWN file — no ambiguity at all.
    let mut sheets = HashMap::new();
    sheets.insert(
        PathBuf::from("/proj/a/root.snxsch"),
        sheet(1, &["power.snxsch"]),
    );
    sheets.insert(
        PathBuf::from("/proj/b/root.snxsch"),
        sheet(2, &["power.snxsch"]),
    );
    sheets.insert(PathBuf::from("/proj/a/power.snxsch"), sheet(0xA, &[]));
    sheets.insert(PathBuf::from("/proj/b/power.snxsch"), sheet(0xB, &[]));

    let graph = project_graph(&sheets, Some(Path::new("/proj")), None);

    assert!(
        graph.issues.is_empty(),
        "each parent resolves its own file, no ambiguity: {:?}",
        graph.issues
    );
    let a_root_key = sheet_key(Path::new("/proj/a/root.snxsch"), Some(Path::new("/proj")));
    let b_root_key = sheet_key(Path::new("/proj/b/root.snxsch"), Some(Path::new("/proj")));
    let a_power_key = graph.resolved[&a_root_key]["power.snxsch"].clone();
    let b_power_key = graph.resolved[&b_root_key]["power.snxsch"].clone();
    assert_ne!(
        a_power_key, b_power_key,
        "the two parents resolve \"power.snxsch\" to two different children"
    );
    assert_eq!(graph.sheets[&a_power_key].uuid, Uuid::from_u128(0xA));
    assert_eq!(graph.sheets[&b_power_key].uuid, Uuid::from_u128(0xB));
}

#[test]
fn a_diamond_sharing_one_child_file_is_not_a_collision() {
    // The safety-critical "do not cry wolf" case: two different parents in
    // the same directory both pull in ONE shared sub-sheet by the same
    // reference string, resolving to the SAME file. A legitimate diamond
    // (a shared power / decoupling sub-sheet) — the same file reached two
    // ways is NOT an ambiguity and must emit no issue.
    let mut sheets = HashMap::new();
    sheets.insert(
        PathBuf::from("/proj/a.snxsch"),
        sheet(1, &["shared.snxsch"]),
    );
    sheets.insert(
        PathBuf::from("/proj/b.snxsch"),
        sheet(2, &["shared.snxsch"]),
    );
    sheets.insert(PathBuf::from("/proj/shared.snxsch"), sheet(0xC, &[]));

    let graph = project_graph(&sheets, Some(Path::new("/proj")), None);

    let a_key = sheet_key(Path::new("/proj/a.snxsch"), Some(Path::new("/proj")));
    let b_key = sheet_key(Path::new("/proj/b.snxsch"), Some(Path::new("/proj")));
    let shared_key = sheet_key(Path::new("/proj/shared.snxsch"), Some(Path::new("/proj")));
    assert_eq!(graph.resolved[&a_key]["shared.snxsch"], shared_key);
    assert_eq!(graph.resolved[&b_key]["shared.snxsch"], shared_key);
    assert_eq!(graph.sheets[&shared_key].uuid, Uuid::from_u128(0xC));
    assert!(
        graph.issues.is_empty(),
        "the same file reached from two parents is not a collision: {:?}",
        graph.issues
    );
}

#[test]
fn case_fold_collision_between_two_loaded_paths_is_the_remaining_ambiguity() {
    // The only ambiguity left after keying by resolved path: two DISTINCT
    // loaded paths that differ only in case collapse onto one `SheetKey`
    // where the policy folds — one sheet loses the slot entirely, so the
    // caller must be told. Both policies run on every host (#543); see
    // `sheet_key` for why the host-family default is only a proxy.
    let mut sheets = HashMap::new();
    sheets.insert(PathBuf::from("/proj/A.snxsch"), sheet(0xA, &[]));
    sheets.insert(PathBuf::from("/proj/a.snxsch"), sheet(0xB, &[]));
    let base = Some(Path::new("/proj"));

    let folded = project_graph_with(&sheets, base, None, CaseFold::FOLD);
    assert_eq!(folded.sheets.len(), 1, "one key wins the collision");
    assert_eq!(folded.issues.len(), 1, "the collision must not be silent");
    assert!(matches!(
        &folded.issues[0],
        StitchIssue::SheetKeyCollision { .. }
    ));
    // Sorted-path first-wins: "/proj/A.snxsch" < "/proj/a.snxsch".
    assert_eq!(
        folded.sheets.values().next().unwrap().uuid,
        Uuid::from_u128(0xA)
    );

    let preserved = project_graph_with(&sheets, base, None, CaseFold::PRESERVE);
    assert_eq!(preserved.sheets.len(), 2, "case-sensitive: two files");
    assert!(preserved.issues.is_empty());
}

#[test]
fn sheet_key_identity_follows_the_injected_case_policy() {
    let base = Some(Path::new("/proj"));
    let upper = Path::new("/proj/Top.snxsch");
    let lower = Path::new("/proj/top.snxsch");
    assert_eq!(
        sheet_key_with(upper, base, CaseFold::FOLD),
        sheet_key_with(lower, base, CaseFold::FOLD)
    );
    assert_ne!(
        sheet_key_with(upper, base, CaseFold::PRESERVE),
        sheet_key_with(lower, base, CaseFold::PRESERVE)
    );
    // The host-default wrapper must agree with its own policy.
    assert_eq!(
        sheet_key(upper, base),
        sheet_key_with(upper, base, CaseFold::host_default())
    );
}

#[test]
fn resolves_a_bare_child_reference_against_the_parent_dir() {
    // The common flat case: a root in /proj references "child.snxsch",
    // which lives beside it.
    let mut sheets = HashMap::new();
    sheets.insert(
        PathBuf::from("/proj/root.snxsch"),
        sheet(1, &["child.snxsch"]),
    );
    sheets.insert(PathBuf::from("/proj/child.snxsch"), sheet(2, &[]));

    let graph = project_graph(&sheets, Some(Path::new("/proj")), None);

    let root_key = sheet_key(Path::new("/proj/root.snxsch"), Some(Path::new("/proj")));
    let child_key = graph.resolved[&root_key]["child.snxsch"].clone();
    assert_eq!(graph.sheets[&child_key].uuid, Uuid::from_u128(2));
    assert!(graph.issues.is_empty());
}

#[test]
fn unreferenced_and_unloadable_sheets_are_absent_from_resolution() {
    // A reference whose file isn't in the loaded set resolves to nothing
    // (no panic, no phantom entry); a sheet nobody references is still
    // loaded into `sheets` — only its resolution is empty.
    let mut sheets = HashMap::new();
    sheets.insert(
        PathBuf::from("/proj/root.snxsch"),
        sheet(1, &["missing.snxsch"]),
    );
    sheets.insert(PathBuf::from("/proj/orphan.snxsch"), sheet(3, &[]));

    let graph = project_graph(&sheets, Some(Path::new("/proj")), None);
    let root_key = sheet_key(Path::new("/proj/root.snxsch"), Some(Path::new("/proj")));
    assert!(graph.resolved[&root_key].is_empty());
    assert!(graph.issues.is_empty());
    let orphan_key = sheet_key(Path::new("/proj/orphan.snxsch"), Some(Path::new("/proj")));
    assert!(graph.sheets.contains_key(&orphan_key));
}

#[test]
fn sheet_key_is_relative_to_the_base_dir() {
    assert_eq!(
        sheet_key(Path::new("/proj/sub/root.snxsch"), Some(Path::new("/proj"))),
        key("sub/root.snxsch")
    );
    assert_eq!(
        sheet_key(
            Path::new("/elsewhere/root.snxsch"),
            Some(Path::new("/proj"))
        ),
        key("root.snxsch")
    );
}

#[test]
fn pages_are_ordered_by_sheet_key_not_by_absolute_path() {
    // Occurrence order is NetId order, so root order is part of the
    // exported `.net`. `Path`'s Ord is component-wise and `SheetKey`'s is
    // byte-wise over the whole string, and they disagree on an ordinary
    // nested project: `Path` compares the component "sub" against
    // "sub-b.snxsch" and puts the nested page first, while the byte-wise
    // compare reaches '-' (0x2d) before '/' (0x2f) and puts the sibling
    // first. The byte-wise one is what the pre-#466 children-map keys
    // produced, so keying the order to `SheetKey` leaves an existing
    // project's netlist unrenumbered (#541).
    let base = Path::new("/proj");
    let root_path = PathBuf::from("/proj/root.snxsch");
    let nested = PathBuf::from("/proj/sub/a.snxsch");
    let sibling = PathBuf::from("/proj/sub-b.snxsch");

    let mut sheets = HashMap::new();
    sheets.insert(root_path.clone(), sheet(0x1, &[]));
    sheets.insert(nested.clone(), sheet(0x2, &[]));
    sheets.insert(sibling.clone(), sheet(0x3, &[]));

    let mut pages = vec![nested, sibling];
    pages.sort();
    assert_eq!(
        pages[0],
        PathBuf::from("/proj/sub/a.snxsch"),
        "sorted absolute paths put the nested page first — the order NOT to inherit"
    );

    let graph = project_graph(&sheets, Some(base), None);
    let root_key = sheet_key(&root_path, Some(base));
    let roots = project_roots(
        root_key.clone(),
        &pages,
        &graph,
        Some(base),
        CaseFold::host_default(),
    );

    assert_eq!(
        roots.into_iter().map(|r| r.key).collect::<Vec<_>>(),
        vec![root_key, key("sub-b.snxsch"), key("sub/a.snxsch")],
        "root first, then pages in SheetKey order"
    );
}

/// #536 — the root must survive a `SheetKey` collision.
///
/// Reproducible on EVERY platform, not just Windows as the issue
/// first read. The host-default fold only folds case under `cfg!(windows)`, but
/// `sheet_key` relativizes against `base` and falls back to the bare
/// `file_name()` when a path is not under it. A sheet living outside
/// the project directory therefore keys as `top.snxsch` and collides
/// with the project's own `/proj/top.snxsch`, case-folding or not.
///
/// Sorted first-wins then handed the slot to the outsider — `/other`
/// sorts before `/proj` — and both netlist callers, finding no root
/// key, bailed without a word.
#[test]
fn an_out_of_tree_namesake_cannot_evict_the_root() {
    let root_path = PathBuf::from("/proj/top.snxsch");
    let mut sheets = HashMap::new();
    sheets.insert(root_path.clone(), sheet(0x0777, &[]));
    sheets.insert(PathBuf::from("/other/top.snxsch"), sheet(0x0BAD, &[]));

    let graph = project_graph(&sheets, Some(Path::new("/proj")), Some(&root_path));

    assert_eq!(
        graph.sheets[&key("top.snxsch")].uuid,
        Uuid::from_u128(0x0777),
        "the root must own its key, not the out-of-tree namesake"
    );
}

/// The exemption does not hide the collision — the outsider is still
/// reported, just as `dropped` rather than `kept`. Silently preferring
/// the root would trade one invisible failure for another.
#[test]
fn the_namesake_the_root_displaces_is_still_reported() {
    let root_path = PathBuf::from("/proj/top.snxsch");
    let mut sheets = HashMap::new();
    sheets.insert(root_path.clone(), sheet(0x0777, &[]));
    sheets.insert(PathBuf::from("/other/top.snxsch"), sheet(0x0BAD, &[]));

    let graph = project_graph(&sheets, Some(Path::new("/proj")), Some(&root_path));

    assert!(
        matches!(
            graph.issues.as_slice(),
            [StitchIssue::SheetKeyCollision { key, kept, dropped }]
                if key == "top.snxsch"
                    && kept == "/proj/top.snxsch"
                    && dropped == "/other/top.snxsch"
        ),
        "expected one collision naming the root as kept, got {:?}",
        graph.issues
    );
}

/// `None` is what ERC passes, and it must keep the old rule exactly:
/// sorted-path first-wins, no notion of a root. Without this the
/// exemption could quietly become "whichever path the caller happened
/// to mention", which is not a total order.
#[test]
fn without_a_root_the_winner_is_still_sorted_first_wins() {
    let mut sheets = HashMap::new();
    sheets.insert(PathBuf::from("/proj/top.snxsch"), sheet(0x0777, &[]));
    sheets.insert(PathBuf::from("/other/top.snxsch"), sheet(0x0BAD, &[]));

    let graph = project_graph(&sheets, Some(Path::new("/proj")), None);

    assert_eq!(
        graph.sheets[&key("top.snxsch")].uuid,
        Uuid::from_u128(0x0BAD),
        "/other sorts before /proj, so it wins when no root is named"
    );
}

// New with the move (#1304): the resolution rule and the graph's refusal
// hook, asserted against this crate's API directly.

#[test]
fn resolve_child_reference_names_the_file_or_says_why_not() {
    let dir = Path::new("/p");
    assert_eq!(
        resolve_child_reference(dir, "  sub/../b.snxsch "),
        Ok(PathBuf::from("/p/b.snxsch"))
    );
    assert_eq!(
        resolve_child_reference(dir, "   "),
        Err(ChildReferenceRefusal::Empty)
    );
    assert_eq!(
        resolve_child_reference(dir, "../x.snxsch"),
        Err(ChildReferenceRefusal::Escapes {
            reference: "../x.snxsch".to_owned(),
            resolved: PathBuf::from("/x.snxsch"),
            root: PathBuf::from("/p"),
        })
    );
    assert!(matches!(
        resolve_child_reference(Path::new(""), "a.snxsch"),
        Err(ChildReferenceRefusal::Escapes { .. })
    ));
}

#[test]
fn the_graph_hands_each_escaping_reference_to_on_refusal_and_skips_blanks() {
    let mut sheets = HashMap::new();
    sheets.insert(
        PathBuf::from("/proj/root.snxsch"),
        sheet(1, &["../out.snxsch", "  ", "child.snxsch"]),
    );
    sheets.insert(PathBuf::from("/proj/child.snxsch"), sheet(2, &[]));
    let mut refused = Vec::new();

    let graph = super::project_graph(
        &sheets,
        Some(Path::new("/proj")),
        None,
        CaseFold::PRESERVE,
        |r| refused.push(format!("{r:?}")),
    );

    let root_key = sheet_key_with(
        Path::new("/proj/root.snxsch"),
        Some(Path::new("/proj")),
        CaseFold::PRESERVE,
    );
    assert_eq!(graph.resolved[&root_key].len(), 1);
    assert_eq!(
        graph.resolved[&root_key]["child.snxsch"],
        key("child.snxsch")
    );
    assert_eq!(
        refused.len(),
        1,
        "only the escaping reference, not the blank one: {refused:?}"
    );
}

#[test]
fn ownership_follows_every_reference_and_clamps_at_the_root() {
    let dir = Path::new("/w/a");
    assert_eq!(
        ownership_reference(dir, " ../b/s.snxsch "),
        Some(PathBuf::from("/w/b/s.snxsch"))
    );
    assert_eq!(
        ownership_reference(dir, "../../../../x.snxsch"),
        Some(PathBuf::from("/x.snxsch"))
    );
    assert_eq!(
        ownership_reference(dir, "/elsewhere/x.snxsch"),
        Some(PathBuf::from("/elsewhere/x.snxsch"))
    );
    assert_eq!(ownership_reference(dir, "   "), None);
}
