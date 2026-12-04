//! Navigator panel model — the project's sheet hierarchy as a [`TreeView`]
//! tree, plus the click state that tree needs.
//!
//! The hierarchy itself ([`SheetHierarchy`]) is built once from the assembled
//! project sheet set; this module only turns it into rows and remembers which
//! row is highlighted, so the panel keeps showing the whole project whichever
//! sheet is focused.
//!
//! Selection, the previous click and the collapsed branches are remembered by
//! *occurrence* (the chain of reference names down from the top-level row),
//! not by tree index, so a rebuild that inserts or removes a reference above
//! them does not move them onto a different sheet.
//!
//! [`TreeView`]: signex_widgets::tree_view::TreeView
//!
//! The panel draws the rows itself (`view.rs`) from the flat list
//! `rows.rs` derives: sheet name, file name, page number, the Filter sheets
//! field, and the markers of problem rows and loose pages.

mod rows;
mod view;

#[cfg(test)]
mod filter_tests;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use signex_types::schematic::InstancePath;
use signex_widgets::tree_view::{TreeIcon, TreeNode};

pub use rows::NavigatorRow;
pub(crate) use view::view;

use crate::app::sheet_hierarchy::CaseFold;
use crate::app::sheet_hierarchy::{
    SheetHierarchy, SheetNode, SheetNodeKind, normalised_key, sheet_path_key,
};

/// A row identified by what it is rather than where it currently sits: one
/// `name|file|n` element per level, `n` counting earlier siblings with the
/// same name and file.
type OccurrenceKey = Vec<String>;

/// State behind the Navigator panel.
#[derive(Debug, Default, Clone)]
pub struct NavigatorModel {
    /// What the hierarchy was built from; unchanged means the cached
    /// `hierarchy` is still current and the disk is not read again.
    pub fingerprint: String,
    /// The occurrence tree; `None` when no project is in view.
    pub hierarchy: Option<SheetHierarchy>,
    /// Keys of the sheets `hierarchy` places below another sheet, built once
    /// with it so command enablement is a lookup, not a tree walk.
    placed_sheets: HashSet<String>,
    /// Rows derived from `hierarchy`: the root, then any loose pages. Holds
    /// expand/collapse state.
    pub tree: Vec<TreeNode>,
    /// Highlighted row (single click).
    pub selected: Option<Vec<usize>>,
    /// Previous click, for double-click detection.
    pub last_click: crate::double_click::DoubleClick<Vec<usize>>,
    /// The page number of each sheet placement, as the project's sheet
    /// numbering gives it; swapped in with `hierarchy`.
    pub numbers: SheetNumbers,
    /// The Filter sheets text; empty lists every row.
    pub filter: String,
    /// The SHEETS section is folded: only its header shows.
    pub sheets_collapsed: bool,
}

/// Page numbers by `(normalised sheet key, placement)`: one entry per
/// placement, so a sheet placed twice has two numbers.
pub type SheetNumbers = HashMap<(String, InstancePath), usize>;

/// What happened in the Navigator panel besides its tree rows.
#[derive(Debug, Clone)]
pub enum NavigatorMsg {
    FilterChanged(String),
    /// The no-match card's Clear filter was pressed.
    FilterCleared,
    /// The SHEETS section header was pressed: it folds or unfolds.
    SheetsToggled,
    /// The no-project card's Open Project… was pressed.
    OpenProjectPressed,
}

impl NavigatorModel {
    /// The page number of the row at `tree_path`; `None` for a row that is
    /// not a loaded sheet placement (missing, cycle, …) or that the
    /// numbering does not reach.
    pub fn number_at(&self, tree_path: &[usize]) -> Option<usize> {
        let hierarchy = self.hierarchy.as_ref()?;
        let node = hierarchy.node_at(tree_path)?;
        if node.kind != SheetNodeKind::Present {
            return None;
        }
        let placement = hierarchy.placement_at(tree_path)?;
        self.numbers
            .get(&(normalised_key(&node.path, hierarchy.fold), placement))
            .copied()
    }

    /// How many sheet placements the hierarchy holds: the Sheets count.
    pub fn sheet_count(&self) -> usize {
        self.hierarchy.as_ref().map_or(0, |h| h.occurrences().len())
    }
}

impl NavigatorModel {
    /// The hierarchy node a tree row path stands for.
    pub fn node_at(&self, tree_path: &[usize]) -> Option<&SheetNode> {
        self.hierarchy.as_ref()?.node_at(tree_path)
    }

    /// Whether some sheet symbol in the hierarchy places the sheet at
    /// `path`, compared under the project's key rules like Up Hierarchy.
    pub fn is_placed_below_a_sheet(&self, path: &Path) -> bool {
        let Some(hierarchy) = self.hierarchy.as_ref() else {
            return false;
        };
        self.placed_sheets
            .contains(&normalised_key(path, hierarchy.fold))
    }

    /// Swap in a freshly built hierarchy, carrying the selection, the pending
    /// double-click and the collapsed branches over by occurrence: whatever
    /// no longer exists is dropped, and nothing lands on a different sheet.
    pub fn replace_hierarchy(
        &mut self,
        hierarchy: SheetHierarchy,
        active: Option<&Path>,
        open: &[PathBuf],
    ) {
        let old = self.hierarchy.take();
        let remembered = |path: &[usize]| old.as_ref().and_then(|h| occurrence_key(h, path));
        let selected = self.selected.as_deref().and_then(remembered);
        let last_click = self.last_click.key().and_then(|path| remembered(path));
        let collapsed: Vec<OccurrenceKey> = collapsed_paths(&self.tree)
            .iter()
            .filter_map(|path| remembered(path))
            .collect();

        self.placed_sheets = hierarchy.keys_of_placed_sheets();
        self.hierarchy = Some(hierarchy);
        let new = self.hierarchy.as_ref();
        let locate = |key: &OccurrenceKey| new.and_then(|h| resolve_occurrence(h, key));
        self.selected = selected.as_ref().and_then(locate);
        self.last_click
            .remap(|_| last_click.as_ref().and_then(locate));
        let collapsed_now: Vec<Vec<usize>> = collapsed.iter().filter_map(locate).collect();
        self.rebuild_with(active, open, &collapsed_now);
    }

    /// Take `main`'s Navigator (a window that shares it), keeping which
    /// branches this one had expanded or collapsed: a window's expansion is
    /// its own and must outlive a refresh of the hierarchy.
    pub fn adopt_from(&mut self, main: &NavigatorModel) {
        let old = self.hierarchy.take();
        let remembered: Vec<(OccurrenceKey, bool)> = branch_states(&self.tree)
            .into_iter()
            .filter_map(|(path, expanded)| Some((occurrence_key(old.as_ref()?, &path)?, expanded)))
            .collect();
        self.clone_from(main);
        let Some(hierarchy) = self.hierarchy.as_ref() else {
            return;
        };
        let located: Vec<(Vec<usize>, bool)> = remembered
            .iter()
            .filter_map(|(key, expanded)| Some((resolve_occurrence(hierarchy, key)?, *expanded)))
            .collect();
        for (path, expanded) in located {
            if let Some(node) = node_mut(&mut self.tree, &path)
                && !node.children.is_empty()
            {
                node.expanded = expanded;
            }
        }
    }

    /// Re-derive the rows from the cached hierarchy, keeping the collapsed
    /// branches the user chose, and mark the active and open sheets.
    pub fn rebuild_tree(&mut self, active: Option<&Path>, open: &[PathBuf]) {
        let collapsed = collapsed_paths(&self.tree);
        self.rebuild_with(active, open, &collapsed);
    }

    fn rebuild_with(&mut self, active: Option<&Path>, open: &[PathBuf], collapsed: &[Vec<usize>]) {
        // Path keys are computed once per call, not once per node and tab.
        let fold = self
            .hierarchy
            .as_ref()
            .map_or_else(CaseFold::host_default, |h| h.fold);
        let active_key = active.map(|p| sheet_path_key(p, fold));
        let open_keys: HashSet<String> = open.iter().map(|p| sheet_path_key(p, fold)).collect();
        self.tree = self
            .hierarchy
            .as_ref()
            .map(|h| {
                let top: Vec<&SheetNode> = h.top_level().collect();
                (0..top.len())
                    .map(|i| tree_node(&top, i, active_key.as_deref(), &open_keys, fold))
                    .collect()
            })
            .unwrap_or_default();
        for path in collapsed {
            if let Some(node) = node_mut(&mut self.tree, path)
                && !node.children.is_empty()
            {
                node.expanded = false;
            }
        }
    }

    /// Record a click on `path`; `true` when it completes a double-click.
    pub fn register_click(&mut self, path: &[usize], now: Instant) -> bool {
        self.last_click.register(path.to_vec(), now)
    }
}

fn sibling_key(siblings: &[&SheetNode], index: usize) -> String {
    let node = siblings[index];
    let earlier = siblings[..index]
        .iter()
        .filter(|s| s.name == node.name && s.filename == node.filename)
        .count();
    format!("{}|{}|{earlier}", node.name, node.filename)
}

/// The occurrence a tree row path stands for, in `hierarchy`.
fn occurrence_key(hierarchy: &SheetHierarchy, path: &[usize]) -> Option<OccurrenceKey> {
    let mut siblings: Vec<&SheetNode> = hierarchy.top_level().collect();
    let mut key = Vec::with_capacity(path.len());
    for &i in path {
        let node = *siblings.get(i)?;
        key.push(sibling_key(&siblings, i));
        siblings = node.children.iter().collect();
    }
    Some(key)
}

/// The tree row path of `key` in `hierarchy`, when that occurrence still exists.
fn resolve_occurrence(hierarchy: &SheetHierarchy, key: &OccurrenceKey) -> Option<Vec<usize>> {
    let mut siblings: Vec<&SheetNode> = hierarchy.top_level().collect();
    let mut path = Vec::with_capacity(key.len());
    for wanted in key {
        let i = (0..siblings.len()).find(|&i| sibling_key(&siblings, i) == *wanted)?;
        path.push(i);
        siblings = siblings[i].children.iter().collect();
    }
    Some(path)
}

/// The row for `siblings[index]`; its key is the occurrence key among
/// `siblings`, so it survives the hierarchy being rebuilt around it.
fn tree_node(
    siblings: &[&SheetNode],
    index: usize,
    active: Option<&str>,
    open: &HashSet<String>,
    fold: CaseFold,
) -> TreeNode {
    let node = siblings[index];
    // The cached row reads en-US; the panel names it in its own language
    // with `NavigatorModel::shown_tree`.
    let label = row_label(&signex_i18n::I18n::en_us(), node);
    let kids: Vec<&SheetNode> = node.children.iter().collect();
    let children: Vec<TreeNode> = (0..kids.len())
        .map(|i| tree_node(&kids, i, active, open, fold))
        .collect();
    let row = if children.is_empty() {
        TreeNode::leaf(label, TreeIcon::Sheet)
    } else {
        TreeNode::branch(label, TreeIcon::Sheet, children)
    };
    let key = sheet_path_key(&node.path, fold);
    // The file name rides along as the secondary text, the same pair
    // (name, file) the Properties panel shows for a selected sheet.
    row.with_key(sibling_key(siblings, index))
        .with_badge(node.filename.clone())
        .with_active(active == Some(key.as_str()))
        .with_open(open.contains(&key))
}

/// A sheet's row text in `i18n`'s language: its name, with the mark of a
/// sheet that is not a plain page. Plain text, so no isolation marks.
fn row_label(i18n: &signex_i18n::I18n, node: &SheetNode) -> String {
    use signex_i18n::ids;
    let id = match node.kind {
        SheetNodeKind::Present => return node.name.clone(),
        SheetNodeKind::Missing => ids::PANELS_NAVIGATOR_MISSING,
        SheetNodeKind::Unreadable => ids::PANELS_NAVIGATOR_UNREADABLE,
        SheetNodeKind::Rejected => ids::PANELS_NAVIGATOR_REJECTED,
        SheetNodeKind::Cycle => ids::PANELS_NAVIGATOR_CYCLE,
        SheetNodeKind::Truncated => ids::PANELS_NAVIGATOR_NOT_EXPANDED,
    };
    i18n.message_plain(id, &[("name", node.name.as_str().into())])
}

impl NavigatorModel {
    /// The rows as the panel shows them in `i18n`'s language. Rows, keys and
    /// paths are the cached tree's, so selection and navigation, which go
    /// by path and key, are unchanged.
    pub fn shown_tree(&self, i18n: &signex_i18n::I18n) -> Vec<TreeNode> {
        fn walk(
            model: &NavigatorModel,
            i18n: &signex_i18n::I18n,
            nodes: &mut [TreeNode],
            path: &mut Vec<usize>,
        ) {
            for (i, node) in nodes.iter_mut().enumerate() {
                path.push(i);
                if let Some(sheet) = model.node_at(path) {
                    node.label = row_label(i18n, sheet);
                }
                walk(model, i18n, &mut node.children, path);
                path.pop();
            }
        }
        let mut rows = self.tree.clone();
        walk(self, i18n, &mut rows, &mut Vec::new());
        rows
    }
}

/// Every branch row with whether it is expanded.
fn branch_states(roots: &[TreeNode]) -> Vec<(Vec<usize>, bool)> {
    fn walk(nodes: &[TreeNode], prefix: &mut Vec<usize>, out: &mut Vec<(Vec<usize>, bool)>) {
        for (i, node) in nodes.iter().enumerate() {
            prefix.push(i);
            if !node.children.is_empty() {
                out.push((prefix.clone(), node.expanded));
            }
            walk(&node.children, prefix, out);
            prefix.pop();
        }
    }
    let mut out = Vec::new();
    walk(roots, &mut Vec::new(), &mut out);
    out
}

fn collapsed_paths(roots: &[TreeNode]) -> Vec<Vec<usize>> {
    fn walk(nodes: &[TreeNode], prefix: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        for (i, node) in nodes.iter().enumerate() {
            prefix.push(i);
            if !node.children.is_empty() && !node.expanded {
                out.push(prefix.clone());
            }
            walk(&node.children, prefix, out);
            prefix.pop();
        }
    }
    let mut out = Vec::new();
    walk(roots, &mut Vec::new(), &mut out);
    out
}

fn node_mut<'a>(roots: &'a mut [TreeNode], path: &[usize]) -> Option<&'a mut TreeNode> {
    let (&first, rest) = path.split_first()?;
    let mut node = roots.get_mut(first)?;
    for &i in rest {
        node = node.children.get_mut(i)?;
    }
    Some(node)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn node(name: &str, file: &str, children: Vec<SheetNode>) -> SheetNode {
        SheetNode {
            name: name.to_string(),
            filename: file.to_string(),
            placed_as: None,
            path: PathBuf::from("/proj").join(file),
            kind: SheetNodeKind::Present,
            detail: None,
            children,
        }
    }

    fn model() -> NavigatorModel {
        let mut m = NavigatorModel {
            hierarchy: Some(SheetHierarchy {
                fold: Default::default(),
                root: Some(node(
                    "root",
                    "root.snxsch",
                    vec![node(
                        "MCU",
                        "mcu.snxsch",
                        vec![node("ADC", "adc.snxsch", vec![])],
                    )],
                )),
                loose: Vec::new(),
            }),
            ..NavigatorModel::default()
        };
        m.rebuild_tree(None, &[]);
        m
    }

    #[test]
    fn rows_nest_with_the_file_name_as_secondary_text() {
        let m = model();
        let adc = &m.tree[0].children[0].children[0];
        assert_eq!(adc.label, "ADC");
        assert_eq!(adc.badge.as_deref(), Some("adc.snxsch"));
    }

    #[test]
    fn the_active_sheet_is_highlighted_wherever_it_sits() {
        let mut m = model();
        m.rebuild_tree(Some(Path::new("/proj/adc.snxsch")), &[]);
        assert!(m.tree[0].children[0].children[0].is_active);
        assert!(!m.tree[0].is_active);
    }

    #[test]
    fn rebuild_keeps_collapsed_branches() {
        let mut m = model();
        m.tree[0].children[0].expanded = false;
        m.rebuild_tree(None, &[]);
        assert!(!m.tree[0].children[0].expanded);
        assert!(m.tree[0].expanded);
    }

    /// #2059: each mark reads as the `format!` it replaced in en-US (one
    /// space before the mark) and follows the language.
    #[test]
    fn every_row_mark_reads_as_before_and_follows_the_language() {
        let en = signex_i18n::I18n::en_us();
        let xa = signex_i18n::I18n::new(&signex_i18n::LanguagePref::Locale("en-XA".into()));
        for (kind, english) in [
            (SheetNodeKind::Present, "ADC"),
            (SheetNodeKind::Missing, "ADC (missing)"),
            (SheetNodeKind::Unreadable, "ADC (unreadable)"),
            (SheetNodeKind::Rejected, "ADC (rejected)"),
            (SheetNodeKind::Cycle, "ADC (cycle)"),
            (SheetNodeKind::Truncated, "ADC (not expanded)"),
        ] {
            let sheet = SheetNode {
                kind,
                ..node("ADC", "adc.snxsch", vec![])
            };
            assert_eq!(row_label(&en, &sheet), english, "{kind:?}");
            if kind != SheetNodeKind::Present {
                assert_ne!(row_label(&xa, &sheet), english, "{kind:?}");
            }
        }
    }

    /// The shown rows are renamed in the panel's language while keys and
    /// paths stay the cached tree's, so a row still leads to its sheet.
    #[test]
    fn shown_rows_follow_the_language_and_keep_their_paths() {
        let mut m = model();
        if let Some(root) = m.hierarchy.as_mut().and_then(|h| h.root.as_mut()) {
            root.children[0].children[0].kind = SheetNodeKind::Missing;
        }
        m.rebuild_tree(None, &[]);
        let xa = signex_i18n::I18n::new(&signex_i18n::LanguagePref::Locale("en-XA".into()));
        let shown = m.shown_tree(&xa);
        let adc = &shown[0].children[0].children[0];
        assert_ne!(adc.label, "ADC (missing)");
        assert_eq!(
            adc.label,
            xa.message_plain(
                signex_i18n::ids::PANELS_NAVIGATOR_MISSING,
                &[("name", "ADC".into())]
            )
        );
        assert_eq!(adc.key, m.tree[0].children[0].children[0].key);
        assert_eq!(
            m.node_at(&[0, 0, 0]).map(|n| n.filename.as_str()),
            Some("adc.snxsch")
        );
        assert_eq!(
            signex_widgets::tree_view::key_of(&shown, &[0, 0, 0]),
            signex_widgets::tree_view::key_of(&m.tree, &[0, 0, 0])
        );
    }

    /// The Navigator panel draws the rows in its own language.
    #[test]
    fn the_navigator_panel_shows_the_rows_in_its_language() {
        let mut m = model();
        if let Some(root) = m.hierarchy.as_mut().and_then(|h| h.root.as_mut()) {
            root.children[0].children[0].kind = SheetNodeKind::Missing;
        }
        m.rebuild_tree(None, &[]);
        let (app, _boot) = crate::app::Signex::new();
        let mut ctx = app.document_view.panel_ctx.clone();
        ctx.navigator = m;
        ctx.i18n = std::sync::Arc::new(signex_i18n::I18n::new(&signex_i18n::LanguagePref::Locale(
            "en-XA".into(),
        )));
        let want = ctx.i18n.message_plain(
            signex_i18n::ids::PANELS_NAVIGATOR_MISSING,
            &[("name", "ADC".into())],
        );
        let texts: Vec<String> = crate::layout_probe::lay_out_texts(
            crate::panels::navigator::view(&ctx),
            iced::Size::new(360.0, 900.0),
        )
        .into_iter()
        .map(|t| t.text)
        .collect();
        assert!(texts.contains(&want), "{want:?} in {texts:#?}");
        assert!(!texts.iter().any(|t| t == "ADC (missing)"), "{texts:#?}");
    }

    #[test]
    fn missing_and_cycle_rows_carry_a_marker() {
        let mut m = model();
        let h = m
            .hierarchy
            .as_mut()
            .and_then(|h| h.root.as_mut())
            .expect("hierarchy");
        h.children[0].children[0].kind = SheetNodeKind::Missing;
        h.children.push(SheetNode {
            kind: SheetNodeKind::Cycle,
            ..node("Loop", "root.snxsch", vec![])
        });
        m.rebuild_tree(None, &[]);
        assert_eq!(m.tree[0].children[0].children[0].label, "ADC (missing)");
        assert_eq!(m.tree[0].children[1].label, "Loop (cycle)");
    }

    #[test]
    fn tree_paths_map_to_hierarchy_nodes() {
        let m = model();
        assert_eq!(m.node_at(&[0]).map(|n| n.name.as_str()), Some("root"));
        assert_eq!(m.node_at(&[0, 0, 0]).map(|n| n.name.as_str()), Some("ADC"));
        assert!(m.node_at(&[1]).is_none());
        assert!(m.node_at(&[]).is_none());
    }

    #[test]
    fn double_click_needs_the_same_row_inside_the_window() {
        let mut m = model();
        let t0 = Instant::now();
        assert!(!m.register_click(&[0, 0], t0));
        assert!(m.register_click(&[0, 0], t0 + Duration::from_millis(400)));
        // The completed double-click is consumed: a third click starts over.
        assert!(!m.register_click(&[0, 0], t0 + Duration::from_millis(450)));
        // Different row, or too slow, is not a double-click.
        assert!(!m.register_click(&[0], t0 + Duration::from_millis(500)));
        assert!(!m.register_click(&[0], t0 + Duration::from_millis(1100)));
    }

    fn two_children(first: &str, second: &str) -> SheetHierarchy {
        SheetHierarchy {
            fold: Default::default(),
            root: Some(node(
                "root",
                "root.snxsch",
                vec![
                    node(
                        first,
                        &format!("{first}.snxsch"),
                        vec![node("Deep", "deep.snxsch", vec![])],
                    ),
                    node(second, &format!("{second}.snxsch"), vec![]),
                ],
            )),
            loose: Vec::new(),
        }
    }

    #[test]
    fn selection_and_collapse_follow_the_sheet_across_a_rebuild() {
        let mut m = NavigatorModel::default();
        m.replace_hierarchy(two_children("A", "B"), None, &[]);
        m.selected = Some(vec![0, 1]);
        m.tree[0].children[0].expanded = false;

        // A new reference is inserted above both: A and B shift down one row.
        let mut grown = two_children("A", "B");
        let root = grown.root.as_mut().expect("root");
        root.children.insert(0, node("New", "new.snxsch", vec![]));
        m.replace_hierarchy(grown, None, &[]);

        assert_eq!(m.selected, Some(vec![0, 2]), "still B");
        assert!(!m.tree[0].children[1].expanded, "A stays collapsed");
    }

    #[test]
    fn adopting_the_main_navigator_keeps_the_windows_own_expansion() {
        let mut main = NavigatorModel::default();
        main.replace_hierarchy(two_children("A", "B"), None, &[]);
        let mut window = main.clone();
        window.tree[0].children[0].expanded = false;

        // The hierarchy changed in main: a sheet is inserted above A and B,
        // and main (which still has A open) is cloned over the window's.
        let mut grown = two_children("A", "B");
        let root = grown.root.as_mut().expect("root");
        root.children.insert(0, node("New", "new.snxsch", vec![]));
        main.replace_hierarchy(grown, None, &[]);
        window.adopt_from(&main);

        assert_eq!(window.tree[0].children.len(), 3, "main's hierarchy");
        assert!(!window.tree[0].children[1].expanded, "A stays collapsed");
        assert!(window.tree[0].expanded);
    }

    #[test]
    fn a_removed_sheet_drops_its_selection_and_pending_click() {
        let mut m = NavigatorModel::default();
        m.replace_hierarchy(two_children("A", "B"), None, &[]);
        m.selected = Some(vec![0, 1]);
        let t0 = Instant::now();
        assert!(!m.register_click(&[0, 1], t0));

        m.replace_hierarchy(two_children("A", "C"), None, &[]);

        assert_eq!(m.selected, None);
        assert!(m.last_click.key().is_none());
    }

    #[test]
    fn loose_pages_are_extra_top_level_rows() {
        let mut m = model();
        let loose = node("Extra", "extra.snxsch", vec![]);
        if let Some(h) = m.hierarchy.as_mut() {
            h.loose.push(loose);
        }
        m.rebuild_tree(None, &[]);
        assert_eq!(m.tree.len(), 2);
        assert_eq!(m.tree[1].label, "Extra");
        assert_eq!(m.node_at(&[1]).map(|n| n.name.as_str()), Some("Extra"));
    }
}
