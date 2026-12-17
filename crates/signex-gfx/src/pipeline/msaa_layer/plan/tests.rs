use super::*;

const LIMIT: u32 = 8192;

/// Runs frames; every allocation works unless `fails`.
struct Run {
    plan: TargetPlan,
    made: Vec<Size>,
    attempts: usize,
    fails: bool,
}

impl Run {
    fn new() -> Self {
        Self {
            plan: TargetPlan::new(LIMIT),
            made: Vec::new(),
            attempts: 0,
            fails: false,
        }
    }

    /// A layer's need; whether it got textures.
    fn reserve(&mut self, wanted: Size) -> bool {
        match self.plan.reserve(wanted) {
            Step::Keep => true,
            Step::Refuse => false,
            Step::Allocate(size) => {
                assert!(size[0] >= wanted[0] && size[1] >= wanted[1]);
                self.attempts += 1;
                if self.fails {
                    self.plan.failed();
                } else {
                    self.plan.allocated(size, wanted);
                    self.made.push(size);
                }
                !self.fails
            }
        }
    }

    /// One frame with these layers; whether the textures went at its end.
    fn frame(&mut self, wanted: &[Size]) -> bool {
        for &wanted in wanted {
            self.reserve(wanted);
        }
        self.plan.end_frame()
    }

    /// `count` frames that keep the textures.
    fn frames(&mut self, count: u32, wanted: &[Size]) {
        for at in 0..count {
            assert!(!self.frame(wanted), "gone in frame {at}");
        }
    }
}

#[test]
fn every_layer_gets_the_largest_layers_textures() {
    let mut run = Run::new();
    run.frames(500, &[[800, 600], [800, 600], [300, 200]]);
    assert_eq!(run.made, [[800, 600]]);
}

#[test]
fn the_textures_grow_in_the_frame_that_needs_it() {
    let mut run = Run::new();
    run.frames(1, &[[300, 200], [1000, 200], [300, 700]]);
    let [.., last] = run.made[..] else {
        panic!("nothing was made");
    };
    assert_eq!(run.made.len(), 3);
    assert!(last[0] >= 1000 && last[1] >= 700, "{last:?}");
    run.frames(1, &[[1000, 700]]);
    assert_eq!(run.made.len(), 3);
}

#[test]
fn two_sizes_drawn_in_turn_need_one_allocation_each() {
    for (one, other) in [([1920, 1080], [800, 600]), ([2000, 500], [500, 2000])] {
        let mut run = Run::new();
        run.frames(1, &[one]);
        run.frames(1, &[other]);
        // What the growth rounded up may be given back, once.
        for _ in 0..2000 {
            run.frame(&[one]);
            run.frame(&[other]);
        }
        assert!(run.made.len() <= 3, "{:?}", run.made);
    }
}

/// The largest of the span counts, not the last, when they do shrink.
#[test]
fn the_textures_shrink_to_the_largest_need_of_the_span() {
    let mut run = Run::new();
    run.frames(1, &[[3840, 2160]]);
    let mut frames = 0;
    let wanted = [[1000, 900], [400, 300]];
    while !run.frame(&[wanted[frames % 2]]) {
        frames += 1;
        assert!(frames < 10_000, "they never shrink");
    }
    assert!(frames > 10, "they shrink after {frames} frames");
    // A small layer comes first, and still they are made once.
    run.frames(1, &[[400, 300], [1000, 900]]);
    assert_eq!(run.made, [[3840, 2160], [1000, 900]]);
}

/// Once per step of some hundred pixels, not once per pixel.
#[test]
fn a_resize_drag_does_not_allocate_every_frame() {
    let mut run = Run::new();
    for width in (1000..2000).step_by(5) {
        run.frame(&[[width, width]]);
    }
    assert!(run.made.len() <= 6, "growing: {}", run.made.len());

    run.made.clear();
    for width in (1000..2000).rev().step_by(5) {
        run.frame(&[[width, width]]);
    }
    assert!(run.made.len() <= 3, "shrinking: {}", run.made.len());

    // At rest the spare pixels go.
    run.made.clear();
    for _ in 0..3 * SPAN_FRAMES {
        run.frame(&[[1000, 1000]]);
    }
    assert_eq!(run.made.last(), Some(&[1000, 1000]));
}

#[test]
fn the_textures_go_when_nothing_needs_them() {
    let mut run = Run::new();
    run.frames(1, &[[800, 600]]);
    let frames = (1..1000).find(|_| run.frame(&[]));
    assert!(frames.is_some_and(|frames| frames > 10), "{frames:?}");
    // And are not given back twice, or remembered.
    run.frames(500, &[]);
    run.frames(1, &[[300, 200]]);
    assert_eq!(run.made, [[800, 600], [300, 200]]);
}

#[test]
fn nothing_is_allocated_until_a_layer_needs_it() {
    let mut run = Run::new();
    run.frames(500, &[]);
    assert_eq!(run.attempts, 0);
}

#[test]
fn a_failed_allocation_is_not_tried_again_every_frame() {
    let mut run = Run::new();
    run.fails = true;
    for width in (500..=1000).rev() {
        assert!(!run.reserve([width, 700]));
        run.plan.end_frame();
    }
    assert_eq!(run.attempts, 1);
    run.fails = false;
    let got = (0..RETRY_FRAMES).any(|_| {
        let got = run.reserve([700, 700]);
        run.plan.end_frame();
        got
    });
    assert!(got, "it is tried again some time");
}

/// What fits keeps its textures, whatever failed.
#[test]
fn a_failed_growth_leaves_the_textures_there_are() {
    let mut run = Run::new();
    run.frames(1, &[[800, 600]]);
    run.fails = true;
    for _ in 0..1000 {
        assert!(run.reserve([800, 600]));
        assert!(!run.reserve([3000, 2000]));
        assert!(!run.plan.end_frame());
    }
    assert!(run.attempts <= 3, "{}", run.attempts);
}

#[test]
fn no_texture_is_larger_than_the_device_takes() {
    let mut run = Run::new();
    assert!(!run.reserve([LIMIT + 1, 10]));
    assert!(!run.reserve([10, LIMIT + 1]));
    assert_eq!(run.attempts, 0);
    assert!(run.reserve([LIMIT - 1, 10]));
    assert!(run.reserve([LIMIT, 10]));
    assert_eq!(run.made.last(), Some(&[LIMIT, 10]));
}

#[test]
fn the_samples_live_in_tile_memory_only_where_that_saves_any() {
    use wgpu::TextureUsages as Usage;
    let normal = Usage::RENDER_ATTACHMENT;
    assert_eq!(samples_usage(None), normal);
    assert_eq!(samples_usage(Some(false)), normal);
    // wgpu takes no other usage beside these two.
    let transient = normal | Usage::TRANSIENT_ATTACHMENT;
    assert_eq!(samples_usage(Some(true)), transient);
}
