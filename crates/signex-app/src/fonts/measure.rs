//! The shaper the geometry measures text with (#510).
//!
//! One `TextMeasurer` for the process, built on the startup scan's worker
//! thread beside the installed-font catalog so nothing on the update thread
//! ever builds a font system. [`shaped_advance_em`] returns `None` until it
//! exists. Results are cached per (cut, family, text): hit-testing asks for the
//! same label many times a second.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use signex_gfx::pipeline::text_measure::TextMeasurer;
use signex_types::font::FaceStyle;

static MEASURER: OnceLock<Mutex<TextMeasurer>> = OnceLock::new();
static CAP_HEIGHTS: Mutex<Option<HashMap<String, Option<f32>>>> = Mutex::new(None);
/// Per (family, italic): the weight a bold text there draws in.
type HeldWeights = HashMap<(String, bool), Option<u16>>;
static HELD_WEIGHTS: Mutex<Option<HeldWeights>> = Mutex::new(None);
/// Per family, then per text: a hit looks both up by `&str`, no allocation.
type AdvanceCache = HashMap<String, HashMap<String, f32>>;
/// One [`AdvanceCache`] per cut, by [`FaceStyle::index`].
static CACHE: Mutex<Option<[AdvanceCache; 4]>> = Mutex::new(None);

/// Most texts kept per family; at the cap half of that family's entries go
/// (a miss only costs one shaping, so which half does not matter).
const CACHE_CAP: usize = 8192;

/// Build the measurer with the bundled faces and the machine's fonts, the
/// set the renderer shapes with. Slow; run it off the update thread.
pub fn install_blocking() {
    MEASURER.get_or_init(|| Mutex::new(TextMeasurer::new(&super::bundled::BUNDLED_FONTS, true)));
    signex_types::font::set_cap_height_resolver(cap_height_per_em);
    signex_types::font::set_advance_resolver(shaped_advance_em_styled);
    signex_types::font::set_family_resolver(resolve_for_export);
}

/// Cap height over em of an installed family, read once per family from the
/// measurer's font database (#1797). `None` before the measurer exists (not
/// cached, so the next call retries) and for a family with no usable face.
pub fn cap_height_per_em(family: &str) -> Option<f32> {
    let measurer = MEASURER.get()?;
    let mut cache = CAP_HEIGHTS.lock().unwrap_or_else(|e| e.into_inner());
    let map = cache.get_or_insert_with(HashMap::new);
    if let Some(&ratio) = map.get(family) {
        return ratio;
    }
    let ratio = measurer
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .cap_height_per_em(family);
    map.insert(family.to_string(), ratio);
    ratio
}

/// The face the canvas draws a text in, as the exports pick it too.
fn resolve_for_export(item: Option<&str>, document: Option<&str>) -> Option<String> {
    super::resolve::resolve_installed(item, document).map(|family| family.to_string())
}

/// The weight a bold text in `family` draws in: the family's face nearest
/// bold, from the measurer's font database (#4403 review). `None` before the
/// measurer exists and for a family with no face there.
/// Read once per family and slant: the canvas asks for every bold text it
/// draws.
pub fn held_bold_weight(family: &str, italic: bool) -> Option<u16> {
    let measurer = MEASURER.get()?;
    let mut cache = HELD_WEIGHTS.lock().unwrap_or_else(|e| e.into_inner());
    let map = cache.get_or_insert_with(HashMap::new);
    if let Some(&weight) = map.get(&(family.to_string(), italic)) {
        return weight;
    }
    let weight = measurer
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .held_bold_weight(family, italic);
    map.insert((family.to_string(), italic), weight);
    weight
}

/// Whether the measurer exists yet.
pub fn installed() -> bool {
    MEASURER.get().is_some()
}

/// Width of `text` in em, shaped in `family`, or `None` before the measurer
/// is installed.
pub fn shaped_advance_em(text: &str, family: &str) -> Option<f32> {
    shaped_advance_em_styled(text, family, FaceStyle::REGULAR)
}

/// [`shaped_advance_em`] in the `style` cut of `family` (#4394).
pub fn shaped_advance_em_styled(text: &str, family: &str, style: FaceStyle) -> Option<f32> {
    let measurer = MEASURER.get()?;
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let map = &mut cache.get_or_insert_with(Default::default)[style.index()];
    if let Some(&em) = map.get(family).and_then(|texts| texts.get(text)) {
        return Some(em);
    }
    let em = measurer
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .advance_em_styled(text, family, style.bold, style.italic);
    let texts = map.entry(family.to_string()).or_default();
    if texts.len() >= CACHE_CAP {
        let evict: Vec<String> = texts.keys().take(CACHE_CAP / 2).cloned().collect();
        for key in evict {
            texts.remove(&key);
        }
    }
    texts.insert(text.to_string(), em);
    Some(em)
}

/// Teach the measurer a project's font file (#3358), then forget the widths
/// and cap heights read before it was there: a family that was missing was
/// measured in the stand-in. Does nothing before the measurer exists; the
/// scan builds it and a later load adds the face. Blocking; run it on a
/// worker.
pub fn add_font(bytes: std::sync::Arc<Vec<u8>>) {
    let Some(measurer) = MEASURER.get() else {
        return;
    };
    measurer
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .add_font(bytes);
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *CAP_HEIGHTS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *HELD_WEIGHTS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The bundled faces only, so tests and headless runs do not depend on the
/// machine's fonts.
pub fn install_hermetic() {
    MEASURER.get_or_init(|| Mutex::new(TextMeasurer::new(&super::bundled::BUNDLED_FONTS, false)));
    signex_types::font::set_cap_height_resolver(cap_height_per_em);
    signex_types::font::set_advance_resolver(shaped_advance_em_styled);
    signex_types::font::set_family_resolver(resolve_for_export);
}
