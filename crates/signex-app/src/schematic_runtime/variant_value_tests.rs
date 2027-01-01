//! #2948: the canvas scene draws, and boxes, a part's value as the active
//! variant gives it; with no variant value the sheet's value is drawn.
//! #3140: that value draws in the chrome accent text.

use iced::Rectangle;
use signex_output::DrawnValueMap;
use signex_types::schematic::{
    HAlign, Point, SchematicSheet, SelectedItem, SelectedKind, Symbol, TextProp, VAlign,
};
use signex_types::theme::{ThemeId, canvas_colors, theme_tokens};

use super::{
    Designators, SceneOverrides, ScreenTransform, WireWidths, build_renderer_snapshot,
    selection::selection_bounds,
};

/// The variant value ink the canvas passes in `theme`.
fn canvas_ink(theme: ThemeId) -> iced::Color {
    crate::canvas::GraphiteCanvasInk::from_tokens(&theme_tokens(theme)).variant_value
}

/// The chrome accent text of `theme`, the token the Variant Manager
/// outlines its selected cell in.
fn accent_text(theme: ThemeId) -> iced::Color {
    crate::styles::tokens::resolve(&theme_tokens(theme)).accent_text
}

/// `color` as a scene text carries it.
fn rgba(color: iced::Color) -> [f32; 4] {
    [color.r, color.g, color.b, color.a]
}

/// `accent_text(theme)` as a canvas colour, to draw a sheet's own value in.
fn accent_as_value(theme: ThemeId) -> signex_types::theme::Color {
    theme_tokens(theme)
        .extended
        .accent_text
        .expect("Graphite sets the accent text")
}

fn sheet() -> SchematicSheet {
    let text = TextProp {
        position: Point::new(20.0, 25.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        hidden: false,
    };
    SchematicSheet {
        symbols: vec![Symbol {
            uuid: uuid::Uuid::now_v7(),
            reference: "R1".to_owned(),
            value: "10k".to_owned(),
            position: Point::new(20.0, 20.0),
            val_text: Some(text),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn drawn_texts(sheet: &SchematicSheet, values: Option<&DrawnValueMap>) -> Vec<String> {
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 4.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let snap = build_renderer_snapshot(
        sheet,
        &transform,
        &canvas_colors(ThemeId::GraphiteLight),
        Rectangle::new(iced::Point::ORIGIN, iced::Size::new(2000.0, 2000.0)),
        None,
        SceneOverrides {
            variant_values: values,
            ..SceneOverrides::default()
        },
    );
    snap.reference_value_texts
        .iter()
        .map(|text| text.content.clone())
        .collect()
}

#[test]
fn the_scene_draws_the_variant_value_in_place_of_the_sheet_value() {
    let sheet = sheet();
    let values = DrawnValueMap::from([(sheet.symbols[0].uuid, "47k".to_string())]);
    let lite = drawn_texts(&sheet, Some(&values));
    assert!(lite.iter().any(|t| t == "47k"), "{lite:?}");
    assert!(!lite.iter().any(|t| t == "10k"), "{lite:?}");
    for none in [None, Some(&DrawnValueMap::new())] {
        let base = drawn_texts(&sheet, none);
        assert!(base.iter().any(|t| t == "10k"), "{base:?}");
    }
    // The stored value is the sheet's.
    assert_eq!(sheet.symbols[0].value, "10k");
}

/// The value field is boxed on the variant's longer value.
#[test]
fn the_value_box_measures_the_variant_value() {
    let sheet = sheet();
    let field = [SelectedItem::new(
        sheet.symbols[0].uuid,
        SelectedKind::SymbolValField,
    )];
    let width = |values: Option<&DrawnValueMap>| {
        let widths = WireWidths {
            variant_values: values,
            ..WireWidths::default()
        };
        let Some(bounds) = selection_bounds(&sheet, &field, &Designators::new(), widths) else {
            panic!("the value field has a box");
        };
        bounds.max_x - bounds.min_x
    };
    let values = DrawnValueMap::from([(sheet.symbols[0].uuid, "100.5k 1%".to_string())]);
    assert!(width(Some(&values)) > width(None));
}

/// The colour the renderer snapshot gives the text `content`, the sheet
/// drawn in `theme` with the variant `values` and the canvas's variant
/// value ink.
fn drawn_color(
    sheet: &SchematicSheet,
    theme: ThemeId,
    values: Option<&DrawnValueMap>,
    content: &str,
) -> [f32; 4] {
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 4.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let snap = build_renderer_snapshot(
        sheet,
        &transform,
        &canvas_colors(theme),
        Rectangle::new(iced::Point::ORIGIN, iced::Size::new(2000.0, 2000.0)),
        None,
        SceneOverrides {
            variant_values: values,
            variant_value_ink: Some(canvas_ink(theme)),
            ..SceneOverrides::default()
        },
    );
    snap.reference_value_texts
        .iter()
        .find(|text| text.content == content)
        .unwrap_or_else(|| panic!("{content} is drawn"))
        .color
}

/// #3140 (Caner, 2026-11-30): a variant's own value is the chrome accent
/// text token, not the canvas selection green; an ordinary value, and a
/// variant value equal to the sheet's, keep the value colour. Graphite
/// Light and Dark.
#[test]
fn a_variant_value_is_the_accent_text_token_and_an_ordinary_value_keeps_its_ink() {
    let sheet = sheet();
    let values = DrawnValueMap::from([(sheet.symbols[0].uuid, "47k".to_string())]);
    let same = DrawnValueMap::from([(sheet.symbols[0].uuid, "10k".to_string())]);
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let colors = canvas_colors(theme);
        let accent = rgba(accent_text(theme));
        assert_eq!(
            drawn_color(&sheet, theme, Some(&values), "47k"),
            accent,
            "{theme:?}"
        );
        assert_ne!(
            accent,
            rgba(super::to_iced(&colors.selection)),
            "{theme:?}: the accent is not the canvas selection colour"
        );
        let own = rgba(super::to_iced(&colors.value));
        assert_ne!(accent, own, "{theme:?}: the accent is not the value ink");
        assert_eq!(drawn_color(&sheet, theme, None, "10k"), own, "{theme:?}");
        assert_eq!(
            drawn_color(&sheet, theme, Some(&same), "10k"),
            own,
            "{theme:?}"
        );
    }
}

/// The colour of the scene text `content`, the sheet drawn with `colors`,
/// the variant `values` and the variant value `ink`, on the CPU replay's
/// scene.
fn cpu_text_color(
    sheet: &SchematicSheet,
    colors: &signex_types::theme::CanvasColors,
    values: Option<&DrawnValueMap>,
    ink: Option<iced::Color>,
    content: &str,
) -> [f32; 4] {
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 4.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let scene = super::build_schematic_scene(
        sheet,
        &transform,
        colors,
        Rectangle::new(iced::Point::ORIGIN, iced::Size::new(2000.0, 2000.0)),
        None,
        SceneOverrides {
            variant_values: values,
            variant_value_ink: ink,
            ..SceneOverrides::default()
        },
    )
    .expect("the sheet draws");
    scene
        .texts
        .iter()
        .find(|text| text.content == content)
        .unwrap_or_else(|| panic!("{content} is drawn"))
        .color
}

/// Mockup row 209: a value the active variant gives the part draws in the
/// chrome accent text (#3140) on the CPU replay; the sheet's own value keeps
/// the value colour. Both themes.
#[test]
fn the_cpu_scene_draws_a_variant_value_in_the_accent() {
    let sheet = sheet();
    let values = DrawnValueMap::from([(sheet.symbols[0].uuid, "47k".to_string())]);
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let colors = canvas_colors(theme);
        let ink = Some(canvas_ink(theme));
        // The same text drawn in the value colour set to the accent.
        let accented = signex_types::theme::CanvasColors {
            value: accent_as_value(theme),
            ..colors
        };
        let expected = cpu_text_color(&sheet, &accented, None, ink, "10k");
        let own = cpu_text_color(&sheet, &colors, None, ink, "10k");
        assert_ne!(expected, own, "{theme:?}: the accent is not the value ink");
        assert_eq!(
            cpu_text_color(&sheet, &colors, Some(&values), ink, "47k"),
            expected,
            "{theme:?}"
        );
        // A variant value equal to the sheet's is not the variant's own.
        let same = DrawnValueMap::from([(sheet.symbols[0].uuid, "10k".to_string())]);
        assert_eq!(
            cpu_text_color(&sheet, &colors, Some(&same), ink, "10k"),
            own
        );
    }
}

/// The texts the GPU path uploads, recorded instead of sent to a device.
#[derive(Default)]
struct RecordedTexts(Vec<signex_gfx::primitive::text::TextItem>);

impl signex_gfx::scene::SceneUploadTarget for RecordedTexts {
    type TextError = std::convert::Infallible;

    fn upload_lines(&mut self, _: &[signex_gfx::primitive::line::LineSegment]) {}
    fn upload_circles(&mut self, _: &[signex_gfx::primitive::circle::Circle]) {}
    fn upload_arcs(&mut self, _: &[signex_gfx::primitive::arc::Arc]) {}
    fn upload_polygons(&mut self, _: &[signex_gfx::primitive::polygon::GpuPolygon]) {}
    fn upload_top_polygons(&mut self, _: &[signex_gfx::primitive::polygon::GpuPolygon]) {}
    fn upload_drawings(&mut self, _: &[signex_gfx::primitive::ordered::OrderedItem]) {}
    fn upload_drawings_front(&mut self, _: &[signex_gfx::primitive::ordered::OrderedItem]) {}
    fn upload_texts(
        &mut self,
        texts: &[signex_gfx::primitive::text::TextItem],
        _: signex_gfx::scene::TextUploadParams,
    ) -> Result<(), Self::TextError> {
        self.0 = texts.to_vec();
        Ok(())
    }
    fn refresh_grid(&mut self) {}
    fn upload_overlay_lines(&mut self, _: &[signex_gfx::primitive::line::LineSegment]) {}
    fn upload_overlay_circles(&mut self, _: &[signex_gfx::primitive::circle::Circle]) {}
    fn upload_overlay_polygons(&mut self, _: &[signex_gfx::primitive::polygon::GpuPolygon]) {}
    fn upload_erc_marker_lines(&mut self, _: &[signex_gfx::primitive::line::LineSegment]) {}
    fn upload_erc_marker_circles(&mut self, _: &[signex_gfx::primitive::circle::Circle]) {}
    fn upload_erc_marker_polygons(&mut self, _: &[signex_gfx::primitive::polygon::GpuPolygon]) {}
    fn refresh_theme(&mut self) {}
}

/// Mockup row 209 on the GPU path: the content scene the shader takes from
/// the shared scene cache uploads the variant value's text in the accent.
#[test]
fn the_gpu_upload_carries_a_variant_value_in_the_accent() {
    let sheet = sheet();
    let values = DrawnValueMap::from([(sheet.symbols[0].uuid, "47k".to_string())]);
    let colors = canvas_colors(ThemeId::GraphiteDark);
    let ink = Some(canvas_ink(ThemeId::GraphiteDark));
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 4.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(2000.0, 2000.0));
    let mut cache = super::ContentSceneCache::default();
    let scene = cache
        .scene_for(
            &sheet,
            &transform,
            &colors,
            bounds,
            None,
            SceneOverrides {
                variant_values: Some(&values),
                variant_value_ink: ink,
                ..SceneOverrides::default()
            },
        )
        .cloned()
        .expect("the sheet draws");
    let mut target = RecordedTexts::default();
    let uploaded = signex_gfx::scene::apply_dirty_uploads(
        &scene,
        signex_gfx::scene::DirtyFlags::TEXT,
        &mut target,
        signex_gfx::scene::TextUploadParams::new(4.0, [2000, 2000]),
    );
    assert!(uploaded.is_ok());
    let value = target
        .0
        .iter()
        .find(|text| text.content == "47k")
        .expect("the variant value is uploaded");
    let accented = signex_types::theme::CanvasColors {
        value: accent_as_value(ThemeId::GraphiteDark),
        ..colors
    };
    assert_eq!(
        value.color,
        cpu_text_color(&sheet, &accented, None, ink, "10k"),
        "the GPU upload and the CPU replay draw the same accent"
    );
}

/// A change of the variant value ink (a chrome theme change) rebuilds the
/// cached scene.
#[test]
fn the_scene_cache_rebuilds_for_another_variant_value_ink() {
    let sheet = sheet();
    let values = DrawnValueMap::from([(sheet.symbols[0].uuid, "47k".to_string())]);
    let colors = canvas_colors(ThemeId::GraphiteDark);
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 4.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(2000.0, 2000.0));
    let mut cache = super::ContentSceneCache::default();
    let mut value_color = |theme: ThemeId| {
        let scene = cache
            .scene_for(
                &sheet,
                &transform,
                &colors,
                bounds,
                None,
                SceneOverrides {
                    variant_values: Some(&values),
                    variant_value_ink: Some(canvas_ink(theme)),
                    ..SceneOverrides::default()
                },
            )
            .cloned()
            .expect("the sheet draws");
        scene
            .texts
            .iter()
            .find(|text| text.content == "47k")
            .expect("the variant value is drawn")
            .color
    };
    let dark = value_color(ThemeId::GraphiteDark);
    let light = value_color(ThemeId::GraphiteLight);
    assert_ne!(dark, light);
    assert_eq!(light, rgba(accent_text(ThemeId::GraphiteLight)));
}
