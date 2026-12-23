//! Package over a real folder for the tests: the native sink with the
//! layout's project folder bound, under a run's own stamp.

use signex_commands::capability::Capability;
use signex_i18n::Translatable;
use signex_io::{ActorId, Confine, EffectScope, OriginClass};

use super::Layout;
use super::clear_disk::ClearDisk;
use super::disk::LocalDisk;
use super::package::{Packaged, write_package};
use super::package_work::write_bound;
use super::sink_disk::SinkDisk;
use crate::app::core::ports::admission::{Admitted, EffectTarget};
use crate::app::core::ports::effect::{InstalledPorts, Performer};
use crate::app::handlers::menu::export::job_outputs::JobFile;
use crate::app::root_binding::folder_key;
use crate::configure::native::native_ports_holding;

/// Package as the app runs it, for the test that runs the same refusal cases
/// through `signex-batch` (`handlers/menu/export/tests/batch_parity/package.rs`).
pub(crate) fn package_for_parity(
    layout: &Layout,
    files: Vec<JobFile>,
) -> Result<Packaged, Translatable> {
    package_clearing_with(&LocalDisk, layout, files)
}

/// [`package_for_parity`] with Clear on `clear_disk`.
pub(super) fn package_clearing_with(
    clear_disk: &dyn ClearDisk,
    layout: &Layout,
    files: Vec<JobFile>,
) -> Result<Packaged, Translatable> {
    let root = folder_key(&layout.project_dir).expect("a project key");
    let (ports, epoch) = native_ports_holding(root.clone()).expect("the project binds");
    let ports = InstalledPorts::install(ports).expect("every required port");
    let bound = write_bound(layout);
    let confine = Confine::new([root.clone()], [root]).expect("a confine");
    // ast-grep-ignore: no-raw-literal-widget (an actor id, not a widget)
    let actor = ActorId::opaque("package-tests").expect("an actor id");
    let scope = EffectScope::new(OriginClass::Person, actor, confine, epoch);
    let target = EffectTarget::Under(folder_key(&bound).expect("a folder key"));
    let admitted = Admitted::for_effect_tests(scope, Capability::Export, target);
    Performer::within(&ports, admitted, |performer| {
        let disk = SinkDisk::open(performer, &layout.project_dir, &layout.folder, &bound)?;
        write_package(&disk, clear_disk, layout, files)
    })
}
