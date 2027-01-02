//! Building a BOM Studio tab's model off the update thread. The update thread
//! gathers what the BOM export gathers (the project's sheets, the library
//! part names, the cached prices, the alternates and the parts the board
//! leaves out, as `bom_lines_answer` does); the roll-up and the model run on
//! the worker port. A tab asks again when its settings change and when the
//! sheets it was built from have changed (`sync_bom_studio`, after every
//! update).

use std::collections::{BTreeSet, HashMap};

use chrono::{DateTime, Utc};
use iced::Task;
use signex_i18n::{ids, t};
use signex_output::ExportContext;
use signex_output::bom::studio::{RowFactsBook, Sourcing, StudioModel, StudioSettings};
use signex_output::bom::{BomGrouping, BomOptions, PriceBook, rollup_with_validation};
use signex_types::project::BomLineAlternates;

use super::export::{refuse_owed, write_owed};
use super::msg::BomStudioMsg;
use super::state::{PartPlace, PriceCache, StudioBuilt};
use crate::app::handlers::menu::export::build_bom_export_scope_for_source;
use crate::app::state::ProjectId;
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{Message, Signex};

impl Signex {
    /// Build the model of `id`'s tab again. The answer comes back as
    /// `BomStudioMsg::Built`; an earlier request still running is superseded.
    pub(crate) fn request_bom_studio_build(&mut self, id: ProjectId) -> Task<Message> {
        request_bom_studio_build(self, id)
    }

    /// What the roll-up reads: the project's sheets as the BOM export reads
    /// them, and the options with the library's names, the cached prices
    /// and the variant. `Err` is the reason in words.
    pub(super) fn gather_bom_inputs(
        &self,
        id: ProjectId,
        variant: Option<String>,
        boards: u32,
    ) -> Result<(ExportContext, BomOptions), String> {
        gather_bom_inputs(self, id, variant, boards)
    }

    /// Ask again for the shown tab when the sheets changed since its last
    /// build; none while a build runs. Runs after every update.
    pub(crate) fn sync_bom_studio(&mut self) -> Task<Message> {
        sync_bom_studio(self)
    }

    /// A build finished: kept when it answers the latest request, and the
    /// files that waited for it are written.
    pub(crate) fn bom_studio_built(
        &mut self,
        id: ProjectId,
        generation: u64,
        result: Result<StudioBuilt, String>,
    ) -> Task<Message> {
        bom_studio_built(self, id, generation, result)
    }
}

fn request_bom_studio_build(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let epoch = app.document_state.sheet_content_epoch;
    let Some(tab) = app.document_view.bom_studio_tabs.get(&id) else {
        return Task::none();
    };
    // A snapshot is read from its file and never built again.
    if tab.snapshot.is_some() {
        return Task::none();
    }
    let (variant, boards, overage, currency) = (
        tab.variant.clone(),
        tab.boards,
        tab.overage,
        tab.currency.clone(),
    );
    let line_overage = tab.line_overage.clone();
    let gathered = app.gather_bom_inputs(id, variant, boards);
    let alternates = app.project_bom_alternates(id);
    let facts = app.approved_row_facts(id);
    let docs = &app.document_state;
    let read = (docs.project_by_id(id))
        .map(|project| WholeRead::of_project(project, ProjectReads::SheetsAndBoards));
    let taken = read.map(|read| docs.project_taken(read));
    let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) else {
        return Task::none();
    };
    tab.build.generation += 1;
    tab.build.epoch = Some(epoch);
    tab.build.alternates_seen = alternates;
    let generation = tab.build.generation;
    let (ctx, opts) = match gathered {
        Ok(inputs) => inputs,
        Err(why) => {
            // Nothing to build: the tab says why.
            not_built(app, id, why);
            return Task::none();
        }
    };
    tab.build.pending = true;
    tab.build.requested = taken;
    let settings = StudioSettings {
        build_quantity: boards,
        overage,
        line_overage,
        currency,
    };
    let newest = BuildExtras {
        newest: newest_price(&app.library),
        facts,
    };
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || build_studio(ctx, opts, settings, newest))
                .await
        },
        move |result| {
            Message::from(BomStudioMsg::Built {
                project_id: id,
                generation,
                result: Box::new(result),
            })
        },
    )
}

fn gather_bom_inputs(
    app: &Signex,
    id: ProjectId,
    variant: Option<String>,
    boards: u32,
) -> Result<(ExportContext, BomOptions), String> {
    let words = |key: signex_i18n::MessageId| t!(app.ui_state.i18n, key).into_string();
    let project = app
        .document_state
        .project_by_id(id)
        .ok_or_else(|| words(ids::BOM_STUDIO_NO_PROJECT_TITLE))?;
    let source = app
        .document_state
        .bom_source(id)
        .ok_or_else(|| words(ids::NOTICE_BOM_NO_SHEET))?;
    let (ctx, issues) = build_bom_export_scope_for_source(&app.document_state, &source)
        .ok_or_else(|| words(ids::NOTICE_BOM_NO_SHEET))?;
    if issues.channel_naming_unreadable {
        return Err(words(ids::DIALOG_SCHEMATIC_DESIGN_UNREADABLE));
    }
    // On the agent channel only the project's own libraries name and
    // price it (#3571).
    let scope = app.project_library_ids(Some(project));
    let opts = BomOptions {
        library_names: app.names_in_scope(scope.as_ref()),
        grouping: BomGrouping::Grouped,
        // The DNP chip counts the parts a variant leaves out.
        include_not_fitted: true,
        active_variant: variant.filter(|name| !signex_types::project::is_base_variant(name)),
        price_book: crate::library::bom_prices::price_book_in(&app.library, scope.as_ref()),
        board_left_out: app.board_left_out_of_bom(&source),
        alternates: app.bom_alternates_of(&source),
        lifecycle_book: crate::library::bom_prices::lifecycle_book_in(&app.library, scope.as_ref()),
        boards,
        ..BomOptions::default()
    };
    Ok((ctx, opts))
}

fn sync_bom_studio(app: &mut Signex) -> Task<Message> {
    let docs = &app.document_state;
    let Some(id) = docs
        .tabs
        .get(docs.active_tab)
        .and_then(|tab| tab.kind.as_bom_studio())
    else {
        return Task::none();
    };
    let epoch = docs.sheet_content_epoch;
    // An undo of the Build qty or an overage: the tab follows the
    // project, and the build running for the old numbers is superseded.
    if app.follow_project_bom_settings(id) {
        return app.request_bom_studio_build(id);
    }
    // An edit or an undo of an alternate or a pick changes the project,
    // not its sheets.
    let alternates = app.project_bom_alternates(id);
    let stale = app
        .document_view
        .bom_studio_tabs
        .get(&id)
        .is_some_and(|tab| {
            let moved = tab
                .build
                .alternates_seen
                .as_ref()
                .is_some_and(|seen| Some(seen) != alternates.as_ref());
            !tab.build.pending && (tab.build.epoch != Some(epoch) || moved)
        });
    if stale {
        app.request_bom_studio_build(id)
    } else {
        Task::none()
    }
}

fn bom_studio_built(
    app: &mut Signex,
    id: ProjectId,
    generation: u64,
    result: Result<StudioBuilt, String>,
) -> Task<Message> {
    let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) else {
        return Task::none();
    };
    if tab.build.generation != generation {
        return Task::none();
    }
    tab.build.pending = false;
    match result {
        Ok(built) => {
            tab.build.error = None;
            tab.build.taken = tab.build.requested.take();
            tab.apply_built(built);
            app.bom_note_stranded(id);
            write_owed(app, id)
        }
        Err(why) => {
            not_built(app, id, why);
            Task::none()
        }
    }
}

/// `id`'s tab has no model for `why`, and the files that waited for one are
/// not written.
fn not_built(app: &mut Signex, id: ProjectId, why: String) {
    let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) else {
        return;
    };
    tab.build.pending = false;
    tab.build.taken = None;
    tab.built = None;
    let owed = std::mem::take(&mut tab.owed_files);
    tab.build.error = Some(why.clone());
    refuse_owed(app, &owed, &why);
}

/// The newest time any open library fetched a price.
fn newest_price(library: &crate::library::LibraryState) -> Option<DateTime<Utc>> {
    library
        .open_libraries
        .iter()
        .flat_map(|open| open.pricing.values())
        .flat_map(|row| row.values())
        .flat_map(|per_sku| per_sku.values())
        .map(|price| price.fetched_at)
        .max()
}

/// What the worker needs besides the roll-up's inputs: when the newest
/// price was fetched, and what the library says of the rows the alternates
/// name.
#[derive(Debug, Default)]
pub(super) struct BuildExtras {
    pub newest: Option<DateTime<Utc>>,
    pub facts: RowFactsBook,
}

impl Signex {
    /// The project's BOM alternates and picks as stored.
    pub(super) fn project_bom_alternates(&self, id: ProjectId) -> Option<Vec<BomLineAlternates>> {
        project_bom_alternates(self, id)
    }

    /// The library's facts about the rows `id`'s alternates may name.
    fn approved_row_facts(&self, id: ProjectId) -> RowFactsBook {
        approved_row_facts(self, id)
    }
}

fn project_bom_alternates(app: &Signex, id: ProjectId) -> Option<Vec<BomLineAlternates>> {
    let project = app.document_state.project_by_id(id)?;
    Some(project.data.bom_alternates.clone())
}

fn approved_row_facts(app: &Signex, id: ProjectId) -> RowFactsBook {
    let Some(project) = app.document_state.project_by_id(id) else {
        return RowFactsBook::new();
    };
    let scope = app.project_library_ids(Some(project));
    crate::library::bom_prices::row_facts_in(&app.library, scope.as_ref())
}

/// The roll-up and the model: runs on the worker port.
pub(super) fn build_studio(
    ctx: ExportContext,
    opts: BomOptions,
    settings: StudioSettings,
    extras: BuildExtras,
) -> StudioBuilt {
    let (table, _) = rollup_with_validation(&ctx, &opts);
    let mut model = StudioModel::build(Some(&table), &opts.price_book, &settings);
    let sourcing = Sourcing::build(
        &table,
        &model,
        &opts.price_book,
        &extras.facts,
        &opts.alternates,
        opts.active_variant.as_deref(),
    );
    model.apply_sourcing(&sourcing);
    StudioBuilt {
        model,
        sourcing,
        places: places_of(&ctx),
        cache: price_cache_of(&opts.price_book, extras.newest),
    }
}

/// Where each designator of the printed sheets sits.
pub(super) fn places_of(ctx: &ExportContext) -> HashMap<String, PartPlace> {
    let mut places = HashMap::new();
    for sheet in &ctx.sheets {
        for symbol in &sheet.schematic.symbols {
            places
                .entry(symbol.reference.clone())
                .or_insert_with(|| PartPlace {
                    sheet: sheet.sheet_name.clone(),
                    path: sheet.path.clone(),
                    symbol: symbol.uuid,
                });
        }
    }
    places
}

/// The currencies and distributors `book` holds, sorted, with the time of
/// the newest price.
pub(super) fn price_cache_of(book: &PriceBook, newest: Option<DateTime<Utc>>) -> PriceCache {
    let quotes = || book.by_row.values().chain(book.by_mpn.values()).flatten();
    let currencies: BTreeSet<String> = quotes()
        .map(|quote| quote.currency.trim().to_uppercase())
        .filter(|code| !code.is_empty())
        .collect();
    let distributors: BTreeSet<String> = quotes()
        .map(|quote| quote.distributor.trim().to_string())
        .filter(|name| !name.is_empty())
        .collect();
    PriceCache {
        currencies: currencies.into_iter().collect(),
        distributors: distributors.into_iter().collect(),
        newest,
    }
}
