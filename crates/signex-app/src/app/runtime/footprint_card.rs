//! The Properties FOOTPRINT card of the selected placed part: resolve its
//! footprint, read it off the UI thread, and show the result in every
//! panel context that waits for it.

use super::super::*;
use crate::library::LibraryMessage;
use crate::library::access::asker_of;
use crate::panels::{FootprintCardFacts, FootprintCardKey, FootprintCardStatus, FootprintCardView};
use signex_library::primitive::PrimitiveRef;
use std::sync::Arc;

impl Signex {
    /// The card of the single selected placed part, from the cache. A
    /// library footprint not read at the current library version is queued
    /// for [`Self::start_footprint_card_reads`]. `None` when the selection
    /// is not one placed part or the part holds no footprint.
    pub(crate) fn resolve_footprint_card(&mut self) -> Option<FootprintCardView> {
        resolve_footprint_card(self)
    }

    /// The name the part shows and the library footprint behind it. A name
    /// typed over the bound footprint is not that footprint, so it gets no
    /// library footprint. `None` when the part has no footprint at all.
    fn footprint_card_target(
        &self,
        symbol: &signex_types::schematic::Symbol,
    ) -> Option<(String, Option<PrimitiveRef>)> {
        footprint_card_target(self, symbol)
    }

    /// After an update: re-resolve a card resolved at an older library
    /// version (a footprint was saved, a library opened), then start the
    /// queued reads.
    pub(crate) fn refresh_footprint_card(&mut self) -> Task<Message> {
        refresh_footprint_card(self)
    }

    /// Read every queued footprint on a worker.
    fn start_footprint_card_reads(&mut self) -> Task<Message> {
        start_footprint_card_reads(self)
    }

    /// A footprint read finished: cache it and show it in every panel
    /// context (main and undocked windows) whose card waits for it.
    pub(crate) fn finish_footprint_card_load(
        &mut self,
        key: FootprintCardKey,
        result: Result<Arc<FootprintCardFacts>, String>,
    ) {
        finish_footprint_card_load(self, key, result)
    }
}

fn resolve_footprint_card(app: &mut Signex) -> Option<FootprintCardView> {
    let ctx = &app.document_view.panel_ctx;
    if ctx.selected_kind != Some(signex_types::schematic::SelectedKind::Symbol) {
        return None;
    }
    let uuid = ctx.selected_uuid?;
    let path = app.document_state.active_path.as_ref()?;
    let engine = app.document_state.engines.get(path)?;
    let symbol = engine.document().symbols.iter().find(|s| s.uuid == uuid)?;
    let (name, reference) = app.footprint_card_target(symbol)?;
    let version = app.library.data_version;
    let key = reference.map(|footprint| FootprintCardKey { footprint, version });
    let status = match key {
        Some(key) => app.library.properties_footprints.status(key),
        None => FootprintCardStatus::Unlinked,
    };
    Some(FootprintCardView {
        name,
        key,
        version,
        status,
    })
}

fn footprint_card_target(
    app: &Signex,
    symbol: &signex_types::schematic::Symbol,
) -> Option<(String, Option<PrimitiveRef>)> {
    let held = symbol.footprint.trim();
    let mut reference = app.bound_footprint_of(symbol);
    let listed = reference.and_then(|r| app.library.footprint_name(&r));
    if reference.is_some_and(|r| app.footprint_typed_over(symbol, &r)) {
        reference = None;
    }
    let name = if held.is_empty() {
        listed?
    } else {
        held.to_string()
    };
    Some((name, reference))
}

fn refresh_footprint_card(app: &mut Signex) -> Task<Message> {
    let version = app.library.data_version;
    let is_stale = |ctx: &crate::panels::PanelContext| {
        ctx.footprint_card
            .as_ref()
            .is_some_and(|card| card.version != version)
    };
    if is_stale(&app.document_view.panel_ctx) {
        app.document_view.panel_ctx.footprint_card = app.resolve_footprint_card();
    }
    // An undocked window keeps its own card; re-resolve it against its
    // own selection. Inside a window's swap the main slot is that window.
    if app.interaction_state.acting_window.is_none() {
        let stale: Vec<iced::window::Id> = app
            .document_view
            .window_panel_ctx
            .iter()
            .filter(|(window, ctx)| is_stale(ctx) && app.is_document_window(**window))
            .map(|(window, _)| *window)
            .collect();
        for window in stale {
            drop(app.run_in_window(window, true, |app| {
                app.document_view.panel_ctx.footprint_card = app.resolve_footprint_card();
                Task::none()
            }));
        }
    }
    app.start_footprint_card_reads()
}

fn start_footprint_card_reads(app: &mut Signex) -> Task<Message> {
    let keys = app.library.properties_footprints.take_queued();
    let mut reads = Vec::with_capacity(keys.len());
    for key in keys {
        let Some(adapter) = app
            .library
            .mounts
            .access(key.footprint.library_id, &asker_of(app))
        else {
            app.finish_footprint_card_load(key, Err("its library is not open".to_string()));
            continue;
        };
        // Behind every write of this library started so far, so the read
        // never sees a file half-way through a rewrite (#893).
        let root = app
            .library
            .open_libraries
            .iter()
            .find(|lib| lib.library_id == key.footprint.library_id)
            .map(|lib| lib.root.clone());
        let turn = root.map(|root| app.library.writes.read_turn(&root));
        reads.push(Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || {
                    if let Some(turn) = turn {
                        turn.wait();
                    }
                    adapter
                        .get_footprint(key.footprint.uuid)
                        .map(|footprint| Arc::new(FootprintCardFacts::of(&footprint)))
                        .map_err(|e| e.to_string())
                })
                .await
                .unwrap_or_else(|e| Err(format!("footprint worker failed: {e}")))
            },
            move |result| {
                Message::Library(LibraryMessage::PropertiesFootprintCardLoaded { key, result })
            },
        ));
    }
    Task::batch(reads)
}

fn finish_footprint_card_load(
    app: &mut Signex,
    key: FootprintCardKey,
    result: Result<Arc<FootprintCardFacts>, String>,
) {
    if let Err(why) = &result {
        crate::diagnostics::log_warning(format!(
            "Could not read footprint {} for the Properties panel: {why}.",
            key.footprint.uuid
        ));
    }
    let Some(status) = app.library.properties_footprints.finish(key, result) else {
        return;
    };
    let contexts = std::iter::once(&mut app.document_view.panel_ctx)
        .chain(app.document_view.window_panel_ctx.values_mut());
    for ctx in contexts {
        if let Some(card) = ctx.footprint_card.as_mut()
            && card.key == Some(key)
        {
            card.status = status.clone();
        }
    }
}
