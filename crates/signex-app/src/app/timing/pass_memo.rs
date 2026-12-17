//! What the timing pass after every update worked out for each diagram, and
//! from what (#3748): a diagram whose sheet revision, palette and text size
//! did not move keeps its key without hashing its source again, and one
//! whose caption inputs did not move keeps its caption without rendering
//! it again. A typed Source draft is hashed on every pass.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_output::timing::TimingPalette;

use super::state::TimingKey;

#[cfg(test)]
thread_local! {
    /// Test probe: how many source keys and captions this thread worked out.
    pub(crate) static TIMING_PASS_WORK: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn count_work() {
    TIMING_PASS_WORK.with(|work| work.set(work.get() + 1));
}

/// What a stored source's key depends on besides the source, which the
/// sheet's engine revision stands for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct KeyInputs {
    pub revision: u64,
    pub palette: TimingPalette,
    pub text_mm_bits: u64,
}

/// Where a caption is read: the sheet's engine revision, the diagram's
/// index on the sheet and the language.
pub(crate) type CaptionAt = (u64, usize, &'static str);

/// What a caption depends on: the sheet (name, scale, order), the
/// diagram's place on it, the language and the head text shown.
#[derive(Debug, Clone, PartialEq)]
struct CaptionInputs {
    revision: u64,
    index: usize,
    locale: &'static str,
    head: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct DiagramMemo {
    key: Option<(KeyInputs, TimingKey)>,
    caption: Option<CaptionInputs>,
}

/// Per sheet file and diagram id, as the renders are kept.
#[derive(Debug, Clone, Default)]
pub(crate) struct PassMemo {
    by_sheet: HashMap<PathBuf, HashMap<uuid::Uuid, DiagramMemo>>,
}

impl PassMemo {
    fn get(&self, sheet: &Path, diagram: uuid::Uuid) -> Option<&DiagramMemo> {
        self.by_sheet.get(sheet)?.get(&diagram)
    }

    /// Called only when something moved, so the path copy is not per pass.
    fn entry(&mut self, sheet: &Path, diagram: uuid::Uuid) -> &mut DiagramMemo {
        self.by_sheet
            .entry(sheet.to_path_buf())
            .or_default()
            .entry(diagram)
            .or_default()
    }

    /// The key of the diagram's source: kept when `inputs` did not move,
    /// else `compute`d. `None` inputs (a typed draft) always compute.
    pub(crate) fn key(
        &mut self,
        sheet: &Path,
        diagram: uuid::Uuid,
        inputs: Option<KeyInputs>,
        compute: impl FnOnce() -> TimingKey,
    ) -> TimingKey {
        let kept = self.get(sheet, diagram).and_then(|memo| memo.key);
        if let (Some(inputs), Some((kept_inputs, key))) = (inputs, kept)
            && inputs == kept_inputs
        {
            return key;
        }
        #[cfg(test)]
        count_work();
        let key = compute();
        self.entry(sheet, diagram).key = inputs.map(|inputs| (inputs, key));
        key
    }

    /// Whether the diagram's caption must be rendered again: something it
    /// depends on moved since [`Self::caption_rendered`].
    pub(crate) fn caption_moved(
        &self,
        sheet: &Path,
        diagram: uuid::Uuid,
        (revision, index, locale): CaptionAt,
        head: Option<&str>,
    ) -> bool {
        let Some(kept) = self.get(sheet, diagram).and_then(|m| m.caption.as_ref()) else {
            return true;
        };
        kept.revision != revision
            || kept.index != index
            || kept.locale != locale
            || kept.head.as_deref() != head
    }

    /// The caption was rendered from these inputs.
    pub(crate) fn caption_rendered(
        &mut self,
        sheet: &Path,
        diagram: uuid::Uuid,
        (revision, index, locale): CaptionAt,
        head: Option<&str>,
    ) {
        #[cfg(test)]
        count_work();
        self.entry(sheet, diagram).caption = Some(CaptionInputs {
            revision,
            index,
            locale,
            head: head.map(str::to_string),
        });
    }

    /// Forget the diagrams `keep` says no to, as the renders do.
    pub(crate) fn retain(&mut self, keep: impl Fn(&Path, uuid::Uuid) -> bool) {
        for (sheet, on_sheet) in &mut self.by_sheet {
            on_sheet.retain(|id, _| keep(sheet, *id));
        }
        self.by_sheet.retain(|_, on_sheet| !on_sheet.is_empty());
    }
}
