//! Annotation settings stored in a `.snxprj` (#1232): which designator
//! standard decides the reference letters of newly placed parts.
//!
//! A top-level `annotation` key, deliberately not under `rules`: a present
//! `rules` section means "this project stores its ERC rules".

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{AnnotateUndo, ProjectData, UnknownJson};
use crate::designator::{
    DesignatorStandard, NumberingScheme, SheetPrefixProblem, normalize_sheet_prefix,
};

/// The `.snxprj` key of the annotation settings.
pub(super) const ANNOTATION_KEY: &str = "annotation";

/// Per-project annotation settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AnnotationSettings {
    /// Absent = the library symbol's own designator letter decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub designator_standard: Option<DesignatorStandard>,
    /// How many undo steps one annotate run is (#1692). Absent = this
    /// machine's Preferences value decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotate_undo: Option<AnnotateUndo>,
    /// How Annotate numbers new designators (#1292). Absent = continuous;
    /// the continuous scheme is never written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbering: Option<NumberingScheme>,
    /// The custom prefix of each sheet file (#3458), by its path from the
    /// project folder with `/`. Read by the sheet prefix scheme only, and
    /// kept while another scheme is picked.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sheet_prefixes: BTreeMap<String, String>,
    /// Keys a newer build wrote inside the section; kept for re-save.
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

impl AnnotationSettings {
    /// Nothing chosen and nothing kept: the section is dropped on save.
    pub fn is_empty(&self) -> bool {
        self.designator_standard.is_none()
            && self.annotate_undo.is_none()
            && self.numbering.is_none()
            && self.sheet_prefixes.is_empty()
            && self.unknown.is_empty()
    }
}

/// A project's annotation state taken for undo: the readable settings and
/// any unreadable section kept verbatim. Opaque; compare or restore only.
#[derive(Debug, Clone, PartialEq)]
pub struct AnnotationState(Option<AnnotationSettings>, Option<Value>);

/// Interpret an `annotation` section, or keep it verbatim for re-save when
/// this build cannot: an unknown standard string, or a value of another
/// shape. The project opens either way; the section is just not applied.
pub(super) fn take_annotation(data: &mut ProjectData, raw: Value) {
    match serde_json::from_value::<AnnotationSettings>(raw.clone()) {
        // `{}` and `{"designator_standard": null}` say nothing: load as None
        // so a re-save omits the section.
        Ok(settings) if settings == AnnotationSettings::default() => {}
        Ok(settings) => data.annotation = Some(settings),
        Err(err) => {
            tracing::warn!(
                target: "signex::project",
                "The project's annotation settings are not readable by this version of Signex \
                 ({err}); they are kept unchanged and not applied."
            );
            data.unknown.insert(ANNOTATION_KEY.into(), raw);
        }
    }
}

impl ProjectData {
    /// The project's designator standard; `None` for the library default.
    pub fn designator_standard(&self) -> Option<DesignatorStandard> {
        self.annotation.as_ref()?.designator_standard
    }

    /// The file has an `annotation` section this build could not interpret:
    /// kept verbatim for re-save, not applied.
    pub fn has_unreadable_annotation(&self) -> bool {
        self.annotation.is_none() && self.unknown.get(ANNOTATION_KEY).is_some()
    }

    /// The annotation state as one value: the readable settings and any
    /// unreadable section kept verbatim. For undo snapshots.
    pub fn annotation_state(&self) -> AnnotationState {
        AnnotationState(
            self.annotation.clone(),
            self.unknown.get(ANNOTATION_KEY).cloned(),
        )
    }

    /// Put back a value taken with [`Self::annotation_state`], byte for byte.
    pub fn restore_annotation_state(&mut self, state: AnnotationState) {
        self.annotation = state.0;
        match state.1 {
            Some(raw) => {
                self.unknown.insert(ANNOTATION_KEY.into(), raw);
            }
            None => {
                self.unknown.remove(ANNOTATION_KEY);
            }
        }
    }

    /// Set (or, with `None`, remove) the designator standard. An unreadable
    /// section kept from a newer build is replaced by the explicit choice.
    /// Settings left empty are dropped, so clearing the choice on a project
    /// that never had one saves byte-identical to before.
    pub fn set_designator_standard(&mut self, standard: Option<DesignatorStandard>) {
        self.edit_annotation(|settings| settings.designator_standard = standard);
    }

    /// The project's own annotate undo choice; `None` follows Preferences.
    pub fn annotate_undo(&self) -> Option<AnnotateUndo> {
        self.annotation.as_ref()?.annotate_undo
    }

    /// Set (or, with `None`, remove) the annotate undo choice (#1692), on
    /// the same terms as [`Self::set_designator_standard`].
    pub fn set_annotate_undo(&mut self, choice: Option<AnnotateUndo>) {
        self.edit_annotation(|settings| settings.annotate_undo = choice);
    }

    /// How Annotate numbers this project's new designators (#1292).
    pub fn annotate_numbering(&self) -> NumberingScheme {
        self.annotation
            .as_ref()
            .and_then(|settings| settings.numbering)
            .unwrap_or_default()
    }

    /// Set the numbering scheme, on the same terms as
    /// [`Self::set_designator_standard`]. Continuous is the default and is
    /// stored as no key, so choosing it on a project that never had another
    /// saves byte-identical to before.
    pub fn set_annotate_numbering(&mut self, scheme: NumberingScheme) {
        let stored = (scheme != NumberingScheme::Continuous).then_some(scheme);
        self.edit_annotation(|settings| settings.numbering = stored);
    }

    /// The custom prefix stored for the sheet file `sheet` (#3458), a path
    /// from the project folder with `/`. `None` when there is none, or when
    /// the stored text is not a prefix (a hand edit): it is kept, not used.
    pub fn sheet_prefix(&self, sheet: &str) -> Option<String> {
        let stored = self.annotation.as_ref()?.sheet_prefixes.get(sheet)?;
        normalize_sheet_prefix(stored)
            .ok()
            .filter(|prefix| !prefix.is_empty())
    }

    /// Every usable stored sheet prefix (#3458), by sheet key; the ones
    /// [`Self::sheet_prefix`] would not use are left out.
    pub fn sheet_prefixes(&self) -> BTreeMap<String, String> {
        let Some(settings) = self.annotation.as_ref() else {
            return BTreeMap::new();
        };
        (settings.sheet_prefixes.keys())
            .filter_map(|sheet| Some((sheet.clone(), self.sheet_prefix(sheet)?)))
            .collect()
    }

    /// Set the sheet file's custom prefix from what was typed; an empty one
    /// removes it. A refused prefix changes nothing. Settings left empty are
    /// dropped, as [`Self::set_designator_standard`] drops them.
    pub fn set_sheet_prefix(&mut self, sheet: &str, typed: &str) -> Result<(), SheetPrefixProblem> {
        let prefix = normalize_sheet_prefix(typed)?;
        self.edit_annotation(|settings| {
            if prefix.is_empty() {
                settings.sheet_prefixes.remove(sheet);
            } else {
                settings.sheet_prefixes.insert(sheet.to_owned(), prefix);
            }
        });
        Ok(())
    }

    /// The project numbers by sheet prefix or stores a sheet prefix, used or
    /// not (#3458): what writes `snxprj/1.6` (Caner, 2026-12-02).
    pub fn holds_sheet_prefix_numbering(&self) -> bool {
        self.annotation.as_ref().is_some_and(|settings| {
            settings.numbering == Some(NumberingScheme::SheetPrefix)
                || !settings.sheet_prefixes.is_empty()
        })
    }

    /// Move the prefix stored for the sheet file `from` to `to`, both keys
    /// from the project folder, when the sheet is renamed or moved. `false`
    /// when `from` has none. A prefix already stored for `to` is replaced:
    /// the file now at `to` is the renamed sheet.
    pub fn rename_sheet_prefix(&mut self, from: &str, to: &str) -> bool {
        let Some(settings) = self.annotation.as_mut() else {
            return false;
        };
        let Some(prefix) = settings.sheet_prefixes.remove(from) else {
            return false;
        };
        settings.sheet_prefixes.insert(to.to_owned(), prefix);
        true
    }

    /// Edit the settings; an unreadable section is replaced and empty
    /// settings are dropped.
    fn edit_annotation(&mut self, edit: impl FnOnce(&mut AnnotationSettings)) {
        self.unknown.remove(ANNOTATION_KEY);
        let mut settings = self.annotation.take().unwrap_or_default();
        edit(&mut settings);
        self.annotation = (!settings.is_empty()).then_some(settings);
    }
}

#[cfg(test)]
mod tests;
