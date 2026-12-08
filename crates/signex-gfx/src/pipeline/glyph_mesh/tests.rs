use super::OutlineCommand::{Close, CubicTo, LineTo, MoveTo, QuadTo};
use super::*;

const BUCKET: ToleranceBucket = ToleranceBucket(0);

type Cache = GlyphMeshCache<u32>;

fn cache_of(meshes: usize, bytes: usize) -> Cache {
    Cache::with_limits(Limits { meshes, bytes })
}

/// A square of side `side`, its top left corner at `at`.
fn square(at: f32, side: f32) -> Vec<OutlineCommand> {
    let far = at + side;
    vec![
        MoveTo([at, at]),
        LineTo([far, at]),
        LineTo([far, far]),
        LineTo([at, far]),
        Close,
    ]
}

fn glyph(cache: &mut Cache, key: u32, outline: &[OutlineCommand]) -> GlyphId {
    cache.intern(&key, || outline.into())
}

fn resolve_one(cache: &mut Cache, glyph: GlyphId, bucket: ToleranceBucket) -> GlyphMesh {
    let meshes = cache.resolve(&[(glyph, bucket)]);
    assert_eq!(meshes.len(), 1);
    meshes[0]
}

/// The mesh of `outline` in a cache of its own.
fn mesh_of(outline: &[OutlineCommand]) -> (Cache, GlyphMesh) {
    let mut cache = Cache::new();
    let id = glyph(&mut cache, 0, outline);
    let mesh = resolve_one(&mut cache, id, BUCKET);
    (cache, mesh)
}

/// The triangles `mesh` draws once the arena is uploaded.
fn triangles(cache: &Cache, mesh: &GlyphMesh) -> Vec<[[f32; 2]; 3]> {
    let arena = cache.arena();
    let Some(range) = Resident::whole(arena).draw_range(mesh) else {
        return Vec::new();
    };
    let indices = &arena.indices[range.start as usize..range.end as usize];
    assert_eq!(indices.len() % 3, 0);
    indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| t.map(|i| arena.vertices[i as usize]))
        .collect()
}

fn area(cache: &Cache, mesh: &GlyphMesh) -> f32 {
    triangles(cache, mesh)
        .iter()
        .map(|t| polygon_area(t).abs())
        .sum()
}

/// Signed, by the shoelace formula.
fn polygon_area(points: &[[f32; 2]]) -> f32 {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum::<f32>()
        / 2.0
}

fn assert_close(got: f32, expected: f32, tolerance: f32) {
    assert!(
        (got - expected).abs() <= tolerance,
        "{got} against {expected}"
    );
}

#[test]
fn an_em_size_takes_the_bucket_of_its_quarter_octave_rounded_up() {
    for (em_px, bucket) in [
        (64.0, 0),
        (64.01, 1),
        (63.99, 0),
        // 64 * 2^(1/4) = 76.109
        (76.1, 1),
        (76.12, 2),
        (128.0, 4),
        (128.1, 5),
        (32.0, -4),
        (32.1, -3),
        (31.9, -4),
        // The size clamp of schematic text.
        (6.0, -13),
    ] {
        assert_eq!(
            ToleranceBucket::for_em_px(em_px),
            Some(ToleranceBucket(bucket)),
            "{em_px} px"
        );
    }
}

#[test]
fn an_em_size_that_cannot_be_drawn_has_no_bucket() {
    for em_px in [0.0, -0.0, -12.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(ToleranceBucket::for_em_px(em_px), None, "{em_px} px");
    }

    // The last sizes in and the first sizes out.
    assert_eq!(
        ToleranceBucket::for_em_px(16384.0),
        Some(ToleranceBucket(32))
    );
    assert_eq!(ToleranceBucket::for_em_px(16400.0), None);
    assert_eq!(ToleranceBucket::for_em_px(0.25), Some(ToleranceBucket(-32)));
    assert_eq!(ToleranceBucket::for_em_px(0.2), None);
    assert_eq!(ToleranceBucket::for_em_px(f32::MIN_POSITIVE), None);
    assert_eq!(ToleranceBucket::for_em_px(f32::MAX), None);
}

#[test]
fn the_tolerance_halves_every_four_buckets() {
    assert_eq!(ToleranceBucket(0).tolerance(), 0.1);
    assert_close(ToleranceBucket(1).tolerance(), 0.084_089_64, 1e-6);
    assert_close(ToleranceBucket(4).tolerance(), 0.05, 1e-6);
    assert_close(ToleranceBucket(8).tolerance(), 0.025, 1e-6);
    assert_close(ToleranceBucket(-4).tolerance(), 0.2, 1e-6);
}

#[test]
fn the_error_on_screen_stays_within_a_tenth_of_a_pixel() {
    for k in -112..=112 {
        let em_px = REF_EM_PX * (k as f32 / 16.0).exp2();
        let bucket = ToleranceBucket::for_em_px(em_px);
        assert!(bucket.is_some(), "{em_px} px has no bucket");

        let error = bucket.map_or(0.0, ToleranceBucket::tolerance) * em_px / REF_EM_PX;
        assert!(error <= 0.1 * 1.00001, "{em_px} px: {error} is too coarse");
        assert!(
            error >= 0.1 / 2f32.powf(0.25) * 0.99999,
            "{em_px} px: {error} is wastefully fine"
        );
    }
}

#[test]
fn a_key_is_interned_once() {
    let mut cache = Cache::new();
    let first = glyph(&mut cache, 7, &square(0.0, 10.0));
    let again = cache.intern(&7, || panic!("the outline was asked for again"));
    let other = glyph(&mut cache, 8, &square(0.0, 10.0));

    assert_eq!(first, again);
    assert_ne!(first, other);
}

#[test]
fn a_second_request_returns_the_same_mesh_without_tessellating() {
    let mut cache = Cache::new();
    let id = glyph(&mut cache, 0, &square(0.0, 10.0));

    let first = resolve_one(&mut cache, id, BUCKET);
    assert!(!first.is_empty());
    let resident = Resident::whole(cache.arena());

    assert_eq!(resolve_one(&mut cache, id, BUCKET), first);
    assert_eq!(cache.resolve(&[(id, BUCKET), (id, BUCKET)]), [first; 2]);
    assert_eq!(cache.tessellations, 1);
    assert_eq!(Resident::whole(cache.arena()), resident);
}

#[test]
fn a_blank_glyph_is_cached_too() {
    let mut cache = Cache::new();
    let blank = glyph(&mut cache, 0, &[]);

    for _ in 0..2 {
        assert!(resolve_one(&mut cache, blank, BUCKET).is_empty());
    }
    assert_eq!(cache.tessellations, 1);
}

#[test]
fn each_bucket_has_its_own_mesh_and_a_finer_one_has_more_triangles() {
    let mut cache = Cache::new();
    let id = glyph(
        &mut cache,
        0,
        &[
            MoveTo([0.0, 0.0]),
            CubicTo {
                control_a: [0.0, 60.0],
                control_b: [60.0, 60.0],
                to: [60.0, 0.0],
            },
            Close,
        ],
    );

    let meshes = cache.resolve(&[
        (id, ToleranceBucket(-8)),
        (id, ToleranceBucket(0)),
        (id, ToleranceBucket(16)),
    ]);
    let counts: Vec<_> = meshes
        .iter()
        .map(|mesh| triangles(&cache, mesh).len())
        .collect();

    assert!(counts[0] > 0, "{counts:?}");
    assert!(counts.is_sorted_by(|a, b| a < b), "{counts:?}");
    // The integral of y dx: 180 * 360 * t^2 (1 - t)^2 over 0..1.
    assert_close(area(&cache, &meshes[2]), 2160.0, 5.0);
}

#[test]
fn the_shipped_limits_are_those_of_the_fork() {
    assert_eq!(
        Cache::new().limits,
        Limits {
            meshes: 16 * 1024,
            bytes: 64 * 1024 * 1024,
        }
    );
}

#[test]
fn a_cache_full_of_meshes_resets_and_says_so() {
    let mut cache = cache_of(2, usize::MAX);
    let ids = [0, 1, 2].map(|key| glyph(&mut cache, key, &square(0.0, 10.0 + key as f32)));

    let old = cache.resolve(&[(ids[0], BUCKET), (ids[1], BUCKET)]);
    let before = cache.generation();
    assert_eq!(triangles(&cache, &old[0]).len(), 2, "two meshes fit");

    let new = resolve_one(&mut cache, ids[2], BUCKET);

    assert_ne!(cache.generation(), before, "the reset is reported");
    assert_eq!(cache.meshes.len(), 1);
    assert_close(area(&cache, &new), 144.0, 0.01);
    for stale in &old {
        assert_eq!(
            Resident::whole(cache.arena()).draw_range(stale),
            None,
            "a stale range must not draw"
        );
    }

    // The ids outlive the reset.
    let redrawn = resolve_one(&mut cache, ids[0], BUCKET);
    assert_close(area(&cache, &redrawn), 100.0, 0.01);
}

#[test]
fn a_cache_full_of_bytes_resets_and_says_so() {
    let one = {
        let (cache, _) = mesh_of(&square(0.0, 10.0));
        cache.arena().bytes()
    };
    // Four vertices and two triangles.
    assert_eq!(one, 4 * 8 + 6 * 4);

    let mut cache = cache_of(usize::MAX, 2 * one);
    let ids = [0, 1, 2].map(|key| glyph(&mut cache, key, &square(0.0, 10.0)));
    let before = cache.generation();

    resolve_one(&mut cache, ids[0], BUCKET);
    resolve_one(&mut cache, ids[1], BUCKET);
    assert_eq!(cache.generation(), before, "two meshes fit exactly");
    assert_eq!(cache.arena().bytes(), 2 * one);

    let third = resolve_one(&mut cache, ids[2], BUCKET);
    assert_ne!(cache.generation(), before, "the reset is reported");
    assert_eq!(cache.arena().bytes(), one);
    assert!(!third.is_empty());
}

#[test]
fn a_reset_half_way_through_a_call_leaves_all_its_meshes_valid() {
    let mut cache = cache_of(2, usize::MAX);
    let ids = [0, 1, 2].map(|key| glyph(&mut cache, key, &square(0.0, 10.0 + key as f32)));
    cache.resolve(&[(ids[0], BUCKET), (ids[1], BUCKET)]);

    // The first is a hit in the full cache, the second makes it reset.
    let meshes = cache.resolve(&[(ids[1], BUCKET), (ids[2], BUCKET)]);

    assert_eq!(cache.generation(), 1);
    assert_close(area(&cache, &meshes[0]), 121.0, 0.01);
    assert_close(area(&cache, &meshes[1]), 144.0, 0.01);
}

#[test]
fn one_call_over_the_limits_still_gets_every_mesh_and_is_not_redone() {
    let mut cache = cache_of(2, usize::MAX);
    let ids = [0, 1, 2].map(|key| glyph(&mut cache, key, &square(0.0, 10.0 + key as f32)));
    let wanted = ids.map(|id| (id, BUCKET));

    let meshes = cache.resolve(&wanted);
    let areas: Vec<_> = meshes.iter().map(|mesh| area(&cache, mesh)).collect();
    assert_close(areas[0], 100.0, 0.01);
    assert_close(areas[1], 121.0, 0.01);
    assert_close(areas[2], 144.0, 0.01);

    let (tessellations, generation) = (cache.tessellations, cache.generation());
    assert_eq!(cache.resolve(&wanted), meshes);
    assert_eq!(cache.tessellations, tessellations);
    assert_eq!(cache.generation(), generation);
}

#[test]
fn only_a_mesh_in_the_gpu_buffers_draws() {
    let mut cache = Cache::new();
    let first = glyph(&mut cache, 0, &square(0.0, 10.0));
    let second = glyph(&mut cache, 1, &square(0.0, 20.0));

    let first = resolve_one(&mut cache, first, BUCKET);
    let uploaded = Resident::whole(cache.arena());
    let second = resolve_one(&mut cache, second, BUCKET);

    assert_eq!(Resident::default().draw_range(&first), None);
    assert_eq!(uploaded.draw_range(&first), Some(0..6));
    assert_eq!(uploaded.draw_range(&second), None, "not uploaded yet");
    assert_eq!(
        uploaded.held(cache.arena()),
        uploaded,
        "only the tail is left"
    );

    let uploaded = Resident::whole(cache.arena());
    assert_eq!(uploaded.draw_range(&second), Some(6..12));

    // Indices that arrived without their vertices (a clamped buffer) draw none.
    let clamped = Resident {
        vertices: uploaded.vertices - 1,
        ..uploaded
    };
    assert_eq!(clamped.draw_range(&second), None);

    cache.reset();
    assert_eq!(uploaded.held(cache.arena()), Resident::default());
}

#[test]
fn overlapping_contours_fill_solid() {
    // Two squares the same way round, overlapping in a 10 x 10 corner. The
    // even-odd rule would cut that corner out.
    let outline = [square(0.0, 20.0), square(10.0, 20.0)].concat();
    let (cache, mesh) = mesh_of(&outline);

    assert_close(area(&cache, &mesh), 700.0, 0.1);
}

/// An outline collected from a font, scaled to [`REF_EM_PX`] and flipped to
/// y down.
struct FontOutline {
    scale: f32,
    commands: Vec<OutlineCommand>,
}

impl FontOutline {
    fn point(&self, x: f32, y: f32) -> [f32; 2] {
        [x * self.scale, -y * self.scale]
    }
}

impl ttf_parser::OutlineBuilder for FontOutline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.commands.push(MoveTo(self.point(x, y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.commands.push(LineTo(self.point(x, y)));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.commands.push(QuadTo {
            control: self.point(x1, y1),
            to: self.point(x, y),
        });
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.commands.push(CubicTo {
            control_a: self.point(x1, y1),
            control_b: self.point(x2, y2),
            to: self.point(x, y),
        });
    }

    fn close(&mut self) {
        self.commands.push(Close);
    }
}

fn iosevka(letter: char) -> Vec<OutlineCommand> {
    let face = ttf_parser::Face::parse(
        include_bytes!("../../../tests/fonts/Iosevka-Regular.ttf"),
        0,
    )
    .expect("the bundled font parses");
    let mut outline = FontOutline {
        scale: REF_EM_PX / f32::from(face.units_per_em()),
        commands: Vec::new(),
    };
    let id = face.glyph_index(letter).expect("the font has the letter");
    face.outline_glyph(id, &mut outline)
        .expect("the letter has an outline");
    outline.commands
}

/// The signed area of each contour, flattened finely without lyon.
fn contour_areas(outline: &[OutlineCommand]) -> Vec<f32> {
    let mut areas = Vec::new();
    let mut points: Vec<[f32; 2]> = Vec::new();
    let mix = |a: [f32; 2], b: [f32; 2], t: f32| [0, 1].map(|i| a[i] + (b[i] - a[i]) * t);

    for command in outline {
        let from = points.last().copied().unwrap_or_default();
        match *command {
            MoveTo(to) => points = vec![to],
            LineTo(to) => points.push(to),
            QuadTo { control, to } => points.extend((1..=64).map(|i| {
                let t = i as f32 / 64.0;
                mix(mix(from, control, t), mix(control, to, t), t)
            })),
            CubicTo { .. } => unreachable!("a TrueType outline has no cubics"),
            Close => areas.push(polygon_area(&points)),
        }
    }
    areas
}

#[test]
fn the_letter_o_keeps_its_hole() {
    let outline = iosevka('O');
    let contours = contour_areas(&outline);
    assert_eq!(contours.len(), 2, "{contours:?}");
    assert!(
        contours[0] * contours[1] < 0.0,
        "the hole runs the other way: {contours:?}"
    );

    let ring = contours.iter().sum::<f32>().abs();
    let outer = contours.iter().fold(0.0, |max: f32, c| max.max(c.abs()));
    assert!(outer > 1.5 * ring, "the hole is most of it: {contours:?}");

    let (cache, mesh) = mesh_of(&outline);
    assert_close(area(&cache, &mesh), ring, 0.02 * ring);
}

#[test]
fn a_broken_outline_gives_an_empty_mesh() {
    let mut broken = vec![
        ("empty", vec![]),
        ("a lone move", vec![MoveTo([1.0, 1.0])]),
        ("a lone close", vec![Close]),
        ("closes", vec![Close, Close]),
        ("a line from nowhere", vec![LineTo([1.0, 1.0]), Close]),
        (
            "a line after a close",
            [square(0.0, 10.0), vec![LineTo([5.0, 5.0])]].concat(),
        ),
        ("a point", square(3.0, 0.0)),
        (
            "a line there and back",
            vec![MoveTo([0.0, 0.0]), LineTo([9.0, 9.0]), Close],
        ),
    ];

    for bad in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        MAX_COORD * 1.01,
    ] {
        let ok = [5.0, 5.0];
        for at in [[bad, 0.0], [0.0, bad]] {
            for (what, command) in [
                ("move", MoveTo(at)),
                ("line", LineTo(at)),
                (
                    "quad control",
                    QuadTo {
                        control: at,
                        to: ok,
                    },
                ),
                (
                    "quad end",
                    QuadTo {
                        control: ok,
                        to: at,
                    },
                ),
                (
                    "cubic control a",
                    CubicTo {
                        control_a: at,
                        control_b: ok,
                        to: ok,
                    },
                ),
                (
                    "cubic control b",
                    CubicTo {
                        control_a: ok,
                        control_b: at,
                        to: ok,
                    },
                ),
                (
                    "cubic end",
                    CubicTo {
                        control_a: ok,
                        control_b: ok,
                        to: at,
                    },
                ),
            ] {
                let mut outline = square(0.0, 10.0);
                outline.insert(4, command);
                broken.push((what, outline));
            }
        }
    }

    // One cache for all: a broken glyph must not spoil the next one.
    let mut cache = Cache::new();
    for (key, (what, outline)) in broken.iter().enumerate() {
        let id = glyph(&mut cache, key as u32, outline);
        let mesh = resolve_one(&mut cache, id, BUCKET);
        assert!(mesh.is_empty(), "{what}: {outline:?}");
    }

    let id = glyph(&mut cache, u32::MAX, &square(0.0, 10.0));
    let mesh = resolve_one(&mut cache, id, BUCKET);
    assert_close(area(&cache, &mesh), 100.0, 0.01);
}

#[test]
fn an_open_contour_is_filled_as_if_closed() {
    let mut open = square(0.0, 10.0);
    open.pop();
    open.extend(square(20.0, 10.0));
    let (cache, mesh) = mesh_of(&open);

    assert_close(area(&cache, &mesh), 200.0, 0.01);
}

#[test]
fn an_id_of_another_cache_gives_an_empty_mesh() {
    assert!(resolve_one(&mut Cache::new(), GlyphId(9), BUCKET).is_empty());
}

#[test]
fn the_cache_can_live_in_a_shared_pipeline() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Cache>();
    assert_send_sync::<GlyphMeshBuffers>();
}
