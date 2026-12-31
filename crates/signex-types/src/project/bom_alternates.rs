//! Alternate parts per BOM line (#2938): for a line of the project's BOM,
//! the library rows that may be bought in its place, in order of
//! preference. A line is named by its key (`signex_bom::line_key`): the
//! library row its parts were placed from, `<library id>/<row id>`, or
//! `mpn:<MPN>` for parts placed without one. An alternate is a library row,
//! `<library id>/<row id>`. Stored in the `.snxprj` under `bom_alternates`,
//! skipped when empty. A line also keeps its pick rule and, for the Fixed
//! rule, the cell it is fixed on, and may override the rows and the pick for
//! one variant (#2793), and BOM Studio's own overage for the line (#3715);
//! each is written only when set, and then the project is `snxprj/1.8`. A
//! line with no library row and no MPN is named `refs:<designators>`; only
//! an overage is kept under such a key. See `docs/CLI.md`, "BOM", and
//! `docs/FORMAT_VERSIONS.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use uuid::Uuid;

use super::{ProjectData, UnknownJson, is_base_variant};

/// The `.snxprj` key the alternates are stored under.
pub(crate) const BOM_ALTERNATES_KEY: &str = "bom_alternates";

/// The longest line key or row key kept, in characters.
pub const MAX_BOM_KEY_CHARS: usize = 256;

/// The prefix of a line key that names its parts by MPN.
pub const MPN_LINE_PREFIX: &str = "mpn:";

/// The prefix of a line key that names its parts by designator: a line with
/// no library row and no MPN (`signex_bom::studio::line_id`). It keeps only
/// an overage (#3715).
pub const REFS_LINE_PREFIX: &str = "refs:";

/// The largest overage a line or the project keeps, in hundredths of a
/// percent: 100 %.
pub const MAX_BOM_OVERAGE: u32 = 10_000;

/// How a BOM line chooses where to buy (#2793, mockup row 113).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BomPickRule {
    /// The preferred MPN's cheapest in-stock distributor, else the next
    /// approved MPN's (the default, never written).
    #[default]
    PreferredFirst,
    /// The cheapest in-stock cell over every approved MPN.
    CheapestInStock,
    /// The cell in `fixed`, until a person picks another.
    Fixed,
}

impl BomPickRule {
    /// Whether this is the rule a line has when none is stored.
    pub fn is_default(&self) -> bool {
        *self == Self::PreferredFirst
    }
}

/// The cell a Fixed line buys from: an approved MPN at one distributor,
/// held by name so a reorder of the approved list moves nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BomFixedCell {
    pub mpn: String,
    pub distributor: String,
    /// Keys written by a newer build that this one does not know; kept so a
    /// save does not drop them (#3622).
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// One variant's override of a line's approved rows and pick (DECISIONS
/// item 8). While a variant has one, it replaces the line's own rows, rule
/// and fixed cell as a whole for that variant.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BomVariantPick {
    #[serde(default)]
    pub rows: Vec<String>,
    #[serde(default, skip_serializing_if = "BomPickRule::is_default")]
    pub pick: BomPickRule,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<BomFixedCell>,
    /// Keys written by a newer build that this one does not know; kept so a
    /// save does not drop them (#3622).
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// One BOM line's alternates, most preferred first, and its pick.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BomLineAlternates {
    pub line: String,
    #[serde(default)]
    pub rows: Vec<String>,
    /// How the line chooses its cell; not written while it is the default.
    #[serde(default, skip_serializing_if = "BomPickRule::is_default")]
    pub pick: BomPickRule,
    /// The cell of the Fixed rule. Kept while another rule is on, so a
    /// return to Fixed finds it; kept, with a warning on the line, when its
    /// MPN or distributor is no longer offered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<BomFixedCell>,
    /// The per-variant overrides, by variant name. One whose variant is no
    /// longer in the project stays saved (see
    /// [`ProjectData::stale_bom_variants`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variants: BTreeMap<String, BomVariantPick>,
    /// Keys written by a newer build that this one does not know; kept so a
    /// save does not drop them (#788). The line's own overage
    /// ([`BOM_LINE_OVERAGE_KEY`]) is kept here too.
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// The key of a line's own overage (#3715), in hundredths of a percent, in
/// place of the project's; the same in every variant. Kept in the line's
/// key bag and read on demand, so a value this build cannot read (a
/// fraction, over 100 %) reads as no override, is kept as written and does
/// not make the other lines unreadable. Not written while unset.
pub const BOM_LINE_OVERAGE_KEY: &str = "overage";

impl BomLineAlternates {
    /// Whether the entry holds an approved list in the wide sense: anything
    /// but an overage (#3715). An entry holding only an overage is no list.
    pub fn holds_list(&self) -> bool {
        !self.rows.is_empty()
            || !self.pick.is_default()
            || self.fixed.is_some()
            || !self.variants.is_empty()
            || self
                .unknown
                .iter()
                .any(|(key, _)| key.as_str() != BOM_LINE_OVERAGE_KEY)
    }

    /// Whether the entry holds anything a person set: alternates, a rule, a
    /// fixed cell, a variant override, an overage or a key of a newer build.
    pub fn holds_data(&self) -> bool {
        !self.unknown.is_empty() || self.holds_list()
    }

    /// The line's own overage in hundredths of a percent; `None` when it has
    /// none or the stored value cannot be read.
    pub fn overage(&self) -> Option<u32> {
        let stored = self.unknown.get(BOM_LINE_OVERAGE_KEY)?.as_u64()?;
        u32::try_from(stored)
            .ok()
            .filter(|&overage| overage <= MAX_BOM_OVERAGE)
    }

    /// Whether the entry has an overage key, read or not.
    pub fn holds_overage(&self) -> bool {
        self.unknown.get(BOM_LINE_OVERAGE_KEY).is_some()
    }

    /// Set the line's own overage, over any stored value read or not;
    /// `None` takes it away. The value is not checked here
    /// ([`ProjectData::set_bom_line_overage`] does).
    pub fn set_overage(&mut self, overage: Option<u32>) {
        match overage {
            Some(overage) => self
                .unknown
                .insert(BOM_LINE_OVERAGE_KEY.to_string(), Value::from(overage)),
            None => self.unknown.remove(BOM_LINE_OVERAGE_KEY),
        }
    }
}

/// The file's `bom_alternates` value: read when it is a list of lines;
/// anything else is kept verbatim for the next save, said in the log, and
/// the project still opens (edits of the alternates are refused then).
pub(crate) fn take_bom_alternates(data: &mut ProjectData, raw: Value) {
    match serde_json::from_value::<Vec<BomLineAlternates>>(raw.clone()) {
        Ok(lines) => data.bom_alternates = lines,
        Err(error) => {
            tracing::warn!(
                target: "signex::project",
                "The project's BOM alternates could not be read ({error}); they are kept as written."
            );
            data.unknown.insert(BOM_ALTERNATES_KEY.to_string(), raw);
        }
    }
}

/// Why an alternate edit was refused. A refused edit changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BomAlternateProblem {
    #[error(
        "`{0}` is no BOM line key: give the `key` `query_bom` answers for the line (`<library id>/<row id>` or `mpn:<MPN>`)"
    )]
    BadLine(String),
    #[error("`{0}` is no library row: give it as `<library id>/<row id>`")]
    BadRow(String),
    #[error("{row} is the line's own part, not an alternate")]
    OwnPart { row: String },
    #[error("{row} is already an alternate of line {line}")]
    AlreadyListed { line: String, row: String },
    #[error("{row} is no alternate of line {line}")]
    NotListed { line: String, row: String },
    #[error("line {line} has {count} alternate(s): `position` is 1 to {count}, not {position}")]
    NoPosition {
        line: String,
        position: usize,
        count: usize,
    },
    #[error(
        "the project's BOM alternates could not be read; they are kept as written and are not edited"
    )]
    Unreadable,
    #[error("line {0} has no fixed cell: pick a distributor's price first")]
    NoFixedCell(String),
    #[error("a fixed cell names an MPN and a distributor, each up to 256 characters")]
    BadCell,
    #[error("`{0}` is no variant name: give 1 to 256 characters, none a control character")]
    BadVariant(String),
    #[error("an overage is 0 to 100 %, not {0} hundredths of a percent")]
    BadOverage(u32),
    #[error("a Build quantity is a whole number of at least 1")]
    BadBuildQuantity,
    #[error("the project's `{0}` could not be read; it is kept as written and is not edited")]
    UnreadableSetting(&'static str),
    /// The project file may not change now (another program holds it); the
    /// reason as the app worded it.
    #[error("{0}")]
    Held(String),
}

/// `cell` with its two names trimmed; refused when one is empty, too long
/// or holds a control character.
fn checked_cell(cell: BomFixedCell) -> Result<BomFixedCell, BomAlternateProblem> {
    let sound = |text: &str| {
        !text.is_empty()
            && text.chars().count() <= MAX_BOM_KEY_CHARS
            && !text.chars().any(char::is_control)
    };
    let (mpn, distributor) = (cell.mpn.trim(), cell.distributor.trim());
    if !sound(mpn) || !sound(distributor) {
        return Err(BomAlternateProblem::BadCell);
    }
    Ok(BomFixedCell {
        mpn: mpn.to_string(),
        distributor: distributor.to_string(),
        unknown: cell.unknown,
    })
}

/// The variant an edit writes: `None` for Base (the line's own rows and
/// pick), else the trimmed name; refused when it is empty, too long or holds
/// a control character.
fn checked_variant(variant: Option<&str>) -> Result<Option<&str>, BomAlternateProblem> {
    let Some(name) = variant.map(str::trim) else {
        return Ok(None);
    };
    if is_base_variant(name) {
        return Ok(None);
    }
    if name.is_empty()
        || name.chars().count() > MAX_BOM_KEY_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(BomAlternateProblem::BadVariant(name.to_string()));
    }
    Ok(Some(name))
}

/// `<library id>/<row id>`, both hyphenated uuids, as written; `None` for
/// anything else.
fn row_key(text: &str) -> Option<String> {
    let (library, row) = text.trim().split_once('/')?;
    let library = Uuid::parse_str(library.trim()).ok()?;
    let row = Uuid::parse_str(row.trim()).ok()?;
    Some(format!("{library}/{row}"))
}

/// A library row key in its stored form, or the reason it is refused.
pub fn bom_row_key(text: &str) -> Result<String, BomAlternateProblem> {
    row_key(text).ok_or_else(|| BomAlternateProblem::BadRow(text.trim().to_string()))
}

/// A line key in its stored form: a row key, or `mpn:` and the MPN
/// trimmed and upper-cased (as the BOM matches MPNs). Refused when it is
/// neither, too long, or holds a control character.
pub fn bom_line_key(text: &str) -> Result<String, BomAlternateProblem> {
    let text = text.trim();
    let bad = || BomAlternateProblem::BadLine(text.to_string());
    if text.chars().count() > MAX_BOM_KEY_CHARS || text.chars().any(char::is_control) {
        return Err(bad());
    }
    if let Some(key) = row_key(text) {
        return Ok(key);
    }
    match text.strip_prefix(MPN_LINE_PREFIX).map(str::trim) {
        Some(mpn) if !mpn.is_empty() => Ok(format!("{MPN_LINE_PREFIX}{}", bom_mpn_key(mpn))),
        _ => Err(bad()),
    }
}

/// The key a line's overage is kept under (#3715): a line key as
/// [`bom_line_key`] reads it, or `refs:` and the line's designators as BOM
/// Studio names a line with neither (kept as written: the designators come
/// from the design, so no length cap).
pub fn bom_overage_line_key(text: &str) -> Result<String, BomAlternateProblem> {
    if let Ok(key) = bom_line_key(text) {
        return Ok(key);
    }
    let text = text.trim();
    match text.strip_prefix(REFS_LINE_PREFIX) {
        Some(refs) if !refs.trim().is_empty() && !text.chars().any(char::is_control) => {
            Ok(text.to_string())
        }
        _ => Err(BomAlternateProblem::BadLine(text.to_string())),
    }
}

/// An MPN as the BOM compares it, in a line key and in the price book:
/// trimmed and upper-cased. The one normalisation (`signex_bom` calls it).
pub fn bom_mpn_key(mpn: &str) -> String {
    mpn.trim().to_uppercase()
}

/// Append to `kept` each of `moved` it does not hold yet, in order, never
/// the line's own `line` key.
fn append_missing_rows(kept: &mut Vec<String>, moved: Vec<String>, line: &str) {
    for row in moved {
        if row != line && !kept.contains(&row) {
            kept.push(row);
        }
    }
}

/// Let `kept` take the rule and cell of `moved` where its own are unset. A
/// default rule that takes a Fixed rule takes its cell with it; a cell
/// `kept` holds under another rule stays.
fn take_unset_pick(
    kept: (&mut BomPickRule, &mut Option<BomFixedCell>),
    moved: (BomPickRule, Option<BomFixedCell>),
) {
    let (pick, fixed) = kept;
    let (moved_pick, moved_fixed) = moved;
    if pick.is_default() && !moved_pick.is_default() {
        *pick = moved_pick;
        if moved_pick == BomPickRule::Fixed && moved_fixed.is_some() {
            let replaced = fixed.take();
            *fixed = moved_fixed;
            if let (Some(taken), Some(lost)) = (fixed.as_mut(), replaced.as_ref()) {
                taken.unknown.fill_missing_from(&lost.unknown);
            }
            return;
        }
    }
    match (fixed.as_mut(), moved_fixed) {
        (Some(held), Some(other)) => held.unknown.fill_missing_from(&other.unknown),
        (None, other) => *fixed = other,
        (Some(_), None) => {}
    }
}

/// What an edit reads and writes: the line's own rows, rule and cell, or
/// one variant's override of them.
struct Scope<'a> {
    rows: &'a mut Vec<String>,
    pick: &'a mut BomPickRule,
    fixed: &'a mut Option<BomFixedCell>,
}

/// `entry`'s scope for `variant`. A variant with no override gets one that
/// starts as a copy of the line's own, so the edit changes only that
/// variant.
fn scope<'a>(entry: &'a mut BomLineAlternates, variant: Option<&str>) -> Scope<'a> {
    let Some(name) = variant else {
        return Scope {
            rows: &mut entry.rows,
            pick: &mut entry.pick,
            fixed: &mut entry.fixed,
        };
    };
    let copy = BomVariantPick {
        rows: entry.rows.clone(),
        pick: entry.pick,
        fixed: entry.fixed.clone(),
        unknown: UnknownJson::default(),
    };
    let held = entry.variants.entry(name.to_string()).or_insert(copy);
    Scope {
        rows: &mut held.rows,
        pick: &mut held.pick,
        fixed: &mut held.fixed,
    }
}

impl ProjectData {
    /// The file has a `bom_alternates` value this build could not read: kept
    /// verbatim for re-save.
    pub fn has_unreadable_bom_alternates(&self) -> bool {
        self.unknown.get(BOM_ALTERNATES_KEY).is_some()
    }

    /// Refused while the stored alternates are unreadable: an edit would
    /// write a second `bom_alternates` over the kept one.
    fn alternates_editable(&self) -> Result<(), BomAlternateProblem> {
        if self.has_unreadable_bom_alternates() {
            return Err(BomAlternateProblem::Unreadable);
        }
        Ok(())
    }

    /// The rows, rule and fixed cell the line `line` (a stored key) has in
    /// `variant`: the variant's override when it has one, else the line's
    /// own.
    fn bom_scope_of(
        &self,
        variant: Option<&str>,
        line: &str,
    ) -> (&[String], BomPickRule, Option<&BomFixedCell>) {
        let Some(entry) = self.bom_alternates.iter().find(|e| e.line == line) else {
            return (Default::default(), BomPickRule::default(), None);
        };
        match variant.and_then(|name| entry.variants.get(name)) {
            Some(held) => (&held.rows, held.pick, held.fixed.as_ref()),
            None => (&entry.rows, entry.pick, entry.fixed.as_ref()),
        }
    }

    /// The alternates of the line `line` (a stored key), most preferred
    /// first; empty when it has none.
    pub fn bom_alternates_of(&self, line: &str) -> &[String] {
        self.bom_alternates_in(None, line)
    }

    /// The alternates of `line` in `variant` (`None` or Base is the line's
    /// own): the variant's override when it has one.
    pub fn bom_alternates_in(&self, variant: Option<&str>, line: &str) -> &[String] {
        self.bom_scope_of(variant, line).0
    }

    /// The rule of the line `line` (a stored key) and its fixed cell; the
    /// default rule and no cell when it has no entry.
    pub fn bom_pick_of(&self, line: &str) -> (BomPickRule, Option<&BomFixedCell>) {
        self.bom_pick_in(None, line)
    }

    /// The rule and fixed cell of `line` in `variant`.
    pub fn bom_pick_in(
        &self,
        variant: Option<&str>,
        line: &str,
    ) -> (BomPickRule, Option<&BomFixedCell>) {
        let (_, pick, fixed) = self.bom_scope_of(variant, line);
        (pick, fixed)
    }

    /// Whether any line keeps a pick rule, a fixed cell, a variant override
    /// or an overage: the project is then written as `snxprj/1.8`.
    pub fn holds_bom_picks(&self) -> bool {
        self.bom_alternates.iter().any(|entry| {
            !entry.pick.is_default()
                || entry.fixed.is_some()
                || !entry.variants.is_empty()
                || entry.holds_overage()
        })
    }

    /// The overage kept for the line `line` (a stored key), in hundredths of
    /// a percent; `None` when it follows the project's (or the stored value
    /// cannot be read).
    pub fn bom_line_overage(&self, line: &str) -> Option<u32> {
        self.bom_alternates
            .iter()
            .find(|entry| entry.line == line)
            .and_then(BomLineAlternates::overage)
    }

    /// Every line's own overage that can be read, by stored key.
    pub fn bom_line_overages(&self) -> BTreeMap<String, u32> {
        self.bom_alternates
            .iter()
            .filter_map(|entry| Some((entry.line.clone(), entry.overage()?)))
            .collect()
    }

    /// Give the line `line` its own overage (hundredths of a percent), or,
    /// with `None`, take it away so the line follows the project's. `line`
    /// may be a `refs:` key ([`bom_overage_line_key`]); an entry left with
    /// nothing is dropped.
    pub fn set_bom_line_overage(
        &mut self,
        line: &str,
        overage: Option<u32>,
    ) -> Result<(), BomAlternateProblem> {
        self.alternates_editable()?;
        if let Some(too_much) = overage.filter(|&overage| overage > MAX_BOM_OVERAGE) {
            return Err(BomAlternateProblem::BadOverage(too_much));
        }
        let line = bom_overage_line_key(line)?;
        match overage {
            Some(overage) => {
                let at = self.bom_line_entry(&line);
                self.bom_alternates[at].set_overage(Some(overage));
            }
            None => {
                if let Some(at) = self.bom_alternates.iter().position(|e| e.line == line) {
                    self.bom_alternates[at].set_overage(None);
                    self.prune_bom_line(at);
                }
            }
        }
        Ok(())
    }

    /// The overrides whose variant is not in the project any more, as
    /// `(line, variant)`. They stay saved; the Sourcing pane names them.
    pub fn stale_bom_variants(&self) -> Vec<(String, String)> {
        let known = |name: &str| {
            self.variant_definitions
                .iter()
                .any(|variant| variant == name)
        };
        self.bom_alternates
            .iter()
            .flat_map(|entry| {
                entry
                    .variants
                    .keys()
                    .filter(|name| !known(name))
                    .map(|name| (entry.line.clone(), name.clone()))
            })
            .collect()
    }

    /// Add `row` after the line's other alternates.
    pub fn add_bom_alternate(&mut self, line: &str, row: &str) -> Result<(), BomAlternateProblem> {
        self.add_bom_alternate_in(None, line, row)
    }

    /// [`Self::add_bom_alternate`] in `variant`'s override.
    pub fn add_bom_alternate_in(
        &mut self,
        variant: Option<&str>,
        line: &str,
        row: &str,
    ) -> Result<(), BomAlternateProblem> {
        self.alternates_editable()?;
        let variant = checked_variant(variant)?;
        let (line, row) = (bom_line_key(line)?, bom_row_key(row)?);
        if line == row {
            return Err(BomAlternateProblem::OwnPart { row });
        }
        if self.bom_alternates_in(variant, &line).contains(&row) {
            return Err(BomAlternateProblem::AlreadyListed { line, row });
        }
        let at = self.bom_line_entry(&line);
        scope(&mut self.bom_alternates[at], variant).rows.push(row);
        Ok(())
    }

    /// Take `row` off the line's alternates; a line left with none is
    /// dropped, so the key is not saved empty.
    pub fn remove_bom_alternate(
        &mut self,
        line: &str,
        row: &str,
    ) -> Result<(), BomAlternateProblem> {
        self.remove_bom_alternate_in(None, line, row)
    }

    /// [`Self::remove_bom_alternate`] in `variant`'s override.
    pub fn remove_bom_alternate_in(
        &mut self,
        variant: Option<&str>,
        line: &str,
        row: &str,
    ) -> Result<(), BomAlternateProblem> {
        self.alternates_editable()?;
        let variant = checked_variant(variant)?;
        let (line, row) = (bom_line_key(line)?, bom_row_key(row)?);
        let (entry, at) = self.alternate_place(variant, &line, &row)?;
        scope(&mut self.bom_alternates[entry], variant)
            .rows
            .remove(at);
        self.prune_bom_line(entry);
        Ok(())
    }

    /// Move `row` to `position` (1 is the most preferred) among the line's
    /// alternates.
    pub fn move_bom_alternate(
        &mut self,
        line: &str,
        row: &str,
        position: usize,
    ) -> Result<(), BomAlternateProblem> {
        self.move_bom_alternate_in(None, line, row, position)
    }

    /// [`Self::move_bom_alternate`] in `variant`'s override.
    pub fn move_bom_alternate_in(
        &mut self,
        variant: Option<&str>,
        line: &str,
        row: &str,
        position: usize,
    ) -> Result<(), BomAlternateProblem> {
        self.alternates_editable()?;
        let variant = checked_variant(variant)?;
        let (line, row) = (bom_line_key(line)?, bom_row_key(row)?);
        let (entry, at) = self.alternate_place(variant, &line, &row)?;
        let count = self.bom_alternates_in(variant, &line).len();
        if position == 0 || position > count {
            return Err(BomAlternateProblem::NoPosition {
                line,
                position,
                count,
            });
        }
        let rows = scope(&mut self.bom_alternates[entry], variant).rows;
        let moved = rows.remove(at);
        rows.insert(position - 1, moved);
        Ok(())
    }

    /// Set the line's rule. `Fixed` needs a cell the line already holds
    /// (see [`Self::fix_bom_cell`]); the cell is kept when another rule is
    /// set.
    pub fn set_bom_pick(
        &mut self,
        line: &str,
        pick: BomPickRule,
    ) -> Result<(), BomAlternateProblem> {
        self.set_bom_pick_in(None, line, pick)
    }

    /// [`Self::set_bom_pick`] in `variant`'s override.
    pub fn set_bom_pick_in(
        &mut self,
        variant: Option<&str>,
        line: &str,
        pick: BomPickRule,
    ) -> Result<(), BomAlternateProblem> {
        self.alternates_editable()?;
        let variant = checked_variant(variant)?;
        let line = bom_line_key(line)?;
        if pick == BomPickRule::Fixed && self.bom_pick_in(variant, &line).1.is_none() {
            return Err(BomAlternateProblem::NoFixedCell(line));
        }
        // A variant with no override already has this rule: no override is
        // written for it.
        let has_override = variant.is_some_and(|name| {
            self.bom_alternates
                .iter()
                .any(|entry| entry.line == line && entry.variants.contains_key(name))
        });
        if variant.is_some() && !has_override && self.bom_pick_in(variant, &line).0 == pick {
            return Ok(());
        }
        let at = self.bom_line_entry(&line);
        *scope(&mut self.bom_alternates[at], variant).pick = pick;
        self.prune_bom_line(at);
        Ok(())
    }

    /// Fix the line on `cell`: the rule becomes Fixed.
    pub fn fix_bom_cell(
        &mut self,
        line: &str,
        cell: BomFixedCell,
    ) -> Result<(), BomAlternateProblem> {
        self.fix_bom_cell_in(None, line, cell)
    }

    /// [`Self::fix_bom_cell`] in `variant`'s override.
    pub fn fix_bom_cell_in(
        &mut self,
        variant: Option<&str>,
        line: &str,
        cell: BomFixedCell,
    ) -> Result<(), BomAlternateProblem> {
        self.alternates_editable()?;
        let variant = checked_variant(variant)?;
        let line = bom_line_key(line)?;
        let mut cell = checked_cell(cell)?;
        let at = self.bom_line_entry(&line);
        let held = scope(&mut self.bom_alternates[at], variant);
        // Picking the cell the line is already fixed on keeps its keys.
        if let Some(old) = held
            .fixed
            .as_ref()
            .filter(|old| old.mpn == cell.mpn && old.distributor == cell.distributor)
        {
            cell.unknown.fill_missing_from(&old.unknown);
        }
        *held.pick = BomPickRule::Fixed;
        *held.fixed = Some(cell);
        Ok(())
    }

    /// Drop the entry at `at` when it holds nothing: no alternate, the
    /// default rule, no fixed cell, no override and no key of a newer build.
    fn prune_bom_line(&mut self, at: usize) {
        if !self.bom_alternates[at].holds_data() {
            self.bom_alternates.remove(at);
        }
    }

    /// Move line `from`'s whole entry to line `to` (#2793): an MPN edit gives
    /// a line keyed by its MPN a new key, and its approved list, rule, fixed
    /// cell and variant overrides go with it. A `to` that has an entry keeps
    /// what it has and takes what it lacks:
    /// - the rows it does not list, after its own, in order, never `to` itself;
    /// - the rule and the fixed cell when it has none of its own;
    /// - each variant override it does not have, merged the same way into
    ///   each it has;
    /// - the overage when it has none of its own;
    /// - the keys of a newer build it does not have.
    ///
    /// No list, base or override, keeps `to` itself as an alternate. Nothing
    /// else is dropped. A `from` with no entry, or `from == to`, changes
    /// nothing. Refused, like every edit, while the value is unreadable.
    pub fn move_bom_list(&mut self, from: &str, to: &str) -> Result<(), BomAlternateProblem> {
        if self.has_unreadable_bom_alternates() {
            return Err(BomAlternateProblem::Unreadable);
        }
        let (from, to) = (bom_line_key(from)?, bom_line_key(to)?);
        if from == to {
            return Ok(());
        }
        let Some(at) = self.bom_alternates.iter().position(|e| e.line == from) else {
            return Ok(());
        };
        let Some(target) = self.bom_alternates.iter().position(|e| e.line == to) else {
            let entry = &mut self.bom_alternates[at];
            entry.line = to.clone();
            entry.rows.retain(|row| *row != to);
            for over in entry.variants.values_mut() {
                over.rows.retain(|row| *row != to);
            }
            self.prune_bom_line(at);
            return Ok(());
        };
        let moved = self.bom_alternates.remove(at);
        let target = if target > at { target - 1 } else { target };
        let kept = &mut self.bom_alternates[target];
        append_missing_rows(&mut kept.rows, moved.rows, &to);
        take_unset_pick((&mut kept.pick, &mut kept.fixed), (moved.pick, moved.fixed));
        // The overage is in the key bag: taken below when `to` has none.
        for (name, mut over) in moved.variants {
            match kept.variants.entry(name) {
                std::collections::btree_map::Entry::Vacant(slot) => {
                    over.rows.retain(|row| *row != to);
                    slot.insert(over);
                }
                std::collections::btree_map::Entry::Occupied(mut slot) => {
                    let held = slot.get_mut();
                    append_missing_rows(&mut held.rows, over.rows, &to);
                    take_unset_pick((&mut held.pick, &mut held.fixed), (over.pick, over.fixed));
                    held.unknown.fill_missing_from(&over.unknown);
                }
            }
        }
        kept.unknown.fill_missing_from(&moved.unknown);
        Ok(())
    }

    /// The place of the entry of `line`, added empty when it has none.
    fn bom_line_entry(&mut self, line: &str) -> usize {
        if let Some(at) = self.bom_alternates.iter().position(|e| e.line == line) {
            return at;
        }
        self.bom_alternates.push(BomLineAlternates {
            line: line.to_string(),
            ..BomLineAlternates::default()
        });
        self.bom_alternates.len() - 1
    }

    /// The entry of `line` and the place of `row` in its rows in `variant`.
    fn alternate_place(
        &self,
        variant: Option<&str>,
        line: &str,
        row: &str,
    ) -> Result<(usize, usize), BomAlternateProblem> {
        let not_listed = || BomAlternateProblem::NotListed {
            line: line.to_string(),
            row: row.to_string(),
        };
        let entry = self
            .bom_alternates
            .iter()
            .position(|e| e.line == line)
            .ok_or_else(not_listed)?;
        let at = self
            .bom_alternates_in(variant, line)
            .iter()
            .position(|r| r == row)
            .ok_or_else(not_listed)?;
        Ok((entry, at))
    }
}
