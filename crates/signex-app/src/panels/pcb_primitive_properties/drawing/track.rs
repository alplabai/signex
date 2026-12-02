//! The Track illustration (mockup row 95): a track run with its Width
//! callout, its net and the "layer · round ends" note; the run's ends take
//! the Ends row's cap, and a pair adds its partner track and a Gap callout
//! (#3361). While placing, a dashed run to the pointer and a cursor cross.

use iced::Point;
use signex_i18n::{I18n, UserText, ids, t};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_widgets::Label;
use signex_widgets::property_illustration::{Anchor, Illustration, Part, TextRole};

use super::{
    at, band, callout, canvas, cap_of, cross, dashed, keys, label, layer_ends_note, layer_label,
};
use crate::panels::pcb_primitive_properties::TrackFacts;
use crate::panels::pcb_primitive_properties::rows::fixed_mm;

/// The width a mixed or unknown selection is drawn with, mm.
const STAND_IN_WIDTH_MM: f64 = 0.2;
/// The gap between a pair's tracks drawn when it is unknown, mm.
const STAND_IN_GAP_MM: f64 = 0.15;
/// The drawn gap stays between these, view units, so it shows and fits.
const GAP_VIEW_RANGE: (f32, f32) = (4.0, 16.0);

/// How far the Gap label's baseline sits below the partner track's far edge,
/// view units: a label height and the dimension line's overhang.
const PARTNER_LABEL_DROP: f32 = 20.0;
/// How far a short dimension line runs past its span (about 1.1 captions
/// at the narrowest dock), view units; the Width label stays beyond it.
const TICK_REACH: f32 = 14.0;
/// A Width label's gap from the end of the tick, view units, and the room
/// its text takes above its baseline.
const WIDTH_LABEL_GAP: f32 = 3.0;
const WIDTH_LABEL_BODY: f32 = 15.0;
/// A span at least this long (view units) has its heads inside: no overhang.
const LONG_SPAN: f32 = 16.0;

/// Where the run's two levels sit: a pair's moves up to leave room for the
/// partner track and the Gap callout below it.
fn levels(is_pair: bool) -> (f32, f32) {
    if is_pair { (74.0, 44.0) } else { (96.0, 52.0) }
}

/// `points` moved `distance` to the right of the run's direction, the
/// corners mitred so the copy stays parallel.
fn offset_run(points: &[Point], distance: f32) -> Vec<Point> {
    let normal = |a: Point, b: Point| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = dx.hypot(dy).max(f32::EPSILON);
        (-dy / len, dx / len)
    };
    (0..points.len())
        .map(|i| {
            // An end has one side only: both normals are that side's, else
            // the missing one is zero and the end is pushed out twice as far.
            let prev = i.checked_sub(1).map(|p| normal(points[p], points[i]));
            let next = points.get(i + 1).map(|n| normal(points[i], *n));
            let (before, after) = match (prev, next) {
                (Some(p), Some(n)) => (p, n),
                (Some(side), None) | (None, Some(side)) => (side, side),
                (None, None) => ((0.0, 0.0), (0.0, 0.0)),
            };
            let (mx, my) = (before.0 + after.0, before.1 + after.1);
            let scale = distance * 2.0 / (mx * mx + my * my).max(f32::EPSILON);
            at(points[i].x + mx * scale, points[i].y + my * scale)
        })
        .collect()
}

/// The Gap callout across the space between a pair's tracks, from the first
/// track's lower edge at `edge_y`; its label, "Gap 0.150" or, while the gap
/// is not known (`gap_mm` is `None`), "Gap" alone, sits below the pair.
fn gap_callout(i18n: &I18n, edge_y: f32, gap: f32, ws: f32, gap_mm: Option<f64>) -> Part {
    let text: Label<'static> = match gap_mm {
        Some(mm) => t!(i18n, ids::PCB_PRIM_DRAWING_GAP_VALUE, "value" => fixed_mm(mm)).into(),
        None => t!(i18n, ids::PCB_PRIM_DRAWING_GAP).into(),
    };
    callout(
        at(40.0, edge_y),
        at(40.0, edge_y + gap),
        Some((
            text,
            at(40.0, edge_y + gap + ws + PARTNER_LABEL_DROP),
            Anchor::Middle,
        )),
        &[keys::PAIR_GAP],
    )
}

pub(in crate::panels::pcb_primitive_properties) fn illustration(
    i18n: &I18n,
    f: &TrackFacts,
) -> Illustration {
    let placing = f.common.target.is_placement();
    let pair = f.pair.as_ref().filter(|_| !placing);
    let (lower_y, upper_y) = levels(pair.is_some());
    let width = f.width.unwrap_or(STAND_IN_WIDTH_MM).max(0.01);
    let scale = (40.0_f64).min(20.0 / width);
    let ws = (width * scale) as f32;
    let end_x = if placing { 196.0 } else { 240.0 };
    let run = vec![
        at(22.0, lower_y),
        at(96.0, lower_y),
        at(140.0, upper_y),
        at(end_x, upper_y),
    ];
    let layer = f
        .layer
        .as_ref()
        .map_or(PcbLayer::Copper(CopperLayer::Top), |l| {
            PcbLayer::Copper(l.layer)
        });
    let (paint, cap) = (super::layer_paint(layer), cap_of(f.end_cap));
    let partner = pair.map(|p| {
        let gap_mm = p.gap_mm.unwrap_or(STAND_IN_GAP_MM).max(0.0);
        let gap = ((gap_mm * scale) as f32).clamp(GAP_VIEW_RANGE.0, GAP_VIEW_RANGE.1);
        (offset_run(&run, ws + gap), gap, p.gap_mm)
    });
    let mut drawing = canvas().part(band(
        run,
        ws,
        cap,
        paint,
        &[keys::WIDTH, keys::NET, keys::LAYER, keys::ENDS],
    ));
    if let Some((points, gap, gap_mm)) = partner {
        drawing = drawing
            .part(band(
                points,
                ws,
                cap,
                paint,
                &[keys::WIDTH, keys::LAYER, keys::ENDS],
            ))
            .part(gap_callout(i18n, lower_y + ws / 2.0, gap, ws, gap_mm));
    }
    if placing {
        drawing = drawing
            .part(dashed(at(196.0, upper_y), at(240.0, upper_y), &[]))
            .parts(cross(at(240.0, upper_y), 6.0, &[]))
            .part(label(
                at(240.0, upper_y - 10.0),
                t!(i18n, ids::PCB_PRIM_DRAWING_CURSOR),
                Anchor::Middle,
                TextRole::Note,
                &[],
            ));
    }
    let width_label = t!(i18n, ids::PCB_PRIM_DRAWING_WIDTH_VALUE, "value" => fixed_mm(width));
    // A pair's Width label goes above the run: the Gap callout takes below.
    // Either way it starts past the tick's end: a short tick overhangs.
    let reach = if ws < LONG_SPAN { TICK_REACH } else { 2.0 };
    let width_label_y = if pair.is_some() {
        lower_y - ws / 2.0 - reach - WIDTH_LABEL_GAP
    } else {
        lower_y + ws / 2.0 + reach + WIDTH_LABEL_BODY + WIDTH_LABEL_GAP
    };
    drawing = drawing.part(callout(
        at(60.0, lower_y - ws / 2.0),
        at(60.0, lower_y + ws / 2.0),
        Some((width_label.into(), at(60.0, width_label_y), Anchor::Middle)),
        &[keys::WIDTH],
    ));
    if let Some(name) = f.common.net_info.name.as_ref() {
        let net: Label<'static> = if placing {
            t!(i18n, ids::PCB_PRIM_DRAWING_NEXT, "net" => name.clone()).into()
        } else {
            UserText::new(name.clone()).into()
        };
        drawing = drawing.part(label(
            at(
                if placing { 168.0 } else { 190.0 },
                upper_y - ws / 2.0 - 9.0,
            ),
            net,
            Anchor::Middle,
            TextRole::Note,
            &[keys::NET],
        ));
    }
    let name = f.layer.as_ref().map_or("", |l| l.label.as_str());
    let place = f
        .layer
        .as_ref()
        .and_then(|l| f.layers.iter().position(|c| c.layer == l.layer));
    drawing.part(layer_ends_note(
        i18n,
        &layer_label(i18n, layer, place, name),
        f.end_cap,
    ))
}

#[cfg(test)]
mod tests {
    use pcb_geom::ItemRef;
    use signex_types::pcb_end_cap::EndCap;
    use signex_widgets::property_illustration::{Cap, Primitive, TextRole};
    use uuid::Uuid;

    use super::super::fixture::{common, lights};
    use super::*;

    fn facts(items: Vec<ItemRef>) -> TrackFacts {
        TrackFacts {
            common: common(items),
            location: None,
            layer: None,
            layers: Vec::new(),
            width: Some(0.25),
            end_cap: Some(signex_types::pcb_end_cap::EndCap::Round),
            start: (None, None),
            end: (None, None),
            length_mm: None,
            locked: Some(false),
            paste_mask: None,
            solder_mask: None,
            tented: (Some(false), Some(false)),
            mask_open: true,
            pair: None,
        }
    }

    #[test]
    fn the_width_field_lights_its_callout_and_the_layer_row_its_note() {
        let i18n = I18n::en_us();
        let drawing = illustration(&i18n, &facts(vec![ItemRef::Track(Uuid::nil())]));
        assert!(lights(&drawing, &keys::WIDTH));
        assert!(lights(&drawing, &keys::LAYER));
        let callout = drawing
            .visible_parts()
            .find(|p| matches!(p.primitive, Primitive::Callout(_)))
            .expect("a width callout");
        assert_eq!(callout.primary_field(), Some(&keys::WIDTH));
    }

    #[test]
    fn placing_draws_the_run_to_the_cursor() {
        let i18n = I18n::en_us();
        let drawing = illustration(&i18n, &facts(Vec::new()));
        let notes = drawing
            .visible_parts()
            .filter(|p| matches!(&p.primitive, Primitive::Label(l) if l.role == TextRole::Note))
            .count();
        assert_eq!(notes, 2, "the cursor label and the layer note");
    }

    fn bands(drawing: &Illustration) -> Vec<Cap> {
        drawing
            .visible_parts()
            .filter_map(|p| match p.primitive {
                Primitive::Band { cap, .. } => Some(cap),
                _ => None,
            })
            .collect()
    }

    fn paired(gap_mm: Option<f64>) -> TrackFacts {
        use crate::panels::pcb_primitive_properties::PairFacts;
        let mut f = facts(vec![ItemRef::Track(Uuid::nil())]);
        f.pair = Some(PairFacts {
            name: "USB_D".into(),
            positive: "USB_D+".into(),
            negative: "USB_D-".into(),
            paired_net: Some("USB_D-".into()),
            gap_mm,
            tracks: Vec::new(),
        });
        f
    }

    fn gap_callout_of(drawing: &Illustration) -> Vec<&Part> {
        drawing
            .visible_parts()
            .filter(|p| {
                matches!(p.primitive, Primitive::Callout(_)) && p.is_linked_to(&keys::PAIR_GAP)
            })
            .collect()
    }

    /// #3361: the band's ends follow the Ends row; a mixed row stays round.
    #[test]
    fn the_band_takes_the_shared_end_cap() {
        let i18n = I18n::en_us();
        let caps = |cap: Option<EndCap>| {
            let mut f = facts(vec![ItemRef::Track(Uuid::nil())]);
            f.end_cap = cap;
            bands(&illustration(&i18n, &f))
        };
        assert_eq!(caps(Some(EndCap::Square)), [Cap::Square]);
        assert_eq!(caps(Some(EndCap::Flat)), [Cap::Flat]);
        assert_eq!(caps(Some(EndCap::Round)), [Cap::Round]);
        assert_eq!(caps(None), [Cap::Round]);
    }

    /// #3361: a pair draws its partner track and a Gap callout with the gap.
    #[test]
    fn a_pair_draws_two_tracks_and_a_gap_callout_with_its_value() {
        let i18n = I18n::en_us();
        let drawing = illustration(&i18n, &paired(Some(0.15)));
        assert_eq!(bands(&drawing).len(), 2);
        let gap = gap_callout_of(&drawing);
        assert_eq!(gap.len(), 1);
        let Primitive::Callout(c) = &gap[0].primitive else {
            unreachable!()
        };
        let text = c.label.as_ref().expect("a label").as_str().to_string();
        assert!(text.contains("0.150"), "{text}");
        assert!(lights(&drawing, &keys::PAIR_GAP));
        assert!(lights(&drawing, &keys::WIDTH));
    }

    #[test]
    fn an_unknown_gap_keeps_the_callout_and_drops_its_value() {
        let i18n = I18n::en_us();
        let drawing = illustration(&i18n, &paired(None));
        assert_eq!(bands(&drawing).len(), 2);
        let gap = gap_callout_of(&drawing);
        let Primitive::Callout(c) = &gap[0].primitive else {
            unreachable!()
        };
        let text = c.label.as_ref().expect("a label").as_str().to_string();
        assert!(!text.chars().any(|ch| ch.is_ascii_digit()), "{text}");
    }

    #[test]
    fn a_single_track_draws_one_band_and_no_gap_callout() {
        let i18n = I18n::en_us();
        let drawing = illustration(&i18n, &facts(vec![ItemRef::Track(Uuid::nil())]));
        assert_eq!(bands(&drawing).len(), 1);
        assert!(gap_callout_of(&drawing).is_empty());
    }

    /// #2575: the layer note names the cap the tracks share.
    #[test]
    fn the_layer_note_names_the_shared_end_cap() {
        use signex_types::pcb_end_cap::EndCap;
        let i18n = I18n::en_us();
        let note_of = |cap: Option<EndCap>| {
            let mut f = facts(vec![ItemRef::Track(Uuid::nil())]);
            f.end_cap = cap;
            let drawing = illustration(&i18n, &f);
            drawing
                .visible_parts()
                .filter_map(|p| match &p.primitive {
                    // Fluent isolates the layer and the cap selector in
                    // FSI/PDI marks; read the text as drawn without them.
                    Primitive::Label(l) if l.role == TextRole::Note => {
                        Some(l.text.as_str().replace(['\u{2068}', '\u{2069}'], ""))
                    }
                    _ => None,
                })
                .find(|note| note.contains(" · "))
                .expect("a layer note")
        };
        assert!(note_of(Some(EndCap::Square)).ends_with("square ends"));
        assert!(note_of(Some(EndCap::Flat)).ends_with("flat ends"));
        assert!(note_of(None).ends_with("mixed ends"));
    }
}
