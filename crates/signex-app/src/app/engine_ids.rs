//! The id source the app hands every schematic engine it builds (#2681,
//! ADR-0006): the one its commands mint caller ids from.

use signex_engine::Engine;
use signex_types::object_id::UuidV7Ids;

/// `engine`, drawing the ids of the objects it derives from the app's source.
pub(crate) fn with_app_ids(mut engine: Engine) -> Engine {
    engine.set_id_source(Box::new(UuidV7Ids));
    engine
}
