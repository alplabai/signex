use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::schematic::{HAlign, Point, TextProp};

/// Captures Standard property metadata without forcing all callers off the legacy
/// key/value field map at once.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SchematicProperty {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub id: Option<u32>,
    #[serde(default)]
    pub text: Option<TextProp>,
    #[serde(default)]
    pub show_name: Option<bool>,
    #[serde(default)]
    pub do_not_autoplace: Option<bool>,
    /// Standard 10 property-level variant values: variant_name -> value.
    #[serde(default)]
    pub variant_overrides: BTreeMap<String, String>,
}

/// Captures Standard footprint property metadata while preserving the legacy
/// footprint `reference` and `value` compatibility fields.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PcbProperty {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub position: Option<Point>,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub font_size: Option<f64>,
    #[serde(default)]
    pub hidden: bool,
    /// Where the text's anchor sits along its line (#2368); centred when
    /// not saved.
    #[serde(default, skip_serializing_if = "is_centred")]
    pub justify: HAlign,
    /// The designator's or comment's TrueType family, weight, slant and
    /// inversion, as a board string's (#4383); each key written only when
    /// set.
    #[serde(flatten)]
    pub face: crate::pcb_text_face::BoardTextFace,
    /// Derived, never saved: the glyphs of `face`'s family, filled by
    /// `update` and by `signex-batch` as a board string's are (#4383). Read
    /// through [`PcbProperty::glyphs`]. Not compared.
    #[serde(skip)]
    pub drawn_glyphs: Option<std::sync::Arc<crate::pcb_text_face::DrawnGlyphs>>,
}

impl PartialEq for PcbProperty {
    fn eq(&self, other: &Self) -> bool {
        // Destructured so a new field fails to build until it is compared
        // (or, like the derived glyphs, said to be left out).
        let PcbProperty {
            key,
            value,
            position,
            rotation,
            layer,
            font_size,
            hidden,
            justify,
            face,
            drawn_glyphs: _,
        } = self;
        *key == other.key
            && *value == other.value
            && *position == other.position
            && *rotation == other.rotation
            && *layer == other.layer
            && *font_size == other.font_size
            && *hidden == other.hidden
            && *justify == other.justify
            && *face == other.face
    }
}

impl PcbProperty {
    /// The glyphs its TrueType family draws, when `update` drew them for
    /// what the text holds now; None as for [`crate::pcb::BoardText::glyphs`].
    pub fn glyphs(&self) -> Option<&crate::pcb_text_face::DrawnGlyphs> {
        self.current_glyphs().filter(|glyphs| glyphs.miss.is_none())
    }

    /// Why the text, in a TrueType family, is drawn in the stroke font,
    /// when the glyph pass said so for what it holds now.
    pub fn glyph_miss(&self) -> Option<&crate::pcb_text_face::GlyphMiss> {
        self.current_glyphs()?.miss.as_ref()
    }

    /// Whether the text is in a TrueType family and its glyphs are not
    /// worked out yet for what it holds now, as
    /// [`crate::pcb::BoardText::glyphs_pending`] says of a string.
    pub fn glyphs_pending(&self) -> bool {
        use crate::pcb_text_face::GlyphMiss;
        self.face.family().is_some()
            && self
                .current_glyphs()
                .is_none_or(|glyphs| glyphs.miss == Some(GlyphMiss::FontsLoading))
    }

    /// The derived glyphs, or the pass's refusal, when worked out for what
    /// the text holds now.
    pub fn current_glyphs(&self) -> Option<&crate::pcb_text_face::DrawnGlyphs> {
        let glyphs = self.drawn_glyphs.as_deref()?;
        let wanted = crate::pcb_text_face::GlyphSource::of_property(self)?;
        (glyphs.drawn_for == wanted).then_some(glyphs)
    }
}

fn is_centred(justify: &HAlign) -> bool {
    *justify == HAlign::Center
}
