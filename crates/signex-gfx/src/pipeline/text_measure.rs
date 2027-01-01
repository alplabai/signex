//! Shaped text width, measured with the same shaper the text pipeline draws
//! with (#510).
//!
//! Selection boxes and label flags are sized in the app, but the text inside
//! them is shaped in whatever family the document names. A proportional face
//! is not `chars x advance`, so the width has to come from the shaper: this
//! runs the pipeline's own `shaped_buffer` / `held_attrs` for the
//! family and reads the laid-out width.

use super::text::{measure_text_bounds_px, shaped_buffer};
use crate::primitive::text::TextItem;

/// Size the measurement shapes at. Widths scale linearly with size, so this
/// only fixes the unit; large enough that hinting does not round the advance.
const PROBE_PX: f32 = 100.0;

/// A font system holding the faces text is drawn with.
pub struct TextMeasurer {
    font_system: cryoglyph::FontSystem,
    weights: super::held_weight::WeightRanges,
}

impl TextMeasurer {
    /// `bundled` are the faces compiled into the app. `with_system_fonts`
    /// adds the machine's installed fonts, as the renderer's font system has;
    /// tests pass `false` to stay hermetic.
    pub fn new(bundled: &[&'static [u8]], with_system_fonts: bool) -> Self {
        let mut db = cryoglyph::fontdb::Database::new();
        if with_system_fonts {
            db.load_system_fonts();
        }
        for font in bundled {
            db.load_font_source(cryoglyph::fontdb::Source::Binary(std::sync::Arc::new(
                *font,
            )));
        }
        Self {
            font_system: cryoglyph::FontSystem::new_with_locale_and_db("en-US".to_string(), db),
            weights: Default::default(),
        }
    }

    /// Add a face loaded after startup (a project's font file, #3358), so
    /// text in its family measures with it.
    pub fn add_font(&mut self, font: std::sync::Arc<Vec<u8>>) {
        self.font_system
            .db_mut()
            .load_font_source(cryoglyph::fontdb::Source::Binary(font));
    }

    /// Cap height over em of the installed `family` (#1797): the face's
    /// OS/2 `sCapHeight`, else the height of its `H` outline. `None` when no
    /// installed face carries that name or neither reading works.
    pub fn cap_height_per_em(&self, family: &str) -> Option<f32> {
        let db = self.font_system.db();
        let query = cryoglyph::fontdb::Query {
            families: &[cryoglyph::fontdb::Family::Name(family)],
            ..Default::default()
        };
        let id = db.query(&query)?;
        db.with_face_data(id, |data, index| {
            ttf_parser::Face::parse(data, index)
                .ok()
                .and_then(|face| cap_height_ratio(&face))
        })?
    }

    /// The weight a bold text in `family` draws in: the family's face
    /// nearest bold (#4403 review). `None` when no face of `family` is held.
    pub fn held_bold_weight(&mut self, family: &str, italic: bool) -> Option<u16> {
        let bold = cryoglyph::fontdb::Weight::BOLD;
        let db = self.font_system.db();
        super::held_weight::held_weight(db, &mut self.weights, family, italic, bold)
            .map(|weight| weight.0)
    }

    /// Width of `text` in em, single line, shaped in `family`.
    pub fn advance_em(&mut self, text: &str, family: &str) -> f32 {
        self.advance_em_styled(text, family, false, false)
    }

    /// [`Self::advance_em`] in the bold and/or italic cut, the face
    /// `held_attrs` draws such text in.
    pub fn advance_em_styled(&mut self, text: &str, family: &str, bold: bool, italic: bool) -> f32 {
        let item = TextItem {
            content: text.to_string(),
            family: Some(family.into()),
            bold,
            italic,
            ..Default::default()
        };
        let db = self.font_system.db();
        let attrs = super::held_weight::held_attrs(db, &mut self.weights, &item, family);
        let metrics = cryoglyph::Metrics::new(PROBE_PX, PROBE_PX * 1.2);
        let buffer = shaped_buffer(
            &mut self.font_system,
            &item,
            metrics,
            &attrs,
            [NO_WRAP_PX, NO_WRAP_PX],
        );
        measure_text_bounds_px(&buffer)[0] / PROBE_PX
    }
}

/// A wrap width no text reaches: sheet text is never wrapped.
pub(crate) const NO_WRAP_PX: f32 = 1.0e7;

/// `sCapHeight / unitsPerEm`, falling back to the bounding box of `H`.
fn cap_height_ratio(face: &ttf_parser::Face<'_>) -> Option<f32> {
    let upm = f32::from(face.units_per_em());
    let cap = face.capital_height().filter(|&cap| cap > 0).or_else(|| {
        let h = face.glyph_index('H')?;
        face.glyph_bounding_box(h)
            .map(|b| b.y_max)
            .filter(|&y| y > 0)
    })?;
    (upm > 0.0).then(|| f32::from(cap) / upm)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measurer() -> TextMeasurer {
        TextMeasurer::new(
            &[
                include_bytes!("../../tests/fonts/Iosevka-Regular.ttf"),
                include_bytes!("../../../signex-app/assets/fonts/Roboto-Regular.ttf"),
            ],
            false,
        )
    }

    #[test]
    fn a_monospace_face_advances_the_same_for_every_glyph() {
        let mut m = measurer();
        let narrow = m.advance_em("iiiiiiii", "Iosevka");
        let wide = m.advance_em("WWWWWWWW", "Iosevka");
        assert!((narrow - wide).abs() < 1e-3, "{narrow} vs {wide}");
    }

    #[test]
    fn a_proportional_face_does_not() {
        let mut m = measurer();
        let narrow = m.advance_em("iiiiiiii", "Roboto");
        let wide = m.advance_em("WWWWWWWW", "Roboto");
        assert!(wide > narrow * 2.0, "{narrow} vs {wide}");
    }

    /// #4394 — bold text is measured in the bold cut it is drawn in.
    #[test]
    fn a_bold_request_measures_the_bold_cut() {
        let mut m = TextMeasurer::new(
            &[
                include_bytes!("../../../signex-app/assets/fonts/Roboto-Regular.ttf"),
                include_bytes!("../../../signex-app/assets/fonts/Roboto-Bold.ttf"),
            ],
            false,
        );
        let regular = m.advance_em("Bold body text", "Roboto");
        let bold = m.advance_em_styled("Bold body text", "Roboto", true, false);
        assert!(bold > regular + 0.02, "{regular} em vs {bold} em");
    }

    /// #4403 review: bold in a family with no bold face stays in the family,
    /// in its nearest weight, with the machine's fonts loaded and any
    /// installed copy of the family removed, so a system bold cannot stand
    /// in. In a monospace family eight `i` and eight `W` are equally wide.
    #[test]
    fn bold_in_a_family_with_no_bold_face_stays_in_the_family() {
        let mut m = TextMeasurer::new(&[], true);
        let named = |face: &cryoglyph::fontdb::FaceInfo| {
            (face.families.iter()).any(|(name, _)| name.eq_ignore_ascii_case("JetBrains Mono"))
        };
        let installed: Vec<_> = (m.font_system.db().faces())
            .filter(|face| named(face))
            .map(|face| face.id)
            .collect();
        for id in installed {
            m.font_system.db_mut().remove_face(id);
        }
        for font in [
            &include_bytes!("../../../signex-app/assets/fonts/JetBrainsMono-Regular.ttf")[..],
            &include_bytes!("../../../signex-app/assets/fonts/JetBrainsMono-Medium.ttf")[..],
        ] {
            m.add_font(std::sync::Arc::new(font.to_vec()));
        }
        assert_eq!(m.held_bold_weight("JetBrains Mono", false), Some(500));
        let narrow = m.advance_em_styled("iiiiiiii", "JetBrains Mono", true, false);
        let wide = m.advance_em_styled("WWWWWWWW", "JetBrains Mono", true, false);
        assert!((narrow - wide).abs() < 1e-3, "bold: {narrow} vs {wide}");
    }

    static SYSTEM: std::sync::OnceLock<std::sync::Mutex<TextMeasurer>> = std::sync::OnceLock::new();

    fn system_cap_height(family: &str) -> Option<f32> {
        SYSTEM
            .get_or_init(|| std::sync::Mutex::new(TextMeasurer::new(&[], true)))
            .lock()
            .ok()?
            .cap_height_per_em(family)
    }

    /// #1797 — a system family is sized by its own cap height: a 1.27 mm
    /// label's capitals measure 1.27 mm, as in the bundled faces. Skips when
    /// the machine has none of the common sans faces.
    #[test]
    fn a_system_family_label_measures_its_requested_cap_height() {
        use crate::primitive::text::{TextSizePolicy, text_px_in};
        signex_types::font::set_cap_height_resolver(system_cap_height);
        let Some(family) = ["DejaVu Sans", "Liberation Sans", "Arial", "Helvetica"]
            .into_iter()
            .find(|f| system_cap_height(f).is_some())
        else {
            eprintln!("no common system font installed; skipping");
            return;
        };
        // The reading must be the face's real capital height, not the 0.72
        // fallback: measure the `H` outline independently.
        let mut db = cryoglyph::fontdb::Database::new();
        db.load_system_fonts();
        let id = db
            .query(&cryoglyph::fontdb::Query {
                families: &[cryoglyph::fontdb::Family::Name(family)],
                ..Default::default()
            })
            .expect("face");
        let outline = db
            .with_face_data(id, |data, index| {
                let face = ttf_parser::Face::parse(data, index).ok()?;
                let h = face.glyph_bounding_box(face.glyph_index('H')?)?;
                Some(f32::from(h.y_max) / f32::from(face.units_per_em()))
            })
            .flatten()
            .expect("H outline");

        let policy = TextSizePolicy::new(0.0, f32::INFINITY);
        let em_px = text_px_in(1.27, 10.0, policy, Some(family));
        let cap_px = em_px * outline;
        assert!((cap_px - 12.7).abs() < 0.03, "{family}: {cap_px} px");
    }
}
