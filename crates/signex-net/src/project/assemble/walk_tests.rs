//! The sheet walk over an in-memory loader (#1304): what it reaches, what
//! it reports, and that it asks `load` only for paths the project reaches.

use super::tests::sheet;
use super::*;

/// What a test's "disk" holds at one path.
enum Entry {
    Sheet(Box<SchematicSheet>),
    Broken(&'static str),
}

impl Entry {
    /// A readable sheet at a path.
    fn on_disk(sheet: SchematicSheet) -> Self {
        Self::Sheet(Box::new(sheet))
    }
}

/// A loader over `files`, recording every path it is asked for.
fn loader<'a>(
    files: &'a HashMap<PathBuf, Entry>,
    asked: &'a mut Vec<PathBuf>,
) -> impl FnMut(&Path) -> Result<Option<SchematicSheet>, String> + 'a {
    move |path: &Path| {
        asked.push(path.to_path_buf());
        match files.get(path) {
            Some(Entry::Sheet(sheet)) => Ok(Some((**sheet).clone())),
            Some(Entry::Broken(why)) => Err((*why).to_owned()),
            None => Ok(None),
        }
    }
}

#[test]
fn the_project_is_its_pages_and_its_hierarchy() {
    let mut files = HashMap::new();
    files.insert(
        PathBuf::from("/p/root.snxsch"),
        Entry::on_disk(sheet(1, &["sub/child.snxsch"])),
    );
    files.insert(
        PathBuf::from("/p/sub/child.snxsch"),
        Entry::on_disk(sheet(2, &[])),
    );
    files.insert(
        PathBuf::from("/p/flat.snxsch"),
        Entry::on_disk(sheet(3, &[])),
    );
    let pages = vec![
        PathBuf::from("/p/root.snxsch"),
        PathBuf::from("/p/flat.snxsch"),
    ];
    let mut asked = Vec::new();

    let set = assemble_sheets(
        loader(&files, &mut asked),
        &pages,
        Path::new("/p/root.snxsch"),
        CaseFold::PRESERVE,
        |_| {},
    );

    assert_eq!(set.sheets.len(), 3);
    assert!(set.sheets.contains_key(Path::new("/p/sub/child.snxsch")));
    assert_eq!(
        set.pages_outside_the_hierarchy,
        [PathBuf::from("/p/flat.snxsch")]
    );
    assert!(set.absent.is_empty() && set.failed.is_empty() && set.refused.is_empty());
    assert_eq!(asked.len(), 3, "each sheet is read once: {asked:?}");
}

#[test]
fn the_walk_reports_absent_failed_and_refused_children() {
    let mut files = HashMap::new();
    files.insert(
        PathBuf::from("/p/root.snxsch"),
        Entry::on_disk(sheet(
            1,
            &["gone.snxsch", "bad.snxsch", "../outside.snxsch", "  "],
        )),
    );
    files.insert(PathBuf::from("/p/bad.snxsch"), Entry::Broken("garbled"));
    let mut asked = Vec::new();
    let mut refusals = Vec::new();

    let set = assemble_sheets(
        loader(&files, &mut asked),
        &[],
        Path::new("/p/root.snxsch"),
        CaseFold::PRESERVE,
        |r| refusals.push(format!("{r:?}")),
    );

    assert_eq!(set.sheets.len(), 1);
    assert_eq!(set.absent, [PathBuf::from("/p/gone.snxsch")]);
    assert_eq!(
        set.failed,
        [(PathBuf::from("/p/bad.snxsch"), "garbled".to_owned())]
    );
    assert_eq!(
        set.refused,
        [RefusedChild {
            parent: PathBuf::from("/p/root.snxsch"),
            reference: "../outside.snxsch".into(),
        }]
    );
    assert_eq!(refusals.len(), 1, "a blank reference is not a refusal");
    assert!(
        !asked.contains(&PathBuf::from("/outside.snxsch")),
        "a refused reference is never read: {asked:?}"
    );
}

#[test]
fn a_cycle_written_through_dot_dot_terminates() {
    let mut files = HashMap::new();
    files.insert(
        PathBuf::from("/p/a.snxsch"),
        Entry::on_disk(sheet(1, &["sub/b.snxsch"])),
    );
    files.insert(
        PathBuf::from("/p/sub/b.snxsch"),
        Entry::on_disk(sheet(2, &["c/../../sub/b.snxsch", "../a.snxsch"])),
    );
    let mut asked = Vec::new();

    let set = assemble_sheets(
        loader(&files, &mut asked),
        &[],
        Path::new("/p/a.snxsch"),
        CaseFold::PRESERVE,
        |_| {},
    );

    // `../a.snxsch` escapes `/p/sub` and is refused; the `..` spelling of b
    // folds onto b's own key and is not read again.
    assert_eq!(set.sheets.len(), 2);
    assert_eq!(asked.len(), 2, "{asked:?}");
}

#[test]
fn a_seeded_walk_skips_what_the_caller_already_counted() {
    let mut files = HashMap::new();
    files.insert(
        PathBuf::from("/p/a.snxsch"),
        Entry::on_disk(sheet(1, &["b.snxsch", "c.snxsch"])),
    );
    files.insert(PathBuf::from("/p/b.snxsch"), Entry::on_disk(sheet(2, &[])));
    files.insert(PathBuf::from("/p/c.snxsch"), Entry::on_disk(sheet(3, &[])));
    let mut asked = Vec::new();

    let set = assemble_from_seeds(
        loader(&files, &mut asked),
        &[PathBuf::from("/p/a.snxsch")],
        &[PathBuf::from("/p/B.snxsch")],
        CaseFold::FOLD,
        |_| {},
    );

    assert_eq!(set.sheets.len(), 2, "b is skipped under the folding rule");
    assert!(!set.sheets.contains_key(Path::new("/p/b.snxsch")));
    assert!(set.pages_outside_the_hierarchy.is_empty());
    assert!(!asked.contains(&PathBuf::from("/p/b.snxsch")));
}
