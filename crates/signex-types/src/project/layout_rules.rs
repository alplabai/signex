//! Layout rules of the project's `rules` section (#3666): how each net is
//! drawn on the sheet, and the spacing and keepouts of each kind of sheet.
//!
//! Stored as `rules.layout`. While it holds anything the section is written
//! at [`RULES_SCHEMA_V3`], so a build that reads rules up to schema 2 keeps
//! the whole section verbatim and unapplied (#1180) instead of dropping it.
//! A value the rules cannot hold (a keepout without area, a spacing that is
//! not above 0) makes the section unreadable the same way. Format:
//! `docs/architecture/snxprj-format.md`, "Project-scoped rules".

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

use super::UnknownJson;

/// The schema of a section that holds layout rules. Content-driven:
/// [`super::ProjectRules::written_schema`].
pub const RULES_SCHEMA_V3: u32 = 3;

/// How a net is expected to reach its pins on the sheet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NetPolicy {
    /// Not checked.
    #[default]
    None,
    /// Drawn wires.
    Direct,
    /// Net labels.
    Label,
    /// Power ports.
    Power,
    /// Sheet ports.
    Port,
}

impl NetPolicy {
    /// The default: the net is not checked.
    pub fn is_unchecked(&self) -> bool {
        *self == Self::None
    }
}

/// The project's net drawing policies: one for every net, overridden by a
/// net class and then by the net itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NetPolicies {
    #[serde(default, skip_serializing_if = "NetPolicy::is_unchecked")]
    pub default: NetPolicy,
    /// Net class name -> policy.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub classes: BTreeMap<String, NetPolicy>,
    /// Net name -> policy.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub nets: BTreeMap<String, NetPolicy>,
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

impl NetPolicies {
    /// No policy set and no foreign keys.
    pub fn is_empty(&self) -> bool {
        self.default.is_unchecked()
            && self.classes.is_empty()
            && self.nets.is_empty()
            && self.unknown.is_empty()
    }

    /// The policy of net `net` in class `class`: the net's own, else its
    /// class's, else the default.
    pub fn policy_for(&self, net: &str, class: Option<&str>) -> NetPolicy {
        self.nets
            .get(net)
            .or_else(|| class.and_then(|class| self.classes.get(class)))
            .copied()
            .unwrap_or(self.default)
    }
}

/// Which sheets a [`SheetRule`] applies to. Written as
/// `{"template": "<name>"}`, `{"size": "<size>"}` or `"other"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SheetRuleScope {
    /// Sheets drawn on the named sheet template.
    Template(String),
    /// Sheets of the named size (`A4`, ...).
    Size(String),
    /// Every other sheet.
    Other,
}

/// The spacing and keepouts of one kind of sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetRule {
    pub applies: SheetRuleScope,
    /// The least gap between two part bodies, in mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_spacing_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keepouts: Vec<Keepout>,
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// An area of the sheet no part may cover. Millimetres from the top-left
/// corner of the frame's inner border, y down.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keepout {
    #[serde(default)]
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// The `layout` block of the `rules` section.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LayoutRules {
    #[serde(default, skip_serializing_if = "NetPolicies::is_empty")]
    pub net_policies: NetPolicies,
    /// Sheet rules; the first that matches a sheet at the best level wins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sheet: Vec<SheetRule>,
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// Why a layout rule value cannot be held. Names the field as a path under
/// `rules.layout`.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum LayoutRuleProblem {
    #[error("rules.layout.{field} must be a finite number, not {value}")]
    NotFinite { field: String, value: f64 },
    #[error("rules.layout.{field} must be a finite number above 0, not {value}")]
    NotPositive { field: String, value: f64 },
}

impl LayoutRules {
    /// No policy, no sheet rule and no foreign keys.
    pub fn is_empty(&self) -> bool {
        self.net_policies.is_empty() && self.sheet.is_empty() && self.unknown.is_empty()
    }

    /// `None`, or a block that holds nothing: not written.
    pub fn is_absent(rules: &Option<Self>) -> bool {
        rules.as_ref().is_none_or(Self::is_empty)
    }

    /// See [`NetPolicies::policy_for`].
    pub fn policy_for(&self, net: &str, class: Option<&str>) -> NetPolicy {
        self.net_policies.policy_for(net, class)
    }

    /// The rule of a sheet drawn on `template` at `size`: the template's,
    /// else the size's, else the `other` rule.
    pub fn sheet_rule_for(&self, template: Option<&str>, size: &str) -> Option<&SheetRule> {
        let first = |wanted: &dyn Fn(&SheetRuleScope) -> bool| {
            self.sheet.iter().find(|rule| wanted(&rule.applies))
        };
        template
            .and_then(|name| first(&|s| matches!(s, SheetRuleScope::Template(t) if t == name)))
            .or_else(|| first(&|s| matches!(s, SheetRuleScope::Size(z) if z == size)))
            .or_else(|| first(&|s| *s == SheetRuleScope::Other))
    }

    /// Every coordinate finite, every keepout with an area, every spacing
    /// above 0.
    pub fn check(&self) -> Result<(), LayoutRuleProblem> {
        for (i, rule) in self.sheet.iter().enumerate() {
            if let Some(mm) = rule.min_spacing_mm {
                positive(format!("sheet[{i}].min_spacing_mm"), mm)?;
            }
            for (k, keepout) in rule.keepouts.iter().enumerate() {
                let field = |name: &str| format!("sheet[{i}].keepouts[{k}].{name}");
                finite(field("x"), keepout.x)?;
                finite(field("y"), keepout.y)?;
                positive(field("w"), keepout.w)?;
                positive(field("h"), keepout.h)?;
            }
        }
        Ok(())
    }
}

fn finite(field: String, value: f64) -> Result<(), LayoutRuleProblem> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(LayoutRuleProblem::NotFinite { field, value })
    }
}

fn positive(field: String, value: f64) -> Result<(), LayoutRuleProblem> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(LayoutRuleProblem::NotPositive { field, value })
    }
}

/// Reads `rules.layout`, refusing a value [`LayoutRules::check`] refuses, so
/// the section is kept unread (#1180) rather than applied.
pub(super) fn checked_layout_rules<'de, D>(deserializer: D) -> Result<Option<LayoutRules>, D::Error>
where
    D: Deserializer<'de>,
{
    let rules = Option::<LayoutRules>::deserialize(deserializer)?;
    if let Some(rules) = &rules {
        rules.check().map_err(serde::de::Error::custom)?;
    }
    Ok(rules)
}
