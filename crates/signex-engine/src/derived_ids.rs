//! Where the ids of objects the engine derives come from (#2429, ADR-0006).
//!
//! A junction dot, a rubber-band wire, an automatic sheet entry or a pin uuid
//! a part swap splits off is made by the engine, not named by the caller's
//! command, yet the engine mints no ids: it draws them from the host's
//! [`IdSource`]. The production v7 source stands in until a host sets one
//! ([`crate::Engine::set_id_source`]); a test sets a deterministic one.

use signex_types::object_id::{IdSource, UuidV7Ids};
use uuid::Uuid;

/// The id source of an engine's derived objects.
pub(crate) struct DerivedIds {
    ids: Box<dyn IdSource + Send + Sync>,
    /// Ids drawn while a batch runs, for its id index; `None` outside one.
    drawn: Option<Vec<Uuid>>,
    /// Whether the host set `ids`, not the stand-in.
    from_host: bool,
}

impl DerivedIds {
    pub(crate) fn new(ids: Box<dyn IdSource + Send + Sync>) -> Self {
        Self {
            ids,
            drawn: None,
            from_host: true,
        }
    }

    /// Whether the host set the source.
    pub(crate) fn is_from_host(&self) -> bool {
        self.from_host
    }

    /// The source to draw the next ids from.
    pub(crate) fn source(&mut self) -> &mut dyn IdSource {
        self
    }

    /// Start (`true`) or stop noting the ids drawn; returns whether it was on.
    pub(crate) fn note_drawn(&mut self, on: bool) -> bool {
        let was = self.drawn.is_some();
        self.drawn = on.then(Vec::new);
        was
    }

    /// The ids drawn since the last call while noting is on.
    pub(crate) fn take_drawn(&mut self) -> Vec<Uuid> {
        self.drawn.as_mut().map(std::mem::take).unwrap_or_default()
    }
}

impl IdSource for DerivedIds {
    fn next_id(&mut self) -> Uuid {
        let id = self.ids.next_id();
        if let Some(drawn) = &mut self.drawn {
            drawn.push(id);
        }
        id
    }
}

impl DerivedIds {
    /// The source an engine draws from until the host sets its own; on the
    /// engine id allowlist (`scripts/engine-ids-allowlist.txt`), with one
    /// caller. No `Default`, so a second engine constructor cannot take it
    /// unseen by `scripts/check_engine_ids.sh` (#2681).
    pub(crate) fn v7_stand_in() -> Self {
        Self {
            ids: Box::new(UuidV7Ids),
            drawn: None,
            from_host: false,
        }
    }
}

impl std::fmt::Debug for DerivedIds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DerivedIds")
    }
}
