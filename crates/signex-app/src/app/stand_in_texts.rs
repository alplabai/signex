//! The texts of each shown sheet drawn in a stand-in font (#3401), worked
//! out in `update` when the sheet, the open projects' fonts or the
//! installed-font scan changes, and read by the canvas marks in `view`
//! (#3739), so a view does not walk every text of the sheet.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use uuid::Uuid;

use crate::app::Signex;
use crate::fonts::project_fonts::ProjectFamilies;

/// What a sheet's texts were worked out from: the engine's revision, the
/// open projects' families and whether the installed-font scan had landed.
#[derive(Debug, Clone)]
struct Inputs {
    revision: u64,
    project: Arc<ProjectFamilies>,
    scanned: bool,
}

impl Inputs {
    fn same_as(&self, other: &Inputs) -> bool {
        self.revision == other.revision
            && self.scanned == other.scanned
            && (Arc::ptr_eq(&self.project, &other.project) || self.project == other.project)
    }
}

/// One text drawn in a stand-in: what selecting it selects, and the family
/// it asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StandInText {
    pub item: Uuid,
    pub family: String,
}

#[derive(Debug, Clone)]
struct SheetTexts {
    inputs: Inputs,
    texts: Vec<StandInText>,
}

/// The stand-in texts of each shown sheet, by path.
#[derive(Debug, Clone, Default)]
pub struct StandInTexts {
    by_path: HashMap<PathBuf, SheetTexts>,
}

#[cfg(test)]
thread_local! {
    /// Test probe: how many times this thread walked a sheet's texts for
    /// the ones drawn in a stand-in.
    pub(crate) static STAND_IN_WALKS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

impl Signex {
    /// The inputs the stand-in texts of the sheet at `path` follow; `None`
    /// when it is not open.
    fn stand_in_inputs(&self, path: &Path) -> Option<Inputs> {
        let engine = self.document_state.engines.get(path)?;
        Some(Inputs {
            revision: engine.revision(),
            project: crate::fonts::project_fonts::current(),
            scanned: crate::fonts::catalog::installed().is_some(),
        })
    }

    /// Walk the sheet at `path` for its texts drawn in a stand-in. None
    /// before the installed-font scan has landed, as nothing can be called
    /// missing then.
    fn walk_stand_in_texts(&self, path: &Path, project: &ProjectFamilies) -> Vec<StandInText> {
        #[cfg(test)]
        STAND_IN_WALKS.with(|n| n.set(n.get() + 1));
        let Some(catalog) = crate::fonts::catalog::installed() else {
            return Vec::new();
        };
        let Some(engine) = self.document_state.engines.get(path) else {
            return Vec::new();
        };
        crate::fonts::document_report::substituted_texts(engine.document(), catalog, project)
            .into_iter()
            .map(|text| StandInText {
                item: text.item.uuid,
                family: text.family.to_string(),
            })
            .collect()
    }

    /// Work out again the stand-in texts of every shown sheet whose inputs
    /// changed; those of sheets no longer open are dropped.
    pub(crate) fn refresh_stand_in_texts(&mut self) {
        let engines = &self.document_state.engines;
        (self.document_view.stand_in_texts.by_path).retain(|path, _| engines.contains_key(path));
        for path in self.shown_sheet_paths() {
            let Some(inputs) = self.stand_in_inputs(&path) else {
                continue;
            };
            let held = self.document_view.stand_in_texts.by_path.get(&path);
            if held.is_some_and(|held| held.inputs.same_as(&inputs)) {
                continue;
            }
            let texts = self.walk_stand_in_texts(&path, &inputs.project);
            (self.document_view.stand_in_texts.by_path).insert(path, SheetTexts { inputs, texts });
        }
    }

    /// The texts of the sheet at `path` drawn in a stand-in: those worked
    /// out in `update` while still current, else walked for this one read.
    pub(crate) fn stand_in_texts(&self, path: &Path) -> Cow<'_, [StandInText]> {
        let Some(inputs) = self.stand_in_inputs(path) else {
            return Cow::Borrowed(&[]);
        };
        match self.document_view.stand_in_texts.by_path.get(path) {
            Some(held) if held.inputs.same_as(&inputs) => Cow::Borrowed(&held.texts),
            _ => Cow::Owned(self.walk_stand_in_texts(path, &inputs.project)),
        }
    }
}
