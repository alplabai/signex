use super::OutlineCommand::{Close, LineTo, MoveTo, QuadTo};
use super::*;

const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];

type Stage = GlyphStage<u32>;

fn sizing(scale_px_per_mm: f32) -> GlyphSizing {
    GlyphSizing {
        scale_px_per_mm,
        min_em_px: 0.0,
        max_em_px: f32::MAX,
    }
}

/// A square one em wide, its top left corner on the pen.
fn square() -> Arc<[OutlineCommand]> {
    let em = REF_EM_PX;
    [
        MoveTo([0.0, 0.0]),
        LineTo([em, 0.0]),
        LineTo([em, em]),
        LineTo([0.0, em]),
        Close,
    ]
    .into()
}

/// One em of text at `(x, 0)` mm.
fn text(x: f32, color: [f32; 4]) -> GlyphText {
    GlyphText {
        anchor_mm: [x, 0.0],
        rotation: 0.0,
        em_mm: 1.0,
        color,
    }
}

/// Push `text` with one glyph per key, an em apart.
fn push(stage: &mut Stage, text: GlyphText, keys: &[u32]) {
    let glyphs: Vec<_> = keys
        .iter()
        .enumerate()
        .map(|(i, key)| (stage.intern(key, square), [i as f32, 0.0]))
        .collect();
    stage.push(&text, glyphs);
}

/// A stage of `texts`, each with its glyph keys, at 10 px/mm.
fn staged(texts: &[(GlyphText, &[u32])]) -> Stage {
    let mut stage = Stage::new();
    assert!(stage.update(1, sizing(10.0), |stage| {
        for (text, keys) in texts {
            push(stage, *text, keys);
        }
    }));
    stage
}

/// The anchor x of every instance, in the order they are painted.
fn painted(stage: &Stage) -> Vec<Vec<f32>> {
    stage
        .draws()
        .iter()
        .map(|draw| {
            let range = draw.instances.start as usize..draw.instances.end as usize;
            stage.instances()[range]
                .iter()
                .map(|instance| instance.anchor_mm[0])
                .collect()
        })
        .collect()
}

#[test]
fn equal_glyphs_of_one_size_share_a_draw() {
    let mut large = text(40.0, RED);
    large.em_mm = 8.0;
    let mut stage = staged(&[
        (text(0.0, RED), &[7, 8]),
        (text(10.0, RED), &[8, 7]),
        (text(20.0, RED), &[7]),
        (large, &[7]),
    ]);
    // Glyph 7 at 1 mm, 7 at 8 mm, 8 at 1 mm. Equal glyphs in scene order.
    assert_eq!(
        painted(&stage),
        [vec![0.0, 10.0, 20.0], vec![40.0], vec![0.0, 10.0]]
    );
    // The draws cover the instances end to end.
    let ends: Vec<_> = stage.draws().iter().map(|d| d.instances.clone()).collect();
    assert_eq!(ends, [0..3, 3..4, 4..6]);

    // Each with the mesh of its glyph and size.
    let seven = stage.intern(&7, || unreachable!("interned"));
    let small = sizing(10.0).bucket(1.0).expect("a bucket");
    let mesh = stage.cache.resolve(&[(seven, small)])[0];
    assert_eq!(stage.draws()[0].mesh, mesh);
    assert_ne!(stage.draws()[1].mesh, mesh);
}

#[test]
fn overlapping_texts_of_different_colours_keep_scene_order() {
    // Sorted by glyph alone the green text would come first.
    let overlapping = [(text(0.0, RED), &[2, 1][..]), (text(1.5, GREEN), &[1][..])];
    let stage = {
        let mut stage = Stage::new();
        stage.update(1, sizing(10.0), |stage| {
            // Glyph 1 gets the lower id.
            stage.intern(&1, square);
            for (text, keys) in overlapping {
                push(stage, text, keys);
            }
        });
        stage
    };
    assert_eq!(painted(&stage), [vec![0.0], vec![0.0], vec![1.5]]);

    // Apart, they share the draw of glyph 1.
    let stage = staged(&[(text(0.0, RED), &[1, 2]), (text(5.0, GREEN), &[1])]);
    assert_eq!(painted(&stage), [vec![0.0, 5.0], vec![0.0]]);

    // Alpha is part of the colour.
    let mut faint = RED;
    faint[3] = 0.5;
    let stage = staged(&[(text(0.0, RED), &[1]), (text(0.5, faint), &[1])]);
    assert_eq!(painted(&stage), [vec![0.0], vec![0.5]]);
}

/// A red, a green over it, then a red over the green: three levels. A red
/// far away joins the first.
#[test]
fn a_colour_drawn_again_on_top_stays_on_top() {
    let stage = staged(&[
        (text(0.0, RED), &[1]),
        (text(0.5, GREEN), &[1]),
        (text(1.25, RED), &[1]),
        (text(50.0, RED), &[1]),
    ]);
    assert_eq!(painted(&stage), [vec![0.0, 50.0], vec![0.5], vec![1.25]]);
}

#[test]
fn texts_of_one_colour_share_a_draw_even_where_they_overlap() {
    let stage = staged(&[
        (text(0.0, RED), &[1]),
        (text(0.25, RED), &[1]),
        (text(9.0, GREEN), &[1]),
    ]);
    assert_eq!(painted(&stage), [vec![0.0, 0.25, 9.0]]);
}

/// Turned a half turn the text reaches left and up of its anchor.
#[test]
fn the_overlap_follows_the_rotation() {
    let mut turned = text(0.0, RED);
    turned.rotation = std::f32::consts::PI;
    let right = staged(&[(turned, &[1]), (text(0.5, GREEN), &[1])]);
    assert_eq!(painted(&right), [vec![0.0, 0.5]]);

    let mut left = text(-0.5, GREEN);
    left.anchor_mm[1] = -0.5;
    let left = staged(&[(turned, &[1]), (left, &[1])]);
    assert_eq!(painted(&left), [vec![0.0], vec![-0.5]]);
}

/// The size floor makes texts overlap that do not at true size.
#[test]
fn the_overlap_follows_the_size_clamp() {
    let texts = |stage: &mut Stage| {
        push(stage, text(0.0, RED), &[1]);
        push(stage, text(2.0, GREEN), &[1]);
    };
    let floor = |scale| GlyphSizing {
        min_em_px: 10.0,
        ..sizing(scale)
    };
    let mut stage = Stage::new();
    stage.update(1, floor(20.0), texts);
    assert_eq!(painted(&stage), [vec![0.0, 2.0]]);
    // At 10 px per em, anchors 12 px apart, then 8: same size, other overlap.
    stage.update(1, floor(6.0), texts);
    assert_eq!(painted(&stage), [vec![0.0, 2.0]]);
    stage.update(1, floor(4.0), texts);
    assert_eq!(painted(&stage), [vec![0.0], vec![2.0]]);
}

#[test]
fn a_pan_or_a_zoom_inside_the_bucket_changes_nothing() {
    let mut stage = staged(&[(text(0.0, RED), &[1])]);
    let unstaged = |_: &mut Stage| unreachable!("the revision did not change");

    // 10 px/mm is in the bucket from 9.51 to 11.31.
    assert!(!stage.update(1, sizing(10.0), unstaged));
    assert!(!stage.update(1, sizing(11.0), unstaged));
    assert!(stage.update(1, sizing(12.0), unstaged));
    assert_eq!(painted(&stage), [vec![0.0]]);

    // Zoomed until there is no size to draw, and back.
    assert!(stage.update(1, sizing(0.01), unstaged));
    assert!(stage.draws().is_empty() && stage.instances().is_empty());
    assert!(stage.update(1, sizing(10.0), unstaged));
    assert_eq!(painted(&stage), [vec![0.0]]);
}

#[test]
fn a_new_revision_replaces_the_texts() {
    let mut stage = staged(&[(text(0.0, RED), &[1])]);
    assert!(stage.update(2, sizing(10.0), |stage| {
        push(stage, text(3.0, RED), &[1]);
    }));
    assert_eq!(painted(&stage), [vec![3.0]]);

    assert!(stage.update(3, sizing(10.0), |_| ()));
    assert!(stage.draws().is_empty() && stage.instances().is_empty());
}

#[test]
fn what_cannot_be_drawn_leaves_no_instance() {
    let mut nan = text(0.0, RED);
    nan.rotation = f32::NAN;
    let mut far = text(1.0e30, GREEN);
    far.em_mm = 1.0e30;
    let mut stage = Stage::new();
    stage.update(1, sizing(10.0), |stage| {
        push(stage, nan, &[1]);
        push(stage, far, &[1]);
        let blank = stage.intern(&9, || [].into());
        stage.push(&text(1.0, RED), [(blank, [0.0; 2])]);
        stage.push(&text(2.0, RED), []);
        push(stage, text(3.0, RED), &[1]);
    });
    assert_eq!(painted(&stage), [vec![3.0]]);
}

#[test]
fn the_ink_box_holds_the_control_points() {
    let em = REF_EM_PX;
    let outline = [
        MoveTo([0.0, 0.0]),
        QuadTo {
            control: [2.0 * em, -em],
            to: [em, 0.5 * em],
        },
        Close,
    ];
    let ink = InkBox::of(&outline).expect("it has points");
    assert_eq!((ink.min, ink.max), ([0.0, -1.0], [2.0, 0.5]));
    assert_eq!(InkBox::of(&[]), None);
    assert_eq!(InkBox::of(&[MoveTo([f32::NAN, 0.0])]), None);
}

/// Overflow one stage's mesh cache. Its own draws are good, and those of
/// another stage (another primitive) are not touched.
#[test]
fn a_full_cache_loses_no_text_here_or_in_another_stage() {
    let mut other = staged(&[(text(0.0, RED), &[1])]);
    let before = other.draws().to_vec();

    let mut stage = staged(&[(text(0.0, RED), &[1])]);
    let many: Vec<u32> = (1..=16 * 1024 + 1).collect();
    let unique = |stage: &mut Stage| push(stage, text(0.0, RED), &many);
    assert!(stage.update(2, sizing(10.0), unique));
    assert_eq!(stage.generation(), 1, "the cache was reset");
    assert_eq!(stage.draws().len(), many.len());

    // The next miss resets again; the glyph that stays is resolved again too.
    assert!(stage.update(3, sizing(10.0), |stage| {
        push(stage, text(0.0, RED), &[1, 1_000_000]);
    }));
    assert_eq!(stage.generation(), 2);
    let one = stage.intern(&1, || unreachable!("interned"));
    let bucket = sizing(10.0).bucket(1.0).expect("a bucket");
    let mesh = stage.cache.resolve(&[(one, bucket)])[0];
    assert_eq!(stage.draws()[0].mesh, mesh);
    assert_eq!(stage.generation(), 2, "the mesh was still cached");

    assert!(!other.update(1, sizing(10.0), |_| unreachable!()));
    assert_eq!((other.generation(), other.draws()), (0, &before[..]));
}
