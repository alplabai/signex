//! Rotated text from glyph meshes on the real mount (#3590), against the same
//! mount with that text on its CPU layer. Names are straight strokes only, as
//! the zoom pixel criterion needs (`rotated_text_reuse_tests`), and texts are
//! dimmed where one drawn twice must show.

use signex_gfx::primitive::text::GlyphMeshDrawer;

use super::*;
use crate::canvas::rotated_text_reuse_tests::zoom_criterion;

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: WIDTH as f32,
    height: HEIGHT as f32,
};

/// How a mount is shot.
#[derive(Clone, Copy)]
struct Shot {
    glyph_meshes: GlyphMeshDrawer,
    dpi: f32,
    antialiasing: bool,
}

/// Rotated text from glyph meshes.
const MESHES: Shot = Shot {
    glyph_meshes: GlyphMeshDrawer::Gpu,
    dpi: 1.0,
    antialiasing: false,
};
/// The mount as it was: rotated text on the CPU layer.
const CPU_TEXT: Shot = Shot {
    glyph_meshes: GlyphMeshDrawer::Canvas,
    ..MESHES
};

impl Shot {
    fn at(self, dpi: f32) -> Self {
        Self { dpi, ..self }
    }

    fn antialiased(self) -> Self {
        Self {
            antialiasing: true,
            ..self
        }
    }

    fn with_prefs<R>(self, f: impl FnOnce(CanvasViewPrefs<'_>) -> R) -> R {
        let (overrides, filters) = (Default::default(), Default::default());
        let mut prefs = test_prefs(&overrides, &filters);
        prefs.grid_visible = false;
        prefs.device_px_per_logical_px = self.dpi;
        prefs.antialiasing = self.antialiasing;
        f(prefs)
    }

    fn mount(self, gpu: &mut Gpu, slot: &CanvasSlot) -> Frame {
        self.with_prefs(|prefs| {
            let stack = gpu_mount::view_with(slot, prefs, None, self.glyph_meshes);
            render_at(gpu, stack, self.dpi)
        })
    }

    /// The text layer that sits above the glyph meshes, alone.
    fn text_layer(self, gpu: &mut Gpu, slot: &CanvasSlot) -> Frame {
        self.with_prefs(|prefs| {
            let layer = gpu_text_layer::SchematicStaticTextLayer::new(slot, prefs)
                .above_glyph_meshes()
                .boxed();
            render_at(gpu, layer, self.dpi)
        })
    }
}

fn large(text: &str, x: f64, y: f64, rotation: f64) -> Label {
    Label {
        font_size: 4.0,
        ..label(text, x, y, rotation)
    }
}

/// Five labels, none of them horizontal.
fn turned_sheet() -> SchematicSheet {
    SchematicSheet {
        labels: vec![
            large("VIEW", 16.0, 3.0, 90.0),
            large("HALT", 14.0, 14.0, 180.0),
            large("LIFT", 3.0, 14.0, 270.0),
            large("ZINK", 6.0, 3.0, 37.0),
            large("TILE", 4.0, 12.0, -60.0),
        ],
        ..SchematicSheet::default()
    }
}

/// A slot over `sheet` at `scale`.
fn slot_at(sheet: &SchematicSheet, scale: f32) -> CanvasSlot {
    let slot = slot_with(sheet);
    slot.camera_mut().scale = scale;
    slot
}

/// A slot over the empty sheet at `slot`'s camera.
fn blank_like(slot: &CanvasSlot) -> CanvasSlot {
    let blank = slot_with(&SchematicSheet::default());
    *blank.camera_mut() = slot.camera().clone();
    blank
}

fn inked(frame: &Frame, blank: &Frame) -> Vec<(u32, u32)> {
    frame.changed_vs(blank, (0, 0, frame.width, frame.height))
}

/// `frame` shows what `expected` shows, and that is something.
fn assert_same(frame: &Frame, expected: &Frame, blank: &Frame, what: &str) {
    let ink = inked(expected, blank).len();
    assert!(ink > 300, "{what}: only {ink} inked pixels to compare");
    match zoom_criterion(frame, expected, blank) {
        Ok(measured) => eprintln!("{what}: {}", measured.summary()),
        Err(tripped) => panic!("{what}: {tripped}"),
    }
}

/// How many texts of `slot`'s sheet each drawer of rotated text has: the glyph
/// meshes, the CPU layer above them, the overlay's moving texts.
fn drawers(slot: &CanvasSlot) -> [usize; 3] {
    MESHES.with_prefs(|prefs| {
        let mut canvas = SchematicCanvas::new(slot, prefs).gpu_overlay();
        canvas.glyph_meshes = GlyphMeshDrawer::Gpu;
        let transform = canvas.screen_transform();
        let (scene, generation) = canvas.gpu_scene(BOUNDS);
        let split = canvas
            .text_split(&scene, generation, &transform)
            .expect("the glyph meshes are mounted");
        let moving = canvas
            .drag_moving_scene(&transform, BOUNDS)
            .and_then(|moving| moving.scene);
        [
            canvas.glyph_primitive(BOUNDS).text_count(),
            (0..scene.texts.len())
                .filter(|&index| split.canvas_draws(index))
                .count(),
            moving.map_or(0, |scene| {
                let rotated = scene.texts.iter().filter(|text| !text.is_axis_aligned());
                rotated.count()
            }),
        ]
    })
}

/// Texts the mount's CPU layer has laid out so far.
fn cpu_layouts(slot: &CanvasSlot) -> u32 {
    slot.gpu_text_surface.borrow().outline_texts()
}

/// Dim everything, so that a text drawn twice is darker.
fn dim(slot: &mut CanvasSlot) {
    slot.set_probe_focus(Some(Default::default()), 50);
}

#[test]
fn the_glyph_meshes_match_the_cpu_texts_at_every_angle_zoom_and_dpi() {
    let mut gpu = gpu();
    let sheet = turned_sheet();
    for (scale, dpi) in [
        (5.0, 1.0),
        (8.3, 1.0),
        (11.0, 1.0),
        (8.3, 1.5),
        (5.0, 2.0),
        (8.3, 2.0),
    ] {
        let what = format!("{scale} px/mm, {dpi}x");
        let slot = slot_at(&sheet, scale);
        let meshes = MESHES.at(dpi).mount(&mut gpu, &slot);
        assert_eq!(cpu_layouts(&slot), 0, "{what}: the CPU layer drew a text");
        let blank_slot = blank_like(&slot);
        let blank = MESHES.at(dpi).mount(&mut gpu, &blank_slot);
        let cpu_text = CPU_TEXT.at(dpi).mount(&mut gpu, &slot_at(&sheet, scale));
        assert_same(&meshes, &cpu_text, &blank, &what);

        let above = MESHES.at(dpi).text_layer(&mut gpu, &slot);
        let nothing = MESHES.at(dpi).text_layer(&mut gpu, &blank_slot);
        assert!(inked(&above, &nothing).is_empty(), "{what}: drawn twice");
    }
}

#[test]
fn antialiasing_smooths_the_glyph_meshes() {
    let mut gpu = gpu();
    let slot = slot_at(&turned_sheet(), 8.3);
    let plain = MESHES.mount(&mut gpu, &slot);
    let smooth = MESHES.antialiased().mount(&mut gpu, &slot);
    let blank = MESHES.mount(&mut gpu, &blank_like(&slot));

    let shades = |frame: &Frame| {
        let colours: std::collections::HashSet<&[u8]> = frame.data.chunks(4).collect();
        colours.len()
    };
    let (plain_shades, smooth_shades) = (shades(&plain), shades(&smooth));
    assert!(
        smooth_shades > plain_shades,
        "{smooth_shades} colours antialiased, {plain_shades} not"
    );
    let mass = |frame: &Frame| -> f64 {
        let bytes = frame.data.iter().zip(&blank.data);
        bytes.map(|(a, b)| f64::from(a.abs_diff(*b))).sum()
    };
    let (plain_mass, smooth_mass) = (mass(&plain), mass(&smooth));
    assert!(
        (smooth_mass - plain_mass).abs() < 0.03 * plain_mass,
        "ink {smooth_mass:.0} antialiased, {plain_mass:.0} not"
    );
}

/// The CPU canvas and the mount without glyph meshes are as before #3590.
#[test]
fn without_the_glyph_meshes_nothing_asks_for_one() {
    let mut gpu = gpu();
    let sheet = turned_sheet();

    let cpu = slot_with(&sheet);
    CPU_TEXT.with_prefs(|prefs| {
        let canvas = SchematicSurface::new(SchematicCanvas::new(&cpu, prefs)).boxed();
        render(&mut gpu, canvas);
    });
    assert!(cpu.glyph_mount.borrow().is_unused(), "the CPU canvas");

    let old = slot_with(&sheet);
    let frame = CPU_TEXT.mount(&mut gpu, &old);
    assert!(old.glyph_mount.borrow().is_unused(), "the old mount");
    assert_eq!(cpu_layouts(&old), 5, "its CPU layer draws every text");
    // Nor does the preference reach it.
    let preferred = CPU_TEXT.antialiased().mount(&mut gpu, &slot_with(&sheet));
    assert!(frame.data == preferred.data);

    // What the app mounts follows the constant.
    let mounted = slot_with(&sheet);
    MESHES.with_prefs(|prefs| {
        render(&mut gpu, gpu_mount::view(&mounted, prefs, None, None));
    });
    assert_eq!(
        mounted.glyph_mount.borrow().is_unused(),
        !std::hint::black_box(crate::feature_flags::SCHEMATIC_GPU_GLYPHS_ENABLED)
    );
}

/// A horizontal note and a vertical label over it, which draws on top whatever
/// the scene order (#2166); the dimming and the selection stay as they were.
#[test]
fn rotated_text_stays_above_atlas_text_and_below_the_selection() {
    let mut gpu = gpu();
    let note = signex_types::schematic::TextNote {
        uuid: uuid::Uuid::now_v7(),
        text: "HHHH".into(),
        position: Point::new(8.0, 9.0),
        rotation: 0.0,
        font_size: 4.0,
        font_family: None,
        style: Default::default(),
        justify_h: Default::default(),
        justify_v: signex_types::schematic::VAlign::Bottom,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    };
    let only_label = SchematicSheet {
        labels: vec![large("HALT", 8.0, 2.0, 90.0)],
        ..SchematicSheet::default()
    };
    let only_note = SchematicSheet {
        text_notes: vec![note.clone()],
        ..SchematicSheet::default()
    };
    let both = SchematicSheet {
        text_notes: vec![note],
        ..only_label.clone()
    };

    let blank = MESHES.mount(&mut gpu, &slot_with(&SchematicSheet::default()));
    let frame = MESHES.mount(&mut gpu, &slot_with(&both));
    let label_frame = MESHES.mount(&mut gpu, &slot_with(&only_label));
    let note_frame = MESHES.mount(&mut gpu, &slot_with(&only_note));
    let note_ink = inked(&note_frame, &blank);
    let label_ink = inked(&label_frame, &blank);
    let span = |ink: &[(u32, u32)]| {
        let of = |axis: fn(&(u32, u32)) -> u32| {
            let values = ink.iter().map(axis);
            (values.clone().min(), values.max())
        };
        (ink.len(), of(|p| p.0), of(|p| p.1))
    };
    let where_they_are = format!("label {:?}, note {:?}", span(&label_ink), span(&note_ink));
    let overlap: Vec<_> = label_ink
        .into_iter()
        .filter(|pixel| note_ink.contains(pixel))
        .collect();
    assert!(overlap.len() > 10, "{}: {where_they_are}", overlap.len());
    for (x, y) in overlap {
        let (got, want) = (frame.px(x, y), label_frame.px(x, y));
        assert!(
            (0..3).all(|c| got[c].abs_diff(want[c]) <= 24),
            "({x}, {y}) is {got:?}, the label's {want:?} is under the note"
        );
    }

    let dressed = || {
        let mut slot = slot_with(&both);
        dim(&mut slot);
        slot.selected = vec![SelectedItem::new(both.labels[0].uuid, SelectedKind::Label)];
        slot
    };
    let meshes = MESHES.mount(&mut gpu, &dressed());
    let cpu_text = CPU_TEXT.mount(&mut gpu, &dressed());
    assert_same(&meshes, &cpu_text, &blank, "dimmed and selected");
}

/// A text that grows past the atlas limit goes from the meshes to the CPU
/// layer and back, and the retained layer, which a zoom inside one tolerance
/// bucket would keep, follows.
#[test]
fn a_text_crossing_the_oversize_limit_changes_drawer_both_ways() {
    /// The scale the large label reaches the limit at. The zooms around it
    /// are in one bucket, 6.73 to 8 px/mm.
    const LIMIT: f32 = 7.3;
    let mut gpu = gpu();
    let small = SchematicSheet {
        labels: vec![large("LIT", 12.0, 6.0, 90.0)],
        ..SchematicSheet::default()
    };
    let limit_px = crate::renderer_scene_canvas::ATLAS_TEXT_LIMIT_PX;
    let mut sheet = small.clone();
    // Anchored up and left of the window, so that its first H crosses it.
    sheet.labels.push(Label {
        font_size: f64::from(limit_px * signex_types::font::mm_per_em(None) / LIMIT),
        ..label("HHH", -23.0, -11.0, 90.0)
    });

    let walked = slot_at(&sheet, 7.2);
    let mut laid_out = 0;
    for (step, scale) in [7.2, 7.4, 7.2, 7.4, 7.2].into_iter().enumerate() {
        let what = format!("step {step}, {scale} px/mm");
        walked.camera_mut().scale = scale;
        let frame = MESHES.mount(&mut gpu, &walked);
        let oversize = scale > LIMIT;
        let expected = if oversize { [1, 1, 0] } else { [2, 0, 0] };
        assert_eq!(drawers(&walked), expected, "{what}");
        laid_out += u32::from(oversize);
        assert_eq!(cpu_layouts(&walked), laid_out, "{what}: the CPU layer");
        assert_eq!(
            walked.gpu_text_surface.borrow().rebuilds(),
            step as u32 + 1,
            "{what}: the retained layer still has the texts of the last step"
        );

        let fresh = MESHES.mount(&mut gpu, &slot_at(&sheet, scale));
        let blank = MESHES.mount(&mut gpu, &blank_like(&walked));
        assert_same(&frame, &fresh, &blank, &what);
        let without = MESHES.mount(&mut gpu, &slot_at(&small, scale));
        assert!(
            inked(&frame, &without).len() > 500,
            "{what}: the large label is not on screen"
        );
    }
}

/// A zoom in one bucket with every text on the meshes keeps the (empty) CPU
/// layer, and a zoom past it lays out no text there.
#[test]
fn a_zoom_lays_out_no_text_on_the_cpu() {
    let mut gpu = gpu();
    let slot = slot_at(&turned_sheet(), 7.0);
    for scale in [7.0, 7.3, 7.6, 9.0, 12.0] {
        slot.camera_mut().scale = scale;
        let _ = MESHES.mount(&mut gpu, &slot);
        assert_eq!(drawers(&slot), [5, 0, 0], "{scale}");
    }
    assert_eq!(cpu_layouts(&slot), 0);
    assert_eq!(slot.gpu_text_surface.borrow().rebuilds(), 3);
}

/// A font can take a text from the meshes (it now has a bitmap glyph, say)
/// while nothing else that the retained CPU layer looks at changes.
#[test]
fn a_loaded_font_rebuilds_the_retained_cpu_layer() {
    let mut gpu = gpu();
    crate::layout_probe::load_app_fonts();
    let sheet = turned_sheet();
    let slot = slot_with(&sheet);
    let before = MESHES.mount(&mut gpu, &slot);
    assert_eq!(drawers(&slot), [5, 0, 0]);
    assert_eq!(slot.gpu_text_surface.borrow().rebuilds(), 1);

    let face = crate::fonts::bundled::BUNDLED_FONTS[0].to_vec();
    iced::advanced::graphics::text::font_system()
        .write()
        .expect("font system")
        .load_font(std::borrow::Cow::Owned(face));
    MESHES.with_prefs(|prefs| {
        let (scene, _) = SchematicCanvas::new(&slot, prefs).gpu_scene(BOUNDS);
        slot.glyph_mount.borrow_mut().pin_to_canvas(&scene.texts[0]);
    });

    let after = MESHES.mount(&mut gpu, &slot);
    assert_eq!(drawers(&slot), [4, 1, 0]);
    assert_eq!(cpu_layouts(&slot), 1, "the text is on neither layer");
    let blank = MESHES.mount(&mut gpu, &blank_like(&slot));
    assert_same(&after, &before, &blank, "after the font");

    let _ = MESHES.mount(&mut gpu, &slot);
    assert_eq!(
        slot.gpu_text_surface.borrow().rebuilds(),
        2,
        "one rebuild per font"
    );
}

fn send(slot: &CanvasSlot, state: &mut CanvasState, event: iced::Event) {
    MESHES.with_prefs(|prefs| {
        let overlay = SchematicCanvas::new(slot, prefs).gpu_overlay();
        let cursor = iced::mouse::Cursor::Available(iced::Point::new(150.0, 60.0));
        canvas::Program::update(&overlay, state, &event, BOUNDS, cursor);
    });
}

fn redraw() -> iced::Event {
    iced::Event::Window(iced::window::Event::RedrawRequested(
        std::time::Instant::now(),
    ))
}

fn escape() -> iced::Event {
    use iced::keyboard::{self, Key, key::Named};
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(Named::Escape),
        modified_key: Key::Named(Named::Escape),
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Escape),
        location: keyboard::Location::Standard,
        modifiers: Default::default(),
        text: None,
        repeat: false,
    })
}

/// A dimmed slot with the first label selected and floating to the right.
fn floating(sheet: &SchematicSheet) -> (CanvasSlot, CanvasState) {
    let mut slot = slot_with(sheet);
    dim(&mut slot);
    slot.selected = vec![SelectedItem::new(sheet.labels[0].uuid, SelectedKind::Label)];
    let mut state = CanvasState::default();
    let lifted = slot.selected.clone();
    state.start_floating_move(
        (12.5, 5.0),
        slot.move_epoch,
        lifted.clone(),
        lifted,
        Default::default(),
    );
    let position = iced::Point::new(150.0, 60.0);
    let moved = iced::Event::Mouse(iced::mouse::Event::CursorMoved { position });
    send(&slot, &mut state, moved);
    assert!(slot.published_drag.frame().is_some(), "a drag is under way");
    (slot, state)
}

/// Moving rotated text stays on the overlay; what the drag leaves alone stays
/// on the meshes. Every text has one drawer, and dimmed texts show it.
#[test]
fn a_drag_takes_only_the_moving_text_off_the_meshes() {
    let mut gpu = gpu();
    let sheet = turned_sheet();
    let blank = MESHES.mount(&mut gpu, &slot_with(&SchematicSheet::default()));

    let (slot, _) = floating(&sheet);
    let meshes = MESHES.mount(&mut gpu, &slot);
    assert_eq!(drawers(&slot), [4, 0, 1]);
    let (slot, _) = floating(&sheet);
    let cpu_text = CPU_TEXT.mount(&mut gpu, &slot);
    assert_same(&meshes, &cpu_text, &blank, "a floating label");
}

#[test]
fn every_end_of_a_drag_leaves_each_text_drawn_once() {
    let mut gpu = gpu();
    let sheet = turned_sheet();
    let blank = MESHES.mount(&mut gpu, &slot_with(&SchematicSheet::default()));

    type End = fn(&mut CanvasSlot, &mut CanvasState, &mut SchematicSheet);
    let ends: [(&str, End, usize); 4] = [
        ("Esc", |slot, state, _| send(slot, state, escape()), 5),
        ("Undo", |slot, _, _| slot.move_epoch += 1, 5),
        (
            "drop",
            |slot, state, sheet| {
                state.clear_move();
                sheet.labels[0].position.x += 3.0;
                edited(slot, sheet);
            },
            5,
        ),
        (
            "Delete",
            |slot, _, sheet| {
                slot.selected.clear();
                sheet.labels.remove(0);
                edited(slot, sheet);
            },
            4,
        ),
    ];
    for (what, end, left) in ends {
        let mut sheet = sheet.clone();
        let (mut slot, mut state) = floating(&sheet);
        let _ = MESHES.mount(&mut gpu, &slot);
        end(&mut slot, &mut state, &mut sheet);
        send(&slot, &mut state, redraw());
        let frame = MESHES.mount(&mut gpu, &slot);
        assert_eq!(drawers(&slot), [left, 0, 0], "{what}");

        let mut fresh = slot_with(&sheet);
        dim(&mut fresh);
        fresh.selected.clone_from(&slot.selected);
        let expected = MESHES.mount(&mut gpu, &fresh);
        assert_same(&frame, &expected, &blank, what);
    }
}

/// The app's part of a document edit.
fn edited(slot: &mut CanvasSlot, sheet: &SchematicSheet) {
    slot.set_render_cache(Some(
        crate::schematic_runtime::SchematicRenderCache::from_sheet_at(sheet, 2),
    ));
    slot.clear_content_cache();
}

/// Two canvases of one window (or two windows, which share iced's pipelines)
/// keep their own texts.
#[test]
fn two_mounts_do_not_share_their_texts() {
    let mut gpu = gpu();
    let sheet = turned_sheet();
    let side_by_side = |gpu: &mut Gpu, left: &CanvasSlot, right: &CanvasSlot| {
        MESHES.with_prefs(|prefs| {
            let half = |slot| {
                iced::widget::container(gpu_mount::view_with(
                    slot,
                    prefs,
                    None,
                    GlyphMeshDrawer::Gpu,
                ))
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
            };
            render(gpu, iced::widget::row![half(left), half(right)].boxed())
        })
    };
    let empty = || slot_with(&SchematicSheet::default());
    let blank = side_by_side(&mut gpu, &empty(), &empty());
    let frame = side_by_side(&mut gpu, &slot_with(&sheet), &empty());
    let (left, right): (Vec<_>, Vec<_>) = inked(&frame, &blank)
        .into_iter()
        .partition(|&(x, _)| x < WIDTH / 2);
    assert!(left.len() > 200, "{} pixels on the left", left.len());
    assert!(right.is_empty(), "{} pixels on the right", right.len());
}
