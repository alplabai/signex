use std::f32::consts::{FRAC_PI_2, PI};

use iced::widget::shader::{Primitive as _, Program as _};

use super::*;
use crate::layout_probe::load_app_fonts;
use crate::renderer_scene_canvas::ATLAS_TEXT_LIMIT_PX;
use crate::renderer_scene_canvas::rotated_text::gpu_stages_text;

/// Text `index` of a scene; its anchor says which one it is.
fn item(index: usize, size_mm: f32, rotation: f32) -> TextItem {
    TextItem {
        content: format!("T{index}"),
        position: [index as f32, 0.0],
        size_mm,
        color: [1.0; 4],
        rotation,
        ..Default::default()
    }
}

fn scene(texts: Vec<TextItem>) -> Scene {
    Scene {
        texts,
        ..Default::default()
    }
}

fn transform(scale: f32, device_px_per_logical_px: f32) -> ScreenTransform {
    ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale,
        device_px_per_logical_px,
    }
}

fn options(scale: f32, dpr: f32) -> SceneDrawOptions {
    schematic_draw_options(&transform(scale, dpr))
}

/// Which texts the primitive draws, by index.
fn drawn(split: &TextSplit) -> Vec<usize> {
    split
        .meshes
        .iter()
        .map(|mesh| mesh.text.anchor_mm[0] as usize)
        .collect()
}

/// A mount that splits with one font version, so that a font another test
/// loads changes nothing here.
struct Rig {
    mount: GlyphMount,
    scene: Scene,
}

impl Rig {
    fn new(texts: Vec<TextItem>) -> Self {
        load_app_fonts();
        Self {
            mount: GlyphMount::default(),
            scene: scene(texts),
        }
    }

    fn split(&mut self, generation: Option<u64>, scale: f32, dpr: f32) -> Arc<TextSplit> {
        self.mount.split_with(
            Version::default(),
            &self.scene,
            generation,
            options(scale, dpr),
        )
    }
}

/// The zoom at which a text of `size_mm` has an em of `px` logical pixels.
fn scale_for(size_mm: f32, px: f32) -> f32 {
    px / text_px_in(size_mm, 1.0, TextSizePolicy::UNCLAMPED, None)
}

/// Atlas, glyph primitive and canvas, for every text in every view, walking
/// up and down through the zooms in one mount and one generation.
#[test]
fn every_text_is_drawn_by_exactly_one_layer() {
    let mut texts = Vec::new();
    for size_mm in [0.5, 1.27, 10.0, 40.0, 100.0, f32::NAN, f32::INFINITY] {
        for rotation in [0.0, -0.0, FRAC_PI_2, PI, -FRAC_PI_2, 0.61, 2.0 * PI] {
            texts.push(item(texts.len(), size_mm, rotation));
        }
    }
    // One the meshes cannot draw right, see `TextLayout::Canvas`.
    let emoji = texts.len();
    texts.push(item(emoji, 1.27, FRAC_PI_2));
    let mut rig = Rig::new(texts);
    rig.mount.layouts.use_fonts(Version::default());
    rig.mount
        .layouts
        .pin(&rig.scene.texts[emoji], TextLayout::Canvas);

    let limit = scale_for(1.27, ATLAS_TEXT_LIMIT_PX);
    let up = [
        0.05,
        0.17,
        0.75,
        3.0,
        48.0,
        192.0,
        limit * 0.999,
        limit,
        limit * 1.001,
        800.0,
    ];
    let zooms = up.into_iter().chain(up.into_iter().rev());
    let mut on_layer = [0; 3];
    for scale in zooms {
        for dpr in [1.0, 2.0, 3.0] {
            let split = rig.split(Some(7), scale, dpr);
            let meshes = drawn(&split);
            assert!(meshes.is_sorted(), "scene order: {meshes:?}");
            for (index, text) in rig.scene.texts.iter().enumerate() {
                let options = options(scale, dpr);
                let layers = [
                    usize::from(gpu_stages_text(text, options)),
                    meshes.iter().filter(|&&mesh| mesh == index).count(),
                    usize::from(split.canvas_draws(index)),
                ];
                let expected = usize::from(text_route(text, options) != TextRoute::Skip);
                assert_eq!(
                    layers.iter().sum::<usize>(),
                    expected,
                    "{layers:?}: {text:?} at {scale} px/mm, {dpr}x"
                );
                for (total, layer) in on_layer.iter_mut().zip(layers) {
                    *total += layer;
                }
                assert!(index != emoji || layers[1] == 0);
            }
        }
    }
    assert!(on_layer.iter().all(|&total| total > 0), "{on_layer:?}");
}

#[test]
fn a_pan_or_a_zoom_that_moves_no_text_keeps_the_revision() {
    let mut rig = Rig::new(vec![item(0, 1.27, FRAC_PI_2), item(1, 1.27, 0.0)]);
    let first = rig.split(Some(1), 3.0, 1.0);
    assert_eq!(drawn(&first), [0]);
    assert!(Arc::ptr_eq(&first, &rig.split(Some(1), 3.0, 1.0)));
    for (scale, dpr) in [(3.1, 1.0), (48.0, 1.0), (48.0, 2.0), (3.0, 1.0)] {
        let split = rig.split(Some(1), scale, dpr);
        assert_eq!(split.revision, first.revision, "{scale} px/mm, {dpr}x");
        assert!(Arc::ptr_eq(&split.meshes, &first.meshes));
    }
}

#[test]
fn a_zoom_across_the_oversize_limit_changes_the_revision_both_ways() {
    // Text 1 reaches the limit first, text 0 not yet.
    let mut rig = Rig::new(vec![item(0, 1.27, FRAC_PI_2), item(1, 2.54, FRAC_PI_2)]);
    let limit = scale_for(2.54, ATLAS_TEXT_LIMIT_PX);
    let (below, above) = (limit * 0.99, limit * 1.01);

    let mut revisions = Vec::new();
    for (scale, meshes) in [
        (below, vec![0, 1]),
        (above, vec![0]),
        (below, vec![0, 1]),
        (above, vec![0]),
    ] {
        let split = rig.split(Some(1), scale, 1.0);
        assert_eq!(drawn(&split), meshes, "{scale}");
        assert_eq!(split.canvas_draws(1), scale == above, "{scale}");
        assert!(!split.canvas_draws(0));
        revisions.push(split.revision);
    }
    let mut distinct = revisions.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), revisions.len(), "{revisions:?}");
}

/// The canvas's share changes, the primitive's does not.
#[test]
fn an_unrotated_text_crossing_the_limit_keeps_the_revision() {
    let mut rig = Rig::new(vec![item(0, 1.27, FRAC_PI_2), item(1, 2.54, 0.0)]);
    let limit = scale_for(2.54, ATLAS_TEXT_LIMIT_PX);
    let below = rig.split(Some(1), limit * 0.99, 1.0);
    let above = rig.split(Some(1), limit * 1.01, 1.0);
    assert_eq!(
        (below.canvas_draws(1), above.canvas_draws(1)),
        (false, true)
    );
    assert_eq!(below.revision, above.revision);
}

/// The scene cache and the retained text layer keep what they have for a
/// scale this close, so the decision stays too.
#[test]
fn a_scale_the_scene_cache_calls_equal_keeps_the_decision() {
    let mut rig = Rig::new(vec![item(0, 100.0, FRAC_PI_2)]);
    let limit = scale_for(100.0, ATLAS_TEXT_LIMIT_PX);
    let first = rig.split(Some(1), limit - 0.00004, 1.0);
    assert_eq!(drawn(&first), [0]);
    let kept = rig.split(Some(1), limit + 0.00004, 1.0);
    assert!(Arc::ptr_eq(&first, &kept));
    // A new scene is decided afresh.
    assert!(drawn(&rig.split(Some(2), limit + 0.00004, 1.0)).is_empty());
}

#[test]
fn a_display_change_changes_the_revision_only_when_it_moves_a_text() {
    let mut rig = Rig::new(vec![item(0, 1.27, FRAC_PI_2)]);
    // 0.3 logical px: under half a device pixel at 1x, over it at 2x.
    let scale = scale_for(1.27, 0.3);
    let hidden = rig.split(Some(1), scale, 1.0);
    let shown = rig.split(Some(1), scale, 2.0);
    let more = rig.split(Some(1), scale, 3.0);
    let hidden_again = rig.split(Some(1), scale, 1.0);
    assert_eq!(
        [&hidden, &shown, &more, &hidden_again].map(|split| drawn(split).len()),
        [0, 1, 1, 0]
    );
    assert_ne!(hidden.revision, shown.revision);
    assert_eq!(shown.revision, more.revision);
    assert_ne!(more.revision, hidden_again.revision);
}

#[test]
fn a_new_scene_changes_the_revision() {
    let mut rig = Rig::new(vec![item(0, 1.27, FRAC_PI_2)]);
    let first = rig.split(Some(1), 3.0, 1.0);
    rig.scene.texts[0].content = "other".to_string();
    let second = rig.split(Some(2), 3.0, 1.0);
    assert_ne!(first.revision, second.revision);
    assert_eq!(second.meshes[0].glyphs.len(), "other".len());

    // A scene nobody cached may be another one every time.
    let uncached = rig.split(None, 3.0, 1.0);
    assert_ne!(uncached.revision, second.revision);
    assert_ne!(rig.split(None, 3.0, 1.0).revision, uncached.revision);

    // Two lists of nothing are one list.
    rig.scene.texts.clear();
    let empty = rig.split(None, 3.0, 1.0);
    assert!(empty.meshes.is_empty());
    assert_eq!(rig.split(None, 3.0, 1.0).revision, empty.revision);
    assert_eq!(rig.split(Some(3), 9.0, 1.0).revision, empty.revision);
}

/// Every zoom step of the app builds a scene of its own; one with the same
/// rotated texts needs no new upload.
#[test]
fn a_new_scene_of_the_same_texts_keeps_the_revision() {
    let mut rig = Rig::new(vec![
        item(0, 1.27, FRAC_PI_2),
        item(1, 1.27, 0.0),
        item(2, 1.27, 0.61),
    ]);
    let mut last = rig.split(Some(1), 3.0, 1.0);
    for (generation, scale) in [(2, 3.2), (3, 3.4), (4, 9.0)] {
        // The unrotated text is the atlas's.
        rig.scene.texts[1].content = format!("atlas {generation}");
        let split = rig.split(Some(generation), scale, 1.0);
        assert_eq!(split.revision, last.revision, "{scale}");
        assert!(Arc::ptr_eq(&split.meshes, &last.meshes), "{scale}");
    }

    let changes: [fn(&mut Vec<TextItem>); 7] = [
        |texts| texts[2].content.push('x'),
        |texts| texts[2].position[1] += 0.1,
        |texts| texts[2].size_mm += 0.1,
        |texts| texts[2].rotation += 0.1,
        |texts| texts[2].color[3] = 0.5,
        |texts| texts[2].bold = true,
        |texts| texts.truncate(2),
    ];
    for (index, change) in changes.into_iter().enumerate() {
        change(&mut rig.scene.texts);
        let split = rig.split(Some(10 + index as u64), 3.0, 1.0);
        assert_ne!(split.revision, last.revision, "change {index}");
        last = split;
    }
}

#[test]
fn a_loaded_font_changes_the_revision() {
    let mut rig = Rig::new(vec![item(0, 1.27, FRAC_PI_2)]);
    let first = rig.split(Some(1), 3.0, 1.0);
    let loaded = iced::advanced::graphics::text::font_system()
        .read()
        .expect("font system")
        .version();
    assert_ne!(loaded, Version::default());
    let second = rig
        .mount
        .split_with(loaded, &rig.scene, Some(1), options(3.0, 1.0));
    assert_ne!(first.revision, second.revision);
}

/// Two mounts never share a revision, as they never share a list of texts.
#[test]
fn revisions_and_pipeline_keys_are_unique_to_a_mount() {
    let mut mounts: Vec<Rig> = (0..4)
        .map(|_| Rig::new(vec![item(0, 1.27, FRAC_PI_2)]))
        .collect();
    let mut keys = Vec::new();
    let mut revisions = Vec::new();
    for rig in &mut mounts {
        revisions.push(rig.split(Some(1), 3.0, 1.0).revision);
        let key = rig.mount.pipeline_key;
        assert_ne!(key, 0, "iced's shared default");
        for scale in [3.0, 5.0, 2000.0] {
            let view = transform(scale, 1.0);
            let primitive = rig.mount.primitive(&rig.scene, Some(1), &view, true);
            assert_eq!(primitive.pipeline_key(), key, "stable across frames");
        }
        keys.push(key);
    }
    for ids in [&mut keys, &mut revisions] {
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), mounts.len());
    }
}

#[test]
fn a_mesh_text_carries_the_canvas_size_and_placement() {
    let mut rig = Rig::new(vec![TextItem {
        position: [12.5, -3.0],
        color: [0.1, 0.2, 0.3, 0.4],
        family: Some(Arc::from("Roboto")),
        ..item(0, 1.27, 0.61)
    }]);
    let text = rig.split(Some(1), 3.0, 1.0).meshes[0].text;
    assert_eq!(text.anchor_mm, [12.5, -3.0]);
    assert_eq!(text.rotation, 0.61);
    assert_eq!(text.color, [0.1, 0.2, 0.3, 0.4]);
    let canvas_px = options(3.0, 1.0).text_px(1.27, Some("Roboto"));
    assert!((text.em_mm * 3.0 - canvas_px).abs() < 1.0e-4);
}

#[test]
fn the_frame_is_in_physical_pixels() {
    let mut rig = Rig::new(Vec::new());
    let view = ScreenTransform {
        offset_x: 10.0,
        offset_y: -20.0,
        ..transform(3.0, 2.0)
    };
    for antialias in [false, true] {
        let program = GlyphProgram(|_: Rectangle| {
            GlyphMount::default().primitive(&scene(Vec::new()), None, &view, antialias)
        });
        let bounds = Rectangle {
            x: 30.0,
            y: 40.0,
            width: 200.0,
            height: 100.0,
        };
        let primitive = program.draw(&(), mouse::Cursor::Unavailable, bounds);
        assert_eq!(
            primitive.frame(&bounds, 2.0, [800, 600]),
            GlyphFrame {
                bounds: PixelRect {
                    x: 60.0,
                    y: 80.0,
                    width: 400.0,
                    height: 200.0,
                },
                target_px: [800, 600],
                offset_px: [20.0, -40.0],
                scale_px_per_mm: 6.0,
                size: TextSizePolicy::UNCLAMPED,
                antialias,
            }
        );
    }
    // A clamp is in logical pixels until here.
    let mut clamped = rig.mount.primitive(&rig.scene, None, &view, false);
    clamped.size = TextSizePolicy::new(6.0, 64.0);
    let bounds = Rectangle::with_size(iced::Size::new(1.0, 1.0));
    assert_eq!(
        clamped.frame(&bounds, 2.0, [8, 8]).size,
        TextSizePolicy::new(12.0, 128.0)
    );
}
