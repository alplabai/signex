//! Package over a real folder for the tests: the steps of
//! `package_steps.rs` one after the other, through the native sink with the
//! layout's project folder bound, under a run's own stamps.

use signex_commands::capability::Capability;
use signex_i18n::Translatable;
use signex_io::{ActorId, ClearOutputs, Confine, EffectScope, OriginClass};

use super::Layout;
use super::package::{Next, Packaged, plan};
use super::package_steps::{clear_answer, package_answer};
use super::package_work::PackageKeys;
use crate::app::core::ports::admission::{Admitted, ClearGrant};
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts};
use crate::app::handlers::menu::export::job_outputs::JobFile;
use crate::app::root_binding::perform_here;
use crate::configure::native::native_ports_holding;

/// Package as the app runs it, for the test that runs the same refusal cases
/// through `signex-batch` (`handlers/menu/export/tests/batch_parity/package.rs`).
pub(crate) fn package_for_parity(
    layout: &Layout,
    files: Vec<JobFile>,
) -> Result<Packaged, Translatable> {
    package_then(layout, files, || {})
}

/// [`package_for_parity`], with `once_written` run when the package is
/// written and before the list of written files is kept.
pub(super) fn package_then(
    layout: &Layout,
    files: Vec<JobFile>,
    once_written: impl FnOnce(),
) -> Result<Packaged, Translatable> {
    let keys = PackageKeys::of(layout).expect("the run's keys");
    let root = keys.project.clone();
    let (ports, epoch) = native_ports_holding(root.clone()).expect("the project binds");
    let ports = InstalledPorts::install(ports).expect("every required port");
    let confine = Confine::new([root.clone()], [root]).expect("a confine");
    // ast-grep-ignore: no-raw-literal-widget (an actor id, not a widget)
    let actor = ActorId::opaque("package-tests").expect("an actor id");
    let scope = EffectScope::new(OriginClass::Person, actor, confine, epoch);
    let grant = ClearGrant::for_effect_tests(scope.clone(), keys.folder.clone());
    let admitted = Admitted::for_effect_tests(scope, Capability::Export, keys.target());

    let (write, plan) = plan(layout.clone(), keys, files, None);
    let written = perform(&ports, Effect::WritePackage(Box::new(write)), &admitted);
    let done = package_answer(written, &plan)?;
    once_written();
    let landed = match plan.landed(*done) {
        Next::Ended(result) => return result,
        Next::GoesOn(landed) => landed,
    };
    let landed = match landed.keep_list() {
        Next::Ended(result) => return result,
        Next::GoesOn(landed) => landed,
    };
    let files = landed.old.clone();
    let stamp = grant.for_files(&files);
    let cleared = perform(&ports, Effect::ClearOutputs(ClearOutputs { files }), &stamp);
    landed.cleared(clear_answer(cleared)?)
}

fn perform(
    ports: &InstalledPorts,
    effect: Effect,
    stamp: &Admitted,
) -> Result<EffectResult, String> {
    let issued = effect.issue(stamp).expect("within the run's stamp");
    perform_here(ports, issued).map_err(|lost| lost.to_string())
}
