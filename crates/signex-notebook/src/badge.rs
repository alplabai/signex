//! Notebook badges (mockup rows 165 and 197): the blocks the notebook
//! writes about each part or net, with their worst status. The sheet draws
//! one flag per kind among them ([`Badge::flags`], Caner 2026-12-02); the
//! same blocks are the hover card of a flag and Properties ▸ Design notes.

use crate::annotation::{Annotation, AnnotationKind, Status};
use crate::date::IsoDate;
use crate::measurement::quantity_text;
use crate::reference::Reference;
use crate::si::number;
use crate::{BlockId, Record, Verdict};

/// A status key, mildest first: a set of blocks takes the worst of them.
/// A flag on the sheet takes the key of its kind's blocks; the hover
/// card's status line takes the key of all the part's blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BadgeTone {
    /// Nothing open and no measurement passing or failing.
    Notes,
    /// Every measurement passes.
    Pass,
    /// An issue, bug or warning is open.
    OpenIssue,
    /// A measurement fails.
    Failing,
    /// A hazard is open: worst, as it is a risk to people or equipment
    /// (#3398).
    Hazard,
}

/// What a badge sits on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(tag = "kind", content = "name", rename_all = "snake_case")]
pub enum BadgeTarget {
    /// A part, by designator: its blocks name it or one of its pins.
    Part(String),
    /// A net, by name.
    Net(String),
}

impl BadgeTarget {
    /// The targets a block naming `reference` puts a badge on.
    pub fn of(reference: &Reference) -> Self {
        match reference {
            Reference::Net(name) => BadgeTarget::Net(name.clone()),
            Reference::Component(name)
            | Reference::Pin {
                component: name, ..
            } => BadgeTarget::Part(name.clone()),
        }
    }

    /// The designator or net name.
    pub fn name(&self) -> &str {
        match self {
            BadgeTarget::Part(name) | BadgeTarget::Net(name) => name,
        }
    }
}

/// What a block is called in a list: the kind is put in words by the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockName<'a> {
    Title(&'a str),
    Id(&'a BlockId),
    Kind(AnnotationKind),
}

/// One block a badge, a hover card or Design notes lists.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BlockMention {
    pub kind: AnnotationKind,
    /// The block's id (`MEAS-3.2`), when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<BlockId>,
    pub title: String,
    pub status: Option<Status>,
    pub date: Option<IsoDate>,
    /// The notebook file, as a path inside `notebook/`.
    pub file: String,
    /// The 1-based line the block starts on.
    pub line: u32,
    /// True for a measurement whose result fails its limits (#3021).
    pub failing: bool,
    /// A measurement's verdict: the worst of its rows; `None` unchecked.
    pub verdict: Option<Verdict>,
    /// True for a measurement a later one `supersedes:`; it no longer
    /// counts for the badge colour.
    pub superseded: bool,
    /// Who owns it (an Issue's or a Decision's `owner`), for Design notes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// What a Calculation or Measurement gave, for the hover card and
    /// Design notes (#3470).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<BlockResult>,
}

/// What a checked block gave: the value it computed or measured, with its
/// unit (`3.31 V`), and its verdict.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BlockResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
}

/// Significant digits of a result value: `3.332 V`.
const RESULT_DIGITS: u32 = 4;

impl BlockResult {
    /// The result of `record`: a Calculation's result, a Measurement's one
    /// reading (one with several rows gives its verdict only), and the
    /// verdict; `None` for another kind or with neither. A `compute:`
    /// Calculation gives `None`: its page prints the computed result, which
    /// needs the design, not the written `result` (what it shows is #4004).
    pub fn of(record: &Record) -> Option<Self> {
        let (value, unit) = match record {
            Record::Calculation(calc) if calc.compute.is_some() => return None,
            Record::Calculation(calc) => (calc.result, calc.unit.as_deref()),
            Record::Measurement(measured) => match measured.rows.as_slice() {
                [row] => (Some(row.measured), measured.unit.as_deref()),
                _ => (None, None),
            },
            _ => return None,
        };
        let value = value
            .filter(|value| value.is_finite())
            .map(|value| quantity_text(&number(value, RESULT_DIGITS), unit.unwrap_or_default()));
        let verdict = record.verdict();
        (value.is_some() || verdict.is_some()).then_some(Self { value, verdict })
    }
}

impl BlockMention {
    /// The mention of `annotation` in `file`: a measurement fails when its
    /// record's verdict is Fail.
    pub fn of(annotation: &Annotation, file: &str) -> Self {
        let verdict = match annotation.kind {
            AnnotationKind::Measurement => annotation.record.verdict(),
            _ => None,
        };
        Self {
            kind: annotation.kind,
            id: annotation.id.clone(),
            title: annotation.title.clone(),
            status: annotation.status,
            date: annotation.date,
            file: file.to_string(),
            line: annotation.line,
            failing: verdict == Some(Verdict::Fail),
            verdict,
            superseded: false,
            owner: annotation.record.owner().map(str::to_string),
            result: BlockResult::of(&annotation.record),
        }
    }

    /// What a list of blocks (a card's "Used in") calls this block: its
    /// title, else its id, else its kind (question 18).
    pub fn name(&self) -> BlockName<'_> {
        let title = self.title.trim();
        if !title.is_empty() {
            return BlockName::Title(title);
        }
        match &self.id {
            Some(id) => BlockName::Id(id),
            None => BlockName::Kind(self.kind),
        }
    }

    /// The tone this block alone gives. A measurement goes by its verdict,
    /// whatever its status: Pass is green, Warn and unchecked stay blue.
    pub fn tone(&self) -> BadgeTone {
        match self.kind {
            AnnotationKind::Measurement if self.superseded => BadgeTone::Notes,
            AnnotationKind::Measurement if self.failing => BadgeTone::Failing,
            AnnotationKind::Measurement if self.verdict == Some(Verdict::Pass) => BadgeTone::Pass,
            AnnotationKind::Hazard if self.status == Some(Status::Open) => BadgeTone::Hazard,
            AnnotationKind::Issue | AnnotationKind::Bug | AnnotationKind::Warning
                if self.status == Some(Status::Open) =>
            {
                BadgeTone::OpenIssue
            }
            _ => BadgeTone::Notes,
        }
    }

    /// How bad this block is when two copies share an id: the worse copy
    /// is the one a badge keeps. Unlike [`BadgeTone`]'s order, a Warn or
    /// unchecked measurement outranks a passing one, so the badge stays
    /// blue until every copy passes (Caner, 2026-12-01). A superseded
    /// measurement ranks lowest and never replaces a copy.
    fn duplicate_rank(&self) -> u8 {
        match self.tone() {
            BadgeTone::Hazard => 5,
            BadgeTone::Failing => 4,
            BadgeTone::OpenIssue => 3,
            BadgeTone::Notes if self.counts_as_measurement() => 2,
            BadgeTone::Pass => 1,
            BadgeTone::Notes => 0,
        }
    }

    /// A measurement that counts for the colour: not superseded.
    fn counts_as_measurement(&self) -> bool {
        self.kind == AnnotationKind::Measurement && !self.superseded
    }
}

/// The blocks about one part or net: its flags ([`Badge::flags`]) and
/// their hover card.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Badge {
    pub target: BadgeTarget,
    /// The worst status of all its blocks: the card's status line.
    pub tone: BadgeTone,
    /// The blocks naming it, in notebook order; a flag click opens the
    /// first of the flag's kind ([`Badge::first_block_of`]).
    pub blocks: Vec<BlockMention>,
}

impl Badge {
    /// How many blocks name the part or net, over all its flags.
    pub fn count(&self) -> usize {
        self.blocks.len()
    }

    /// One flag per kind among its blocks, in [`AnnotationKind::ALL`]
    /// order (Caner, 2026-12-02, #3398).
    pub fn flags(&self) -> Vec<KindFlag> {
        AnnotationKind::ALL
            .into_iter()
            .filter_map(|kind| {
                let blocks: Vec<BlockMention> = (self.blocks.iter())
                    .filter(|block| block.kind == kind)
                    .cloned()
                    .collect();
                (!blocks.is_empty()).then(|| KindFlag {
                    kind,
                    tone: worst_tone(&blocks),
                    count: blocks.len(),
                })
            })
            .collect()
    }

    /// The index in [`Badge::blocks`] of the first block of `kind`: the
    /// block a click on that kind's flag opens.
    pub fn first_block_of(&self, kind: AnnotationKind) -> Option<usize> {
        self.blocks.iter().position(|block| block.kind == kind)
    }
}

/// The flag of one kind on a part or net: the blocks of that kind naming
/// it. The sheet draws one flag per kind, with the kind's glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct KindFlag {
    pub kind: AnnotationKind,
    /// The worst status of this kind's blocks ([`worst_tone`]).
    pub tone: BadgeTone,
    /// How many blocks of this kind name the part or net; the flag shows
    /// it from two on.
    pub count: usize,
}

/// The tone of `blocks`: safety yellow for an open hazard, else red for a
/// failing measurement, else amber for an open issue, bug or warning, else
/// green when there are measurements and every verdict is Pass, else blue.
/// A Warn or unchecked measurement keeps a badge blue; a superseded one
/// does not count.
pub fn worst_tone(blocks: &[BlockMention]) -> BadgeTone {
    let tones: Vec<BadgeTone> = blocks.iter().map(BlockMention::tone).collect();
    if tones.contains(&BadgeTone::Hazard) {
        return BadgeTone::Hazard;
    }
    if tones.contains(&BadgeTone::Failing) {
        return BadgeTone::Failing;
    }
    if tones.contains(&BadgeTone::OpenIssue) {
        return BadgeTone::OpenIssue;
    }
    let mut measurements = blocks
        .iter()
        .filter(|b| b.counts_as_measurement())
        .peekable();
    let any = measurements.peek().is_some();
    if any && measurements.all(|b| b.tone() == BadgeTone::Pass) {
        BadgeTone::Pass
    } else {
        BadgeTone::Notes
    }
}

/// The badges of the notebook's blocks, each `(file, annotations)` in
/// notebook order. A block naming a target twice (`#component("U1")` and
/// `#pin("U1", "3")`) counts once. A measurement another one `supersedes:`
/// is listed but leaves the colour. Sorted by target.
pub fn badges<'a>(files: impl IntoIterator<Item = (&'a str, &'a [Annotation])>) -> Vec<Badge> {
    let files: Vec<(&str, &[Annotation])> = files.into_iter().collect();
    let superseded = superseded_measurements(&files);
    let mut found: Vec<(BadgeTarget, Vec<BlockMention>)> = Vec::new();
    // The typed ids each badge already counts, with where the mention is
    // kept: a block copied under the same id (a generated report's
    // decisions) counts once (#3021), but a worse copy (a failing
    // measurement behind a passing one) takes its place (#3082), worse by
    // `BlockMention::duplicate_rank`.
    type Key = (BadgeTarget, BlockId);
    let mut counted: Vec<(Key, (usize, usize))> = Vec::new();
    for (file, annotations) in files {
        for annotation in annotations {
            let mut targets: Vec<BadgeTarget> = Vec::new();
            for target in annotation.references.iter().map(BadgeTarget::of) {
                if !targets.contains(&target) {
                    targets.push(target);
                }
            }
            for target in targets {
                let mut mention = BlockMention::of(annotation, file);
                mention.superseded = annotation.kind == AnnotationKind::Measurement
                    && annotation
                        .id
                        .as_ref()
                        .is_some_and(|id| superseded.contains(id));
                let key = (annotation.id.as_ref()).map(|id| (target.clone(), id.clone()));
                if let Some(key) = &key
                    && let Some(&(_, (at, block))) = counted.iter().find(|(k, _)| k == key)
                {
                    let kept = &mut found[at].1[block];
                    if mention.duplicate_rank() > kept.duplicate_rank() {
                        *kept = mention;
                    }
                    continue;
                }
                let at = match found.iter().position(|(t, _)| *t == target) {
                    Some(at) => {
                        found[at].1.push(mention);
                        at
                    }
                    None => {
                        found.push((target, vec![mention]));
                        found.len() - 1
                    }
                };
                if let Some(key) = key {
                    counted.push((key, (at, found[at].1.len() - 1)));
                }
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
        .into_iter()
        .map(|(target, blocks)| Badge {
            tone: worst_tone(&blocks),
            target,
            blocks,
        })
        .collect()
}

/// The ids of the measurements a measurement of `files` `supersedes:`.
fn superseded_measurements(files: &[(&str, &[Annotation])]) -> Vec<BlockId> {
    files
        .iter()
        .flat_map(|(_, annotations)| annotations.iter())
        .filter_map(|annotation| match &annotation.record {
            Record::Measurement(record) => record.supersedes.clone(),
            _ => None,
        })
        .collect()
}

/// The badge of `target` among `badges`.
pub fn badge_of<'a>(badges: &'a [Badge], target: &BadgeTarget) -> Option<&'a Badge> {
    badges.iter().find(|badge| &badge.target == target)
}
