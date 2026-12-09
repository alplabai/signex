//! The antialiased layers of real mounts over one shared target (#199),
//! against the same layers with textures of their own.

use signex_gfx::pipeline::msaa_layer::test_hooks;

use super::*;

/// Filled shapes, a rotated label and a symbol to drag over both.
fn full_sheet() -> SchematicSheet {
    let mut sheet = triangle_symbol();
    sheet.drawings = filled_sheet().drawings;
    sheet.labels = vec![label("NETB", 22.0, 14.0, 90.0)];
    sheet
}

/// The symbol of `sheet` in mid-drag.
fn dragged(shot: Shot, sheet: &SchematicSheet) -> CanvasSlot {
    let mut slot = slot_with(sheet);
    let symbol = sheet.symbols[0].uuid;
    slot.selected = vec![SelectedItem::new(symbol, SelectedKind::Symbol)];
    shot.with_prefs(|prefs| publish_float_drag(&slot, prefs, 170.0));
    slot
}

fn attempts_of<R>(f: impl FnOnce() -> R) -> (usize, R) {
    let before = test_hooks::attempts();
    let result = f();
    (test_hooks::attempts() - before, result)
}

/// Content, glyphs and drag, in one window.
#[test]
fn the_layers_of_one_mount_share_one_target() {
    let mut gpu = gpu();
    let sheet = full_sheet();
    for (dpi, padding) in [(1.0, 0.0), (1.5, 10.3)] {
        let shot = Shot { dpi, padding, ..ON };
        let (own, expected) =
            attempts_of(|| test_hooks::unshared(|| shot.stack(&mut gpu, &dragged(shot, &sheet))));
        assert_eq!(own, 3, "{dpi}x: the content, the glyphs and the drag");
        let slot = dragged(shot, &sheet);
        let (shared, frames) = attempts_of(|| [(); 3].map(|()| shot.stack(&mut gpu, &slot)));
        assert_eq!(shared, 1, "{dpi}x: textures made in three frames");
        for frame in &frames {
            assert!(frame.data == expected.data, "{dpi}x");
        }
    }
}

/// Two windows of different sizes, in turn.
#[test]
fn two_mounts_drawn_in_turn_share_one_target() {
    let mut gpu = gpu();
    let full = full_sheet();
    let mut other = filled_sheet();
    other.drawings.truncate(1);
    let shots = [(Shot { dpi: 1.5, ..ON }, &full), (ON, &other)];
    let expected =
        test_hooks::unshared(|| shots.map(|(shot, sheet)| shot.stack(&mut gpu, &slot_with(sheet))));
    let slots = shots.map(|(_, sheet)| slot_with(sheet));
    let (made, ()) = attempts_of(|| {
        for round in 0..4 {
            for (((shot, _), slot), expected) in shots.iter().zip(&slots).zip(&expected) {
                let frame = shot.stack(&mut gpu, slot);
                assert!(frame.data == expected.data, "{}x, round {round}", shot.dpi);
            }
        }
    });
    assert_eq!(made, 1, "textures made");
}

/// All of it, in order, as with the preference off.
#[test]
fn a_mount_that_gets_no_textures_is_drawn_without_antialiasing() {
    let mut gpu = gpu();
    let sheet = full_sheet();
    for (dpi, padding) in [(1.0, 0.0), (1.5, 10.3)] {
        let shot = |antialiasing| Shot {
            antialiasing,
            dpi,
            padding,
        };
        let expected = shot(false).stack(&mut gpu, &dragged(shot(false), &sheet));
        let slot = dragged(shot(true), &sheet);
        let frames = test_hooks::refusing(|| [(); 3].map(|()| shot(true).stack(&mut gpu, &slot)));
        for frame in &frames {
            assert!(frame.data == expected.data, "{dpi}x");
        }
        // The fixture has edges to smooth.
        let smooth =
            test_hooks::unshared(|| shot(true).stack(&mut gpu, &dragged(shot(true), &sheet)));
        assert!(smooth.data != expected.data, "{dpi}x");
    }
}

#[test]
fn one_refusal_is_enough_for_every_layer_and_frame() {
    let mut gpu = gpu();
    let slot = dragged(ON, &full_sheet());
    let (attempts, ()) = attempts_of(|| {
        test_hooks::refusing(|| {
            for _ in 0..5 {
                ON.stack(&mut gpu, &slot);
            }
        });
    });
    assert_eq!(attempts, 1);
}

#[test]
fn neither_the_preference_off_nor_a_lone_text_needs_textures() {
    let mut gpu = gpu();
    let text = SchematicSheet {
        labels: vec![label("NETA", 4.0, 12.0, 0.0)],
        ..SchematicSheet::default()
    };
    let (attempts, ()) = attempts_of(|| {
        OFF.stack(&mut gpu, &dragged(OFF, &full_sheet()));
        ON.stack(&mut gpu, &slot_with(&text));
    });
    assert_eq!(attempts, 0);
}
