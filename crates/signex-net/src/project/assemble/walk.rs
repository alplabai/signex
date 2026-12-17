//! The one walker of `child_sheets`: every sheet a project consists of, read
//! through the caller's `load` (#406, #1990).
//!
//! A child that cannot be loaded is reported on the result (`absent`,
//! `failed`, `refused`) instead of dropped, so a caller can say which sheets
//! went unchecked.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_types::path_key::{CaseFold, fold_key};
use signex_types::schematic::SchematicSheet;

use super::{ChildReferenceRefusal, resolve_child_reference};

/// The sheets a walk reached, plus what it could not make sense of. `E` is
/// the caller's reason a present sheet could not be read.
#[derive(Debug, Clone)]
pub struct AssembledSheets<E> {
    /// `absolute path → sheet`: every sheet the walk loaded.
    pub sheets: HashMap<PathBuf, SchematicSheet>,
    /// Declared pages that are **not** reachable from the root down
    /// `child_sheets`, and which the stitcher therefore never visits — a flat
    /// project's second page, a subtree whose parent reference was deleted.
    /// Sorted, so a caller's message is stable. Filled by
    /// [`assemble_sheets`] only.
    pub pages_outside_the_hierarchy: Vec<PathBuf>,
    /// Sheets that EXIST but `load` could not turn into a `SchematicSheet`,
    /// in the order the walk met them, with `load`'s reason.
    pub failed: Vec<(PathBuf, E)>,
    /// Sheets the walk reached that `load` says are not there: declared by a
    /// parent's `child_sheets` or seeded, but nothing is there.
    pub absent: Vec<PathBuf>,
    /// Child references the walk refused to follow because they leave the
    /// parent sheet's folder (#463).
    pub refused: Vec<RefusedChild>,
}

impl<E> AssembledSheets<E> {
    /// Nothing reached yet.
    pub fn new() -> Self {
        Self {
            sheets: HashMap::new(),
            pages_outside_the_hierarchy: Vec::new(),
            failed: Vec::new(),
            absent: Vec::new(),
            refused: Vec::new(),
        }
    }
}

impl<E> Default for AssembledSheets<E> {
    fn default() -> Self {
        Self::new()
    }
}

/// A `child_sheets` reference the walk did not follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedChild {
    /// The sheet holding the reference.
    pub parent: PathBuf,
    /// The reference as written, trimmed.
    pub reference: String,
}

/// Every sheet this project consists of: the declared `pages` **union**
/// everything reachable from `root_path` and from those pages down the
/// `child_sheets` graph.
///
/// Neither half alone is the project. `pages` (the `sheets` list) never gets a
/// hierarchical child, which is reached by `child_sheets` only, so pages alone
/// drop whole subtrees and report a false `MissingChild`. Reachability alone
/// loses every page of a flat project but the root, since nothing requires a
/// listed page to be a child.
///
/// `load` answers one path: `Ok(Some)` a sheet, `Ok(None)` nothing there,
/// `Err` present but unusable. Only paths reached from this project are
/// asked for. Cycle-safe on the visited set (keyed by [`fold_key`] under
/// `fold`). Every refused child reference other than a blank one is handed
/// to `on_refusal`.
pub fn assemble_sheets<E>(
    mut load: impl FnMut(&Path) -> Result<Option<SchematicSheet>, E>,
    pages: &[PathBuf],
    root_path: &Path,
    fold: CaseFold,
    mut on_refusal: impl FnMut(&ChildReferenceRefusal),
) -> AssembledSheets<E> {
    let mut set = AssembledSheets::new();
    let mut visited: HashSet<String> = HashSet::new();

    // Walk the root's subtree first and remember what it covered: that — not
    // the assembled set — is what the netlist stitcher will actually traverse,
    // so it is the only honest answer to "is this page in the netlist?".
    let reachable = walk(
        &mut load,
        &[root_path.to_path_buf()],
        &mut visited,
        &mut set,
        fold,
        &mut on_refusal,
    );
    // Then the declared pages and their own subtrees, so ERC and the children
    // map see the whole project even where the hierarchy does not connect it.
    walk(
        &mut load,
        pages,
        &mut visited,
        &mut set,
        fold,
        &mut on_refusal,
    );

    set.pages_outside_the_hierarchy = pages
        .iter()
        .filter(|p| !reachable.contains(&fold_key(p, fold)))
        .cloned()
        .collect();
    set.pages_outside_the_hierarchy.sort();
    set
}

/// The one walk, started from `seeds` instead of a project's pages: every
/// sheet reachable down `child_sheets`, none of `skip` (sheets the caller
/// already counted) loaded or followed. Nothing is dropped silently: see
/// [`AssembledSheets::absent`], [`AssembledSheets::refused`] and
/// [`AssembledSheets::failed`].
pub fn assemble_from_seeds<E>(
    mut load: impl FnMut(&Path) -> Result<Option<SchematicSheet>, E>,
    seeds: &[PathBuf],
    skip: &[PathBuf],
    fold: CaseFold,
    mut on_refusal: impl FnMut(&ChildReferenceRefusal),
) -> AssembledSheets<E> {
    let mut set = AssembledSheets::new();
    let mut visited: HashSet<String> = skip.iter().map(|p| fold_key(p, fold)).collect();
    walk(
        &mut load,
        seeds,
        &mut visited,
        &mut set,
        fold,
        &mut on_refusal,
    );
    set
}

/// Breadth-first load of `seeds` and their `child_sheets` descendants into
/// `set`, skipping every key already in `visited` (which it extends).
/// Returns the path keys actually loaded by this walk, so a caller running
/// several walks over one `set` can tell what each one covered.
pub fn walk<E>(
    load: &mut impl FnMut(&Path) -> Result<Option<SchematicSheet>, E>,
    seeds: &[PathBuf],
    visited: &mut HashSet<String>,
    set: &mut AssembledSheets<E>,
    fold: CaseFold,
    on_refusal: &mut impl FnMut(&ChildReferenceRefusal),
) -> HashSet<String> {
    let mut loaded: HashSet<String> = HashSet::new();
    let mut queue: Vec<PathBuf> = seeds.to_vec();
    while let Some(path) = queue.pop() {
        let key = fold_key(&path, fold);
        if !visited.insert(key.clone()) {
            // Already handled by this walk or an earlier one. Still counts as
            // covered *by this walk* if it is in the set.
            if set.sheets.contains_key(&path) {
                loaded.insert(key);
            }
            continue;
        }
        let sheet = match load(&path) {
            Ok(Some(sheet)) => sheet,
            // Absent: the stitcher reports this as the MissingChild it is.
            Ok(None) => {
                set.absent.push(path);
                continue;
            }
            Err(why) => {
                set.failed.push((path, why));
                continue;
            }
        };
        let dir = path.parent().unwrap_or_else(|| Path::new("")).to_path_buf();
        for child in &sheet.child_sheets {
            // The same resolver the netlist uses: a `..`-spelled reference
            // names the file it really names (so a cycle written through `..`
            // revisits an already-visited key instead of minting a new path
            // each lap), and a reference escaping the sheet's folder is not
            // loaded (#463).
            match resolve_child_reference(&dir, &child.filename) {
                Ok(resolved) => queue.push(resolved),
                Err(ChildReferenceRefusal::Empty) => {}
                Err(refusal) => {
                    on_refusal(&refusal);
                    if let ChildReferenceRefusal::Escapes { reference, .. } = refusal {
                        set.refused.push(RefusedChild {
                            parent: path.clone(),
                            reference,
                        });
                    }
                }
            }
        }
        loaded.insert(key);
        set.sheets.insert(path, sheet);
    }
    loaded
}
