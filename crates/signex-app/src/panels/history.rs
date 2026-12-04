//! Git history panel — right-dock surface that follows the active
//! tab. Reuses [`signex_widgets::history_pane()`] to render the
//! actual cards. State is kept minimal: an active path resolved
//! from the active tab + the last loaded vec of entries + a
//! "loading" generation counter to discard stale async results.
//!
//! The panel renders the history cards and a per-row restore button
//! (`PanelMsg::HistoryRestoreClicked`); the load path
//! is driven by `signex_app`'s dispatcher via
//! [`crate::app::Message::HistoryLoaded`] (a `Message` variant
//! threads each result back to the panel context with a generation
//! token, so a tab switch in flight discards any pending result).

use chrono::Utc;
use iced::widget::{Column, column, container};
use iced::{Border, Color, Element, Length, Theme, Widget};
use signex_i18n::{I18n, Localized, ids, t};
use signex_widgets::theme_ext;
use signex_widgets::{button, text};

use super::{PanelBody, PanelContext, PanelMsg};
use crate::styles::{Spacing, TypeScale};

mod diff_view;
mod model;
mod repo_view;

pub use model::{
    HistoryBranchScope, HistoryCommitMsg, HistoryDiff, HistoryFilter, HistoryFilterMsg,
    HistoryPanelMsg, HistoryRepoEvent, HistoryRepoView, HistorySwitcherMsg, HistoryUi, RefPrompt,
    RefPromptKind, can_create_branch, changed_files, document_to_show, file_to_diff,
    visible_commits,
};

/// Default type / spacing scales; equal to the old literals at the default size.
const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// In-flight render state for the History panel. Owned by
/// [`crate::app::DocumentViewState`] and projected into
/// [`super::PanelContext`] each refresh.
#[derive(Debug, Clone, Default)]
pub struct HistoryPanelState {
    /// Monotonic counter — bumped every time the active tab changes
    /// (or the panel re-resolves its target path). Each in-flight
    /// async load tags itself with the current generation; results
    /// arriving after the counter has moved on are dropped.
    pub generation: u32,
    /// The path the most-recent load was issued for — `None` means
    /// no active file or the active tab has no history-trackable
    /// resource (e.g. a future ComponentEditor tab).
    pub active_path: Option<std::path::PathBuf>,
    /// The active tab's path when the target was last resolved. Lets the
    /// idle-cursor-move fast path detect a tab switch without walking the
    /// filesystem for a `.git/`.
    pub source_key: Option<std::path::PathBuf>,
    /// Whether the most-recent load is still in flight.
    pub loading: bool,
    /// Loaded entries from the most-recent successful load.
    /// Newest-first per
    /// [`signex_library::project_file_history`]. Empty when the
    /// path has no history yet.
    pub entries: Vec<signex_widgets::HistoryEntry>,
    /// Render mode for the active load. Distinguishes "not in a git
    /// repo" (NoRepo) and "the walk failed" (Error) from "no commits
    /// yet" (Ready with `entries.is_empty()`).
    pub mode: HistoryRenderMode,
    /// True when the active path has uncommitted edits in the
    /// working tree (`DocumentState::is_document_dirty`).
    /// Drives the "Working tree (uncommitted changes)" pseudo-card.
    pub dirty: bool,
    /// SHA of a Restore click waiting for confirmation. Set when the
    /// active file has unsaved edits (restoring replaces the in-memory
    /// document and its undo stack, so they would be lost); the matching
    /// row then asks "Discard unsaved edits and restore?" (#110).
    pub pending_restore: Option<String>,
    /// The repository graph of the last load; `None` until it lands.
    pub repo: Option<std::sync::Arc<HistoryRepoView>>,
    /// The graph rows the filters keep, recomputed in `update`.
    pub visible: std::sync::Arc<Vec<signex_widgets::history_graph::GraphCommit>>,
    /// The graph load for the current target is still running.
    pub repo_loading: bool,
    /// Filters, selection and the switcher.
    pub ui: HistoryUi,
}

/// What the History panel's off-thread load found for the active file.
#[derive(Debug, Clone, PartialEq)]
pub enum HistoryLoad {
    /// No `.git/` above the file: version control is not enabled here.
    NoRepo,
    /// The file's commits, newest first (empty for a fresh repo).
    Entries(Vec<signex_widgets::HistoryEntry>),
}

/// What the panel should render. Needed because `entries` alone
/// doesn't unambiguously cover every case (e.g. the file isn't even
/// version-controlled).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum HistoryRenderMode {
    /// No active file at all (no tabs, ComponentEditor tab, etc.).
    #[default]
    NoActiveFile,
    /// Active file exists but no `.git/` was found at the project
    /// root — the user hasn't enabled version control here.
    NoRepo,
    /// Load is in flight, no result yet.
    Loading,
    /// Load resolved successfully — render `entries` (possibly
    /// empty for fresh repos) plus the optional working-tree card.
    Ready,
    /// The git walk itself failed (corrupt object, unreadable
    /// `.git/`, a `spawn_blocking` join failure). Carries the
    /// stringified error.
    ///
    /// Separate from `Ready` with no entries for the same reason
    /// `NoRepo` is: "the history could not be read" and "this file
    /// has no commits yet" call for different actions from the user,
    /// and rendering the first as the second also makes "Restore
    /// this version" disappear without saying why (#599).
    Error(String),
}

/// Render the History panel. Delegates row rendering to
/// [`signex_widgets::history_pane()`]; layers on the "no active
/// file" / "not in a git repo" / "loading" header + the working-
/// tree pseudo-card. The body scrolls its own rows, so the kit gives it the
/// whole space.
pub fn view_history<'a>(ctx: &'a PanelContext) -> PanelBody<'a, PanelMsg> {
    let muted = theme_ext::text_secondary(&ctx.tokens);
    let primary = theme_ext::text_primary(&ctx.tokens);
    let border = theme_ext::border_color(&ctx.tokens);
    let panel_bg = theme_ext::panel_bg(&ctx.tokens).background;

    let state = &ctx.history;
    let i18n = &ctx.i18n;

    if state.mode == HistoryRenderMode::Ready
        && let Some(repo) = &state.repo
    {
        return PanelBody::Own(repo_view::view(ctx, repo));
    }

    let inner: Element<'a, PanelMsg> = match &state.mode {
        // The file's list is in but the graph is not: one Loading card,
        // not a flash of the plain list.
        HistoryRenderMode::Ready if state.repo_loading => message_card(
            t!(i18n, ids::PANELS_HISTORY_LOADING),
            muted,
            border,
            panel_bg,
        ),
        HistoryRenderMode::NoActiveFile => message_card(
            t!(i18n, ids::PANELS_HISTORY_NO_ACTIVE_FILE),
            muted,
            border,
            panel_bg,
        ),
        HistoryRenderMode::NoRepo => message_card(
            t!(i18n, ids::PANELS_HISTORY_NO_REPO),
            muted,
            border,
            panel_bg,
        ),
        HistoryRenderMode::Loading => message_card(
            t!(i18n, ids::PANELS_HISTORY_LOADING),
            muted,
            border,
            panel_bg,
        ),
        HistoryRenderMode::Error(error) => message_card(
            t!(i18n, ids::PANELS_HISTORY_READ_FAILED, "reason" => error.to_string()),
            muted,
            border,
            panel_bg,
        ),
        HistoryRenderMode::Ready => {
            let mut col: Column<Element<'a, PanelMsg>> = column![].spacing(6);

            if state.dirty {
                col = col.push(working_tree_card(i18n, primary, muted, border, panel_bg));
            }

            // Render rows inline so each card can
            // carry a "Restore this version" button. Bypasses the
            // signex_widgets::history_pane (which is render-only) so
            // the panel can dispatch PanelMsg::HistoryRestoreClicked
            // on click. Empty list still falls back to the widget's
            // "No history yet." card via the helper below.
            if state.entries.is_empty() {
                col = col.push(signex_widgets::history_pane::<PanelMsg>(
                    &state.entries,
                    Utc::now(),
                    &ctx.tokens,
                ));
            } else {
                let now = Utc::now();
                for entry in &state.entries {
                    col = col.push(commit_card(
                        i18n,
                        entry,
                        now,
                        state.pending_restore.as_deref() == Some(entry.sha.as_str()),
                        primary,
                        muted,
                        border,
                        panel_bg,
                    ));
                }
            }

            col.boxed()
        }
    };

    // The scroller keeps the side insets: the cards start at it.
    let body = container(inner)
        .padding(crate::kit::inset::vertical(SP.m))
        .width(Length::Fill)
        .boxed();
    PanelBody::Own(
        super::panel_scrollable(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed(),
    )
}

/// Single muted card used by the empty/no-repo/loading/error states.
///
/// Takes the rendered catalog message.
fn message_card<'a, M: 'a>(
    msg: Localized,
    muted: iced::Color,
    border_c: iced::Color,
    bg: Option<iced::Background>,
) -> Element<'a, M> {
    container(text(msg).size(TS.label).color(muted))
        .padding([6.0, SP.m])
        .width(Length::Fill)
        .style(move |_theme: &iced::Theme| container::Style {
            background: bg,
            text_color: Some(muted),
            border: Border {
                width: 1.0,
                radius: 3.0.into(),
                color: border_c,
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// v0.22 Phase 8.5 — Commit-row card with a "Restore this version"
/// button. Same visual shape as `signex_widgets::history_pane`'s
/// cards (author + relative time + subject + short SHA) plus a
/// muted button on the bottom that fires
/// `PanelMsg::HistoryRestoreClicked { sha }` on press. The handler
/// runs `LocalGitProjectAdapter::restore_at` against the active
/// tab's owning project.
#[expect(
    clippy::too_many_arguments,
    reason = "8 arguments: the language, the entry, the clock, whether a restore awaits confirming, and the primary, muted, border and background colours"
)]
fn commit_card<'a>(
    i18n: &I18n,
    entry: &'a signex_widgets::HistoryEntry,
    now: chrono::DateTime<Utc>,
    confirming: bool,
    primary: Color,
    muted: Color,
    border_c: Color,
    bg: Option<iced::Background>,
) -> Element<'a, PanelMsg> {
    let header = iced::widget::row![
        text(signex_i18n::UserText::new(entry.author_name.clone()))
            .size(TS.label)
            .color(primary),
        iced::widget::Space::new().width(Length::Fill),
        text(format_relative_simple(i18n, entry.time, now))
            .size(TS.body)
            .color(muted),
    ]
    .spacing(SP.m);

    let restore_label = if confirming {
        ids::PANELS_HISTORY_DISCARD_AND_RESTORE
    } else {
        ids::PANELS_HISTORY_RESTORE
    };
    let restore_btn = button(text(t!(i18n, restore_label)).size(TS.caption).color(muted))
        .padding([SP.xs, 6.0])
        .on_press(PanelMsg::HistoryRestoreClicked {
            sha: entry.sha.clone(),
        })
        .style(move |_t: &Theme, _| iced::widget::button::Style {
            background: None,
            border: Border {
                width: 1.0,
                radius: 2.0.into(),
                color: border_c,
                ..Border::default()
            },
            text_color: muted,
            ..iced::widget::button::Style::default()
        });

    let mut footer = iced::widget::row![
        text(signex_i18n::UserText::new(short_sha(&entry.sha)))
            .size(TS.body)
            .color(muted),
        iced::widget::Space::new().width(Length::Fill),
    ]
    .align_y(iced::Alignment::Center)
    .spacing(SP.m);
    if confirming {
        footer = footer.push(
            button(
                text(t!(i18n, ids::PANELS_HISTORY_CANCEL))
                    .size(TS.caption)
                    .color(muted),
            )
            .padding([SP.xs, 6.0])
            .on_press(PanelMsg::HistoryRestoreCancelled)
            .style(move |_t: &Theme, _| iced::widget::button::Style {
                background: None,
                border: Border {
                    width: 1.0,
                    radius: 2.0.into(),
                    color: border_c,
                    ..Border::default()
                },
                text_color: muted,
                ..iced::widget::button::Style::default()
            })
            .boxed(),
        );
    }
    let footer = footer.push(restore_btn.boxed());

    let card_inner = column![
        header,
        text(signex_i18n::UserText::new(entry.subject.clone()))
            .size(TS.title)
            .color(primary),
        footer,
    ]
    .spacing(SP.xs);

    container(card_inner)
        .padding([6.0, SP.m])
        .width(Length::Fill)
        .style(move |_theme: &Theme| container::Style {
            background: bg,
            text_color: Some(primary),
            border: Border {
                width: 1.0,
                radius: 3.0.into(),
                color: border_c,
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

fn short_sha(full: &str) -> String {
    full.chars().take(7).collect()
}

/// Coarse relative-time helper. Mirrors what
/// `signex_widgets::history_pane::format_relative` does but is
/// inlined here so the panel doesn't need to expose the widget's
/// internal helper.
pub(crate) fn format_relative_simple(
    i18n: &I18n,
    time: chrono::DateTime<Utc>,
    now: chrono::DateTime<Utc>,
) -> Localized {
    // The number goes in as `format!` wrote it, so it reads as before.
    let ago = |id, n: i64| t!(i18n, id, "count" => n.to_string());
    let delta = now.signed_duration_since(time);
    let secs = delta.num_seconds().max(0);
    if secs < 60 {
        return ago(ids::PANELS_HISTORY_AGO_SECONDS, secs);
    }
    let mins = secs / 60;
    if mins < 60 {
        return ago(ids::PANELS_HISTORY_AGO_MINUTES, mins);
    }
    let hours = mins / 60;
    if hours < 24 {
        return ago(ids::PANELS_HISTORY_AGO_HOURS, hours);
    }
    let days = hours / 24;
    if days < 30 {
        return ago(ids::PANELS_HISTORY_AGO_DAYS, days);
    }
    let months = days / 30;
    if months < 12 {
        return ago(ids::PANELS_HISTORY_AGO_MONTHS, months);
    }
    ago(ids::PANELS_HISTORY_AGO_YEARS, months / 12)
}

/// "Working tree (uncommitted changes)" pseudo-card pinned above the
/// committed history when the active file is dirty. Same visual
/// shape as a `signex_widgets::history_pane` card so it reads as a
/// peer of the actual commits.
fn working_tree_card<'a, M: 'a>(
    i18n: &I18n,
    primary: iced::Color,
    muted: iced::Color,
    border_c: iced::Color,
    bg: Option<iced::Background>,
) -> Element<'a, M> {
    let inner = column![
        text(t!(i18n, ids::PANELS_HISTORY_WORKING_TREE))
            .size(TS.label)
            .color(primary),
        text(t!(i18n, ids::PANELS_HISTORY_UNCOMMITTED))
            .size(TS.body)
            .color(muted),
    ]
    .spacing(SP.xs);
    container(inner)
        .padding([6.0, SP.m])
        .width(Length::Fill)
        .style(move |_theme: &iced::Theme| container::Style {
            background: bg,
            text_color: Some(primary),
            border: Border {
                width: 1.0,
                radius: 3.0.into(),
                color: border_c,
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The relative time reads as the `format!` it replaced (#2059),
    /// numbers without grouping included.
    #[test]
    fn the_relative_time_reads_as_before() {
        let i18n = I18n::en_us();
        let now = Utc::now();
        let shown = |secs: i64| {
            format_relative_simple(&i18n, now - chrono::Duration::seconds(secs), now)
                .into_string()
                .replace(['\u{2068}', '\u{2069}'], "")
        };
        assert_eq!(shown(5), "5s ago");
        assert_eq!(shown(120), "2m ago");
        assert_eq!(shown(3 * 3600), "3h ago");
        assert_eq!(shown(2 * 86_400), "2d ago");
        assert_eq!(shown(65 * 86_400), "2mo ago");
        assert_eq!(shown(1500 * 360 * 86_400), "1500y ago");
    }
}
