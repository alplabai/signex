//! Modules (#3666): which parts belong together on the sheet, stored in the
//! project's top-level `layout` key. Ownership only: a module names its
//! parts by designator and, optionally, the core part the others serve.
//!
//! A top-level key, skipped when empty, so a project without modules saves
//! as before and a build that does not know the key keeps it in `unknown`;
//! no format token changes. A module set that breaks ownership (a part in
//! two modules, a core that is not a member, two modules with one id) is
//! kept as written and not applied, like any other unreadable section.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use thiserror::Error;

use super::{ProjectData, UnknownJson};

/// The `.snxprj` key of the project's modules.
pub(crate) const LAYOUT_KEY: &str = "layout";

/// The project's `layout` key.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectLayout {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<Module>,
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// A group of parts that belong together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Module {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// The designator of the part the others serve; one of `members`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<String>,
    /// Designators of the module's parts. A part belongs to one module.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// Why a module set cannot be held.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LayoutProblem {
    #[error("two modules have the id {id}")]
    DuplicateId { id: String },
    #[error("{refdes} is a member of both module {first} and module {second}")]
    SharedMember {
        refdes: String,
        first: String,
        second: String,
    },
    #[error("{refdes} is listed twice in module {id}")]
    RepeatedMember { refdes: String, id: String },
    #[error("module {id} names core {core}, which is not one of its members")]
    CoreNotMember { id: String, core: String },
}

impl ProjectLayout {
    /// No module and no foreign keys.
    pub fn is_empty(&self) -> bool {
        self.modules.is_empty() && self.unknown.is_empty()
    }

    /// `None`, or a layout that holds nothing: not written.
    pub fn is_absent(layout: &Option<Self>) -> bool {
        layout.as_ref().is_none_or(Self::is_empty)
    }

    /// Unique ids, each part in at most one module, each core a member.
    pub fn check(&self) -> Result<(), LayoutProblem> {
        let mut ids = BTreeSet::new();
        let mut owner: BTreeMap<&str, &str> = BTreeMap::new();
        for module in &self.modules {
            if !ids.insert(module.id.as_str()) {
                return Err(LayoutProblem::DuplicateId {
                    id: module.id.clone(),
                });
            }
            for refdes in &module.members {
                if let Some(first) = owner.insert(refdes.as_str(), module.id.as_str()) {
                    return Err(if first == module.id {
                        LayoutProblem::RepeatedMember {
                            refdes: refdes.clone(),
                            id: module.id.clone(),
                        }
                    } else {
                        LayoutProblem::SharedMember {
                            refdes: refdes.clone(),
                            first: first.to_string(),
                            second: module.id.clone(),
                        }
                    });
                }
            }
            if let Some(core) = module.core.as_ref()
                && !module.members.contains(core)
            {
                return Err(LayoutProblem::CoreNotMember {
                    id: module.id.clone(),
                    core: core.clone(),
                });
            }
        }
        Ok(())
    }
}

impl ProjectData {
    /// The file has a `layout` key this build could not read: kept verbatim
    /// for re-save, not applied.
    pub fn has_unreadable_layout(&self) -> bool {
        self.layout.is_none() && self.unknown.get(LAYOUT_KEY).is_some()
    }
}

/// Take the `layout` key out of a project's JSON before the rest is read.
pub(super) fn remove_layout(value: &mut Value) -> Option<Value> {
    value.as_object_mut()?.remove(LAYOUT_KEY)
}

/// Read the file's `layout` value, or keep it for the next save when it is
/// not a module set this build can hold; the project opens either way.
pub(super) fn take_layout(data: &mut ProjectData, raw: Option<Value>) {
    let Some(raw) = raw else { return };
    let read = serde_json::from_value::<ProjectLayout>(raw.clone())
        .map_err(|error| error.to_string())
        .and_then(|layout| layout.check().map(|()| layout).map_err(|p| p.to_string()));
    match read {
        Ok(layout) => data.layout = Some(layout),
        Err(problem) => {
            tracing::warn!(
                target: "signex::project",
                "The project's modules could not be read ({problem}); they are kept as written."
            );
            data.unknown.insert(LAYOUT_KEY.into(), raw);
        }
    }
}

/// Modules held in this session replace a `layout` kept unread from the
/// file; serde would otherwise let the kept copy win.
pub(super) fn stamp_layout(
    stamped: &mut Map<String, Value>,
    data: &ProjectData,
) -> Result<(), serde_json::Error> {
    if let Some(layout) = data.layout.as_ref().filter(|layout| !layout.is_empty()) {
        stamped.insert(LAYOUT_KEY.into(), serde_json::to_value(layout)?);
    }
    Ok(())
}
