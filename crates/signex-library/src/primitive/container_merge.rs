//! Saving an editor's changes into a container file that another Signex
//! window may have rewritten since the editor loaded it (#902).
//!
//! A `.snxsym` / `.snxfpt` holds several primitives. An editor keeps the
//! whole container in memory, so writing that copy back would also write
//! back stale copies of the primitives it never touched, dropping whatever
//! another window saved to them. Instead the save is a three-way merge at
//! primitive granularity, keyed by uuid:
//!
//! - `baseline`: the container as the editor last loaded or saved it;
//! - `editor`: the editor's current container;
//! - `disk`: the container as it is on disk now.
//!
//! A primitive the editor changed, added or removed since `baseline` is
//! applied to `disk`. Every other primitive keeps its `disk` version. When
//! `disk` also changed one of the editor's primitives, the editor's version
//! wins and the uuid is reported, so the caller can say which change was
//! replaced.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::{Footprint, FootprintFile, Symbol, SymbolFile};

/// What a merge applied, by primitive uuid.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ContainerMerge {
    /// Primitives the editor changed, added or removed; the file's own id
    /// for a change of the file itself, such as its snap grids.
    pub changed: Vec<Uuid>,
    /// Of those, the ones another writer had also changed or removed on
    /// disk since the editor loaded them. The editor's version replaced
    /// theirs.
    pub overwritten: Vec<Uuid>,
}

/// Why a container could not be merged: two of its primitives share a
/// uuid, so a merge keyed by uuid cannot tell them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplicatedUuid {
    /// In the editor's copy or the file it loaded: the file had them
    /// already.
    InEditorCopy,
    /// Only in the file on disk now: another writer added them since.
    OnDisk,
}

impl ContainerMerge {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty()
    }
}

/// The primitive types a container holds.
trait ContainerItem: Clone + PartialEq {
    fn uuid(&self) -> Uuid;

    /// Whether two versions hold the same content for the merge: what the
    /// file stores, less what the editor adds on open without an edit.
    fn same_content(&self, other: &Self) -> bool {
        self == other
    }
}

impl ContainerItem for Symbol {
    fn uuid(&self) -> Uuid {
        self.uuid
    }
}

impl ContainerItem for Footprint {
    fn uuid(&self) -> Uuid {
        self.uuid
    }

    /// Silk markers the editor wrote on open (#1718) are not a change.
    fn same_content(&self, other: &Self) -> bool {
        self.same_ignoring_silk_markers(other)
    }
}

/// [`ContainerItem::same_content`] for two lookups; both missing is equal.
fn same_item<T: ContainerItem>(a: Option<&T>, b: Option<&T>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.same_content(b),
        (None, None) => true,
        _ => false,
    }
}

fn find<T: ContainerItem>(items: &[T], uuid: Uuid) -> Option<&T> {
    items.iter().find(|item| item.uuid() == uuid)
}

/// Whether two primitives in `items` share a uuid. A merge keyed by uuid
/// cannot tell them apart, so it refuses such a container.
fn has_duplicate_uuids<T: ContainerItem>(items: &[T]) -> bool {
    let mut seen = std::collections::HashSet::new();
    !items.iter().all(|item| seen.insert(item.uuid()))
}

/// Uuids of the primitives in `editor` that differ from, or are missing in,
/// `baseline`, followed by those `editor` removed.
fn changed_uuids<T: ContainerItem>(editor: &[T], baseline: &[T]) -> Vec<Uuid> {
    let edited = editor
        .iter()
        .filter(|item| find(baseline, item.uuid()) != Some(*item))
        .map(ContainerItem::uuid);
    let removed = baseline
        .iter()
        .filter(|item| find(editor, item.uuid()).is_none())
        .map(ContainerItem::uuid);
    edited.chain(removed).collect()
}

/// Whether `a` and `b` hold the same primitives, in any order: a merge
/// appends the editor's new ones to `disk`, so the order of a file and of the
/// editor that saved it may differ.
fn same_items<T: ContainerItem>(a: &[T], b: &[T]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let in_order = (a.iter().zip(b)).all(|(a, b)| a.uuid() == b.uuid() && a.same_content(b));
    // Two primitives under one uuid are only told apart by their place.
    in_order
        || (!has_duplicate_uuids(a)
            && a.iter()
                .all(|item| find(b, item.uuid()).is_some_and(|other| item.same_content(other))))
}

/// Apply the editor's `changed` primitives onto `disk`, keeping `disk`'s
/// order and appending primitives `disk` does not hold.
fn merge_items<T: ContainerItem>(
    disk: &mut Vec<T>,
    editor: &[T],
    baseline: &[T],
    changed: &[Uuid],
) -> Vec<Uuid> {
    let mut overwritten = Vec::new();
    for &uuid in changed {
        if !same_item(find(disk, uuid), find(baseline, uuid)) {
            overwritten.push(uuid);
        }
        let position = disk.iter().position(|item| item.uuid() == uuid);
        match (find(editor, uuid), position) {
            (Some(item), Some(index)) => disk[index] = item.clone(),
            (Some(item), None) => disk.push(item.clone()),
            (None, Some(index)) => {
                disk.remove(index);
            }
            (None, None) => {}
        }
    }
    overwritten
}

impl SymbolFile {
    /// Uuids of the symbols this editor copy changed, added or removed
    /// since `baseline`.
    pub fn changed_since(&self, baseline: &SymbolFile) -> Vec<Uuid> {
        changed_uuids(&self.symbols, &baseline.symbols)
    }

    /// Whether this file holds the symbols and the display name of
    /// `baseline`, a copy an editor last loaded or saved: nobody else changed
    /// them since. The times and the file id are not compared; a save keeps
    /// the file's own.
    pub fn holds_content_of(&self, baseline: &SymbolFile) -> bool {
        self.display_name == baseline.display_name && same_items(&self.symbols, &baseline.symbols)
    }

    /// Merge this editor copy's changes since `baseline` into `disk`; see
    /// the module docs. `disk`'s file-level fields are kept, except the
    /// display name when this copy renamed the file, and `updated` is set to
    /// `now` when anything changed. Refused when two symbols share a uuid,
    /// which a merge cannot tell apart.
    pub fn merge_into(
        &self,
        baseline: &SymbolFile,
        mut disk: SymbolFile,
        now: DateTime<Utc>,
    ) -> Result<(SymbolFile, ContainerMerge), DuplicatedUuid> {
        if has_duplicate_uuids(&self.symbols) || has_duplicate_uuids(&baseline.symbols) {
            return Err(DuplicatedUuid::InEditorCopy);
        }
        if has_duplicate_uuids(&disk.symbols) {
            return Err(DuplicatedUuid::OnDisk);
        }
        let mut changed = self.changed_since(baseline);
        let renamed = self.display_name != baseline.display_name;
        let overwritten = merge_items(
            &mut disk.symbols,
            &self.symbols,
            &baseline.symbols,
            &changed,
        );
        if renamed {
            disk.display_name = self.display_name.clone();
        }
        if !changed.is_empty() || renamed {
            disk.updated = now;
        }
        if renamed && changed.is_empty() {
            changed.push(self.file_uuid);
        }
        Ok((
            disk,
            ContainerMerge {
                changed,
                overwritten,
            },
        ))
    }
}

impl FootprintFile {
    /// Uuids of the footprints this editor copy changed, added or removed
    /// since `baseline`.
    pub fn changed_since(&self, baseline: &FootprintFile) -> Vec<Uuid> {
        changed_uuids(&self.footprints, &baseline.footprints)
    }

    /// Whether this editor copy holds anything a save would write that
    /// `baseline` does not hold: a footprint, the display name, the snap grids
    /// or an embedded model.
    pub fn is_changed_since(&self, baseline: &FootprintFile) -> bool {
        !self.changed_since(baseline).is_empty()
            || self.display_name != baseline.display_name
            || !self.holds_grids_of(baseline)
            || self.embeds_more_than(&[baseline])
    }

    /// The footprint counterpart of [`SymbolFile::holds_content_of`], with the
    /// embedded models. The snap grids are compared on their own
    /// ([`Self::holds_grids_of`]): a save keeps another window's, so the file
    /// may hold others than its editor.
    pub fn holds_content_of(&self, baseline: &FootprintFile) -> bool {
        self.display_name == baseline.display_name
            && same_items(&self.footprints, &baseline.footprints)
            && self.embeds_models_of(baseline)
    }

    /// The footprint counterpart of [`SymbolFile::merge_into`].
    ///
    /// A footprint whose only difference from `baseline` is the repair the
    /// loader made (its `load_repairs` record) is written only while `disk`
    /// still holds the version that was repaired. When another window saved
    /// it since, its version is kept: this editor never edited it.
    ///
    /// The snap grids are merged as one item (#4576): `disk`'s are kept unless
    /// this copy changed them. The merge names them, and a model this copy
    /// alone embeds, by the file's id.
    pub fn merge_into(
        &self,
        baseline: &FootprintFile,
        mut disk: FootprintFile,
        now: DateTime<Utc>,
    ) -> Result<(FootprintFile, ContainerMerge), DuplicatedUuid> {
        if has_duplicate_uuids(&self.footprints) || has_duplicate_uuids(&baseline.footprints) {
            return Err(DuplicatedUuid::InEditorCopy);
        }
        if has_duplicate_uuids(&disk.footprints) {
            return Err(DuplicatedUuid::OnDisk);
        }
        let mut changed = self.changed_since(baseline);
        changed.retain(|&uuid| {
            let (Some(edited), Some(loaded)) = (
                find(&self.footprints, uuid),
                find(&baseline.footprints, uuid),
            ) else {
                return true;
            };
            let mut repaired = loaded.clone();
            repaired.load_repairs.clear();
            *edited != repaired || same_item(find(&disk.footprints, uuid), Some(loaded))
        });
        let renamed = self.display_name != baseline.display_name;
        let regridded = !self.holds_grids_of(baseline);
        let brings_models = self.embeds_more_than(&[baseline, &disk]);
        let mut overwritten = merge_items(
            &mut disk.footprints,
            &self.footprints,
            &baseline.footprints,
            &changed,
        );
        // The editor's embedded models come along; the save drops the ones
        // no footprint attaches.
        disk.models.absorb(&self.models);
        if renamed {
            disk.display_name = self.display_name.clone();
        }
        if regridded {
            if !disk.holds_grids_of(baseline) && !disk.holds_grids_of(self) {
                overwritten.push(self.file_uuid);
            }
            disk.grids = self.grids.clone();
        }
        if regridded || ((renamed || brings_models) && changed.is_empty()) {
            changed.push(self.file_uuid);
        }
        if !changed.is_empty() {
            disk.updated = now;
        }
        Ok((
            disk,
            ContainerMerge {
                changed,
                overwritten,
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn symbol(name: &str) -> Symbol {
        Symbol::empty(name)
    }

    fn container(symbols: Vec<Symbol>) -> SymbolFile {
        let mut file = SymbolFile::from_symbol(symbols[0].clone());
        file.symbols = symbols;
        file
    }

    #[test]
    fn a_file_holds_what_its_editor_saved_into_it() {
        let (a, b) = (symbol("A"), symbol("B"));
        let baseline = container(vec![a.clone(), b.clone()]);
        // The editor puts its new symbol first; the merge appends it.
        let editor = container(vec![symbol("C"), a, b]);

        let (disk, _) = editor
            .merge_into(&baseline, baseline.clone(), Utc::now())
            .unwrap();

        assert_ne!(disk.symbols, editor.symbols, "another order");
        assert!(disk.holds_content_of(&editor));
        assert!(!disk.holds_content_of(&baseline));
    }

    #[test]
    fn a_file_another_program_changed_does_not_hold_the_baseline() {
        let (a, b) = (symbol("A"), symbol("B"));
        let baseline = container(vec![a.clone(), b.clone()]);

        let mut edited = baseline.clone();
        edited.symbols[1].description = "theirs".into();
        let mut renamed = baseline.clone();
        renamed.display_name = "Theirs".into();
        let added = container(vec![a.clone(), b, symbol("C")]);
        let removed = container(vec![a]);

        for theirs in [edited, renamed, added, removed] {
            assert!(!theirs.holds_content_of(&baseline), "{theirs:?}");
        }
    }

    #[test]
    fn two_symbols_under_one_uuid_are_compared_in_their_places() {
        let first = symbol("A");
        let mut second = first.clone();
        second.description = "the other one".into();
        let baseline = container(vec![first.clone(), second.clone()]);

        assert!(baseline.holds_content_of(&baseline));
        let both_first = container(vec![first.clone(), first]);
        assert!(!both_first.holds_content_of(&baseline));
    }

    #[test]
    fn a_footprint_file_is_compared_less_the_markers_an_open_adds() {
        let (on_disk, classified) = unmarked_and_classified();
        let disk = FootprintFile::from_footprint(on_disk);
        let mut loaded = disk.clone();
        loaded.footprints[0] = classified;
        assert!(disk.holds_content_of(&loaded));

        let mut theirs = disk;
        theirs.footprints[0].description = "theirs".into();
        assert!(!theirs.holds_content_of(&loaded));
    }

    /// #4566: an entry the footprints attach is compared, one left behind by
    /// a detach is not: a save drops it.
    #[test]
    fn a_footprint_file_is_compared_with_the_models_it_attaches() {
        let fp = footprint("Y");
        let mut loaded = FootprintFile::from_footprint(fp.clone());
        (loaded.attach_step_model(fp.uuid, "y.step", b"ISO-10303-21;")).expect("attached");
        let text = loaded.to_toml_string().unwrap();
        let disk = FootprintFile::from_bytes(text.as_bytes()).unwrap();
        assert!(disk.holds_content_of(&loaded));

        let mut taken_out = disk.clone();
        taken_out.models = Default::default();
        assert!(!taken_out.holds_content_of(&loaded));

        let mut left_behind = disk;
        left_behind.models.insert_step("z.step", b"another");
        assert!(left_behind.holds_content_of(&loaded));
    }

    /// A grid list whose first grid is named `name`.
    fn grids(name: &str) -> Vec<crate::primitive::FpGrid> {
        let base = crate::primitive::FpGrid::base();
        let mut named = base.clone();
        named.name = name.into();
        vec![named, base]
    }

    /// #4576: the snap grids are merged three ways, as one item.
    #[test]
    fn snap_grids_are_merged_like_a_footprint() {
        let baseline = FootprintFile::from_footprint(footprint("Y"));
        let with_grids = |name: &str| FootprintFile {
            grids: grids(name),
            ..baseline.clone()
        };
        let (ours, theirs) = (with_grids("ours"), with_grids("theirs"));
        let id = baseline.file_uuid;
        for (editor, disk, kept, changed, overwritten) in [
            (&ours, &baseline, &ours, vec![id], vec![]),
            (&baseline, &theirs, &theirs, vec![], vec![]),
            (&ours, &theirs, &ours, vec![id], vec![id]),
            (&ours, &ours, &ours, vec![id], vec![]),
        ] {
            let (merged, merge) = editor
                .merge_into(&baseline, disk.clone(), Utc::now())
                .unwrap();
            assert_eq!(merged.grids, kept.grids);
            assert_eq!((merge.changed, merge.overwritten), (changed, overwritten));
        }
        assert!(ours.is_changed_since(&baseline));
        assert!(!baseline.is_changed_since(&baseline));
    }

    /// A model embedded for an attachment the file already has changes no
    /// footprint, and is written all the same.
    #[test]
    fn a_model_embedded_alone_is_a_change() {
        let fp = footprint("Y");
        let mut editor = FootprintFile::from_footprint(fp.clone());
        (editor.attach_step_model(fp.uuid, "y.step", b"ISO-10303-21;")).expect("attached");
        let mut baseline = editor.clone();
        baseline.models = Default::default();
        assert!(editor.changed_since(&baseline).is_empty());

        let (merged, merge) = editor
            .merge_into(&baseline, baseline.clone(), Utc::now())
            .unwrap();

        assert_eq!(merge.changed, [editor.file_uuid]);
        assert!(merged.embeds_models_of(&editor));
    }

    #[test]
    fn edits_to_different_symbols_from_two_editors_both_survive() {
        let (a, b) = (symbol("A"), symbol("B"));
        let baseline = container(vec![a.clone(), b.clone()]);

        let mut first = baseline.clone();
        first.symbols[0].description = "first".into();
        let mut second = baseline.clone();
        second.symbols[1].description = "second".into();

        let (disk, _) = first
            .merge_into(&baseline, baseline.clone(), Utc::now())
            .unwrap();
        let (disk, merge) = second.merge_into(&baseline, disk, Utc::now()).unwrap();

        assert_eq!(disk.symbols[0].description, "first");
        assert_eq!(disk.symbols[1].description, "second");
        assert_eq!(merge.changed, [b.uuid]);
        assert!(merge.overwritten.is_empty());
    }

    #[test]
    fn an_unchanged_editor_copy_changes_nothing_on_disk() {
        let baseline = container(vec![symbol("A")]);
        let mut disk = baseline.clone();
        disk.symbols[0].description = "elsewhere".into();

        let (merged, merge) = baseline
            .merge_into(&baseline, disk.clone(), Utc::now())
            .unwrap();

        assert!(merge.is_empty());
        assert_eq!(merged, disk);
    }

    #[test]
    fn the_same_symbol_changed_on_both_sides_is_reported_and_the_editor_wins() {
        let a = symbol("A");
        let baseline = container(vec![a.clone()]);
        let mut disk = baseline.clone();
        disk.symbols[0].description = "elsewhere".into();
        let mut editor = baseline.clone();
        editor.symbols[0].description = "here".into();

        let (merged, merge) = editor.merge_into(&baseline, disk, Utc::now()).unwrap();

        assert_eq!(merged.symbols[0].description, "here");
        assert_eq!(merge.overwritten, [a.uuid]);
    }

    #[test]
    fn added_and_removed_symbols_are_applied_and_others_added_elsewhere_kept() {
        let (a, b, c, d) = (symbol("A"), symbol("B"), symbol("C"), symbol("D"));
        let baseline = container(vec![a.clone(), b.clone()]);
        let mut disk = baseline.clone();
        disk.symbols.push(c.clone());
        let editor = container(vec![a.clone(), d.clone()]);

        let (merged, merge) = editor.merge_into(&baseline, disk, Utc::now()).unwrap();

        let names: Vec<&str> = merged.symbols.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["A", "C", "D"]);
        assert_eq!(merge.changed, [d.uuid, b.uuid]);
        assert!(merge.overwritten.is_empty());
    }

    #[test]
    fn a_container_with_a_duplicated_uuid_is_not_merged() {
        let a = symbol("A");
        let baseline = container(vec![a.clone(), a.clone()]);
        let mut editor = baseline.clone();
        editor.symbols[1].description = "second copy".into();

        assert_eq!(
            editor.merge_into(&baseline, baseline.clone(), Utc::now()),
            Err(DuplicatedUuid::InEditorCopy)
        );

        // #904 review: a duplicate only on disk was added by another
        // writer since; the save is refused rather than overwriting it.
        let single = container(vec![a.clone()]);
        let mut disk = container(vec![a.clone(), symbol("B")]);
        disk.symbols[1].uuid = a.uuid;
        assert_eq!(
            single.merge_into(&single, disk, Utc::now()),
            Err(DuplicatedUuid::OnDisk)
        );
    }

    fn footprint(name: &str) -> Footprint {
        Footprint::empty(name)
    }

    /// #902 review: a footprint repaired on load but never edited must not
    /// replace another window's later save of it.
    #[test]
    fn a_footprint_only_repaired_on_load_keeps_another_windows_save() {
        let (y, z) = (footprint("Y"), footprint("Z"));
        let mut loaded = FootprintFile::from_footprint(y.clone());
        loaded.footprints.push(z.clone());
        loaded.footprints[0]
            .load_repairs
            .push(crate::primitive::LoadRepair::DanglingRemoved(1));
        let mut editor = loaded.clone();
        editor.footprints[0].load_repairs.clear();
        editor.footprints[1].description = "edited here".into();
        let mut disk = loaded.clone();
        disk.footprints[0].description = "saved elsewhere".into();

        let (merged, merge) = editor.merge_into(&loaded, disk, Utc::now()).unwrap();

        assert_eq!(merged.footprints[0].description, "saved elsewhere");
        assert_eq!(merged.footprints[1].description, "edited here");
        assert_eq!(merge.changed, [z.uuid]);
    }

    /// While the disk still holds the repaired version, the repair is saved.
    #[test]
    fn a_footprint_repaired_on_load_is_written_while_the_disk_is_unchanged() {
        let y = footprint("Y");
        let mut loaded = FootprintFile::from_footprint(y.clone());
        loaded.footprints[0]
            .load_repairs
            .push(crate::primitive::LoadRepair::DanglingRemoved(1));
        let mut editor = loaded.clone();
        editor.footprints[0].load_repairs.clear();

        let (_, merge) = editor
            .merge_into(&loaded, loaded.clone(), Utc::now())
            .unwrap();

        assert_eq!(merge.changed, [y.uuid]);
    }

    /// A footprint as an older build saved it (silk unmarked), and as this
    /// build's editor holds it after classifying that silk on open (#1718).
    fn unmarked_and_classified() -> (Footprint, Footprint) {
        use crate::primitive::footprint::{FpGraphic, FpGraphicKind};
        let mut disk = footprint("X");
        disk.silk_f.push(FpGraphic::drawn(
            FpGraphicKind::Line {
                from: [0.0, 0.0],
                to: [1.0, 0.0],
            },
            0.12,
            false,
        ));
        let mut classified = disk.clone();
        classified.silk_f[0].sketch_entity = Some(signex_sketch::id::SketchEntityId::new());
        (disk, classified)
    }

    #[test]
    fn editing_a_classified_footprint_does_not_report_an_overwrite() {
        let (on_disk, classified) = unmarked_and_classified();
        let disk = FootprintFile::from_footprint(on_disk);
        let mut loaded = disk.clone();
        loaded.footprints[0] = classified;
        let mut editor = loaded.clone();
        editor.footprints[0].description = "edited".into();

        let (merged, merge) = editor.merge_into(&loaded, disk, Utc::now()).unwrap();

        assert!(merge.overwritten.is_empty(), "{merge:?}");
        assert_eq!(merged.footprints[0], editor.footprints[0]);
    }

    #[test]
    fn a_real_change_on_disk_is_still_reported_beside_classified_markers() {
        let (mut on_disk, classified) = unmarked_and_classified();
        let uuid = on_disk.uuid;
        let loaded_disk = FootprintFile::from_footprint(on_disk.clone());
        let mut loaded = loaded_disk;
        loaded.footprints[0] = classified;
        // Another window changed X's content after this editor loaded it.
        on_disk.description = "changed elsewhere".into();
        let disk = FootprintFile::from_footprint(on_disk);
        let mut editor = loaded.clone();
        editor.footprints[0].description = "edited here".into();

        let (_, merge) = editor.merge_into(&loaded, disk, Utc::now()).unwrap();

        assert_eq!(merge.overwritten, [uuid], "{merge:?}");
    }

    #[test]
    fn a_repair_of_a_classified_footprint_is_still_written() {
        let (mut on_disk, mut classified) = unmarked_and_classified();
        let repair = crate::primitive::LoadRepair::DanglingRemoved(1);
        on_disk.load_repairs.push(repair.clone());
        classified.load_repairs.push(repair);
        let uuid = on_disk.uuid;
        let disk = FootprintFile::from_footprint(on_disk);
        let mut loaded = disk.clone();
        loaded.footprints[0] = classified;
        let mut editor = loaded.clone();
        editor.footprints[0].load_repairs.clear();

        let (_, merge) = editor.merge_into(&loaded, disk, Utc::now()).unwrap();

        assert_eq!(merge.changed, [uuid]);
        assert!(merge.overwritten.is_empty());
    }
}
