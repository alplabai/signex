//! Command palette — fuzzy-search peek that fronts the chrome strip.
//!
//! VS Code-style Ctrl+Shift+P entry. Three sources feed one flat catalog:
//!
//! 1. **Commands** — every registry command the bridge can resolve
//!    (#366), plus every panel open. Rows carry the command id, not a
//!    `Message`, and show the binding the active keymap profile gives
//!    them (#374).
//! 2. **Symbols** — placed designators in the active project (zoom-to).
//! 3. **Files** — sheets/PCB/libraries in every loaded project (open).
//! 4. **Rules** — the active project's written design rules (open the
//!    Rules tab on the rule).
//!
//! Result list is capped at [`MAX_RESULTS`]; a "More results" footer
//! shows when more match. Sublime-text-style non-contiguous scoring with
//! word-boundary bonuses, contiguous-run bonuses, and a length penalty.

use std::path::PathBuf;
use std::sync::LazyLock;

use iced::widget::Id;
use signex_i18n::I18n;

use crate::command::catalog::CatalogTextExt;
use crate::keymap::AppCommandId;
use crate::panels::{ALL_PANELS, PanelKind};

/// Stable widget id for the chrome-strip palette `text_input`. Used by
/// the keyboard shortcut handler to drive
/// `iced::widget::operation::focus`.
pub static COMMAND_PALETTE_INPUT_ID: LazyLock<Id> =
    LazyLock::new(|| Id::new("signex.command_palette"));

/// Widget id of the text input an undocked window's palette carries (the
/// chrome-strip one belongs to the main window).
pub static COMMAND_PALETTE_WINDOW_INPUT_ID: LazyLock<Id> =
    LazyLock::new(|| Id::new("signex.command_palette.window"));

/// Cap on rows rendered in the dropdown. Beyond this the user sees a
/// "More results — refine query" footer; matches VS Code's behaviour.
pub const MAX_RESULTS: usize = 10;

#[derive(Debug, Clone, Default)]
pub struct CommandPaletteState {
    /// Dropdown open flag. The text_input is the title-bar search field, or,
    /// on a window too narrow for the field, a row at the top of the card;
    /// this gates whether the result list shows. Open implies the input is
    /// also focused.
    pub open: bool,
    /// Live query text — echoed on every text_input change.
    pub query: String,
    /// Highlighted row in the result list (0-based, clamped to results
    /// at render time).
    pub selected_index: usize,
    /// The top [`MAX_RESULTS`] ranked entries for `query`, refreshed in
    /// `update` when the palette opens or the query changes, so `view` only
    /// reads them instead of rebuilding and re-ranking the catalog per frame.
    pub results: Vec<CommandEntry>,
    /// How many catalog entries matched `query` (before the cap).
    pub total_matches: usize,
    /// [`catalog_stamp`] when `results` was last built; a different stamp
    /// means the symbols or files behind the rows changed under the open
    /// palette.
    pub catalog_stamp: u64,
    /// Project-wide designators and sheets, built off-thread (#1268).
    pub index: Option<std::sync::Arc<super::palette_index::ProjectSearchIndex>>,
    /// Bumped per index request; an older answer is dropped.
    pub index_generation: u64,
    /// The stamp an in-flight index build is for.
    pub index_building: Option<u64>,
    /// The undocked window the palette was opened from (`None`: the main
    /// window). Its rows are offered by that window's context and a command
    /// picked runs through that window's path (#2037).
    pub window: Option<iced::window::Id>,
    /// How many times a request cloned the open documents (test probe).
    #[cfg(test)]
    pub index_snapshots_taken: u32,
}

/// Hash of the live inputs [`build_catalog`] reads that change while the
/// palette is open: the placed symbols, each project's file list, and the
/// active editor kind / enablement facts that filter the command rows.
pub fn catalog_stamp(app: &super::Signex) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let window = app.ui_state.command_palette.window;
    window.hash(&mut h);
    // The rows are worded in the message language.
    app.ui_state.i18n.locale().hash(&mut h);
    app.palette_panel_ctx().placed_symbols.hash(&mut h);
    // #1070 — which commands the command rows offer follows the active
    // editor kind and the enablement facts, so a tab switch rebuilds.
    app.shortcut_contexts(window).hash(&mut h);
    app.command_context(window).hash(&mut h);
    for project in &app.document_state.projects {
        let d = &project.data;
        (&d.dir, &d.name, &d.schematic_root, &d.pcb_file).hash(&mut h);
        for sheet in &d.sheets {
            sheet.filename.hash(&mut h);
        }
        for lib in &d.libraries {
            lib.path.hash(&mut h);
        }
    }
    // The RULES rows follow the rule text of the project they list.
    app.rules_project_for(None)
        .and_then(|id| app.rules_text_of(id))
        .map(|(text, _)| text)
        .hash(&mut h);
    // #1268 — the project-wide rows follow the index: its stamp, and whether
    // it is still the current one.
    let current = super::palette_index::index_stamp(&app.document_state);
    app.ui_state
        .command_palette
        .index
        .as_ref()
        .map(|index| (index.stamp, index.stamp == current))
        .hash(&mut h);
    h.finish()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandSource {
    Command,
    Symbol,
    Net,
    Sheet,
    File,
    /// A written design rule of the active project (mockup row 9).
    Rule,
}

impl CommandSource {
    /// Position of the source's group in the Graphite palette.
    pub fn group_rank(self) -> u8 {
        match self {
            Self::Command => 0,
            Self::Symbol => 1,
            Self::Net => 2,
            Self::Sheet => 3,
            Self::File => 4,
            Self::Rule => 5,
        }
    }

    /// Header of the source's group in the Graphite palette.
    pub fn group_title(self) -> signex_i18n::MessageId {
        use signex_i18n::ids;
        match self {
            Self::Command => ids::OVERLAY_PALETTE_GROUP_COMMANDS,
            Self::Symbol => ids::OVERLAY_PALETTE_GROUP_COMPONENTS,
            Self::Net => ids::OVERLAY_PALETTE_GROUP_NETS,
            Self::Sheet => ids::OVERLAY_PALETTE_GROUP_SHEETS,
            Self::File => ids::OVERLAY_PALETTE_GROUP_FILES,
            Self::Rule => ids::OVERLAY_PALETTE_GROUP_RULES,
        }
    }
}

/// Order ranked `(entry, score)` rows group by group. The Graphite palette
/// draws group headers, so the flat order that `selected_index` and the
/// arrow keys walk must be the order drawn.
///
/// With a typed query (`by_relevance`) the group holding the best-scoring
/// row comes first, ties broken by [`CommandSource::group_rank`]; with an
/// empty query the groups keep the fixed `group_rank` order. The sort is
/// stable, so rows inside a group keep their rank order.
pub fn group_for_display(rows: &mut [(CommandEntry, i32)], by_relevance: bool) {
    let mut best: Vec<(CommandSource, i32)> = Vec::new();
    for (entry, score) in rows.iter() {
        match best.iter_mut().find(|(source, _)| *source == entry.source) {
            Some((_, top)) => *top = (*top).max(*score),
            None => best.push((entry.source, *score)),
        }
    }
    let group_best = |source: CommandSource| -> i32 {
        if !by_relevance {
            return 0;
        }
        best.iter()
            .find(|(s, _)| *s == source)
            .map_or(i32::MIN, |(_, top)| *top)
    };
    rows.sort_by_key(|(entry, _)| {
        (
            std::cmp::Reverse(group_best(entry.source)),
            entry.source.group_rank(),
        )
    });
}

#[derive(Debug, Clone)]
pub struct CommandEntry {
    pub source: CommandSource,
    pub label: String,
    /// A component's value, drawn after its designator in the label cell.
    /// Empty on every other row.
    pub value: String,
    /// The row's context, right-aligned (sheet, terminal count, project); a
    /// command's is its binding. Empty when not applicable.
    pub detail: String,
    pub action: CommandAction,
}

#[derive(Debug, Clone)]
pub enum CommandAction {
    /// A registry command, named by its stable id (#366). The palette
    /// does not know which `Message` this becomes — that is the point of
    /// the registry, and the dispatcher resolves it through the same
    /// bridge the keyboard uses.
    Command(AppCommandId),
    Panel(PanelKind),
    OpenFile(PathBuf),
    /// Focus a placed symbol on the canvas by reference designator.
    /// Resolution to world coords happens in the dispatcher because
    /// only it has the engine reference.
    FocusSymbol {
        reference: String,
    },
    /// Open `path` at `placement` and, when `select` names an item that is
    /// still there, centre on where it is NOW and select it. The "search
    /// everywhere" rows (#1268): a designator on any sheet, a net's terminal,
    /// a sheet. Read-only navigation: nothing in any document changes.
    Reveal {
        path: PathBuf,
        placement: Option<signex_types::schematic::InstancePath>,
        select: Option<signex_types::schematic::SelectedItem>,
    },
    /// Open `project`'s Rules tab on `domain` with written rule `rule`
    /// selected, as the DRC panel's Rule link does.
    OpenRule {
        project: super::state::ProjectId,
        domain: signex_drc_dsl::table::catalog::Domain,
        rule: String,
    },
}

/// Build the full catalog from the live app state. Cheap: O(menu) +
/// O(panels) + O(placed symbols across active project) +
/// O(sheets across all projects). Called once per query keystroke; the
/// catalog is filtered/scored downstream.
pub fn build_catalog(app: &super::Signex) -> Vec<CommandEntry> {
    let mut out = Vec::with_capacity(256);

    // 1. Commands — straight from the registry (#366).
    //
    // Was a hand-kept 48-row `(label, MenuMessage)` table that named no
    // command ids at all, so a command added to the catalog never
    // appeared here and nothing failed. Now the catalog is the source,
    // which is the epic's founding principle: menus, keybindings and the
    // palette are consumers of one table.
    //
    // Filtered to ids the bridge can actually resolve. 71 catalog ids
    // have no dispatch arm yet (see `app::command::bridge`), and a
    // palette row that silently does nothing is worse than no row.
    let window = app.ui_state.command_palette.window;
    let contexts = app.shortcut_contexts(window);
    let command_ctx = app.command_context(window);
    let gate = crate::app::command::CommandGate::of(app, &command_ctx);
    // The rows are those the app installed. An extension's command has no
    // arm in the bridge; it is listed below, under its extension's name.
    for metadata in app.commands.catalog().rows() {
        let Ok(command) = AppCommandId::new(metadata.id) else {
            continue;
        };
        // Through `bridge::` rather than the `command::core_to_message`
        // re-export: #367 (PR #504) narrows that re-export to private, and
        // the two changes merge cleanly but would not compile together.
        // The module path holds either way.
        // `is_dispatchable`, not `core_to_message` (#619): this asks
        // whether the row would do anything. Resolving through the
        // dispatch entry point made building the palette report every
        // unmapped id to the user, once per rebuild.
        if !crate::app::command::bridge::is_dispatchable(&command) {
            continue;
        }
        // #1070 — only commands that can act where the user is: the
        // editor context named by the command's catalog metadata must be
        // live, and the same predicate
        // that greys the menu row must say yes. Global commands carry no
        // editor context and stay. An edit the ERC dialog would send to a
        // sheet a full-window surface hides is left out too (#3175).
        if !crate::command::catalog::offered_in(metadata, &contexts)
            || !gate.allows(&command)
            || app.surface_refusal(&command, window).is_some()
        {
            continue;
        }
        out.push(CommandEntry {
            source: CommandSource::Command,
            // The descriptive `label`, not `menu_label`: the palette is
            // the surface where the full phrasing helps ("Place wire",
            // not "Wire"). That split is exactly why #281 added the
            // second field.
            label: metadata.label_in(&app.ui_state.i18n),
            value: String::new(),
            // #374 — the binding from the ACTIVE profile, not the
            // catalog's suggested `keybind`, because a profile always
            // overrides the default.
            detail: app
                .ui_state
                .active_keymap
                .shortcut_label(&command)
                .unwrap_or_default(),
            action: CommandAction::Command(command),
        });
    }

    // 1a. The installed extensions' commands (#2495), named with their
    //     extension, run by id like a built-in row.
    for command in app.extensions().commands() {
        let Ok(id) = AppCommandId::new(command.metadata().id) else {
            continue;
        };
        let Some(label) = app
            .ui_state
            .extension_commands
            .label_in(&app.ui_state.i18n, &id)
        else {
            continue;
        };
        out.push(CommandEntry {
            source: CommandSource::Command,
            label,
            value: String::new(),
            detail: app
                .ui_state
                .active_keymap
                .shortcut_label(&id)
                .unwrap_or_default(),
            action: CommandAction::Command(id),
        });
    }

    // 1b. Commands — panel opens, the installed extensions' panels last.
    let extension_panels = app.extensions().panels();
    let panels = ALL_PANELS
        .iter()
        .copied()
        .chain(extension_panels.into_iter().map(PanelKind::Extension));
    for panel in panels {
        out.push(CommandEntry {
            source: CommandSource::Command,
            label: app.ui_state.i18n.message_plain(
                signex_i18n::shortcut_ids::PALETTE_OPEN_PANEL,
                &[(
                    "panel",
                    app.ui_state.i18n.message_plain(panel.message(), &[]).into(),
                )],
            ),
            value: String::new(),
            detail: String::new(),
            action: CommandAction::Panel(panel),
        });
    }

    // 2. Symbols — designators. With the project index: every placement of
    //    every sheet of the active project, closed sheets included (#1268).
    //    Before it arrives: the active sheet's symbols.
    let project_dir = app
        .document_state
        .active_document_project()
        .map(|p| p.dir().to_path_buf());
    let shown = |path: &std::path::Path| -> String {
        project_dir
            .as_deref()
            .and_then(|dir| path.strip_prefix(dir).ok())
            .unwrap_or(path)
            .display()
            .to_string()
    };
    // An index of another project, or of documents that have since changed,
    // is not shown: the active sheet's own rows stand in until a fresh one
    // arrives.
    let current = super::palette_index::index_stamp(&app.document_state);
    let index = app
        .ui_state
        .command_palette
        .index
        .as_deref()
        .filter(|index| index.stamp == current);
    if let Some(index) = index {
        for d in &index.designators {
            let mut detail = vec![shown(&d.path)];
            if let Some(label) = &d.placement_label {
                detail.push(label.clone());
            }
            out.push(CommandEntry {
                source: CommandSource::Symbol,
                label: d.designator.clone(),
                value: d.value.clone(),
                detail: detail.join(" · "),
                action: CommandAction::Reveal {
                    path: d.path.clone(),
                    placement: d.placement.clone(),
                    select: Some(signex_types::schematic::SelectedItem::new(
                        d.symbol,
                        signex_types::schematic::SelectedKind::Symbol,
                    )),
                },
            });
        }
    } else {
        for (reference, value, _footprint, _lib_id) in &app.palette_panel_ctx().placed_symbols {
            if reference.is_empty() {
                continue;
            }
            out.push(CommandEntry {
                source: CommandSource::Symbol,
                label: reference.clone(),
                value: value.clone(),
                detail: String::new(),
                action: CommandAction::FocusSymbol {
                    reference: reference.clone(),
                },
            });
        }
    }

    // 2b. Nets — from the index, which derived them with the same project
    //     build the export and net-class styling use. A row jumps to the first
    //     terminal on a sheet the index can name. Sheets — every occurrence
    //     of the hierarchy, including children no page list names; a sheet
    //     placed more than once has a row per placement.
    if let Some(index) = index {
        for net in &index.nets {
            let Some(target) = &net.target else {
                continue;
            };
            out.push(CommandEntry {
                source: CommandSource::Net,
                label: net.name.clone(),
                value: String::new(),
                detail: format!(
                    "{} terminal{}",
                    net.terminals,
                    if net.terminals == 1 { "" } else { "s" }
                ),
                action: CommandAction::Reveal {
                    path: target.path.clone(),
                    placement: Some(target.placement.clone()),
                    select: Some(signex_types::schematic::SelectedItem::new(
                        target.symbol,
                        signex_types::schematic::SelectedKind::Symbol,
                    )),
                },
            });
        }
        let pages: std::collections::HashSet<PathBuf> = app
            .document_state
            .projects
            .iter()
            .flat_map(|p| {
                let dir = p.data.dir.clone();
                p.data
                    .schematic_root
                    .iter()
                    .chain(p.data.sheets.iter().map(|s| &s.filename))
                    .map(move |f| std::path::Path::new(&dir).join(f))
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut placed: std::collections::HashMap<&std::path::Path, usize> =
            std::collections::HashMap::new();
        for sheet in &index.sheets {
            *placed.entry(sheet.path.as_path()).or_default() += 1;
        }
        for sheet in &index.sheets {
            // A page placed once already has its File row.
            if pages.contains(&sheet.path) && placed[sheet.path.as_path()] == 1 {
                continue;
            }
            out.push(CommandEntry {
                source: CommandSource::Sheet,
                label: sheet.name.clone(),
                value: String::new(),
                detail: shown(&sheet.path),
                action: CommandAction::Reveal {
                    path: sheet.path.clone(),
                    placement: Some(sheet.placement.clone()),
                    select: None,
                },
            });
        }
    }

    // 3. Files — every sheet, library, and PCB across loaded projects.
    for project in &app.document_state.projects {
        let project_dir = std::path::Path::new(&project.data.dir);
        if let Some(root) = &project.data.schematic_root {
            let abs = project_dir.join(root);
            out.push(CommandEntry {
                source: CommandSource::File,
                label: root.clone(),
                value: String::new(),
                detail: project.data.name.clone(),
                action: CommandAction::OpenFile(abs),
            });
        }
        for sheet in &project.data.sheets {
            let abs = project_dir.join(&sheet.filename);
            out.push(CommandEntry {
                source: CommandSource::File,
                label: sheet.filename.clone(),
                value: String::new(),
                detail: project.data.name.clone(),
                action: CommandAction::OpenFile(abs),
            });
        }
        if let Some(pcb) = &project.data.pcb_file {
            let abs = project_dir.join(pcb);
            out.push(CommandEntry {
                source: CommandSource::File,
                label: pcb.clone(),
                value: String::new(),
                detail: project.data.name.clone(),
                action: CommandAction::OpenFile(abs),
            });
        }
        for entry in &project.data.libraries {
            let abs = project.data.resolve_library_path(entry);
            let label = entry
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .map(str::to_string)
                .unwrap_or_else(|| abs.display().to_string());
            out.push(CommandEntry {
                source: CommandSource::File,
                label,
                value: String::new(),
                detail: project.data.name.clone(),
                action: CommandAction::OpenFile(abs),
            });
        }
    }

    // 4. Rules — the active project's written design rules (mockup row 9).
    out.extend(app.palette_rule_rows());

    out
}

/// Added to a row whose own name is the query, above any fuzzy score: typing
/// `GND` leads with the net `GND`, not a component whose value is GND.
const EXACT_LABEL_BONUS: i32 = 1 << 20;

/// Added to a row holding a query's words in the order they were typed.
const WORDS_IN_ORDER_BONUS: i32 = 25;

/// What a query is matched against: the label, then value and detail.
fn search_text(entry: &CommandEntry) -> String {
    [
        entry.label.as_str(),
        entry.value.as_str(),
        entry.detail.as_str(),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

#[cfg(test)]
thread_local! {
    /// Test probe: how many row texts this thread folded for a search.
    pub(crate) static TEXT_FOLDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `text` under the search fold.
fn fold_str(i18n: &I18n, text: &str) -> String {
    text.chars().map(|c| i18n.fold_char_for_search(c)).collect()
}

/// A row's text, folded once per keystroke (#3749). The per-char fold keeps
/// the length (`İ`/`ı` follow the message language), so `chars` and
/// `folded` share indices.
struct FoldedText {
    chars: Vec<char>,
    folded: Vec<char>,
    folded_str: String,
}

impl FoldedText {
    fn new(i18n: &I18n, text: &str) -> Self {
        #[cfg(test)]
        TEXT_FOLDS.with(|folds| folds.set(folds.get() + 1));
        let chars: Vec<char> = text.chars().collect();
        let folded: Vec<char> = chars
            .iter()
            .map(|&c| i18n.fold_char_for_search(c))
            .collect();
        let folded_str = folded.iter().collect();
        Self {
            chars,
            folded,
            folded_str,
        }
    }
}

/// A query, folded once per keystroke: whole and word by word.
struct FoldedQuery {
    whole: String,
    words: Vec<String>,
}

impl FoldedQuery {
    fn new(i18n: &I18n, query: &str) -> Self {
        Self {
            whole: fold_str(i18n, query.trim()),
            words: (query.split_whitespace())
                .map(|word| fold_str(i18n, word))
                .collect(),
        }
    }
}

/// Whether `label` is the query, under the search fold.
fn is_exact_label(i18n: &I18n, query: &FoldedQuery, label: &str) -> bool {
    (query.whole.chars()).eq(label.chars().map(|c| i18n.fold_char_for_search(c)))
}

/// Whether `text` holds every word of `query`, under the search fold: every
/// result the palette draws contains what was typed (mockup row 9).
fn contains_query(query: &FoldedQuery, text: &FoldedText) -> bool {
    (query.words.iter()).all(|word| text.folded_str.contains(word.as_str()))
}

/// Filter the catalog by query and rank the survivors. Returns indices
/// into `catalog` paired with their score, descending by score (higher
/// is better). Empty query passes everything through with a baseline
/// rank that prefers Commands > Symbols > Files. The caller can
/// truncate to `MAX_RESULTS`.
pub fn rank_results_in(i18n: &I18n, catalog: &[CommandEntry], query: &str) -> Vec<(usize, i32)> {
    if query.trim().is_empty() {
        // No query → show the catalog in source-priority order so the
        // empty palette is still useful (recently used menus near top).
        let mut ranked: Vec<(usize, i32)> = catalog
            .iter()
            .enumerate()
            .map(|(idx, entry)| {
                let base = match entry.source {
                    CommandSource::Command => 100,
                    CommandSource::Symbol => 50,
                    CommandSource::Net => 40,
                    CommandSource::Sheet => 30,
                    CommandSource::File => 25,
                    CommandSource::Rule => 20,
                };
                (idx, base)
            })
            .collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        return ranked;
    }

    let query = query.split_whitespace().collect::<Vec<_>>().join(" ");
    let query = FoldedQuery::new(i18n, &query);
    let mut ranked: Vec<(usize, i32)> = catalog
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| Some((idx, entry_score(i18n, &query, entry)?)))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    ranked
}

/// The rank of `entry` for `query`; `None` when it is not a result.
fn entry_score(i18n: &I18n, query: &FoldedQuery, entry: &CommandEntry) -> Option<i32> {
    let text = FoldedText::new(i18n, &search_text(entry));
    if !contains_query(query, &text) {
        return None;
    }
    let source_bonus = match entry.source {
        CommandSource::Command => 5,
        CommandSource::Symbol => 3,
        CommandSource::Net => 2,
        CommandSource::Sheet => 2,
        CommandSource::File | CommandSource::Rule => 1,
    };
    let exact = if is_exact_label(i18n, query, &entry.label) {
        EXACT_LABEL_BONUS
    } else {
        0
    };
    Some(query_score(query, &text)? + source_bonus + exact)
}

/// Each word scored on its own, so any word order is a match; a row holding
/// the words as typed ranks above one holding them reordered.
fn query_score(query: &FoldedQuery, text: &FoldedText) -> Option<i32> {
    let words = (query.words.iter())
        .map(|word| fuzzy_score_folded(word, text))
        .sum::<Option<i32>>()?;
    let in_order = query.words.len() > 1 && text.folded_str.contains(query.whole.as_str());
    Some(words + if in_order { WORDS_IN_ORDER_BONUS } else { 0 })
}

/// Sublime-text-style fuzzy score. Returns `None` if any query
/// character is missing from `target`. Higher is better. Bonuses:
/// word-boundary match (+10), contiguous match (+15), full-substring
/// match (+25). Penalty: target length (-len/4) so shorter labels
/// rank above longer ones with the same match quality. The contiguous
/// bonus dominates the word-boundary bonus so "save" → "Save File"
/// outranks "save" → "Set Animation Variant Edit" (acronym matches
/// rank below literal word matches, which matches VS Code's feel).
pub fn fuzzy_score_in(i18n: &I18n, query: &str, target: &str) -> Option<i32> {
    fuzzy_score_folded(&fold_str(i18n, query), &FoldedText::new(i18n, target))
}

/// [`fuzzy_score_in`] of a folded query word against a folded row text.
fn fuzzy_score_folded(query: &str, target: &FoldedText) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let q: Vec<char> = query.chars().collect();
    let (t_orig, t) = (&target.chars, &target.folded);
    if q.len() > t.len() {
        return None;
    }

    let mut score: i32 = 0;
    let mut q_idx = 0usize;
    let mut prev_match: Option<usize> = None;

    for (i, &ch) in t.iter().enumerate() {
        if q_idx >= q.len() {
            break;
        }
        if ch == q[q_idx] {
            // Base hit.
            score += 1;
            // Word boundary: start of string, after a separator, or
            // start of a CamelCase word.
            let at_word_boundary = if i == 0 {
                true
            } else {
                let prev = t_orig[i - 1];
                prev.is_whitespace()
                    || matches!(
                        prev,
                        '_' | '-' | '/' | '\\' | '.' | ':' | '(' | ')' | '[' | ']'
                    )
                    || (prev.is_lowercase() && t_orig[i].is_uppercase())
            };
            if at_word_boundary {
                score += 10;
            }
            // Contiguous run with the previous match. Heavier than the
            // word-boundary bonus so a literal word match ("save" in
            // "Save File") beats an acronym ("save" via S-A-V-E in
            // "Set Animation Variant Edit").
            if let Some(p) = prev_match
                && p + 1 == i
            {
                score += 15;
            }
            prev_match = Some(i);
            q_idx += 1;
        }
    }

    if q_idx < q.len() {
        return None;
    }
    // Bonus for the entire query appearing as a contiguous lowercase
    // substring — strong signal for "the user typed a real word".
    if target.folded_str.contains(query) {
        score += 25;
    }
    score -= (t.len() as i32) / 4;
    Some(score)
}

/// [`fuzzy_score_in`] under en-US.
#[cfg(test)]
pub fn fuzzy_score(query: &str, target: &str) -> Option<i32> {
    fuzzy_score_in(&I18n::en_us(), query, target)
}

/// [`rank_results_in`] under en-US.
#[cfg(test)]
pub fn rank_results(catalog: &[CommandEntry], query: &str) -> Vec<(usize, i32)> {
    rank_results_in(&I18n::en_us(), catalog, query)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(source: CommandSource, label: &str, detail: &str) -> CommandEntry {
        CommandEntry {
            source,
            label: label.to_string(),
            value: String::new(),
            detail: detail.to_string(),
            action: CommandAction::OpenFile(PathBuf::new()),
        }
    }

    fn labels(rows: &[(CommandEntry, i32)]) -> Vec<&str> {
        rows.iter().map(|(e, _)| e.label.as_str()).collect()
    }

    /// An empty query keeps the fixed group order (COMMANDS first), whatever
    /// the scores, and rows inside a group keep their order.
    #[test]
    fn an_empty_query_keeps_the_fixed_group_order() {
        let mut rows = vec![
            (entry(CommandSource::Sheet, "s1", ""), 90),
            (entry(CommandSource::Command, "c1", ""), 10),
            (entry(CommandSource::Net, "n1", ""), 80),
            (entry(CommandSource::Command, "c2", ""), 5),
        ];
        group_for_display(&mut rows, false);
        assert_eq!(labels(&rows), ["c1", "c2", "n1", "s1"]);
    }

    /// Mockup row 9: for a typed query whose best hit is a net, NETS is the first
    /// group, then the groups follow their best row; rows inside a group stay
    /// in score order. This is the order the arrow keys walk.
    #[test]
    fn a_query_whose_best_hit_is_a_net_puts_nets_first() {
        let catalog = vec![
            entry(
                CommandSource::Command,
                "Run the VBUS wiring check on every sheet of the project",
                "",
            ),
            entry(CommandSource::Net, "VBUS", "9 terminals"),
            entry(CommandSource::Net, "VBUS_SENSE", "2 terminals"),
            entry(
                CommandSource::Symbol,
                "D3",
                "ESD5Z5.0 · VBUS clamp · usb-c.snxsch",
            ),
        ];
        let mut rows: Vec<(CommandEntry, i32)> = rank_results(&catalog, "vbu")
            .into_iter()
            .map(|(idx, score)| (catalog[idx].clone(), score))
            .collect();
        assert_eq!(rows.len(), 4, "every row matches 'vbu'");
        group_for_display(&mut rows, true);
        assert_eq!(
            labels(&rows),
            [
                "VBUS",
                "VBUS_SENSE",
                "D3",
                "Run the VBUS wiring check on every sheet of the project"
            ]
        );
        // The fixed order would have put the command first.
        group_for_display(&mut rows, false);
        assert_eq!(
            labels(&rows)[0],
            "Run the VBUS wiring check on every sheet of the project"
        );
    }

    /// Mockup row 9: a row whose text only holds the query's letters apart
    /// is not a result; a row holding it in its value or detail is.
    #[test]
    fn every_result_contains_the_query_as_typed() {
        let mut component = entry(CommandSource::Symbol, "#P1", "a.snxsch");
        component.value = "GND".into();
        let catalog = vec![
            entry(CommandSource::Command, "Align to grid", ""),
            entry(CommandSource::Command, "Place aligned dimension", ""),
            entry(CommandSource::Net, "GND", "12 terminals"),
            component,
            entry(CommandSource::Sheet, "power", "AGND plane"),
        ];
        let kept: Vec<&str> = rank_results(&catalog, " gnd ")
            .into_iter()
            .map(|(idx, _)| catalog[idx].label.as_str())
            .collect();
        assert_eq!(kept.len(), 3, "{kept:?}");
        for label in ["GND", "#P1", "power"] {
            assert!(kept.contains(&label), "{label}: {kept:?}");
        }
    }

    /// Mockup row 9: a result holds every typed word, in any order and with
    /// any spacing; a row missing a word is not a result.
    #[test]
    fn every_typed_word_matches_in_any_order_and_spacing() {
        let catalog = vec![
            entry(CommandSource::Command, "Place Wire", ""),
            entry(CommandSource::Command, "Place Bus", ""),
            entry(CommandSource::Command, "Align to grid", ""),
        ];
        let hits = |query: &str| -> Vec<String> {
            rank_results(&catalog, query)
                .into_iter()
                .map(|(idx, _)| catalog[idx].label.clone())
                .collect()
        };
        for query in ["place wire", "wire place", "place  wire", "  WIRE   place "] {
            assert_eq!(hits(query), ["Place Wire"], "{query:?}");
        }
        assert_eq!(hits("grid align"), ["Align to grid"]);
        assert!(hits("wire grid").is_empty());
    }

    /// Of two rows holding the same words, the one in the typed order leads.
    #[test]
    fn the_typed_word_order_ranks_first() {
        let catalog = vec![
            entry(CommandSource::Command, "Wire Place", ""),
            entry(CommandSource::Command, "Place Wire", ""),
        ];
        let ranked = rank_results(&catalog, "place wire");
        assert_eq!(ranked.len(), 2);
        assert_eq!(catalog[ranked[0].0].label, "Place Wire");
    }

    /// Mockup row 9: the row named exactly what was typed leads, so NETS comes
    /// first for `GND` even over a short component row whose value is GND.
    #[test]
    fn an_exact_net_name_leads_a_component_with_that_value() {
        let mut component = entry(CommandSource::Symbol, "#P1", "a.snxsch");
        component.value = "GND".into();
        let catalog = vec![
            component,
            entry(CommandSource::Command, "Align to grid", ""),
            entry(CommandSource::Net, "GND", "12 terminals"),
        ];
        let mut rows: Vec<(CommandEntry, i32)> = rank_results(&catalog, "gnd")
            .into_iter()
            .map(|(idx, score)| (catalog[idx].clone(), score))
            .collect();
        group_for_display(&mut rows, true);
        assert_eq!(labels(&rows)[0], "GND");
        assert_eq!(rows[0].0.source, CommandSource::Net);
    }

    /// A component is still found by its value, now a field of its own.
    #[test]
    fn a_component_is_found_by_its_value() {
        let mut component = entry(CommandSource::Symbol, "R1", "");
        component.value = "10k".into();
        assert_eq!(rank_results(&[component], "10k").len(), 1);
    }

    /// Before the index arrives a placed symbol's value is the row's value,
    /// not its right-aligned context.
    #[test]
    fn a_placed_symbol_row_carries_its_value_apart_from_its_context() {
        let (mut app, _task) = crate::app::Signex::new();
        app.document_view.panel_ctx.placed_symbols =
            vec![("R1".into(), "10k".into(), String::new(), String::new())];
        let catalog = build_catalog(&app);
        let row = catalog
            .iter()
            .find(|e| e.source == CommandSource::Symbol)
            .expect("the placed symbol's row");
        assert_eq!((row.value.as_str(), row.detail.as_str()), ("10k", ""));
    }

    /// Two groups whose best rows score the same keep the fixed order.
    #[test]
    fn groups_with_equal_best_scores_follow_group_rank() {
        let mut rows = vec![
            (entry(CommandSource::File, "f1", ""), 40),
            (entry(CommandSource::Symbol, "u1", ""), 40),
            (entry(CommandSource::Net, "n1", ""), 20),
        ];
        group_for_display(&mut rows, true);
        assert_eq!(labels(&rows), ["u1", "f1", "n1"]);
    }

    #[test]
    fn fuzzy_score_survives_lowercase_expansion() {
        // U+0130 lowercases to two chars; indices must stay aligned.
        assert!(fuzzy_score("ab", "\u{130}ab").is_some());
        assert!(fuzzy_score("x", "\u{130}\u{130}\u{130}").is_none());
    }

    #[test]
    fn empty_query_passes_all() {
        let entries = vec![CommandEntry {
            source: CommandSource::Command,
            label: "Open Preferences".into(),
            value: String::new(),
            detail: String::new(),
            action: CommandAction::Command(AppCommandId::new("open_preferences").unwrap()),
        }];
        let ranked = rank_results(&entries, "");
        assert_eq!(ranked.len(), 1);
    }

    /// #366 — every command row the palette offers must resolve through
    /// the bridge. A row that dispatches nothing looks identical to one
    /// that works, so this is the only thing standing between the user
    /// and a menu of silent no-ops.
    #[test]
    fn every_palette_command_row_resolves_through_the_bridge() {
        let (app, _task) = crate::app::Signex::new();
        let dead: Vec<String> = build_catalog(&app)
            .into_iter()
            .filter_map(|entry| match entry.action {
                // `bridge::` and not the `command::core_to_message`
                // re-export, which #367 (PR #504) makes private — the
                // same reason `build_catalog` above spells out the full
                // path. Using the re-export here compiles today and
                // stops compiling the moment #504 lands ahead of this
                // branch in the merge order.
                CommandAction::Command(command) => {
                    (!crate::app::command::bridge::is_dispatchable(&command))
                        .then(|| command.as_str().to_string())
                }
                _ => None,
            })
            .collect();
        assert!(
            dead.is_empty(),
            "the palette is offering command rows the bridge cannot \
             resolve, which would silently do nothing when picked: {dead:?}"
        );
    }

    /// #366 — the palette must actually be reading the catalog. A build
    /// that produced zero command rows would pass the guard above
    /// vacuously. The start screen is the narrowest context (#1070), so
    /// the floor is what survives with no document open.
    #[test]
    fn the_palette_offers_command_rows_from_the_catalog() {
        let (app, _task) = crate::app::Signex::new();
        let commands = build_catalog(&app)
            .into_iter()
            .filter(|entry| matches!(entry.action, CommandAction::Command(_)))
            .count();
        assert!(
            commands >= 10,
            "only {commands} command rows — the catalog-driven source in \
             build_catalog has stopped finding commands"
        );
    }

    /// #374 — a command the active profile binds shows that binding as
    /// its detail text.
    #[test]
    fn a_bound_command_row_shows_its_shortcut() {
        let (app, _task) = crate::app::Signex::new();
        let preferences = build_catalog(&app)
            .into_iter()
            .find(|entry| match &entry.action {
                CommandAction::Command(command) => command.as_str() == "open_preferences",
                _ => false,
            })
            .expect("`open_preferences` should be offered by the palette");
        assert!(
            !preferences.detail.is_empty(),
            "`open_preferences` is bound in the default profile, so its palette row \
             should carry the shortcut — detail was empty"
        );
    }

    #[test]
    fn missing_chars_score_none() {
        assert_eq!(fuzzy_score("xyz", "Open Preferences"), None);
    }

    #[test]
    fn prefix_outscores_substring() {
        let pre = fuzzy_score("pre", "Preferences").unwrap();
        let mid = fuzzy_score("pre", "Compress Path").unwrap();
        assert!(pre > mid, "prefix should beat substring: {pre} vs {mid}");
    }

    #[test]
    fn contiguous_outscores_split() {
        let cont = fuzzy_score("save", "Save File").unwrap();
        let split = fuzzy_score("save", "Set Animation Variant Edit").unwrap();
        assert!(
            cont > split,
            "contiguous should beat split: {cont} vs {split}"
        );
    }

    #[test]
    fn word_boundary_bonus() {
        // "open" matching after the space in "Find Open" should beat
        // matching inside "Reopen" (no boundary on the o).
        let boundary = fuzzy_score("op", "Find Open").unwrap();
        let nonboundary = fuzzy_score("op", "Reopen").unwrap();
        assert!(boundary > nonboundary, "{boundary} vs {nonboundary}");
    }

    #[test]
    fn rank_filters_and_orders() {
        let entries = vec![
            CommandEntry {
                source: CommandSource::Command,
                label: "Preferences".into(),
                value: String::new(),
                detail: String::new(),
                action: CommandAction::Command(AppCommandId::new("open_preferences").unwrap()),
            },
            CommandEntry {
                source: CommandSource::Command,
                label: "Save".into(),
                value: String::new(),
                detail: String::new(),
                action: CommandAction::Command(AppCommandId::new("save_document").unwrap()),
            },
            CommandEntry {
                source: CommandSource::File,
                label: "preferences.bak".into(),
                value: String::new(),
                detail: String::new(),
                action: CommandAction::OpenFile(std::path::PathBuf::from("preferences.bak")),
            },
        ];
        let ranked = rank_results(&entries, "pref");
        // Both "Preferences" entries match; "Save" doesn't.
        let matched: Vec<usize> = ranked.iter().map(|(idx, _)| *idx).collect();
        assert_eq!(matched.len(), 2);
        // Command source breaks the tie before File source.
        assert_eq!(matched[0], 0);
    }

    #[test]
    fn a_turkish_palette_finds_dotted_and_dotless_i_rows() {
        let row = |label: &str| CommandEntry {
            source: CommandSource::Net,
            label: label.into(),
            value: String::new(),
            detail: String::new(),
            action: CommandAction::OpenFile(PathBuf::new()),
        };
        let entries = [row("İSTANBUL"), row("ISPARTA"), row("Izmir")];
        let tr = I18n::with_message_locale_for_test("tr");
        let hits = |query: &str| -> Vec<usize> {
            rank_results_in(&tr, &entries, query)
                .iter()
                .map(|(idx, _)| *idx)
                .collect()
        };
        assert_eq!(hits("istanbul"), [0]);
        assert_eq!(hits("ısparta"), [1]);
        assert_eq!(hits("ızmir"), [2]);
        // `i` does not match a capital `I` under tr.
        assert!(hits("isparta").is_empty());
        // en-US keeps trunk behaviour: `i` finds `İ` and `I`.
        assert_eq!(rank_results(&entries, "istanbul").len(), 1);
        assert_eq!(rank_results(&entries, "isparta").len(), 1);
    }

    #[test]
    fn en_us_palette_still_finds_dotted_capital_i() {
        assert!(fuzzy_score("istanbul", "İSTANBUL").is_some());
    }

    /// #3749 (app-rest-8): a keystroke folds each row's text once, not once
    /// per query word and once more per check.
    #[test]
    fn ranking_folds_each_rows_text_once() {
        let catalog = [
            entry(CommandSource::Command, "Save File", "File"),
            entry(CommandSource::Command, "Save All", "File"),
            entry(CommandSource::Command, "Close", "Window"),
        ];
        let before = TEXT_FOLDS.with(std::cell::Cell::get);

        let ranked = rank_results(&catalog, "save file");

        assert_eq!(
            TEXT_FOLDS.with(std::cell::Cell::get) - before,
            catalog.len()
        );
        let order: Vec<usize> = ranked.iter().map(|(idx, _)| *idx).collect();
        assert_eq!(order, [0, 1]);
    }
}
