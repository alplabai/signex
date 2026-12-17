//! What the timing slice keeps (#3522): the drawings by key, the ones a
//! task draws, and what the canvas shows for each diagram. All UI state:
//! the sheet holds only the source, the place and the stored size.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_output::timing::{TimingDrawing, TimingLastGood, TimingPalette};

/// The cache key of a drawing: a hash of everything it depends on (the
/// source, the palette, the text size and the renderer's release). Equal
/// inputs give equal keys within one run of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimingKey(pub u64);

/// The key of `source` drawn in `palette` with its text em `text_mm`.
#[must_use]
pub fn timing_key(source: &str, palette: &TimingPalette, text_mm: f64) -> TimingKey {
    let mut hasher = std::hash::DefaultHasher::new();
    source.hash(&mut hasher);
    palette.hash(&mut hasher);
    text_mm.to_bits().hash(&mut hasher);
    env!("CARGO_PKG_VERSION").hash(&mut hasher);
    TimingKey(hasher.finish())
}

/// A source that drew: its drawing, and the same drawing greyed, kept for
/// the day its source no longer reads.
#[derive(Debug, Clone, PartialEq)]
pub struct TimingDrawn {
    pub plain: TimingDrawing,
    pub greyed: TimingDrawing,
}

/// What one task drew for one key: the drawing, or why there is none.
#[derive(Debug, Clone, PartialEq)]
pub struct TimingOutcome {
    pub drawn: Result<Arc<TimingDrawn>, String>,
}

/// What the canvas shows for one diagram.
#[derive(Debug, Clone)]
pub struct ShownTiming {
    /// The key of the newest drawing that landed for the diagram.
    pub key: TimingKey,
    /// The last drawing that drew; `None` before the first one, which the
    /// canvas shows as a dashed placeholder.
    pub drawn: Option<Arc<TimingDrawn>>,
    /// The newest source did not draw: the last good drawing shows greyed.
    pub failed: bool,
    /// The source [`Self::drawn`] was drawn from: an export prints it
    /// greyed while the source does not read.
    pub last_good_source: Option<Arc<str>>,
}

impl ShownTiming {
    /// The drawing the canvas draws: the plain one, or the last good one
    /// greyed after a failure.
    #[must_use]
    pub fn drawing(&self) -> Option<&TimingDrawing> {
        let drawn = self.drawn.as_deref()?;
        Some(if self.failed {
            &drawn.greyed
        } else {
            &drawn.plain
        })
    }

    /// The head text of the drawing shown, which names an unnamed diagram.
    #[must_use]
    pub fn head(&self) -> Option<&str> {
        self.drawing()?.head.as_deref()
    }
}

impl PartialEq for ShownTiming {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
            && self.failed == other.failed
            && match (&self.drawn, &other.drawn) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

/// Per sheet file, per diagram id: a copied sheet holds the same ids, so
/// the id alone would name two diagrams (#3522 review).
type BySheet<T> = HashMap<PathBuf, HashMap<uuid::Uuid, T>>;

/// What the canvas draws, by sheet and diagram: the drawings, the caption
/// under each and the palette of the placeholder. `revision` moves with
/// every change.
#[derive(Debug, Clone, Default)]
pub struct TimingRenders {
    shown: BySheet<ShownTiming>,
    captions: BySheet<String>,
    palette: Option<TimingPalette>,
    /// The lanes the cross-probe lights (#3522 W6).
    marks: super::probe::LaneMarks,
    revision: u64,
}

/// Put `value` at `sheet`, `diagram`; `false` when it was there already.
fn put<T: PartialEq>(map: &mut BySheet<T>, sheet: &Path, diagram: uuid::Uuid, value: T) -> bool {
    let on_sheet = map.entry(sheet.to_path_buf()).or_default();
    if on_sheet.get(&diagram) == Some(&value) {
        return false;
    }
    on_sheet.insert(diagram, value);
    true
}

/// Keep what `keep` says yes to; `true` when anything went.
fn keep_only<T>(map: &mut BySheet<T>, keep: &impl Fn(&Path, uuid::Uuid) -> bool) -> bool {
    let before: usize = map.values().map(HashMap::len).sum();
    for (sheet, on_sheet) in map.iter_mut() {
        on_sheet.retain(|id, _| keep(sheet, *id));
    }
    map.retain(|_, on_sheet| !on_sheet.is_empty());
    map.values().map(HashMap::len).sum::<usize>() != before
}

impl TimingRenders {
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The lanes the cross-probe lights and the one under the pointer.
    #[must_use]
    pub fn marks(&self) -> &super::probe::LaneMarks {
        &self.marks
    }

    /// Light `marks`; `false` when they are lit already.
    pub fn set_marks(&mut self, marks: super::probe::LaneMarks) -> bool {
        if self.marks == marks {
            return false;
        }
        self.marks = marks;
        self.revision += 1;
        true
    }

    /// What the canvas shows for `diagram` on `sheet`.
    #[must_use]
    pub fn get(&self, sheet: &Path, diagram: uuid::Uuid) -> Option<&ShownTiming> {
        self.shown.get(sheet)?.get(&diagram)
    }

    /// The caption under `diagram` on `sheet` ("WaveJSON · name · scale
    /// 100 %").
    #[must_use]
    pub fn caption(&self, sheet: &Path, diagram: uuid::Uuid) -> Option<&str> {
        self.captions.get(sheet)?.get(&diagram).map(String::as_str)
    }

    /// The drawings of the one sheet `sheet`, as its canvas reads them.
    #[must_use]
    pub fn of_sheet<'a>(&'a self, sheet: &'a Path) -> SheetTimings<'a> {
        SheetTimings {
            renders: self,
            sheet,
        }
    }

    /// The live palette the drawings were asked for.
    #[must_use]
    pub fn palette(&self) -> Option<&TimingPalette> {
        self.palette.as_ref()
    }

    /// Show `shown` for `diagram` on `sheet`; `false` when it was shown
    /// already.
    pub fn set(&mut self, sheet: &Path, diagram: uuid::Uuid, shown: ShownTiming) -> bool {
        let changed = put(&mut self.shown, sheet, diagram, shown);
        self.revision += u64::from(changed);
        changed
    }

    /// Caption `diagram` on `sheet` with `caption`; `false` when it was
    /// already.
    pub fn set_caption(&mut self, sheet: &Path, diagram: uuid::Uuid, caption: String) -> bool {
        let changed = put(&mut self.captions, sheet, diagram, caption);
        self.revision += u64::from(changed);
        changed
    }

    /// Ask for drawings in `palette` from now on; `false` when it is the
    /// palette already.
    pub fn set_palette(&mut self, palette: TimingPalette) -> bool {
        if self.palette == Some(palette) {
            return false;
        }
        self.palette = Some(palette);
        self.revision += 1;
        true
    }

    /// Forget the diagrams `keep` says no to (gone from their sheet, or the
    /// sheet closed).
    pub fn retain(&mut self, keep: impl Fn(&Path, uuid::Uuid) -> bool) {
        let shown = keep_only(&mut self.shown, &keep);
        let captions = keep_only(&mut self.captions, &keep);
        if shown || captions {
            self.revision += 1;
        }
    }

    /// The last good source of every diagram that drew, by sheet, for an
    /// export.
    #[must_use]
    pub fn last_good(&self) -> TimingLastGood {
        let mut last_good = TimingLastGood::default();
        for (sheet, on_sheet) in &self.shown {
            for (diagram, shown) in on_sheet {
                if let Some(source) = &shown.last_good_source {
                    last_good.insert(sheet, *diagram, Arc::clone(source));
                }
            }
        }
        last_good
    }
}

/// The drawings of one sheet, as that sheet's canvas reads them: the same
/// diagram id on another sheet is another diagram.
#[derive(Debug, Clone, Copy)]
pub struct SheetTimings<'a> {
    renders: &'a TimingRenders,
    sheet: &'a Path,
}

impl<'a> SheetTimings<'a> {
    /// What the canvas shows for `diagram`.
    #[must_use]
    pub fn get(&self, diagram: uuid::Uuid) -> Option<&'a ShownTiming> {
        self.renders.get(self.sheet, diagram)
    }

    /// The caption under `diagram`.
    #[must_use]
    pub fn caption(&self, diagram: uuid::Uuid) -> Option<&'a str> {
        self.renders.caption(self.sheet, diagram)
    }

    /// The live palette the drawings were asked for.
    #[must_use]
    pub fn palette(&self) -> Option<&'a TimingPalette> {
        self.renders.palette()
    }

    /// The lanes of `diagram` the cross-probe lights (#3522 W6).
    #[must_use]
    pub fn lit(&self, diagram: uuid::Uuid) -> &'a [u32] {
        self.renders.marks().lit(self.sheet, diagram)
    }

    /// The lane of `diagram` under the pointer.
    #[must_use]
    pub fn hovered(&self, diagram: uuid::Uuid) -> Option<u32> {
        self.renders.marks().hovered_on(self.sheet, diagram)
    }
}

/// Everything the slice keeps; boxed on `UiState`.
#[derive(Debug, Default)]
pub struct TimingDiagrams {
    /// The drawings by key that an open sheet still asks for.
    pub(crate) drawn: HashMap<TimingKey, Arc<TimingOutcome>>,
    /// Keys a running task draws.
    pub(crate) pending: HashSet<TimingKey>,
    /// What the pass after every update worked out per diagram (#3748).
    pub(crate) memo: super::pass_memo::PassMemo,
    /// The frames laid out for the open sheets' diagrams (#3623).
    pub(crate) frames: super::frames::FrameCache,
    /// What the canvas draws.
    pub renders: TimingRenders,
    /// How many drawings were asked for this session.
    pub drawings: u64,
    /// The lane under the pointer and what the probe line says (#3522 W6).
    pub probe: super::probe::LaneProbe,
    /// The lane whose net list is open in Properties ▸ Lanes and nets: its
    /// sheet, diagram and index.
    pub lane_pick: Option<(std::path::PathBuf, uuid::Uuid, u32)>,
    /// The lane nets of the open sheets (`lanes::LaneNetCache`).
    pub(crate) lane_nets: super::lanes::LaneNetCache,
    /// The nets of the closed project sheets, read in tasks (#3626).
    pub(crate) closed_nets: super::closed_nets::ClosedLaneNets,
    /// The drafts, by sheet and diagram, whose refusal this message said
    /// already: one Messages line per draft per action (#3579).
    pub(crate) refusals_said: HashSet<(std::path::PathBuf, uuid::Uuid)>,
    /// The closes, quits, branch switches and Removes that found a refused
    /// draft while a card waited on its own choice, in order, each once:
    /// each asks in turn once no card waits (`resume_held_drafts_wait`,
    /// #3579).
    pub(crate) waiting_held: std::collections::VecDeque<super::held::HeldDraftsWait>,
    /// What the held-drafts card up asks about, until it is answered or
    /// dismissed: a card set over it puts this back in the queue.
    pub(crate) shown_held: Option<super::held::HeldDraftsWait>,
}
