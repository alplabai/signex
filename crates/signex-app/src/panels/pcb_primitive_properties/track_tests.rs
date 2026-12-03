//! Mockup row 95 (#2808): the Track panel has no Position row (the location
//! is the header's lock), its Start and End each keep their X and Y on one
//! row behind "X" / "Y" prefixes, and a value the selected tracks do not
//! share reads "Mixed" in italics.

use pcb_geom::ItemRef;
use signex_i18n::{MessageId, ids, t};
use uuid::Uuid;

use super::properties;
use crate::app::Signex;
use crate::layout_probe::{LaidOutText, lay_out_inputs, lay_out_texts};
use crate::panels::PanelContext;
use crate::panels::pcb_primitive_properties::TrackFacts;
use crate::panels::pcb_primitive_properties::drawing::fixture;
use crate::panels::pcb_primitive_properties::rows::{Look, input_font};

/// The default dock width.
const DOCK: iced::Size = iced::Size::new(300.0, 2000.0);

fn context() -> PanelContext {
    let (app, _boot) = Signex::new();
    app.document_view.panel_ctx.clone()
}

/// `count` tracks; one track has its own ends, several share none.
fn tracks(count: u128) -> TrackFacts {
    let items = (1..=count)
        .map(|i| ItemRef::Track(Uuid::from_u128(i)))
        .collect();
    let alone = count == 1;
    let at = |x: f64, y: f64| {
        if alone {
            (Some(x), Some(y))
        } else {
            (None, None)
        }
    };
    TrackFacts {
        common: fixture::common(items),
        location: alone.then_some((1.25, 2.5)),
        layer: None,
        layers: Vec::new(),
        width: Some(0.25),
        end_cap: Some(signex_types::pcb_end_cap::EndCap::Round),
        start: at(1.25, 2.5),
        end: at(7.75, 2.5),
        length_mm: alone.then_some(6.5),
        locked: Some(false),
        paste_mask: None,
        solder_mask: None,
        tented: (Some(false), Some(false)),
        mask_open: true,
        pair: None,
    }
}

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

fn said(ctx: &PanelContext, id: MessageId) -> String {
    plain(&t!(ctx.i18n, id).into_string())
}

fn strip(laid: Vec<LaidOutText>) -> Vec<LaidOutText> {
    laid.into_iter()
        .map(|t| LaidOutText {
            text: plain(&t.text),
            ..t
        })
        .collect()
}

/// Whether `at` sits on the row of `label`.
fn on_row(at: &iced::Rectangle, label: &iced::Rectangle) -> bool {
    (at.center_y() - label.center_y()).abs() < label.height
}

/// No Position row; each of Start and End: its label once, then on its row
/// two fields, one "X" and one "Y" prefix.
#[test]
fn position_start_and_end_each_keep_x_and_y_on_one_row() {
    let ctx = context();
    let f = tracks(1);
    let texts = strip(lay_out_texts(
        properties(Look::of(&ctx), &f).expect("the properties"),
        DOCK,
    ));
    let inputs = lay_out_inputs(
        properties(Look::of(&ctx), &f).expect("the properties"),
        DOCK,
    );
    let (x, y) = (said(&ctx, ids::PCB_PRIM_X), said(&ctx, ids::PCB_PRIM_Y));
    let position = said(&ctx, ids::PCB_PRIM_POSITION);
    assert!(
        texts.iter().all(|t| t.text != position),
        "no {position} row: {texts:#?}"
    );
    let mut tops = Vec::new();
    for id in [ids::PCB_PRIM_POINT_START, ids::PCB_PRIM_POINT_END] {
        let name = said(&ctx, id);
        let labels: Vec<&LaidOutText> = texts.iter().filter(|t| t.text == name).collect();
        assert_eq!(labels.len(), 1, "one {name} row: {texts:#?}");
        let label = labels[0].bounds;
        let fields: Vec<_> = inputs
            .iter()
            .filter(|i| on_row(&i.bounds, &label))
            .collect();
        assert_eq!(fields.len(), 2, "{name}: X and Y on its row: {fields:?}");
        assert!(
            fields[0].bounds.x < fields[1].bounds.x,
            "{name}: {fields:?}"
        );
        for prefix in [&x, &y] {
            let shown = texts
                .iter()
                .filter(|t| t.text == *prefix && on_row(&t.bounds, &label))
                .count();
            assert_eq!(shown, 1, "{name}: one {prefix} prefix");
        }
        tops.push(label.y);
    }
    assert!(
        tops.windows(2).all(|w| w[0] < w[1]),
        "Start, End in order: {tops:?}"
    );
}

/// #2585, mockup row 95: a pair track shows Pair, Paired Net and Pair Gap
/// under Net, with the gap to three decimals; a plain track shows none.
#[test]
fn a_pair_track_shows_the_pair_rows() {
    use crate::panels::pcb_primitive_properties::PairFacts;
    let ctx = context();
    let texts = |f: &TrackFacts| -> Vec<String> {
        strip(lay_out_texts(
            properties(Look::of(&ctx), f).expect("the properties"),
            DOCK,
        ))
        .into_iter()
        .map(|t| t.text)
        .collect()
    };
    let rows = [
        said(&ctx, ids::PCB_PRIM_PAIR),
        said(&ctx, ids::PCB_PRIM_PAIRED_NET),
        said(&ctx, ids::PCB_PRIM_PAIR_GAP),
    ];
    let plain_track = texts(&tracks(1));
    for row in &rows {
        assert!(!plain_track.contains(row), "{row}: {plain_track:?}");
    }
    let mut pair = tracks(1);
    pair.pair = Some(PairFacts {
        name: "USB".into(),
        positive: "USB_P".into(),
        negative: "USB_N".into(),
        paired_net: Some("USB_N".into()),
        gap_mm: Some(0.15),
        tracks: vec![Uuid::from_u128(1), Uuid::from_u128(2)],
    });
    let shown = texts(&pair);
    for row in &rows {
        assert!(shown.contains(row), "{row}: {shown:?}");
    }
    for value in ["USB", "USB_N", "0.150"] {
        assert!(shown.iter().any(|t| t == value), "{value}: {shown:?}");
    }
}

/// Two tracks with different ends: every Start and End half reads "Mixed",
/// and a Mixed value is set in italics; one track shows its own numbers.
#[test]
fn ends_the_tracks_do_not_share_read_mixed_in_italics() {
    let ctx = context();
    let mixed = said(&ctx, ids::PCB_PRIM_MIXED);
    let shown = |f: &TrackFacts| -> Vec<String> {
        lay_out_inputs(properties(Look::of(&ctx), f).expect("the properties"), DOCK)
            .into_iter()
            .map(|i| plain(&i.text))
            .collect()
    };

    let two = shown(&tracks(2));
    // Start and End: four halves, all Mixed (no Position row, mockup row 95).
    assert_eq!(two.iter().filter(|t| **t == mixed).count(), 4, "{two:?}");
    let one = shown(&tracks(1));
    assert!(!one.contains(&mixed), "{one:?}");

    let font = input_font(true).expect("a Mixed face");
    assert_eq!(font.style, iced::font::Style::Italic);
    assert_eq!(
        input_font(false),
        None,
        "a shared value keeps the default face"
    );
}

/// Mockup `.sec`: a primitive's Properties section header is the shared
/// one, with its hairline above it.
#[test]
fn a_primitive_section_has_the_shared_hairline() {
    use crate::panels::section_header_tests::{assert_sections_ruled, caps};
    let ctx = context();
    let f = tracks(1);
    let title = caps(&ctx.i18n, &said(&ctx, ids::PCB_PRIM_PROPERTIES));
    assert_sections_ruled(
        || properties(Look::of(&ctx), &f).expect("the properties"),
        DOCK,
        &ctx.tokens,
        &[title],
    );
}

/// Mockup `.secbody` + `.sec`: from the last row of a section to the next
/// section's hairline is the body's 4px bottom padding plus the header's 4px
/// margin, and the stack adds nothing.
#[test]
fn the_gap_between_two_sections_is_the_mockup_gap() {
    use crate::panels::pcb_primitive_properties::rows::{Section, stack};
    use crate::panels::section_header::{SECTION_BODY_PAD_BOTTOM, SECTION_MARGIN_TOP};
    use iced::Widget as _;

    let ctx = context();
    let look = Look::of(&ctx);
    let section = |title: MessageId, key: &'static str, row: &'static str| {
        let mut s = Section::new(look, title).collapsible(key, false, None);
        s.push_row(
            signex_widgets::text(signex_widgets::raw(row))
                .size(crate::styles::TypeScale::DEFAULT.body)
                .boxed(),
        );
        s.finish()
    };
    let view = || {
        stack(vec![
            section(ids::PCB_PRIM_PROPERTIES, "gap.a", "ROW-A"),
            section(ids::PCB_PRIM_NET, "gap.b", "ROW-B"),
        ])
    };
    let texts = strip(lay_out_texts(view(), DOCK));
    let find = |text: &str| {
        texts
            .iter()
            .find(|t| t.text == text)
            .unwrap_or_else(|| panic!("no {text:?} in {texts:#?}"))
            .bounds
    };
    let last_row = find("ROW-A");
    let next_title = find(&crate::panels::section_header_tests::caps(
        &ctx.i18n,
        &said(&ctx, ids::PCB_PRIM_NET),
    ));
    let hairline_top = next_title.center_y() - 14.0;
    let gap = hairline_top - (last_row.y + last_row.height);
    let want = SECTION_BODY_PAD_BOTTOM + SECTION_MARGIN_TOP;
    assert!((gap - want).abs() < 0.6, "gap {gap}, mockup {want}");
}
