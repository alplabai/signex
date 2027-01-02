//! The String panel (#2373, #2523, mockup row 100): under the illustration, the text
//! across the full width, its layer, position, height and rotation, and
//! quick rotation steps.

use iced::widget::{container, row};
use iced::{Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};

use super::drawing::text as dt;
use super::linked::{
    Segment, illustration, linked, linked_row, prefixed, segments, two_fields, unit, with_unit,
};
use super::mask::{flag_box, greyed_unless};
use super::rows::{
    Look, Section, any_layer_row, field, input, input_hinted, labelled, labelled_text, stack,
    sunken_value, with_tip,
};
use super::{
    PcbPrimitiveMsg, PrimitiveField as F, PrimitiveFlag, SP, TS, TextFacts, format_number,
};
use crate::panels::{PanelContext, PanelMsg, form_look};
use signex_widgets::Label;

/// The quick rotation steps, in degrees.
const QUICK_TURNS: [u32; 4] = [0, 90, 180, 270];

pub(super) fn view<'a>(ctx: &'a PanelContext, f: &'a TextFacts) -> Element<'a, PanelMsg> {
    let look = Look::of(ctx);
    let drawing = illustration(look, &f.common, dt::illustration(f, &ctx.i18n));
    stack(vec![Some(drawing), properties(look, f)])
}

fn properties<'a>(look: Look<'a>, f: &'a TextFacts) -> Option<Element<'a, PanelMsg>> {
    let common = &f.common;
    let mut s = Section::new(look, ids::PCB_PRIM_PROPERTIES).collapsible(
        "pcb_prim.text.properties",
        false,
        None,
    );
    if f.in_footprint {
        free_text_facts(look, f, &mut s);
        mirror_rows(look, f, &mut s);
        face_rows(look, f, &mut s);
        return s.finish();
    }
    // The text first, across the full width and a step taller.
    let text = input(common, F::Text, f.text.clone(), look)
        .size(TS.label)
        .padding([SP.s + SP.xs, SP.s])
        .style(form_look::text_input_style);
    s.push(
        common,
        ids::PCB_PRIM_TEXT,
        linked(
            look,
            common,
            dt::TEXT,
            container(text)
                .padding(crate::kit::inset::vertical(SP.xs))
                .width(Length::Fill)
                .boxed(),
        ),
    );
    s.push(
        common,
        ids::PCB_PRIM_LAYER,
        linked(
            look,
            common,
            dt::LAYER,
            any_layer_row(look, common, &f.layers, f.layer.as_ref()),
        ),
    );
    mirror_rows(look, f, &mut s);
    // Where a string not placed yet goes is the pointer's.
    if !common.target.is_placement() {
        s.push(
            common,
            ids::PCB_PRIM_STRING_POSITION,
            linked_row(
                look,
                common,
                dt::POSITION,
                ids::PCB_PRIM_STRING_POSITION,
                two_fields(
                    prefixed(look, common, F::X, f.x, ids::PCB_PRIM_X),
                    prefixed(look, common, F::Y, f.y, ids::PCB_PRIM_Y),
                    unit(look, ids::PCB_PRIM_UNIT_MM),
                ),
            ),
        );
    }
    geometry_rows(look, f, &mut s);
    // The face is a placed string's; the placement form keeps its fields.
    if !common.target.is_placement() {
        face_rows(look, f, &mut s);
    }
    s.finish()
}

/// A footprint's free text (#4582): its words, layer, position, height and
/// rotation as the footprint places them, read-only.
fn free_text_facts<'a>(look: Look<'a>, f: &'a TextFacts, s: &mut Section<'a>) {
    let common = &f.common;
    let shown = |v: Option<f64>| UserText::new(v.map(format_number).unwrap_or_default());
    let fact = |id, value: UserText| labelled(look, id, sunken_value(look, value));
    let words = UserText::new(f.text.clone().unwrap_or_default());
    s.push(common, ids::PCB_PRIM_TEXT, fact(ids::PCB_PRIM_TEXT, words));
    let label = f.layer.as_ref().map(|l| l.label.clone());
    let label = UserText::new(label.unwrap_or_default());
    let layer = fact(ids::PCB_PRIM_LAYER, label);
    s.push(common, ids::PCB_PRIM_LAYER, layer);
    let mm_unit = || unit(look, ids::PCB_PRIM_UNIT_MM);
    let mm = |v: Option<f64>| with_unit(sunken_value(look, shown(v)), mm_unit());
    s.push(
        common,
        ids::PCB_PRIM_STRING_POSITION,
        labelled(
            look,
            ids::PCB_PRIM_STRING_POSITION,
            row![mm(f.x), mm(f.y)].spacing(SP.s).boxed(),
        ),
    );
    s.push(
        common,
        ids::PCB_PRIM_TEXT_HEIGHT,
        labelled(look, ids::PCB_PRIM_TEXT_HEIGHT, mm(f.height)),
    );
    let degrees = with_unit(
        sunken_value(look, shown(f.rotation)),
        unit(look, ids::PCB_PRIM_UNIT_DEGREES),
    );
    s.push(
        common,
        ids::PCB_PRIM_ROTATION,
        labelled(look, ids::PCB_PRIM_ROTATION, degrees),
    );
}

/// The Mirrored fact while the layer's side decides it (mockup row 100)
/// and, for a placed string, the Mirror row that sets its own (#4503).
fn mirror_rows<'a>(look: Look<'a>, f: &'a TextFacts, s: &mut Section<'a>) {
    let common = &f.common;
    if f.is_mirrored_by_side() {
        s.push(
            common,
            ids::PCB_PRIM_STRING_MIRRORED,
            labelled_text(
                look,
                UserText::new(String::new()),
                sunken_value(look, look.t(ids::PCB_PRIM_STRING_MIRRORED)),
            ),
        );
    }
    // A string not placed yet follows its layer's side.
    if !common.target.is_placement() {
        s.push(
            common,
            ids::PCB_PRIM_STRING_MIRROR,
            labelled(
                look,
                ids::PCB_PRIM_STRING_MIRROR,
                with_tip(
                    look,
                    mirror_choices(look, f),
                    ids::PCB_PRIM_STRING_MIRROR_TIP,
                ),
            ),
        );
    }
}

/// A board string's Height and Rotation fields and the quick turns.
fn geometry_rows<'a>(look: Look<'a>, f: &'a TextFacts, s: &mut Section<'a>) {
    let common = &f.common;
    s.push(
        common,
        ids::PCB_PRIM_TEXT_HEIGHT,
        linked_row(
            look,
            common,
            dt::HEIGHT,
            ids::PCB_PRIM_TEXT_HEIGHT,
            with_unit(
                field(
                    common,
                    F::TextHeight,
                    f.height.map(format_number),
                    None,
                    look,
                ),
                unit(look, ids::PCB_PRIM_UNIT_MM),
            ),
        ),
    );
    s.push(
        common,
        ids::PCB_PRIM_ROTATION,
        labelled(
            look,
            ids::PCB_PRIM_ROTATION,
            with_unit(
                field(
                    common,
                    F::Rotation,
                    f.rotation.map(format_number),
                    None,
                    look,
                ),
                unit(look, ids::PCB_PRIM_UNIT_DEGREES),
            ),
        ),
    );
    s.push(
        common,
        ids::PCB_PRIM_ROTATION,
        labelled_text(
            look,
            UserText::new(String::new()),
            with_tip(
                look,
                quick_turns(look, f),
                ids::PCB_PRIM_STRING_QUICK_ROTATION,
            ),
        ),
    );
}

/// Font, Bold and Italic (live only for a TrueType family), Inverted and,
/// for an inverted string, its margin (#4383) and saved box size (#4585).
fn face_rows<'a>(look: Look<'a>, f: &'a TextFacts, s: &mut Section<'a>) {
    let (common, face) = (&f.common, &f.face);
    let font =
        input(common, F::FontFamily, face.font.clone(), look).style(form_look::text_input_style);
    s.push(
        common,
        ids::PCB_PRIM_STRING_FONT,
        labelled(
            look,
            ids::PCB_PRIM_STRING_FONT,
            with_tip(look, font.boxed(), ids::PCB_PRIM_STRING_FONT_TIP),
        ),
    );
    let truetype = face.font.as_deref().is_some_and(|font| !font.is_empty());
    let styles = row![
        flag_box(
            look,
            common,
            PrimitiveFlag::Bold,
            ids::PCB_PRIM_STRING_BOLD,
            face.bold,
            ids::PCB_PRIM_STRING_BOLD_TIP
        ),
        flag_box(
            look,
            common,
            PrimitiveFlag::Italic,
            ids::PCB_PRIM_STRING_ITALIC,
            face.italic,
            ids::PCB_PRIM_STRING_ITALIC_TIP
        ),
    ]
    .spacing(look.ctx.text_scale.spacing.m);
    s.push(
        common,
        ids::PCB_PRIM_STRING_BOLD,
        labelled_text(
            look,
            UserText::new(String::new()),
            greyed_unless(look, truetype, styles.boxed()),
        ),
    );
    s.push(
        common,
        ids::PCB_PRIM_STRING_INVERTED,
        labelled_text(
            look,
            UserText::new(String::new()),
            flag_box(
                look,
                common,
                PrimitiveFlag::Inverted,
                ids::PCB_PRIM_STRING_INVERTED,
                face.inverted,
                ids::PCB_PRIM_STRING_INVERTED_TIP,
            ),
        ),
    );
    if face.inverted == Some(true) {
        inverted_rows(look, f, s);
    }
}

/// An inverted string's margin (#4383) and saved box size (#4585).
fn inverted_rows<'a>(look: Look<'a>, f: &'a TextFacts, s: &mut Section<'a>) {
    let (common, face) = (&f.common, &f.face);
    let own = face.margin.flatten().map(format_number);
    // A saved box draws the knockout, so the margin is unused while one is
    // saved (#4585): shown, not edited.
    let margin = if matches!(face.inverted_box, Some(Some(_))) {
        let drawn = own.or(face.default_margin.map(format_number));
        sunken_value(look, UserText::new(drawn.unwrap_or_default()))
    } else {
        // A margin that follows the default shows it greyed in the empty
        // box; an empty Enter returns to it.
        let hint = match (face.margin, face.default_margin) {
            (Some(None), Some(default)) => Some(Label::from(UserText::new(format_number(default)))),
            (Some(None), None) => Some(Label::from(UserText::new(String::new()))),
            _ => None,
        };
        input_hinted(common, F::InvertedMargin, own, hint, look)
            .style(form_look::text_input_style)
            .boxed()
    };
    s.push(
        common,
        ids::PCB_PRIM_STRING_INVERTED_MARGIN,
        labelled(
            look,
            ids::PCB_PRIM_STRING_INVERTED_MARGIN,
            with_unit(margin, unit(look, ids::PCB_PRIM_UNIT_MM)),
        ),
    );
    // A saved box (#4585) is shown, not edited: it is the file's.
    if let Some(Some(saved)) = face.inverted_box {
        let size = t!(
            look.ctx.i18n,
            ids::PCB_PRIM_STRING_INVERTED_BOX_SIZE,
            "width" => format_number(saved.width),
            "height" => format_number(saved.height)
        );
        s.push(
            common,
            ids::PCB_PRIM_STRING_INVERTED_BOX,
            labelled(
                look,
                ids::PCB_PRIM_STRING_INVERTED_BOX,
                sunken_value(look, size),
            ),
        );
    }
}

/// The Mirror choices (#4503): By side (the layer's side decides, the
/// default), Mirrored and Not mirrored. A pick is one undo step; By side
/// removes the string's own mirror. Strings whose mirrors differ show none
/// on.
fn mirror_choices<'a>(look: Look<'a>, f: &'a TextFacts) -> Element<'a, PanelMsg> {
    let common = &f.common;
    let cells = [
        (None, ids::PCB_PRIM_STRING_MIRROR_BY_SIDE),
        (Some(true), ids::PCB_PRIM_STRING_MIRROR_ON),
        (Some(false), ids::PCB_PRIM_STRING_MIRROR_OFF),
    ]
    .into_iter()
    .map(|(own, label)| Segment {
        label: look.t(label),
        is_on: f.mirror == Some(own),
        msg: common
            .is_editable()
            .then(|| PcbPrimitiveMsg::StringMirrorPicked {
                target: common.target.clone(),
                own,
            }),
    })
    .collect();
    segments(cells)
}

/// 0°, 90°, 180° and 270°: a pick sets the Rotation as one undo step; the
/// step the rotation equals is on.
fn quick_turns<'a>(look: Look<'a>, f: &'a TextFacts) -> Element<'a, PanelMsg> {
    let common = &f.common;
    let turned = f.rotation.map(|r| r.rem_euclid(360.0));
    let cells = QUICK_TURNS
        .into_iter()
        .map(|degrees| Segment {
            label: t!(
                look.ctx.i18n,
                ids::PCB_PRIM_STRING_ROTATION_STEP,
                "degrees" => degrees
            ),
            is_on: turned.is_some_and(|r| (r - f64::from(degrees)).abs() < 1e-9),
            msg: common.is_editable().then(|| PcbPrimitiveMsg::ValuePicked {
                target: common.target.clone(),
                field: F::Rotation,
                value: f64::from(degrees),
            }),
        })
        .collect();
    segments(cells)
}

#[cfg(test)]
mod tests {
    use pcb_geom::ItemRef;
    use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
    use uuid::Uuid;

    use super::*;
    use crate::layout_probe::lay_out_texts;
    use crate::panels::pcb_primitive_properties::AreaLayerChoice;
    use crate::panels::pcb_primitive_properties::drawing::fixture;

    fn on(layer: Option<PcbLayer>) -> TextFacts {
        TextFacts {
            common: fixture::common(vec![ItemRef::Text(Uuid::from_u128(1))]),
            text: Some("SENSOR-NODE rev B".into()),
            x: Some(4.0),
            y: Some(38.2),
            height: Some(1.0),
            rotation: Some(0.0),
            layer: layer.map(|layer| AreaLayerChoice {
                layer,
                label: format!("{layer:?}"),
            }),
            layers: Vec::new(),
            face: Default::default(),
            mirror: Some(None),
            in_footprint: false,
        }
    }

    /// Mockup row 100 (Caner, 2026-11-24): a string reads mirrored when its
    /// layer is on the bottom side; a top, board-wide or mixed layer is not.
    #[test]
    fn a_string_on_a_bottom_layer_is_mirrored() {
        let bottom_silk = PcbLayer::Technical(TechnicalLayer::SilkscreenBottom);
        assert!(on(Some(bottom_silk)).is_mirrored());
        assert!(on(Some(PcbLayer::Copper(CopperLayer::Bottom))).is_mirrored());
        let top_silk = PcbLayer::Technical(TechnicalLayer::SilkscreenTop);
        assert!(!on(Some(top_silk)).is_mirrored());
        let mechanical = signex_types::pcb_layer::MechanicalLayer::new(1).unwrap();
        assert!(!on(Some(PcbLayer::Mechanical(mechanical))).is_mirrored());
        assert!(!on(None).is_mirrored(), "the strings' layers differ");
    }

    /// #4503: a string's own mirror wins over its layer's side, either
    /// way; strings whose mirrors differ are not read as mirrored.
    #[test]
    fn a_strings_own_mirror_wins_over_its_side() {
        let bottom = || on(Some(PcbLayer::Technical(TechnicalLayer::SilkscreenBottom)));
        let top = || on(Some(PcbLayer::Technical(TechnicalLayer::SilkscreenTop)));
        let own = |mut f: TextFacts, mirror| {
            f.mirror = mirror;
            f
        };
        assert!(!own(bottom(), Some(Some(false))).is_mirrored());
        assert!(own(top(), Some(Some(true))).is_mirrored());
        assert!(!own(bottom(), None).is_mirrored(), "the mirrors differ");
        assert!(bottom().is_mirrored_by_side());
        assert!(!own(bottom(), Some(Some(true))).is_mirrored_by_side());
        assert!(!top().is_mirrored_by_side());
    }

    /// #4503: a placed string shows the Mirror row with its three choices;
    /// the side's fact only while the string follows its side.
    #[test]
    fn the_panel_shows_the_mirror_choices_of_a_placed_string() {
        let (app, _boot) = crate::app::Signex::new();
        let ctx = app.document_view.panel_ctx.clone();
        let label = |id| t!(ctx.i18n, id).into_string();
        let texts = |f: &TextFacts| -> Vec<String> {
            let section = properties(Look::of(&ctx), f).expect("the section");
            (lay_out_texts(section, iced::Size::new(300.0, 1600.0)).into_iter())
                .map(|t| t.text)
                .collect()
        };
        let mut string = on(Some(PcbLayer::Technical(TechnicalLayer::SilkscreenBottom)));
        let shown = texts(&string);
        for id in [
            ids::PCB_PRIM_STRING_MIRROR,
            ids::PCB_PRIM_STRING_MIRROR_BY_SIDE,
            ids::PCB_PRIM_STRING_MIRROR_ON,
            ids::PCB_PRIM_STRING_MIRROR_OFF,
            ids::PCB_PRIM_STRING_MIRRORED,
        ] {
            assert!(shown.contains(&label(id)), "{}: {shown:?}", label(id));
        }
        string.mirror = Some(Some(false));
        let shown = texts(&string);
        assert!(shown.contains(&label(ids::PCB_PRIM_STRING_MIRROR)));
        let fact = label(ids::PCB_PRIM_STRING_MIRRORED);
        assert!(!shown.contains(&fact), "its own mirror, not the side's");
    }

    /// The panel says "Mirrored (bottom side)" for a bottom string only.
    #[test]
    fn the_panel_shows_the_mirrored_fact_for_a_bottom_string() {
        let (app, _boot) = crate::app::Signex::new();
        let ctx = app.document_view.panel_ctx.clone();
        let fact = t!(ctx.i18n, ids::PCB_PRIM_STRING_MIRRORED).into_string();
        let shows = |f: &TextFacts| {
            let section = properties(Look::of(&ctx), f).expect("the section");
            lay_out_texts(section, iced::Size::new(300.0, 1200.0))
                .iter()
                .any(|t| t.text == fact)
        };
        let bottom = on(Some(PcbLayer::Technical(TechnicalLayer::SilkscreenBottom)));
        assert!(shows(&bottom), "a bottom string is mirrored");
        let top = on(Some(PcbLayer::Technical(TechnicalLayer::SilkscreenTop)));
        assert!(!shows(&top), "a top string is not");
    }

    /// #4383: a placed string shows its Font and Inverted rows; the Margin
    /// row only while it is inverted.
    #[test]
    fn the_panel_shows_the_face_rows_and_the_margin_of_an_inverted_string() {
        let (app, _boot) = crate::app::Signex::new();
        let ctx = app.document_view.panel_ctx.clone();
        let label = |id| t!(ctx.i18n, id).into_string();
        let texts = |f: &TextFacts| -> Vec<String> {
            let section = properties(Look::of(&ctx), f).expect("the section");
            (lay_out_texts(section, iced::Size::new(300.0, 1600.0)).into_iter())
                .map(|t| t.text)
                .collect()
        };
        let mut string = on(Some(PcbLayer::Technical(TechnicalLayer::SilkscreenTop)));
        string.face.font = Some("Roboto".into());
        string.face.inverted = Some(false);
        let shown = texts(&string);
        for id in [ids::PCB_PRIM_STRING_FONT, ids::PCB_PRIM_STRING_INVERTED] {
            assert!(shown.contains(&label(id)), "{shown:?}");
        }
        let margin = label(ids::PCB_PRIM_STRING_INVERTED_MARGIN);
        assert!(!shown.contains(&margin), "not inverted: no margin row");
        string.face.inverted = Some(true);
        string.face.margin = Some(Some(0.25));
        assert!(texts(&string).contains(&margin));
    }

    /// #4585: an inverted string that saves a box shows its size, width
    /// then height, read-only; one that saves none shows no such row.
    #[test]
    fn the_panel_shows_the_saved_box_size_of_an_inverted_string() {
        let (app, _boot) = crate::app::Signex::new();
        let ctx = app.document_view.panel_ctx.clone();
        let texts = |f: &TextFacts| -> Vec<String> {
            let section = properties(Look::of(&ctx), f).expect("the section");
            (lay_out_texts(section, iced::Size::new(300.0, 1600.0)).into_iter())
                .map(|t| t.text)
                .collect()
        };
        let row = t!(ctx.i18n, ids::PCB_PRIM_STRING_INVERTED_BOX).into_string();
        let mut string = on(Some(PcbLayer::Technical(TechnicalLayer::SilkscreenTop)));
        string.face.inverted = Some(true);
        string.face.inverted_box = Some(None);
        assert!(!texts(&string).contains(&row), "no box saved: no row");
        string.face.inverted_box = Some(Some(signex_types::pcb_text_face::InvertedBox {
            width: 1.905,
            height: 1.27,
        }));
        let shown = texts(&string);
        assert!(shown.contains(&row), "{shown:?}");
        let size = t!(
            ctx.i18n,
            ids::PCB_PRIM_STRING_INVERTED_BOX_SIZE,
            "width" => format_number(1.905),
            "height" => format_number(1.27)
        )
        .into_string();
        assert!(shown.contains(&size), "{size}: {shown:?}");
    }

    /// The words of the strings the panel lays out as text: a field's
    /// value is in its input, not a text.
    fn laid_out(f: &TextFacts) -> Vec<String> {
        let (app, _boot) = crate::app::Signex::new();
        let ctx = app.document_view.panel_ctx.clone();
        let section = properties(Look::of(&ctx), f).expect("the section");
        (lay_out_texts(section, iced::Size::new(300.0, 1600.0)).into_iter())
            .map(|t| t.text)
            .collect()
    }

    /// #4585 review: while a box is saved the margin is unused, so it is
    /// shown, not edited.
    #[test]
    fn the_margin_of_a_string_with_a_saved_box_is_read_only() {
        let mut string = on(Some(PcbLayer::Technical(TechnicalLayer::SilkscreenTop)));
        string.face.inverted = Some(true);
        string.face.margin = Some(Some(0.25));
        string.face.inverted_box = Some(None);
        assert!(!laid_out(&string).contains(&"0.25".to_string()), "a field");
        string.face.inverted_box = Some(Some(signex_types::pcb_text_face::InvertedBox {
            width: 2.0,
            height: 1.0,
        }));
        let shown = laid_out(&string);
        assert!(shown.contains(&"0.25".to_string()), "a fact: {shown:?}");
    }

    /// #4582: a footprint's free text shows its words as a fact, and its
    /// Mirror and face rows as a board string's.
    #[test]
    fn a_free_text_shows_its_words_read_only_and_its_face_rows() {
        let (app, _boot) = crate::app::Signex::new();
        let label = |id| t!(app.document_view.panel_ctx.i18n, id).into_string();
        let mut string = on(Some(PcbLayer::Technical(TechnicalLayer::SilkscreenTop)));
        let words = "SENSOR-NODE rev B".to_string();
        assert!(!laid_out(&string).contains(&words), "a string's field");
        string.in_footprint = true;
        let shown = laid_out(&string);
        assert!(shown.contains(&words), "{shown:?}");
        for id in [
            ids::PCB_PRIM_STRING_MIRROR,
            ids::PCB_PRIM_STRING_FONT,
            ids::PCB_PRIM_STRING_INVERTED,
        ] {
            assert!(shown.contains(&label(id)), "{}: {shown:?}", label(id));
        }
    }
}
