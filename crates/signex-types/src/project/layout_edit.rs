//! Edits of the layout rules (#3666): a net drawing policy, a sheet rule's
//! least spacing and its keepouts, each checked here so an edit never leaves
//! a block [`LayoutRules::check`] refuses. Module edits are in
//! `layout_modules`. The catalog commands and their operands:
//! `docs/CLI.md`, "Schematic layout rules and modules".

use thiserror::Error;

use super::UnknownJson;
use super::layout_rules::{Keepout, LayoutRules, NetPolicy, SheetRule, SheetRuleScope};
use crate::schematic::{SchematicSheet, SheetOrientation, SheetSize};

/// What a net drawing policy is set on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyTarget {
    /// Every net without a policy of its own or of its class.
    Default,
    /// The net class of this name.
    Class(String),
    /// The net of this name.
    Net(String),
}

impl PolicyTarget {
    /// `default`, `class:<name>` or `net:<name>`; `None` for anything else
    /// or an empty name.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text == "default" {
            return Some(Self::Default);
        }
        let (kind, name) = text.split_once(':')?;
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        match kind.trim() {
            "class" => Some(Self::Class(name.to_string())),
            "net" => Some(Self::Net(name.to_string())),
            _ => None,
        }
    }
}

impl NetPolicy {
    /// The policy a word names: `none`, `direct`, `label`, `power` or `port`.
    pub fn from_word(word: &str) -> Option<Self> {
        match word.trim() {
            "none" => Some(Self::None),
            "direct" => Some(Self::Direct),
            "label" => Some(Self::Label),
            "power" => Some(Self::Power),
            "port" => Some(Self::Port),
            _ => None,
        }
    }
}

impl SheetRuleScope {
    /// `template:<id>`, `size:<paper>` or `other`; `None` for anything else
    /// or an empty name.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text == "other" {
            return Some(Self::Other);
        }
        let (kind, name) = text.split_once(':')?;
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        match kind.trim() {
            "template" => Some(Self::Template(name.to_string())),
            "size" => Some(Self::Size(name.to_string())),
            _ => None,
        }
    }

    /// The name a size rule gives `paper_size`: the size's landscape token,
    /// so a portrait sheet of a size has the size's rule.
    pub fn size_token(paper_size: &str) -> String {
        let (size, _) = SheetSize::parse(paper_size);
        size.token(SheetOrientation::Landscape)
    }

    /// The most specific scope `sheet` can have: its template, else its
    /// paper size. A drawn keepout joins this rule.
    pub fn of_sheet(sheet: &SchematicSheet) -> Self {
        match sheet.page_template.as_deref().map(str::trim) {
            Some(id) if !id.is_empty() => Self::Template(id.to_string()),
            _ => Self::Size(Self::size_token(&sheet.paper_size)),
        }
    }

    /// The scope as [`Self::parse`] reads it.
    pub fn operand_text(&self) -> String {
        match self {
            Self::Template(name) => format!("template:{name}"),
            Self::Size(name) => format!("size:{name}"),
            Self::Other => "other".to_string(),
        }
    }
}

/// Why a layout rule or module edit is refused; nothing is changed then.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum LayoutEditProblem {
    #[error("`{operand}` must be a finite number, not {value}")]
    NotFinite { operand: &'static str, value: f64 },
    #[error("`{operand}` must be a finite number above 0, not {value}")]
    NotPositive { operand: &'static str, value: f64 },
    #[error("a keepout needs a name")]
    KeepoutWithoutName,
    #[error("the {scope} sheet rule already has a keepout named {name}")]
    DuplicateKeepout { scope: String, name: String },
    #[error("the {scope} sheet rule has no keepout named {name}")]
    MissingKeepout { scope: String, name: String },
    #[error("the project has no module {id}")]
    UnknownModule { id: String },
    #[error("{core} is not a member of module {id}")]
    CoreNotMember { id: String, core: String },
    #[error("{part} is not a member of module {id}")]
    NotMember { id: String, part: String },
    #[error("a module needs a title")]
    NoTitle,
    #[error("`members` names no part")]
    NoMembers,
}

impl LayoutRules {
    /// Whether `target` has a row of its own (the default always has one).
    pub fn has_policy_row(&self, target: &PolicyTarget) -> bool {
        let policies = &self.net_policies;
        match target {
            PolicyTarget::Default => true,
            PolicyTarget::Class(name) => policies.classes.contains_key(name),
            PolicyTarget::Net(name) => policies.nets.contains_key(name),
        }
    }

    /// Set the policy of `target`. `none` on a net or a class removes its
    /// row, so it follows the level above again; the default may be `none`.
    pub fn set_net_policy(&mut self, target: &PolicyTarget, policy: NetPolicy) {
        let policies = &mut self.net_policies;
        let rows = match target {
            PolicyTarget::Default => {
                policies.default = policy;
                return;
            }
            PolicyTarget::Class(name) => (&mut policies.classes, name),
            PolicyTarget::Net(name) => (&mut policies.nets, name),
        };
        match policy {
            NetPolicy::None => {
                rows.0.remove(rows.1);
            }
            policy => {
                rows.0.insert(rows.1.clone(), policy);
            }
        }
    }

    /// Set the least spacing of the `scope` rule, in mm; `None` clears it.
    /// A rule left with nothing in it is dropped.
    pub fn set_min_spacing(
        &mut self,
        scope: &SheetRuleScope,
        spacing_mm: Option<f64>,
    ) -> Result<(), LayoutEditProblem> {
        if let Some(mm) = spacing_mm {
            positive("min_spacing", mm)?;
        }
        match self.rule_index(scope) {
            Some(index) => self.sheet[index].min_spacing_mm = spacing_mm,
            None if spacing_mm.is_some() => self.sheet.push(SheetRule {
                min_spacing_mm: spacing_mm,
                ..empty_rule(scope)
            }),
            None => {}
        }
        self.drop_empty_rules();
        Ok(())
    }

    /// Add `keepout` to the `scope` rule, making the rule when there is none.
    /// Its name is unique in the rule; `x`, `y` are finite, `w`, `h` above 0.
    pub fn add_keepout(
        &mut self,
        scope: &SheetRuleScope,
        mut keepout: Keepout,
    ) -> Result<(), LayoutEditProblem> {
        keepout.name = keepout.name.trim().to_string();
        if keepout.name.is_empty() {
            return Err(LayoutEditProblem::KeepoutWithoutName);
        }
        finite("x", keepout.x)?;
        finite("y", keepout.y)?;
        positive("w", keepout.w)?;
        positive("h", keepout.h)?;
        let index = match self.rule_index(scope) {
            Some(index) => index,
            None => {
                self.sheet.push(empty_rule(scope));
                self.sheet.len() - 1
            }
        };
        let rule = &mut self.sheet[index];
        if rule.keepouts.iter().any(|k| k.name == keepout.name) {
            return Err(LayoutEditProblem::DuplicateKeepout {
                scope: scope.operand_text(),
                name: keepout.name,
            });
        }
        rule.keepouts.push(keepout);
        Ok(())
    }

    /// Remove the keepout `name` of the `scope` rule; a rule left with
    /// nothing in it is dropped.
    pub fn remove_keepout(
        &mut self,
        scope: &SheetRuleScope,
        name: &str,
    ) -> Result<(), LayoutEditProblem> {
        let name = name.trim();
        let missing = || LayoutEditProblem::MissingKeepout {
            scope: scope.operand_text(),
            name: name.to_string(),
        };
        let index = self.rule_index(scope).ok_or_else(missing)?;
        let keepouts = &mut self.sheet[index].keepouts;
        let at = keepouts
            .iter()
            .position(|k| k.name == name)
            .ok_or_else(missing)?;
        keepouts.remove(at);
        self.drop_empty_rules();
        Ok(())
    }

    /// Place the keepout `name` of the `scope` rule at `[x, y, w, h]`; its
    /// name, its place in the rule and its other keys stay. `x`, `y` are
    /// finite, `w`, `h` above 0.
    pub fn set_keepout_place(
        &mut self,
        scope: &SheetRuleScope,
        name: &str,
        [x, y, w, h]: [f64; 4],
    ) -> Result<(), LayoutEditProblem> {
        finite("x", x)?;
        finite("y", y)?;
        positive("w", w)?;
        positive("h", h)?;
        let missing = || LayoutEditProblem::MissingKeepout {
            scope: scope.operand_text(),
            name: name.to_string(),
        };
        let index = self.rule_index(scope).ok_or_else(missing)?;
        let keepout = (self.sheet[index].keepouts.iter_mut())
            .find(|k| k.name == name)
            .ok_or_else(missing)?;
        (keepout.x, keepout.y, keepout.w, keepout.h) = (x, y, w, h);
        Ok(())
    }

    /// The first rule written for exactly `scope`.
    fn rule_index(&self, scope: &SheetRuleScope) -> Option<usize> {
        self.sheet.iter().position(|rule| rule.applies == *scope)
    }

    fn drop_empty_rules(&mut self) {
        self.sheet.retain(|rule| {
            rule.min_spacing_mm.is_some() || !rule.keepouts.is_empty() || !rule.unknown.is_empty()
        });
    }
}

fn empty_rule(scope: &SheetRuleScope) -> SheetRule {
    SheetRule {
        applies: scope.clone(),
        min_spacing_mm: None,
        keepouts: Vec::new(),
        unknown: UnknownJson::default(),
    }
}

fn finite(operand: &'static str, value: f64) -> Result<(), LayoutEditProblem> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(LayoutEditProblem::NotFinite { operand, value })
    }
}

fn positive(operand: &'static str, value: f64) -> Result<(), LayoutEditProblem> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(LayoutEditProblem::NotPositive { operand, value })
    }
}
