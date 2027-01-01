//! Project settings whose stored value this build cannot read (#4210, Caner
//! 2026-12-22). The project opens with the setting's default, the app names
//! the value in Messages, and a save writes it back unchanged until the
//! setting is changed. Rules: `docs/PROJECT_SETUP.md`, "Settings this
//! version cannot read".

use serde_json::{Map, Value};

use super::{FabOutputKinds, ProjectData, ProjectRules};

/// A setting a stored value can be unread for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnreadSetting {
    /// `fab_outputs`: the defaults are in use.
    FabOutputs,
    /// `router_tool_diameter`: no router tool diameter is in use.
    RouterToolDiameter,
    /// `rules.min_slot`: no min slot is in use.
    MinSlot,
    /// `board_coordinate_limit_mm` (#4227): the default limit is in use.
    BoardCoordinateLimit,
}

impl UnreadSetting {
    /// Every setting, in the order Messages names them.
    pub const ALL: [Self; 4] = [
        Self::FabOutputs,
        Self::RouterToolDiameter,
        Self::MinSlot,
        Self::BoardCoordinateLimit,
    ];

    /// Its place in the `.snxprj`, as Messages names it.
    pub fn key_path(self) -> &'static str {
        match self {
            Self::FabOutputs => "fab_outputs",
            Self::RouterToolDiameter => "router_tool_diameter",
            Self::MinSlot => "rules.min_slot",
            Self::BoardCoordinateLimit => super::BOARD_COORDINATE_LIMIT_KEY,
        }
    }

    /// Its key in the object that holds it.
    fn key(self) -> &'static str {
        match self {
            Self::FabOutputs => "fab_outputs",
            Self::RouterToolDiameter => "router_tool_diameter",
            Self::MinSlot => "min_slot",
            Self::BoardCoordinateLimit => super::BOARD_COORDINATE_LIMIT_KEY,
        }
    }
}

/// A stored value this build could not read, kept exactly as it was read.
/// Nothing reads it; a save writes it back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadValue(Value);

impl UnreadValue {
    /// Keep `value` as it was read.
    pub(super) fn of(value: Value) -> Self {
        Self(value)
    }

    /// The value as the file holds it.
    pub fn raw(&self) -> &Value {
        &self.0
    }

    /// The value as compact JSON, for Messages.
    pub fn text(&self) -> String {
        self.0.to_string()
    }
}

/// The stored values of the settings, taken from the file before it is
/// read; `null` is no value.
pub(super) struct StoredValues {
    fab_outputs: Option<Value>,
    router_tool_diameter: Option<Value>,
    min_slot: Option<Value>,
}

/// Take the stored values from the `.snxprj` object `value`.
pub(super) fn stored_values(value: &Value) -> StoredValues {
    let present = |value: Option<&Value>| value.filter(|v| !v.is_null()).cloned();
    let rules = value.get("rules");
    StoredValues {
        fab_outputs: present(value.get(UnreadSetting::FabOutputs.key())),
        router_tool_diameter: present(value.get(UnreadSetting::RouterToolDiameter.key())),
        min_slot: present(rules.and_then(|r| r.get(UnreadSetting::MinSlot.key()))),
    }
}

/// Keep every stored value the read left absent: it could not be read. A
/// `rules` section kept whole (newer schema) keeps its min slot already.
pub(super) fn keep_unread(data: &mut ProjectData, stored: StoredValues) {
    if data.fab_outputs.is_none() {
        let value = stored.fab_outputs.map(UnreadValue);
        data.unknown.set_unread(UnreadSetting::FabOutputs, value);
    }
    if data.router_tool_diameter.is_none() {
        let value = stored.router_tool_diameter.map(UnreadValue);
        data.unknown
            .set_unread(UnreadSetting::RouterToolDiameter, value);
    }
    super::board_limit::keep_unusable_limit(data);
    if let Some(rules) = data.rules.as_mut().filter(|r| r.min_slot.is_none()) {
        let value = stored.min_slot.map(UnreadValue);
        rules.unknown.set_unread(UnreadSetting::MinSlot, value);
    }
}

/// Write the project's unread values back beside the fields `stamped` holds.
pub(super) fn stamp_project(stamped: &mut Map<String, Value>, data: &ProjectData) {
    let top_level = [
        UnreadSetting::FabOutputs,
        UnreadSetting::RouterToolDiameter,
        UnreadSetting::BoardCoordinateLimit,
    ];
    for setting in top_level {
        if let Some(value) = data.unknown.unread(setting) {
            stamped
                .entry(setting.key())
                .or_insert_with(|| value.0.clone());
        }
    }
}

/// Write the section's unread min slot back into its written `value`.
pub(super) fn stamp_rules(value: &mut Value, rules: &ProjectRules) {
    if let (Some(kept), Value::Object(fields)) = (rules.unread_min_slot(), value) {
        fields
            .entry(UnreadSetting::MinSlot.key())
            .or_insert_with(|| kept.0.clone());
    }
}

impl ProjectData {
    /// The stored value of `setting` this build could not read, when it has
    /// one: the default is in use and a save writes the value back.
    pub fn unread(&self, setting: UnreadSetting) -> Option<&UnreadValue> {
        match setting {
            UnreadSetting::MinSlot => self.rules.as_ref()?.unread_min_slot(),
            _ => self.unknown.unread(setting),
        }
    }

    /// Every setting whose stored value could not be read, with that value.
    pub fn unread_settings(&self) -> Vec<(UnreadSetting, &UnreadValue)> {
        UnreadSetting::ALL
            .into_iter()
            .filter_map(|setting| Some((setting, self.unread(setting)?)))
            .collect()
    }

    /// Store the Fabrication Outputs kinds; this replaces an unread value.
    pub fn set_fab_outputs(&mut self, kinds: Option<FabOutputKinds>) {
        self.restore_fab_outputs(kinds, None);
    }

    /// Put back the kinds and the unread value an undo step holds.
    pub fn restore_fab_outputs(
        &mut self,
        kinds: Option<FabOutputKinds>,
        unread: Option<UnreadValue>,
    ) {
        self.fab_outputs = kinds;
        self.unknown.set_unread(UnreadSetting::FabOutputs, unread);
    }
}

impl ProjectRules {
    /// The stored min slot this build could not read, when it has one.
    pub fn unread_min_slot(&self) -> Option<&UnreadValue> {
        self.unknown.unread(UnreadSetting::MinSlot)
    }
}

#[cfg(test)]
#[path = "unread_tests.rs"]
mod tests;
