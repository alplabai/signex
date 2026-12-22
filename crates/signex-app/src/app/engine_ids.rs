//! The one id source of the app (#2681, #3820, ADR-0006): every schematic
//! engine it builds draws its derived ids from it, and every app call site
//! mints its caller ids from it through [`app_ids`]. Swapping the source (a
//! deterministic one for replay or tests) is a change here only.

use signex_engine::Engine;
use signex_types::object_id::{IdSource, UuidV7Ids};
use uuid::Uuid;

/// A handle on the app's id source, for a call that takes an `IdSource`.
pub(crate) struct AppIds(Box<dyn IdSource + Send + Sync>);

impl IdSource for AppIds {
    fn next_id(&mut self) -> Uuid {
        self.0.next_id()
    }
}

/// The app's id source, for the caller ids an app call site mints.
pub(crate) fn app_ids() -> AppIds {
    AppIds(source())
}

/// One fresh caller id from the app's source, for a call site that mints a
/// single object.
pub(crate) fn next_app_id() -> Uuid {
    app_ids().next_id()
}

/// `engine`, drawing the ids of the objects it derives from the app's source.
pub(crate) fn with_app_ids(mut engine: Engine) -> Engine {
    engine.set_id_source(source());
    engine
}

fn source() -> Box<dyn IdSource + Send + Sync> {
    Box::new(UuidV7Ids)
}
