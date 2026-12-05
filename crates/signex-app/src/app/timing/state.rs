//! What the timing slice keeps (#3522): the drawings by key, the ones a
//! task draws, and what the canvas shows for each diagram. All UI state:
//! the sheet holds only the source, the place and the stored size.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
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

/// What the canvas draws, by diagram uuid: the drawings, the caption under
/// each and the palette of the placeholder. `revision` moves with every
/// change.
#[derive(Debug, Clone, Default)]
pub struct TimingRenders {
    shown: HashMap<uuid::Uuid, ShownTiming>,
    captions: HashMap<uuid::Uuid, String>,
    palette: Option<TimingPalette>,
    /// The lanes the cross-probe lights (#3522 W6).
    marks: super::probe::LaneMarks,
    revision: u64,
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

    #[must_use]
    pub fn get(&self, diagram: uuid::Uuid) -> Option<&ShownTiming> {
        self.shown.get(&diagram)
    }

    /// The caption under `diagram` ("WaveJSON · name · scale 100 %").
    #[must_use]
    pub fn caption(&self, diagram: uuid::Uuid) -> Option<&str> {
        self.captions.get(&diagram).map(String::as_str)
    }

    /// The live palette the drawings were asked for.
    #[must_use]
    pub fn palette(&self) -> Option<&TimingPalette> {
        self.palette.as_ref()
    }

    /// Show `shown` for `diagram`; `false` when it was shown already.
    pub fn set(&mut self, diagram: uuid::Uuid, shown: ShownTiming) -> bool {
        if self.shown.get(&diagram) == Some(&shown) {
            return false;
        }
        self.shown.insert(diagram, shown);
        self.revision += 1;
        true
    }

    /// Caption `diagram` with `caption`; `false` when it was already.
    pub fn set_caption(&mut self, diagram: uuid::Uuid, caption: String) -> bool {
        if self.captions.get(&diagram) == Some(&caption) {
            return false;
        }
        self.captions.insert(diagram, caption);
        self.revision += 1;
        true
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

    /// Forget the diagrams `keep` says no to (gone from every open sheet).
    pub fn retain(&mut self, keep: impl Fn(uuid::Uuid) -> bool) {
        let before = (self.shown.len(), self.captions.len());
        self.shown.retain(|id, _| keep(*id));
        self.captions.retain(|id, _| keep(*id));
        if (self.shown.len(), self.captions.len()) != before {
            self.revision += 1;
        }
    }

    /// The last good source of every diagram that drew, for an export.
    #[must_use]
    pub fn last_good(&self) -> TimingLastGood {
        let mut last_good = TimingLastGood::default();
        for (diagram, shown) in &self.shown {
            if let Some(source) = &shown.last_good_source {
                last_good.insert(*diagram, Arc::clone(source));
            }
        }
        last_good
    }
}

/// Everything the slice keeps; boxed on `UiState`.
#[derive(Debug, Default)]
pub struct TimingDiagrams {
    /// The drawings by key that an open sheet still asks for.
    pub(crate) drawn: HashMap<TimingKey, Arc<TimingOutcome>>,
    /// Keys a running task draws.
    pub(crate) pending: HashSet<TimingKey>,
    /// What the canvas draws.
    pub renders: TimingRenders,
    /// How many drawings were asked for this session.
    pub drawings: u64,
    /// The lane under the pointer and what the probe line says (#3522 W6).
    pub probe: super::probe::LaneProbe,
    /// The lane whose net list is open in Properties ▸ Lanes and nets.
    pub lane_pick: Option<(uuid::Uuid, u32)>,
}
