//! What the Snippets panel draws, built in `update` from its state: one
//! group per scope with its count, the cards the search keeps, and the
//! hovered and dragged card. The Reuse Block picker (#3512) draws the same
//! listing through [`build_for_picker`].

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_types::reuse::ReuseScope;
use signex_types::reuse::summary::SnippetSummary;

use super::SnippetsPanelState;
use crate::project_thumbnail::Thumbnail;

/// Where the listing stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SnippetsStatus {
    /// The first listing is being read.
    #[default]
    Reading,
    Ready,
}

/// The panel's view.
#[derive(Debug, Clone, Default)]
pub struct SnippetsView {
    pub status: SnippetsStatus,
    pub query: String,
    /// Every snippet listed, before the search.
    pub total: usize,
    /// Whether the project's folder, and the user library's, list a snippet
    /// (before the search): the foot names these sources.
    pub has_project: bool,
    pub has_library: bool,
    /// The groups with a snippet the search keeps, project first.
    pub groups: Vec<SnippetGroup>,
}

/// One scope's snippets.
#[derive(Debug, Clone, PartialEq)]
pub struct SnippetGroup {
    pub scope: ReuseScope,
    /// The cards the search keeps.
    pub count: usize,
    pub folded: bool,
    pub cards: Vec<SnippetCard>,
}

/// One snippet's card.
#[derive(Debug, Clone, PartialEq)]
pub struct SnippetCard {
    pub name: String,
    pub file: PathBuf,
    /// The file under its scope's folder, `/`-separated.
    pub relative: String,
    pub summary: Arc<Result<SnippetSummary, String>>,
    /// The line art its thumbnail draws; `None` for an unreadable file.
    pub art: Option<Arc<Thumbnail>>,
    pub hovered: bool,
    pub dragged: bool,
}

/// The view of `state`.
pub(super) fn build(state: &SnippetsPanelState) -> SnippetsView {
    let dragged = state
        .drag
        .as_ref()
        .filter(|drag| drag.started)
        .map(|drag| drag.file.as_path());
    let look = CardsLook {
        query: &state.query,
        folded: &state.folded,
        hovered: state.hovered.as_deref(),
        dragged,
    };
    build_with(state, &look)
}

/// The Reuse Block picker's list (#3512): the same listing, searched by the
/// picker's own `query`; no group is folded and no card hovered or dragged.
pub(super) fn build_for_picker(state: &SnippetsPanelState, query: &str) -> SnippetsView {
    let unfolded = BTreeSet::new();
    let look = CardsLook {
        query,
        folded: &unfolded,
        hovered: None,
        dragged: None,
    };
    build_with(state, &look)
}

/// What a view of the listing searches by and marks.
struct CardsLook<'a> {
    query: &'a str,
    folded: &'a BTreeSet<ReuseScope>,
    hovered: Option<&'a Path>,
    dragged: Option<&'a Path>,
}

/// The listing of `state` as `look` searches and marks it.
fn build_with(state: &SnippetsPanelState, look: &CardsLook<'_>) -> SnippetsView {
    let Some(listing) = state.listing.as_ref() else {
        return SnippetsView {
            query: look.query.to_string(),
            ..SnippetsView::default()
        };
    };
    let needle = look.query.trim().to_lowercase();
    let dragged = look.dragged;
    let scope_listed = |scope| listing.snippets.iter().any(|s| s.entry.scope == scope);
    let mut groups: Vec<SnippetGroup> = Vec::new();
    for listed in &listing.snippets {
        if !needle.is_empty() && !listed.entry.name.to_lowercase().contains(&needle) {
            continue;
        }
        let scope = listed.entry.scope;
        if groups.last().is_none_or(|group| group.scope != scope) {
            groups.push(SnippetGroup {
                scope,
                count: 0,
                folded: look.folded.contains(&scope),
                cards: Vec::new(),
            });
        }
        let Some(group) = groups.last_mut() else {
            continue;
        };
        let file = &listed.entry.file;
        group.count += 1;
        group.cards.push(SnippetCard {
            name: listed.entry.name.clone(),
            file: file.clone(),
            relative: relative(file, &listed.root),
            summary: Arc::clone(&listed.summary),
            art: listed.art.clone(),
            hovered: look.hovered == Some(file.as_path()),
            dragged: dragged == Some(file.as_path()),
        });
    }
    SnippetsView {
        status: SnippetsStatus::Ready,
        query: look.query.to_string(),
        total: listing.snippets.len(),
        has_project: scope_listed(ReuseScope::Project),
        has_library: scope_listed(ReuseScope::Library),
        groups,
    }
}

/// `file` under `root`, `/`-separated; the file name alone when it is not
/// under it.
fn relative(file: &std::path::Path, root: &std::path::Path) -> String {
    match file.strip_prefix(root) {
        Ok(rest) => rest
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
    }
}
