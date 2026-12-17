//! A BOM Studio tab as a [`Snapshot`] and back (`docs/BOM_SNAPSHOT.md`).
//! Pure: no clock and no file. The time taken is passed in; the tab that
//! comes back is the one a `.snxbom` opens as, with no project behind it.
//!
//! The file holds each line's stored pick rule and fixed cell, and the break
//! its offer was priced at; they are read from the tab's sourcing. A line's
//! order quantity and total are worked out again on open from the offer, so
//! they are the ones the table showed.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use chrono::{DateTime, SecondsFormat, Utc};
use signex_output::bom::studio::{
    CellKey, CellQuote, Claims, LinePick, LineSourcing, Offer, Overage, PickRule, Resolution,
    SourcedLine, Sourcing, StudioFilter, StudioIssue, StudioLine, StudioModel, StudioQuery,
    StudioSort, StudioStats,
};
use signex_types::bom_snapshot::{
    ApprovedMpn, Snapshot, SnapshotFilter, SnapshotIssue, SnapshotLayout, SnapshotLine,
    SnapshotMode, SnapshotOffer, SnapshotPickRule, SnapshotProject,
};

use super::approved::{ApprovedBook, approved_in};
use super::column_ids::{column_id, column_of};
use super::money::{price_of_micros, unit_price_micros};
use super::rows::Approved;
use super::state::SnapshotMeta;
use crate::app::bom_tab::state::{BomStudioTab, PriceCache, StudioBuilt};

/// The snapshot of `tab`: every line of its model, with the layout, sort and
/// filter as they are. `None` while the tab has no model.
pub(super) fn snapshot_of(
    tab: &BomStudioTab,
    project: SnapshotProject,
    taken_at: String,
    book: &ApprovedBook,
) -> Option<Snapshot> {
    let built = tab.built.as_ref()?;
    let model = &built.model;
    Some(Snapshot {
        project,
        variant: tab.variant.clone(),
        build_qty: model.build_quantity.max(1),
        overage_basis_points: tab.overage.basis_points(),
        currency: model.currency.clone(),
        taken_at,
        price_cache_at: built.cache.newest.map(rfc3339),
        layout: layout_of(tab),
        lines: model
            .lines
            .iter()
            .map(|line| line_of(line, book, &built.sourcing))
            .collect(),
        unknown: Default::default(),
    })
}

/// `time` as RFC 3339 text in UTC, to the second.
pub(super) fn rfc3339(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// `snapshot` with its project path relative to `folder` (forward slashes)
/// when the project lies under it; else as given.
pub(super) fn with_folder(mut snapshot: Snapshot, folder: &Path) -> Snapshot {
    if let Ok(relative) = Path::new(&snapshot.project.path).strip_prefix(folder) {
        snapshot.project.path = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
    }
    snapshot
}

fn layout_of(tab: &BomStudioTab) -> SnapshotLayout {
    let query = &tab.query;
    SnapshotLayout {
        columns: tab.order.iter().map(column_id).collect(),
        visible: tab
            .order
            .iter()
            .filter(|column| tab.shown.contains(*column))
            .map(column_id)
            .collect(),
        sort_column: column_id(&query.sort.column),
        sort_descending: query.sort.descending,
        filter: match query.filter {
            StudioFilter::All => SnapshotFilter::All,
            StudioFilter::Issues => SnapshotFilter::Issues,
            StudioFilter::NoPrice => SnapshotFilter::NoPrice,
            StudioFilter::Dnp => SnapshotFilter::Dnp,
        },
        text: query.text.clone(),
        mode: SnapshotMode::Chosen,
    }
}

fn line_of(line: &StudioLine, book: &ApprovedBook, sourcing: &Sourcing) -> SnapshotLine {
    SnapshotLine {
        id: line.id.clone(),
        value: line.value.clone(),
        footprint: line.footprint.clone(),
        designators: line.designators.clone(),
        per_board: line.per_board,
        overage_basis_points: line
            .overage_is_override
            .then(|| line.overage.basis_points()),
        approved: approved_in(book, line)
            .into_iter()
            .enumerate()
            .map(|(at, part)| ApprovedMpn {
                mpn: part.mpn,
                preferred: at == 0,
            })
            .collect(),
        pick: pick_rule_of(line, sourcing),
        offer: offer_of(line, sourcing),
        issues: line.issues.iter().filter_map(issue_of).collect(),
        unknown: Default::default(),
    }
}

/// The rule and fixed cell the line stores; the default for a line with no
/// sourcing.
fn pick_rule_of(line: &StudioLine, sourcing: &Sourcing) -> SnapshotPickRule {
    match sourcing
        .line(&line.id)
        .map(|sourced| &sourced.sourcing.rule)
    {
        Some(PickRule::CheapestInStock) => SnapshotPickRule::CheapestInStock,
        Some(PickRule::Fixed(cell)) => SnapshotPickRule::Fixed {
            mpn: cell.mpn.clone(),
            distributor: cell.distributor.clone(),
        },
        Some(PickRule::PreferredFirst) | None => SnapshotPickRule::PreferredFirst,
    }
}

/// The offer a line was priced from, at the break its quote used. A price
/// the file cannot hold (see [`unit_price_micros`]) leaves the offer out.
fn offer_of(line: &StudioLine, sourcing: &Sourcing) -> Option<SnapshotOffer> {
    let break_qty = sourcing
        .pick(&line.id)
        .and_then(|pick| pick.quote.as_ref())
        .map(|quote| quote.break_qty)
        .or(line.buy_qty)
        .unwrap_or(1)
        .max(1);
    let distributor = line.supplier.clone()?;
    let micros = unit_price_micros(line.unit_price?)?;
    Some(SnapshotOffer {
        distributor,
        supplier_pn: line.supplier_pn.clone(),
        unit_price_micros: micros,
        break_qty,
        stock: line.stock,
        age: line.price_age.clone(),
        unknown: Default::default(),
    })
}

/// `Alternate`, `PreferredLifecycle` and `FixedGone` are read off the pick
/// (its stored rule and cell) and the lifecycle again; the file keeps the
/// faults.
fn issue_of(issue: &StudioIssue) -> Option<SnapshotIssue> {
    match issue {
        StudioIssue::NoMpn => Some(SnapshotIssue::NoMpn),
        StudioIssue::NoFootprint => Some(SnapshotIssue::NoFootprint),
        StudioIssue::NoPrice => Some(SnapshotIssue::NoPrice),
        StudioIssue::ShortStock => Some(SnapshotIssue::ShortStock),
        StudioIssue::Alternate | StudioIssue::PreferredLifecycle | StudioIssue::FixedGone => None,
    }
}

fn issue_in(issue: SnapshotIssue) -> StudioIssue {
    match issue {
        SnapshotIssue::NoMpn => StudioIssue::NoMpn,
        SnapshotIssue::NoFootprint => StudioIssue::NoFootprint,
        SnapshotIssue::NoPrice => StudioIssue::NoPrice,
        SnapshotIssue::ShortStock => StudioIssue::ShortStock,
    }
}

/// The tab a `.snxbom` read from `file` opens as: its model built from the
/// file's lines, its layout, sort and filter put back, marked a snapshot.
pub(super) fn tab_of(snapshot: &Snapshot, file: PathBuf) -> BomStudioTab {
    let boards = snapshot.build_qty.max(1);
    let overage = Overage::from_basis_points(snapshot.overage_basis_points);
    let mut tab = BomStudioTab::seeded(snapshot.variant.clone(), boards, overage);
    tab.currency = snapshot.currency.clone();
    let lines: Vec<StudioLine> = snapshot
        .lines
        .iter()
        .enumerate()
        .map(|(at, line)| studio_line(line, at + 1, boards, overage))
        .collect();
    let total: f64 = lines.iter().filter_map(|line| line.line_total).sum();
    let stats = StudioStats {
        lines: Some(lines.len()),
        parts: Some(lines.iter().map(|line| line.per_board).sum()),
        per_board: Some(total / f64::from(boards)),
        total: Some(total),
    };
    let cache = PriceCache {
        currencies: snapshot
            .currency
            .iter()
            .map(|code| code.trim().to_uppercase())
            .collect(),
        distributors: snapshot
            .lines
            .iter()
            .filter_map(|line| line.offer.as_ref())
            .map(|offer| offer.distributor.trim().to_string())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
        newest: snapshot
            .price_cache_at
            .as_deref()
            .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
            .map(|time| time.with_timezone(&Utc)),
    };
    let built_lines = lines.clone();
    tab.apply_built(StudioBuilt {
        model: StudioModel {
            lines,
            currency: snapshot.currency.clone(),
            build_quantity: boards,
            stats,
        },
        sourcing: sourcing_of(snapshot, &built_lines),
        places: HashMap::new(),
        cache,
    });
    restore_layout(&mut tab, &snapshot.layout);
    tab.snapshot = Some(SnapshotMeta {
        file,
        taken_at: snapshot.taken_at.clone(),
        project: snapshot.project.name.clone(),
        approved: snapshot
            .lines
            .iter()
            .map(|line| {
                let parts = line
                    .approved
                    .iter()
                    .map(|part| Approved {
                        mpn: part.mpn.clone(),
                        manufacturer: None,
                    })
                    .collect();
                (line.id.clone(), parts)
            })
            .collect(),
    });
    tab
}

/// What the offer of a snapshot line costs at `need`.
fn quote_of(line: &SnapshotLine, need: u32) -> Option<CellQuote> {
    line.offer.as_ref().and_then(|offer| {
        let offer = Offer {
            distributor: offer.distributor.clone(),
            stock: offer.stock,
            breaks: vec![(offer.break_qty, price_of_micros(offer.unit_price_micros))],
            moq: None,
            multiple: 1,
            supplier_pn: offer.supplier_pn.clone(),
            age: offer.age.clone().unwrap_or_default(),
        };
        CellQuote::at(&offer, need)
    })
}

/// The sourcing of a snapshot tab: each line's stored rule and the quote the
/// file holds. The approved parts and their offers are not re-read, so no
/// pick is worked out again; the picks are the file's.
fn sourcing_of(snapshot: &Snapshot, lines: &[StudioLine]) -> Sourcing {
    let mut sourced = Vec::new();
    let mut picks = Vec::new();
    for (stored, line) in snapshot.lines.iter().zip(lines) {
        let rule = match &stored.pick {
            SnapshotPickRule::PreferredFirst => PickRule::PreferredFirst,
            SnapshotPickRule::CheapestInStock => PickRule::CheapestInStock,
            SnapshotPickRule::Fixed { mpn, distributor } => PickRule::Fixed(CellKey {
                mpn: mpn.clone(),
                distributor: distributor.clone(),
            }),
        };
        sourced.push(SourcedLine {
            sourcing: LineSourcing {
                id: line.id.clone(),
                need: line.need,
                parts: Vec::new(),
                lifecycle: None,
                rule,
            },
            facts: Vec::new(),
            stored_key: None,
            override_variants: Vec::new(),
        });
        picks.push(LinePick {
            id: line.id.clone(),
            cell: None,
            quote: quote_of(stored, line.need),
            stock: line.stock,
            supplier_pn: line.supplier_pn.clone(),
            age: line.price_age.clone(),
            alternate: false,
            short: false,
            preferred_worn: false,
            has_offers: stored.offer.is_some(),
            fixed_gone: false,
        });
    }
    Sourcing {
        lines: sourced,
        resolution: Resolution {
            picks,
            claims: Claims::default(),
        },
        currency: snapshot.currency.clone(),
    }
}

fn studio_line(line: &SnapshotLine, index: usize, boards: u32, project: Overage) -> StudioLine {
    let own = line.overage_basis_points.map(Overage::from_basis_points);
    let overage = own.unwrap_or(project);
    let need = overage.need(line.per_board, boards);
    let quote = quote_of(line, need);
    let offer = line.offer.as_ref();
    let preferred = line
        .approved
        .iter()
        .find(|part| part.preferred)
        .or_else(|| line.approved.first());
    StudioLine {
        index,
        id: line.id.clone(),
        value: line.value.clone(),
        designators: line.designators.clone(),
        per_board: line.per_board,
        footprint: line.footprint.clone(),
        mpn: preferred.map(|part| part.mpn.clone()),
        alternates: line.approved.len().saturating_sub(1),
        manufacturer: None,
        description: String::new(),
        supplier: offer.map(|offer| offer.distributor.clone()),
        supplier_pn: offer.and_then(|offer| offer.supplier_pn.clone()),
        unit_price: quote.as_ref().map(|quote| quote.unit_price),
        line_total: quote.as_ref().map(|quote| quote.extended),
        buy_qty: quote.as_ref().map(|quote| quote.order_qty),
        stock: offer.and_then(|offer| offer.stock),
        price_age: offer.and_then(|offer| offer.age.clone()),
        dnp: line.per_board == 0,
        base_need: line.per_board.saturating_mul(boards),
        overage,
        overage_is_override: own.is_some(),
        need,
        issues: line.issues.iter().copied().map(issue_in).collect(),
    }
}

/// Put the file's column order, shown columns, sort, filter and search back
/// on `tab`. A column this build does not know is skipped; one the tab does
/// not list (a supplier with no offer) too.
fn restore_layout(tab: &mut BomStudioTab, layout: &SnapshotLayout) {
    let listed = tab.order.clone();
    let mut order: Vec<_> = layout
        .columns
        .iter()
        .filter_map(|id| column_of(id))
        .filter(|column| listed.contains(column))
        .collect();
    if !order.is_empty() {
        let missing: Vec<_> = listed
            .iter()
            .filter(|column| !order.contains(*column))
            .cloned()
            .collect();
        order.extend(missing);
        tab.order = order;
        tab.shown = layout
            .visible
            .iter()
            .filter_map(|id| column_of(id))
            .filter(|column| listed.contains(column))
            .collect();
    }
    let default = StudioQuery::default();
    tab.query = StudioQuery {
        filter: match layout.filter {
            SnapshotFilter::All => StudioFilter::All,
            SnapshotFilter::Issues => StudioFilter::Issues,
            SnapshotFilter::NoPrice => StudioFilter::NoPrice,
            SnapshotFilter::Dnp => StudioFilter::Dnp,
        },
        text: layout.text.clone(),
        sort: StudioSort {
            column: column_of(&layout.sort_column).unwrap_or(default.sort.column),
            descending: layout.sort_descending,
        },
    };
}
