//! The pipeline check of the GPU-mounted sheet (#199), on a real renderer: a
//! device that refuses a pipeline is found before the first sheet, or when a
//! sheet first needs it, and nothing of the sheet is drawn with it.

use iced::futures::channel::mpsc::UnboundedReceiver;
use signex_gfx::pipeline::checked::test_hooks;

use super::*;
use crate::gpu_check::{PipelineCheck, Verdict, preflight};

fn verdicts(receiver: &mut UnboundedReceiver<Verdict>) -> Vec<Verdict> {
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

fn is_refusal(verdict: &Verdict) -> bool {
    matches!(verdict, Verdict::Refused(reason) if reason.contains("pipelines"))
}

/// The whole mount of `sheet`, its shaders telling `check`.
fn mounted(
    gpu: &mut Gpu,
    sheet: &SchematicSheet,
    check: Option<&PipelineCheck>,
    antialiasing: bool,
) -> Frame {
    let slot = slot_with(sheet);
    let (overrides, filters) = (Default::default(), Default::default());
    let mut prefs = test_prefs(&overrides, &filters);
    prefs.grid_visible = false;
    prefs.antialiasing = antialiasing;
    prefs.pipeline_check = check;
    render_at(gpu, gpu_mount::view(&slot, prefs, None, None), 1.0)
}

#[test]
fn the_preflight_finds_every_pipeline_built() {
    let mut gpu = gpu();
    let (check, mut receiver) = PipelineCheck::new();
    render_at(&mut gpu, preflight(&check), 1.0);
    render_at(&mut gpu, preflight(&check), 1.0);
    assert_eq!(verdicts(&mut receiver), [Verdict::Built]);
}

#[test]
fn the_preflight_finds_a_refused_pipeline_before_any_sheet() {
    let mut gpu = gpu();
    let (check, mut receiver) = PipelineCheck::new();
    test_hooks::failing(|| {
        render_at(&mut gpu, preflight(&check), 1.0);
        render_at(&mut gpu, preflight(&check), 1.0);
    });
    let told = verdicts(&mut receiver);
    assert!(
        matches!(&told[..], [refused] if is_refusal(refused)),
        "{told:?}"
    );
}

/// The window is drawn, but none of the sheet: as if it were empty.
#[test]
fn a_sheet_whose_pipelines_are_refused_draws_none_of_it_and_says_so() {
    for antialiasing in [false, true] {
        let (check, mut receiver) = PipelineCheck::new();
        let refused = {
            let mut gpu = gpu();
            test_hooks::failing(|| mounted(&mut gpu, &fixture(), Some(&check), antialiasing))
        };
        let empty = mounted(&mut gpu(), &SchematicSheet::default(), None, antialiasing);
        assert!(
            refused.data == empty.data,
            "antialiasing {antialiasing}: something of the sheet was drawn"
        );
        let told = verdicts(&mut receiver);
        assert!(
            !told.is_empty() && told.iter().all(is_refusal),
            "antialiasing {antialiasing}: {told:?}"
        );
    }
}

/// The preference turned on after the preflight builds the antialiased state
/// then; a refusal there is told too.
#[test]
fn a_refusal_after_the_preflight_is_told() {
    let mut gpu = gpu();
    let (check, mut receiver) = PipelineCheck::new();
    render_at(&mut gpu, preflight(&check), 1.0);
    test_hooks::failing(|| mounted(&mut gpu, &fixture(), Some(&check), true));
    let told = verdicts(&mut receiver);
    assert!(
        matches!(&told[..], [Verdict::Built, refused] if is_refusal(refused)),
        "{told:?}"
    );
}

/// The check changes nothing where the device takes the pipelines.
#[test]
fn a_device_that_builds_them_draws_the_sheet_as_before() {
    for antialiasing in [false, true] {
        let plain = mounted(&mut gpu(), &fixture(), None, antialiasing);
        // So that the refusal test above, which finds an empty sheet, means it.
        let empty = mounted(&mut gpu(), &SchematicSheet::default(), None, antialiasing);
        assert!(plain.data != empty.data, "the fixture draws something");
        let (check, mut receiver) = PipelineCheck::new();
        let checked = mounted(&mut gpu(), &fixture(), Some(&check), antialiasing);
        assert!(checked.data == plain.data, "antialiasing {antialiasing}");
        assert_eq!(verdicts(&mut receiver), [], "only the preflight says built");
    }
}
