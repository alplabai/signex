//! The Pad panel (mockup row 97): the read-only Layer, sunken with a round
//! layer dot before the name, and the Paste and Solder mask rows, live
//! while their switches allow editing.

use iced::Size;
use pcb_geom::ItemRef;
use signex_i18n::{MessageId, ids, t};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use uuid::Uuid;

use super::{layer_value, pad_stack, paste, properties, solder};
use crate::app::Signex;
use crate::layout_probe::{draw_pixels, find, lay_out_inputs, lay_out_texts, messages_on_click};
use crate::panels::PanelContext;
use crate::panels::form_look::FormLook;
use crate::panels::pcb_primitive_properties::drawing::fixture;
use crate::panels::pcb_primitive_properties::rows::Look;
use crate::panels::pcb_primitive_properties::{
    PadFacts, PadMaskFacts, PcbPrimitiveMsg, PrimitiveField,
};
use crate::pcb_canvas::layer_style;
use signex_types::pcb_pad_mask::MaskValue;

const WINDOW: Size = Size::new(160.0, 40.0);
const NAME: &str = "Top Layer";

/// The RGB of the pixel at (`x`, `y`) of an RGBA image `WINDOW` wide.
fn pixel(pixels: &[u8], x: f32, y: f32) -> [i32; 3] {
    let at = (y as usize * WINDOW.width as usize + x as usize) * 4;
    [
        pixels[at].into(),
        pixels[at + 1].into(),
        pixels[at + 2].into(),
    ]
}

fn rgb(c: iced::Color) -> [i32; 3] {
    [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32)
}

fn assert_close(got: [i32; 3], want: [i32; 3], what: &str) {
    let is_close = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 3);
    assert!(is_close, "{what}: {got:?} is not {want:?}");
}

/// The texts of the tooltips `element` opens with the pointer at `at`.
fn tooltip_texts(
    mut element: iced::Element<'_, crate::panels::PanelMsg>,
    at: iced::Point,
) -> Vec<String> {
    use iced::Rectangle;
    use iced::advanced::shell::{Bus, Waker};
    use iced::advanced::widget::operation::Text;
    use iced::advanced::widget::{Id, Operation, Tree};
    use iced::advanced::{Layout, Shell, Widget as _, layout, mouse};

    struct Texts(Vec<String>);
    impl<T> Operation<T> for Texts {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
            operate(self);
        }
        fn text(&mut self, _id: Option<&Id>, _bounds: Rectangle, text: &mut dyn Text) {
            self.0.push(text.text().into_owned());
        }
    }

    let renderer = crate::layout_probe::headless_renderer();
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    element.layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, WINDOW),
    );
    let layout = Layout::new(tree.size);
    let viewport = Rectangle::with_size(WINDOW);
    let mut bus = Bus::new();
    let moved = iced::Event::Mouse(mouse::Event::CursorMoved { position: at });
    element.update(
        &mut tree,
        &moved,
        layout,
        mouse::Cursor::Available(at),
        &renderer,
        &mut Shell::new(&iced::window::Headless, Waker::noop(), &mut bus),
        &viewport,
    );
    let mut texts = Texts(Vec::new());
    for mut overlay in element.overlay(
        &mut tree,
        layout,
        &renderer,
        &viewport,
        iced::Vector::ZERO,
        WINDOW,
    ) {
        overlay.as_overlay_mut().operate(&renderer, &mut texts);
    }
    texts
        .0
        .into_iter()
        .map(|t| t.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

/// Mockup row 97 (#2808): hovering the read-only Layer says why it takes no
/// change, and nothing says it with the pointer away.
#[test]
fn the_layer_says_moving_a_pad_is_not_supported_here_yet() {
    let (app, _boot) = Signex::new();
    let ctx = app.document_view.panel_ctx.clone();
    let look = Look::of(&ctx);
    let shown = (NAME.to_string(), Some(PcbLayer::Copper(CopperLayer::Top)));
    let texts: Vec<_> = lay_out_texts(layer_value(look, Some(&shown)), WINDOW)
        .into_iter()
        .map(|t| crate::layout_probe::LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            ..t
        })
        .collect();
    let name = find(&texts, NAME).bounds;
    let why = signex_i18n::t!(ctx.i18n, signex_i18n::ids::PCB_PRIM_PAD_LAYER_UNSUPPORTED)
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "");
    let hovered = tooltip_texts(layer_value(look, Some(&shown)), name.center());
    assert_eq!(hovered, [why], "the tooltip on the Layer");
    let away = iced::Point::new(-1.0, -1.0);
    let quiet = tooltip_texts(layer_value(look, Some(&shown)), away);
    assert!(quiet.is_empty(), "no tooltip away from it: {quiet:?}");
}

#[test]
fn the_layer_is_sunken_with_a_round_dot_and_takes_no_typing() {
    let (app, _boot) = Signex::new();
    let ctx = app.document_view.panel_ctx.clone();
    let look = Look::of(&ctx);
    let layer = PcbLayer::Copper(CopperLayer::Top);
    let shown = (NAME.to_string(), Some(layer));

    assert!(lay_out_inputs(layer_value(look, Some(&shown)), WINDOW).is_empty());
    let texts: Vec<_> = lay_out_texts(layer_value(look, Some(&shown)), WINDOW)
        .into_iter()
        .map(|t| crate::layout_probe::LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            ..t
        })
        .collect();
    let name = find(&texts, NAME).bounds;
    let pixels = draw_pixels(layer_value(look, Some(&shown)), WINDOW);

    // The fill right of the name is the sunken one the probe's theme gives.
    let sunken = FormLook::of(&iced::Theme::Dark).sunken;
    assert_close(
        pixel(&pixels, name.x + name.width + 6.0, name.center_y()),
        rgb(sunken),
        "the value's fill",
    );
    // The dot sits between the box's edge and the name, in the layer colour.
    let dot = layer_style::layer_colour(layer, look.tokens());
    assert_close(
        pixel(&pixels, name.x / 2.0 + 1.0, name.center_y()),
        rgb(dot),
        "the layer dot",
    );
}

const MASK_WINDOW: Size = Size::new(300.0, 400.0);

fn context() -> PanelContext {
    let (app, _boot) = Signex::new();
    app.document_view.panel_ctx.clone()
}

/// One pad, surface or through-hole.
fn pad(has_hole: bool) -> PadFacts {
    PadFacts {
        common: fixture::common(vec![ItemRef::Pad {
            footprint: Uuid::from_u128(1),
            pad: Uuid::from_u128(2),
        }]),
        designator: Some("49".into()),
        layer: None,
        x: None,
        y: None,
        rotation: None,
        size_x: Some(5.6),
        size_y: Some(5.6),
        hole: has_hole.then_some(1.0),
        has_hole,
        shape: None,
        shapes: Vec::new(),
        mode: None,
        layer_sizes: Vec::new(),
        component_designator: Some("U3".into()),
        plated: has_hole.then_some(true),
        // Not editable, as for a free pad (#3228): the inert-Source tests
        // below read this; `placed_pad` makes them editable.
        paste_mask: rule_mask(false),
        solder_mask: rule_mask(false),
        side: None,
    }
}

/// #3618 (mockup row 96b): a through-hole pad with its L3 ring removed
/// names it under the side view in Pad Stack; a surface pad has no side
/// view and no caption.
#[test]
fn a_through_hole_pads_stack_names_its_removed_ring() {
    use signex_types::pcb_layer::InnerCopper;
    let ctx = context();
    let inner = |n| CopperLayer::Inner(InnerCopper::new(n).unwrap());
    let mut th = pad(true);
    th.side = Some(super::super::SideViewFacts {
        copper: vec![
            (CopperLayer::Top, 0.079),
            (inner(1), 1.4),
            (inner(2), 0.079),
            (CopperLayer::Bottom, 0.0),
        ],
        span: (0, 3),
        bare_rows: vec![2],
        depth_mm: 1.6,
        is_micro: false,
    });
    let texts = |f: &PadFacts| -> Vec<String> {
        let section = pad_stack(Look::of(&ctx), f).expect("the pad stack");
        lay_out_texts(section, Size::new(300.0, 2000.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect()
    };
    let caption = "1 ring removed (L3). Restore it with Tools ▸ Restore Pad Shapes.";
    let shown = texts(&th);
    assert!(shown.iter().any(|t| t == caption), "{shown:?}");
    let shown = texts(&pad(false));
    assert!(!shown.iter().any(|t| t.contains("removed")), "{shown:?}");
}

/// A mask that follows a rule of no expansion.
fn rule_mask(editable: bool) -> PadMaskFacts {
    PadMaskFacts {
        manual: Some(false),
        value: Some(MaskValue::ZERO),
        editable,
    }
}

fn said(ctx: &PanelContext, id: MessageId) -> String {
    t!(ctx.i18n, id)
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "")
}

/// The laid-out texts of a subsection, isolation marks stripped. A greyed
/// row is veiled by `Inert`, which hides its texts from the probe.
fn texts(element: iced::Element<'_, crate::panels::PanelMsg>) -> Vec<String> {
    lay_out_texts(element, MASK_WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn count(shown: &[String], label: &str) -> usize {
    shown.iter().filter(|t| *t == label).count()
}

#[test]
fn a_surface_pads_paste_source_is_live_with_rule_chosen_and_manual_inert() {
    let ctx = context();
    let look = Look::of(&ctx);
    let f = pad(false);
    let shown = texts(paste(look, &f));
    let rule = said(&ctx, ids::PCB_PRIM_RULE);
    let manual = said(&ctx, ids::PCB_PRIM_MANUAL);
    // Source shows both segments; the Expansion value ("Rule") stays greyed
    // while the rule decides, so only the segment's "Rule" is laid out.
    assert_eq!(count(&shown, &rule), 1, "{shown:?}");
    assert_eq!(count(&shown, &manual), 1, "{shown:?}");
    assert_eq!(
        count(&shown, &said(&ctx, ids::PCB_PRIM_EXPANSION)),
        1,
        "{shown:?}"
    );
    // A pad that stores no expansion of its own (a free pad, #3228):
    // Manual sends no edit. The pointer entering the row lights its
    // callout, which is not an edit.
    let sent = messages_on_click(paste(look, &f), MASK_WINDOW, &manual);
    let edits: Vec<_> = sent
        .iter()
        .filter(|m| {
            !matches!(
                m,
                crate::panels::PanelMsg::PcbPrimitive(
                    crate::panels::pcb_primitive_properties::PcbPrimitiveMsg::IllustrationHovered(
                        _
                    )
                )
            )
        })
        .collect();
    assert!(edits.is_empty(), "Manual sends no edit: {sent:?}");
}

#[test]
fn a_through_hole_pads_paste_rows_stay_greyed_under_its_unticked_switch() {
    let ctx = context();
    let look = Look::of(&ctx);
    let f = pad(true);
    let shown = texts(paste(look, &f));
    assert_eq!(
        count(&shown, &said(&ctx, ids::PCB_PRIM_RULE)),
        0,
        "{shown:?}"
    );
    assert_eq!(
        count(&shown, &said(&ctx, ids::PCB_PRIM_MANUAL)),
        0,
        "{shown:?}"
    );
}

#[test]
fn the_solder_source_is_live_while_the_pad_is_not_tented() {
    let ctx = context();
    let look = Look::of(&ctx);
    for has_hole in [false, true] {
        let f = pad(has_hole);
        let shown = texts(solder(look, &f));
        assert_eq!(
            count(&shown, &said(&ctx, ids::PCB_PRIM_RULE)),
            1,
            "{shown:?}"
        );
        assert_eq!(
            count(&shown, &said(&ctx, ids::PCB_PRIM_MANUAL)),
            1,
            "{shown:?}"
        );
    }
}

/// #3228: a placed pad's Manual is live and asks for Manual; once manual,
/// Expansion edits the pad's own value, shown with its unit.
#[test]
fn a_placed_pads_manual_is_live_and_shows_its_own_value() {
    let ctx = context();
    let look = Look::of(&ctx);
    let mut f = pad(false);
    f.paste_mask = PadMaskFacts {
        manual: Some(false),
        value: Some(MaskValue::Percent { pct: -40.0 }),
        editable: true,
    };
    let manual = said(&ctx, ids::PCB_PRIM_MANUAL);
    let sent = messages_on_click(paste(look, &f), MASK_WINDOW, &manual);
    let picked = sent.iter().any(|m| {
        matches!(
            m,
            crate::panels::PanelMsg::PcbPrimitive(PcbPrimitiveMsg::MaskModePicked {
                field: PrimitiveField::PasteMask,
                manual: true,
                ..
            })
        )
    });
    assert!(picked, "Manual asks for Manual: {sent:?}");
    f.paste_mask.manual = Some(true);
    let inputs: Vec<String> = lay_out_inputs(paste(look, &f), MASK_WINDOW)
        .into_iter()
        .map(|t| t.text)
        .collect();
    assert_eq!(inputs, ["-40"], "the pad's own value is typed in place");
    let shown = texts(paste(look, &f));
    assert_eq!(
        count(&shown, &said(&ctx, ids::PCB_PRIM_PERCENT)),
        1,
        "{shown:?}"
    );
}

/// Mockup row 97 (#3461): Position reads "X 31.750  Y 22.250  mm" and
/// Rotation "0.0 °", in Graphite Light and Dark: the prefixes stand left of
/// their fields and the units right of them, on one line each.
#[test]
fn position_has_x_y_prefixes_and_mm_and_rotation_has_a_degree_unit() {
    use signex_types::theme::{ThemeId, theme_tokens};
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut ctx = context();
        ctx.tokens = theme_tokens(id);
        let look = Look::of(&ctx);
        let mut f = pad(false);
        f.x = Some(31.75);
        f.y = Some(22.25);
        f.rotation = Some(0.0);
        let element = properties(look, &f).expect("the Properties section");
        let strip = |t: crate::layout_probe::LaidOutText| crate::layout_probe::LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            ..t
        };
        let shown: Vec<_> = lay_out_texts(element, MASK_WINDOW)
            .into_iter()
            .map(strip)
            .collect();
        let element = properties(look, &f).expect("the Properties section");
        let inputs = lay_out_inputs(element, MASK_WINDOW);
        let input = |value: &str| {
            inputs
                .iter()
                .find(|i| i.text == value)
                .unwrap_or_else(|| panic!("{id:?}: no input {value:?} in {inputs:?}"))
                .bounds
        };
        let (x, y, rotation) = (input("31.750"), input("22.250"), input("0.0"));
        let prefix = |label: MessageId| find(&shown, &said(&ctx, label)).bounds;
        let (x_prefix, y_prefix) = (prefix(ids::PCB_PRIM_X), prefix(ids::PCB_PRIM_Y));
        assert!(
            x_prefix.x + x_prefix.width <= x.x && y_prefix.x + y_prefix.width <= y.x,
            "{id:?}: the prefixes stand left of their fields: {x_prefix:?} {y_prefix:?}"
        );
        assert!(
            (x_prefix.center_y() - x.center_y()).abs() < x.height / 2.0
                && (y_prefix.center_y() - y.center_y()).abs() < y.height / 2.0,
            "{id:?}: the prefixes share their fields' line"
        );
        let mm = find(&shown, &said(&ctx, ids::PCB_PRIM_UNIT_MM)).bounds;
        assert!(
            mm.x >= y.x + y.width && (mm.center_y() - y.center_y()).abs() < y.height / 2.0,
            "{id:?}: mm follows the Y field on its line: {mm:?} {y:?}"
        );
        let degrees = find(&shown, &said(&ctx, ids::PCB_PRIM_UNIT_DEGREES)).bounds;
        assert!(
            degrees.x >= rotation.x + rotation.width
                && (degrees.center_y() - rotation.center_y()).abs() < rotation.height / 2.0,
            "{id:?}: ° follows Rotation on its line: {degrees:?} {rotation:?}"
        );
    }
}
