//! The three primitive kinds the server stores (symbols, footprints, sims)
//! behind one trait, so the routes and the queries are written once.

use serde::Serialize;
use serde::de::DeserializeOwned;
use signex_library::primitive::{Footprint, SimModel, Symbol};
use uuid::Uuid;

/// A primitive kind: its table (also its URL collection) and how a reply
/// names one.
pub trait Primitive: Serialize + DeserializeOwned + Send + Sync + 'static {
    /// Table and URL collection, e.g. `symbols`.
    const TABLE: &'static str;
    /// How one is named in a reply, e.g. `symbol`.
    const KIND: &'static str;

    fn uuid(&self) -> Uuid;

    fn name(&self) -> &str;

    /// Repairs applied to a stored payload when it is read back.
    fn repair_stored(&mut self) {}
}

impl Primitive for Symbol {
    const TABLE: &'static str = "symbols";
    const KIND: &'static str = "symbol";

    fn uuid(&self) -> Uuid {
        self.uuid
    }

    fn name(&self) -> &str {
        &self.name
    }
}

impl Primitive for Footprint {
    const TABLE: &'static str = "footprints";
    const KIND: &'static str = "footprint";

    fn uuid(&self) -> Uuid {
        self.uuid
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn repair_stored(&mut self) {
        self.repair_stored_sketch();
    }
}

impl Primitive for SimModel {
    const TABLE: &'static str = "sims";
    const KIND: &'static str = "sim";

    fn uuid(&self) -> Uuid {
        self.uuid
    }

    fn name(&self) -> &str {
        &self.name
    }
}
