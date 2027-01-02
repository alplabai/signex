//! The Messages panel (#86): level chips with counts, the Source and
//! Document filters and a text filter, then the CLASS / DOCUMENT / SOURCE /
//! MESSAGE / TIME table. Copy and Clear sit in the dock title bar
//! (`super::title_actions`). DEBUG and TRACE rows show only when a verbose
//! log level is set. A row that names a sheet offers Show, which opens the
//! sheet and selects the object it names; a plain click does nothing
//! (mockup row 86).

use std::path::PathBuf;

use iced::widget::tooltip::Position as TooltipPosition;
use iced::widget::{Row, column, pick_list};
use signex_i18n::{I18n, MessageId, UserText, ids, t};
use signex_types::schematic::SelectedItem;
use signex_widgets::PickListPlaceholder as _;
use signex_widgets::chips::{ChipMetrics, ChipTone, chip, tag_chip};
use signex_widgets::dropdown_style::GraphiteDropdown as _;

use super::messages_row::{MessageSource, clock_time, document_name, named_documents};
use super::*;
use crate::diagnostics::{DiagnosticEntry, DiagnosticLevel};
use crate::kit::{
    HeaderStyle, RowFace, TableCell, TableColumn, TableEmpty, TableHeader, TableRow, TableSpec,
    table_with, tooltip,
};
use crate::styles::tokens::resolve;
use crate::styles::{PillTone, Spacing, TypeScale, chip_style};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Average advance of a glyph in em, for sizing a column to its longest value.
const GLYPH_ADVANCE_EM: f32 = 0.62;
/// Width of the filter field, in em of the body size.
const FILTER_FIELD_EM: f32 = 20.0;
/// The least the filter field takes on the shared line, in em of the body.
const FILTER_FIELD_MIN_EM: f32 = 10.0;
/// Clock time cells are `HH:MM:SS`.
const TIME_CHARS: usize = 8;
/// How Document, Source and Message share the width Class and Time leave
/// when Document and Source cannot have their measured widths.
const DOCUMENT_PORTION: u16 = 2;
const SOURCE_PORTION: u16 = 2;
const MESSAGE_PORTION: u16 = 4;
/// The least width, in em of the body size, the Message text keeps beside
/// the row's links; a narrower cell puts the links under the text.
const MESSAGE_TEXT_MIN_EM: f32 = 16.0;

/// A level chip: every visible message, or one level.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum MessageLevel {
    #[default]
    All,
    Error,
    Warning,
    Info,
}

impl MessageLevel {
    fn of(level: DiagnosticLevel) -> Option<Self> {
        match level {
            DiagnosticLevel::Error => Some(Self::Error),
            DiagnosticLevel::Warning => Some(Self::Warning),
            DiagnosticLevel::Info => Some(Self::Info),
            DiagnosticLevel::Debug | DiagnosticLevel::Trace => None,
        }
    }
}

/// What the Messages panel shows: view state, never the log itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MessagesView {
    pub level: MessageLevel,
    /// One source, or every source.
    pub source: Option<MessageSource>,
    /// One document, or every document.
    pub document: Option<PathBuf>,
    /// Text a shown message must contain (any case).
    pub query: String,
    /// Clear hides every entry up to this id; the log keeps them.
    pub cleared_through: Option<u64>,
}

/// What the user did in the Messages panel.
#[derive(Debug, Clone, PartialEq)]
pub enum MessagesPanelMsg {
    LevelPicked(MessageLevel),
    SourcePicked(Option<MessageSource>),
    DocumentPicked(Option<PathBuf>),
    QueryEdited(String),
    /// A row's Show: open `document` and select `object` on it.
    ShowPressed {
        document: PathBuf,
        object: Option<SelectedItem>,
    },
    /// Copy in the title bar: the shown rows go to the clipboard.
    Copied,
    /// Clear in the title bar: every message so far is hidden.
    Cleared,
}

impl MessagesView {
    /// Apply a filter event. `newest` is the newest log entry's id, which
    /// Clear hides up to. Copy and Show are the app's (they write the
    /// clipboard, open a sheet).
    pub fn apply(&mut self, msg: MessagesPanelMsg, newest: Option<u64>) {
        match msg {
            MessagesPanelMsg::LevelPicked(level) => self.level = level,
            MessagesPanelMsg::SourcePicked(source) => self.source = source,
            MessagesPanelMsg::DocumentPicked(document) => self.document = document,
            MessagesPanelMsg::QueryEdited(query) => self.query = query,
            MessagesPanelMsg::Cleared => {
                if newest.is_some() {
                    self.cleared_through = newest;
                }
            }
            MessagesPanelMsg::Copied | MessagesPanelMsg::ShowPressed { .. } => {}
        }
    }
}

/// Whether the log level is verbose enough to show DEBUG and TRACE rows.
pub(crate) fn is_verbose(level_label: &str) -> bool {
    matches!(level_label, "debug" | "trace")
}

/// The entries left after Clear and the verbosity rule, newest first.
pub(crate) fn visible<'e>(
    entries: &'e [DiagnosticEntry],
    view: &MessagesView,
    verbose: bool,
) -> Vec<&'e DiagnosticEntry> {
    entries
        .iter()
        .rev()
        .filter(|e| view.cleared_through.is_none_or(|id| e.id > id))
        .filter(|e| verbose || MessageLevel::of(e.level).is_some())
        .collect()
}

/// The visible entries the chips, dropdowns and filter text let through.
/// A document filter lets through only the entries that name that sheet.
pub(crate) fn shown<'e>(
    entries: &'e [DiagnosticEntry],
    view: &MessagesView,
    verbose: bool,
    i18n: &I18n,
) -> Vec<&'e DiagnosticEntry> {
    let query = i18n.fold_for_search(view.query.trim());
    visible(entries, view, verbose)
        .into_iter()
        .filter(|e| {
            view.level == MessageLevel::All || MessageLevel::of(e.level) == Some(view.level)
        })
        .filter(|e| {
            view.source
                .is_none_or(|s| MessageSource::of_code(&e.code) == s)
        })
        .filter(|e| {
            view.document
                .as_ref()
                .is_none_or(|d| e.document.as_ref() == Some(d))
        })
        .filter(|e| query.is_empty() || i18n.fold_for_search(&e.message).contains(&query))
        .collect()
}

/// The chip counts: all visible entries, then errors, warnings and infos.
pub(crate) fn level_counts(visible: &[&DiagnosticEntry]) -> [u32; 4] {
    let count = |level| {
        visible
            .iter()
            .filter(|e| MessageLevel::of(e.level) == Some(level))
            .count() as u32
    };
    [
        visible.len() as u32,
        count(MessageLevel::Error),
        count(MessageLevel::Warning),
        count(MessageLevel::Info),
    ]
}

fn level_id(level: DiagnosticLevel) -> MessageId {
    match level {
        DiagnosticLevel::Error => ids::PANELS_MESSAGES_LEVEL_ERROR,
        DiagnosticLevel::Warning => ids::PANELS_MESSAGES_LEVEL_WARNING,
        DiagnosticLevel::Info => ids::PANELS_MESSAGES_LEVEL_INFO,
        DiagnosticLevel::Debug => ids::PANELS_MESSAGES_LEVEL_DEBUG,
        DiagnosticLevel::Trace => ids::PANELS_MESSAGES_LEVEL_TRACE,
    }
}

/// The shown rows as tab-separated text, for Copy.
pub(crate) fn copy_text(rows: &[&DiagnosticEntry], i18n: &I18n) -> String {
    rows.iter()
        .map(|e| {
            format!(
                "{}\t{}\t{}\t{}",
                t!(i18n, level_id(e.level)).into_string(),
                t!(i18n, MessageSource::of_code(&e.code).id()).into_string(),
                clock_time(e.at),
                e.message
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn messages_msg(msg: MessagesPanelMsg) -> PanelMsg {
    PanelMsg::MessagesView(msg)
}

/// The tone of a level: the row's CLASS pill and the level chip's tag.
fn level_tone(level: DiagnosticLevel) -> PillTone {
    match level {
        DiagnosticLevel::Error => PillTone::Err,
        DiagnosticLevel::Warning => PillTone::Warn,
        DiagnosticLevel::Info => PillTone::Info,
        DiagnosticLevel::Debug | DiagnosticLevel::Trace => PillTone::Neutral,
    }
}

/// Fill and ink of a level chip's tag, from the level's pill tone.
pub(crate) fn level_tag_tone(tokens: &ThemeTokens, level: DiagnosticLevel) -> ChipTone {
    let (fill, ink) = crate::styles::pill_colors(tokens, level_tone(level));
    ChipTone { fill, ink }
}

/// All, then ERROR, WARN and INFO as mono tags in their level's tone, each
/// with its count (mockup row 86).
fn level_chips<'a>(ctx: &'a PanelContext, visible: &[&DiagnosticEntry]) -> Element<'a, PanelMsg> {
    let i18n: &'a I18n = &ctx.i18n;
    let picked = ctx.validation.messages.level;
    let style = chip_style(&ctx.tokens);
    let metrics = ChipMetrics::from_text_size(TS.body);
    let [all, errors, warnings, infos] = level_counts(visible);
    let press = |level| Some(messages_msg(MessagesPanelMsg::LevelPicked(level)));
    let mut chips: Row<Element<'a, PanelMsg>> = Row::new().spacing(metrics.row_gap).push(chip(
        t!(i18n, ids::PANELS_MESSAGES_LEVEL_ALL),
        Some(all),
        picked == MessageLevel::All,
        style,
        metrics,
        i18n,
        press(MessageLevel::All),
    ));
    for (level, diagnostic, count) in [
        (MessageLevel::Error, DiagnosticLevel::Error, errors),
        (MessageLevel::Warning, DiagnosticLevel::Warning, warnings),
        (MessageLevel::Info, DiagnosticLevel::Info, infos),
    ] {
        chips = chips.push(tag_chip(
            t!(i18n, level_id(diagnostic)),
            level_tag_tone(&ctx.tokens, diagnostic),
            None,
            Some(count),
            picked == level,
            style,
            metrics,
            i18n,
            press(level),
        ));
    }
    chips.wrap().vertical_spacing(metrics.row_gap).boxed()
}

/// The filter field: the search glyph and a borderless input in one field
/// frame (mockup row 86).
fn filter_field<'a>(ctx: &'a PanelContext) -> Element<'a, PanelMsg> {
    // This panel's field is sized by its text: body-size glyph, the panel's
    // gaps and the chrome field height, not the kit's 14 / 8 / 6 / 26.
    let look = crate::kit::SearchLook {
        icon: TS.body,
        pad_left: SP.m,
        pad_right: SP.m,
        gap: SP.s,
        height: crate::styles::ChromeMetrics::DEFAULT.field,
        width: Length::FillPortion(2).max(TS.body * FILTER_FIELD_EM),
        ..crate::kit::SearchLook::KIT
    };
    crate::kit::search_field_in(
        &ctx.tokens,
        &look,
        t!(ctx.i18n, ids::PANELS_MESSAGES_FILTER_HINT),
        &ctx.validation.messages.query,
        true,
        |q| messages_msg(MessagesPanelMsg::QueryEdited(q)),
        None,
    )
}

/// One entry of the Source or Document dropdown; `None` is "all".
#[derive(Debug, Clone, PartialEq)]
enum MessagesChoice {
    Source(Option<MessageSource>),
    Document(Option<PathBuf>),
}

fn choice_label(i18n: &I18n, choice: &MessagesChoice) -> String {
    match choice {
        MessagesChoice::Source(None) => t!(i18n, ids::PANELS_MESSAGES_ALL_SOURCES).into_string(),
        MessagesChoice::Source(Some(s)) => t!(i18n, s.id()).into_string(),
        MessagesChoice::Document(None) => {
            t!(i18n, ids::PANELS_MESSAGES_ALL_DOCUMENTS).into_string()
        }
        MessagesChoice::Document(Some(d)) => document_name(d),
    }
}

/// The toolbar: level chips, Source and Document, and the filter field.
fn toolbar<'a>(ctx: &'a PanelContext, visible: &[&DiagnosticEntry]) -> Element<'a, PanelMsg> {
    let i18n: &'a I18n = &ctx.i18n;
    let view = &ctx.validation.messages;
    let mut sources = vec![MessagesChoice::Source(None)];
    let mut present: Vec<MessageSource> = visible
        .iter()
        .map(|e| MessageSource::of_code(&e.code))
        .collect();
    present.sort();
    present.dedup();
    sources.extend(present.into_iter().map(|s| MessagesChoice::Source(Some(s))));
    let mut documents = vec![MessagesChoice::Document(None)];
    documents.extend(
        named_documents(visible)
            .into_iter()
            .map(|d| MessagesChoice::Document(Some(d))),
    );
    let label = move |choice: &MessagesChoice| choice_label(i18n, choice);
    let dropdown = |selected: MessagesChoice, options: Vec<MessagesChoice>, width: Length| {
        pick_list(Some(selected), options, label)
            .graphite()
            .width(width)
            .on_select(|choice: MessagesChoice| match choice {
                MessagesChoice::Source(s) => messages_msg(MessagesPanelMsg::SourcePicked(s)),
                MessagesChoice::Document(d) => messages_msg(MessagesPanelMsg::DocumentPicked(d)),
            })
            .boxed()
    };
    // The filter, then the chips and the dropdowns, on one line while they
    // fit at their natural widths (the filter takes what is left, between
    // its least and its most); otherwise two rows: the chips, then the
    // dropdowns and the filter sharing the width (`FitBar`, as the Command
    // Log's bar). Measured at layout time, never a wrap.
    let middle = row![
        level_chips(ctx, visible),
        dropdown(
            MessagesChoice::Source(view.source),
            sources.clone(),
            Length::Shrink
        ),
        dropdown(
            MessagesChoice::Document(view.document.clone()),
            documents.clone(),
            Length::Shrink
        ),
    ]
    .spacing(SP.s)
    .align_y(iced::Alignment::Center);
    let stacked = column![
        level_chips(ctx, visible),
        row![
            dropdown(
                MessagesChoice::Source(view.source),
                sources,
                Length::FillPortion(1)
            ),
            dropdown(
                MessagesChoice::Document(view.document.clone()),
                documents,
                Length::FillPortion(1)
            ),
            filter_field(ctx),
        ]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill),
    ]
    .spacing(SP.s)
    .width(Length::Fill);
    let bar: Element<'a, PanelMsg> = signex_widgets::FitBar::new(
        filter_field(ctx),
        middle.boxed(),
        Space::new().boxed(),
        stacked.boxed(),
    )
    .field_width(TS.body * FILTER_FIELD_MIN_EM, TS.body * FILTER_FIELD_EM)
    .spacing(SP.s)
    .into();
    container(bar)
        .padding(crate::kit::inset::xy(SP.m, SP.s))
        .width(Length::Fill)
        .clip(true)
        .boxed()
}

/// Width of a column whose longest value is `chars` long at `size`.
fn column_width(chars: usize, size: f32, pad: f32) -> f32 {
    (chars as f32 * size * GLYPH_ADVANCE_EM + 2.0 * pad).ceil()
}

/// Fixed column widths: CLASS, DOCUMENT, SOURCE, TIME, each sized to its
/// longest value or its header.
fn column_widths(i18n: &I18n, rows: &[&DiagnosticEntry]) -> [f32; 4] {
    let chars = |id: MessageId| t!(i18n, id).into_string().chars().count();
    let pad = SP.m;
    let class = rows
        .iter()
        .map(|e| chars(level_id(e.level)) + 2)
        .chain([chars(ids::PANELS_MESSAGES_COLUMN_CLASS)])
        .max()
        .unwrap_or_default();
    let document = rows
        .iter()
        .filter_map(|e| e.document.as_deref())
        .map(|d| document_name(d).chars().count())
        .chain([
            chars(ids::PANELS_MESSAGES_COLUMN_DOCUMENT),
            chars(ids::PANELS_MESSAGES_NO_VALUE),
        ])
        .max()
        .unwrap_or_default();
    let source = rows
        .iter()
        .map(|e| chars(MessageSource::of_code(&e.code).id()))
        .chain([chars(ids::PANELS_MESSAGES_COLUMN_SOURCE)])
        .max()
        .unwrap_or_default();
    let time = TIME_CHARS.max(chars(ids::PANELS_MESSAGES_COLUMN_TIME));
    [
        column_width(class, TS.caption, pad),
        column_width(document, TS.body, pad),
        column_width(source, TS.body, pad),
        column_width(time, TS.body, pad),
    ]
}

fn level_pill<'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    level: DiagnosticLevel,
) -> Element<'a, PanelMsg> {
    container(text(t!(i18n, level_id(level))).size(TS.caption))
        .padding(crate::kit::inset::horizontal(SP.s))
        .style(crate::styles::pill(tokens, level_tone(level)))
        .boxed()
}

/// A row's cell: the content in the cell padding, cut at the cell's edge.
/// The table gives it the column's width.
fn cell<'a>(content: Element<'a, PanelMsg>) -> Element<'a, PanelMsg> {
    container(content)
        .padding(crate::kit::inset::xy(SP.m, SP.xs))
        .width(Length::Fill)
        .clip(true)
        .boxed()
}

/// Face and inks of the Document, Source and Time cells (mockup row 86): the
/// sheet name in mono at full ink, a missing sheet's dash faint, the source
/// in muted ink, the time faint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CellLook {
    pub document_font: iced::Font,
    pub document_ink: iced::Color,
    pub none_ink: iced::Color,
    pub source_ink: iced::Color,
    pub time_ink: iced::Color,
}

pub(crate) fn cell_look(tokens: &ThemeTokens) -> CellLook {
    let r = resolve(tokens);
    CellLook {
        document_font: crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT),
        document_ink: theme_ext::text_primary(tokens),
        none_ink: r.ink4,
        source_ink: r.ink3,
        time_ink: r.ink4,
    }
}

/// The table header (mockup row 86): caption-size labels at medium weight
/// in faint ink on the panel colour, with only the hairline under them.
pub(crate) fn heading_style(tokens: &ThemeTokens) -> HeaderStyle {
    HeaderStyle {
        band: None,
        rule: true,
        text_size: TS.caption,
        ink: resolve(tokens).ink4,
        upper: false,
        medium: true,
        padding: crate::kit::inset::xy(SP.m, SP.xs),
        height: None,
        wrap: true,
        ..HeaderStyle::kit(tokens)
    }
}

/// The Document cell: the file name of the sheet the row names, else a dash.
fn document_text<'a>(
    i18n: &I18n,
    entry: &DiagnosticEntry,
    look: CellLook,
) -> Element<'a, PanelMsg> {
    let cell = match entry.document.as_deref() {
        Some(document) => text(UserText::new(document_name(document))).color(look.document_ink),
        None => text(t!(i18n, ids::PANELS_MESSAGES_NO_VALUE)).color(look.none_ink),
    };
    cell.size(TS.body)
        .font(look.document_font)
        .wrapping(iced::widget::text::Wrapping::None)
        .boxed()
}

/// A Document or Source cell with its whole value on hover: in a narrow
/// dock the column shares the width with Message and can cut the value
/// (#4108). Whether it is cut is known only at layout, so the hint is
/// always there.
fn hinted_cell<'a>(
    tokens: &ThemeTokens,
    content: Element<'a, PanelMsg>,
    full: impl Into<signex_widgets::Label<'a>>,
) -> Element<'a, PanelMsg> {
    tooltip(cell(content), full, tokens, TooltipPosition::Bottom)
}

/// The Document cell; a row that names a sheet shows its name on hover.
fn document_cell<'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    entry: &DiagnosticEntry,
    look: CellLook,
) -> Element<'a, PanelMsg> {
    let content = document_text(i18n, entry, look);
    match entry.document.as_deref() {
        Some(document) => hinted_cell(tokens, content, UserText::new(document_name(document))),
        None => cell(content),
    }
}

/// The Source cell, its name on hover.
fn source_cell<'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    entry: &DiagnosticEntry,
    look: CellLook,
) -> Element<'a, PanelMsg> {
    let source = MessageSource::of_code(&entry.code).id();
    let content = text(t!(i18n, source))
        .size(TS.body)
        .color(look.source_ink)
        .wrapping(iced::widget::text::Wrapping::None)
        .boxed();
    hinted_cell(tokens, content, t!(i18n, source))
}

/// What a row's Show sends: the sheet it names and the object on it.
fn show_message(entry: &DiagnosticEntry) -> Option<MessagesPanelMsg> {
    Some(MessagesPanelMsg::ShowPressed {
        document: entry.document.clone()?,
        object: entry.object,
    })
}

/// The Message cell of a Messages row: the text, then the actions the row
/// offers, if any (`messages_row::row_actions`), and Show when the row names
/// a sheet. Sizes come from `scale`, the live text scale.
fn message_text<'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    entry: &'a DiagnosticEntry,
    ink: iced::Color,
    scale: crate::styles::TextScale,
) -> Element<'a, PanelMsg> {
    use super::messages_row::RowAction;
    let (ts, sp) = (scale.type_scale, scale.spacing);
    let line = move || {
        text(UserText::new(entry.message.as_str()))
            .size(ts.body)
            .color(ink)
            .width(Length::Fill)
    };
    let mut actions = super::messages_row::row_actions(entry);
    if let Some(msg) = show_message(entry) {
        actions.push(RowAction::Button(
            messages_msg(msg),
            ids::PANELS_MESSAGES_SHOW,
        ));
    }
    if actions.is_empty() {
        return line().boxed();
    }
    // The row's links read as accent, underlined, medium (mockup row 86).
    let accent = super::validation_kit::link_ink(tokens);
    let links = || {
        let mut links: Row<Element<'a, PanelMsg>> =
            Row::new().spacing(sp.s).align_y(iced::Alignment::Center);
        for action in actions.clone() {
            links = links.push(match action {
                RowAction::Button(press, label) => {
                    super::validation_kit::link(t!(i18n, label), press, accent)
                }
                RowAction::ReplaceFont { document, family } => {
                    replace_font_list(i18n, document, family)
                }
            });
        }
        links
    };
    // The text wraps in what the links leave beside it while it keeps at
    // least `MESSAGE_TEXT_MIN_EM`; a narrower cell puts the links on their
    // own line under the text, so they never run past the cell's edge
    // (#4108). Measured at layout time (`FitBar`).
    let stacked = column![
        line().boxed(),
        links().wrap().vertical_spacing(sp.xs).boxed(),
    ]
    .spacing(sp.xs)
    .width(Length::Fill);
    signex_widgets::FitBar::new(
        line().boxed(),
        links().boxed(),
        Space::new().boxed(),
        stacked.boxed(),
    )
    .field_width(ts.body * MESSAGE_TEXT_MIN_EM, f32::INFINITY)
    .spacing(sp.s)
    .into()
}

/// Replace with another font... (#3401): the project and installed families
/// other than the missing one; picking one replaces it on the sheet.
fn replace_font_list<'a>(i18n: &I18n, document: PathBuf, family: String) -> Element<'a, PanelMsg> {
    use crate::choice::Choice;
    let choices: Vec<Choice<String>> =
        super::element_properties::font_row::replacement_families(&family)
            .into_iter()
            .map(|name| Choice {
                label: name.clone(),
                value: name,
            })
            .collect();
    pick_list(None::<Choice<String>>, choices, |c: &Choice<String>| {
        c.label.clone()
    })
    .graphite()
    .placeholder_label(t!(i18n, ids::PROJECT_FONTS_REPLACE))
    .on_select(move |c: Choice<String>| PanelMsg::MissingFontActed {
        document: document.clone(),
        family: family.clone(),
        action: super::MissingFontAction::Replace { with: c.value },
    })
    .padding(crate::kit::inset::xy(SP.m, SP.xs))
    .boxed()
}

/// The empty state: centred title, the hint, and the variables in mono.
fn empty_state<'a>(ctx: &'a PanelContext) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let r = resolve(&ctx.tokens);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let words = |id| text(t!(i18n, id)).size(TS.caption).color(r.ink3);
    // Environment variables: code, the same in every language.
    let variable = |name: &'static str| {
        text(UserText::new(name))
            .size(TS.caption)
            .font(mono)
            .color(r.ink3)
    };
    // One line: "Set RUST_LOG=debug or SIGNEX_LOG=debug for verbose output".
    let hint = row![
        words(ids::PANELS_MESSAGES_HINT_SET),
        variable("RUST_LOG=debug"),
        words(ids::PANELS_MESSAGES_HINT_OR),
        variable("SIGNEX_LOG=debug"),
        words(ids::PANELS_MESSAGES_HINT_FOR),
    ]
    .spacing(SP.xs)
    .wrap();
    container(
        column![
            text(t!(i18n, ids::PANELS_MESSAGES_EMPTY))
                .size(TS.body)
                .font(iced::Font {
                    weight: iced::font::Weight::Medium,
                    ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
                })
                .color(theme_ext::text_primary(&ctx.tokens)),
            hint,
        ]
        .spacing(SP.xs)
        .align_x(iced::Alignment::Center),
    )
    .center_x(Length::Fill)
    .padding(SP.xl)
    .boxed()
}

/// The Graphite Messages table under its toolbar.
pub fn view_messages<'a>(ctx: &'a PanelContext) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let view = &ctx.validation.messages;
    let verbose = is_verbose(&ctx.diagnostics_level);
    let visible = visible(&ctx.diagnostics, view, verbose);
    if visible.is_empty() {
        return empty_state(ctx);
    }
    let rows = shown(&ctx.diagnostics, view, verbose, i18n);
    let r = resolve(tokens);
    let (ink3, err_soft) = (r.ink3, r.err_soft);
    let ink = theme_ext::text_primary(tokens);
    let look = cell_look(tokens);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    // Class, Document, Source and Time are as wide as their longest value
    // and Message takes the rest (mockup row 86). In a dock too narrow for
    // that, Document, Source and Message share what Class and Time leave,
    // so the row never runs past the pane's content edge; a Document or
    // Source value that does not fit is clipped and shows whole on hover.
    let [class_w, document_px, source_px, time_w] = column_widths(i18n, &rows);
    let document_w = Length::FillPortion(DOCUMENT_PORTION).max(document_px);
    let source_w = Length::FillPortion(SOURCE_PORTION).max(source_px);
    let message_w = Length::FillPortion(MESSAGE_PORTION);
    let columns = [
        TableColumn::measured(t!(i18n, ids::PANELS_MESSAGES_COLUMN_CLASS), class_w),
        TableColumn::new(t!(i18n, ids::PANELS_MESSAGES_COLUMN_DOCUMENT), document_w),
        TableColumn::new(t!(i18n, ids::PANELS_MESSAGES_COLUMN_SOURCE), source_w),
        TableColumn::new(t!(i18n, ids::PANELS_MESSAGES_COLUMN_MESSAGE), message_w),
        TableColumn::measured(t!(i18n, ids::PANELS_MESSAGES_COLUMN_TIME), time_w),
    ];
    // The `heading_style` header, rows as tall as their content with cells
    // at the top, a rule after every row. The cells bring their own padding
    // and clip (`cell`).
    let spec = TableSpec::default()
        .content_height()
        .header(TableHeader::Styled(heading_style(tokens)))
        .face(RowFace::Plain { radius: 0.0 })
        .cell_padding(iced::Padding::ZERO)
        .align_y(iced::Alignment::Start)
        .trailing_rule(true);
    let none_match = container(
        text(t!(i18n, ids::PANELS_MESSAGES_NONE_MATCH))
            .size(TS.body)
            .color(ink3),
    )
    .padding(crate::kit::inset::xy(SP.m, SP.s))
    .boxed();
    let table_rows = rows
        .into_iter()
        .map(|entry| {
            let cells = vec![
                TableCell::Element(cell(level_pill(tokens, i18n, entry.level))),
                TableCell::Element(document_cell(tokens, i18n, entry, look)),
                TableCell::Element(source_cell(tokens, i18n, entry, look)),
                TableCell::Element(cell(message_text(tokens, i18n, entry, ink, ctx.text_scale))),
                TableCell::Element(cell(
                    text(UserText::new(clock_time(entry.at)))
                        .size(TS.body)
                        .font(mono)
                        .color(look.time_ink)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .boxed(),
                )),
            ];
            let row = TableRow::new(cells);
            match entry.level {
                DiagnosticLevel::Error => row.fill(err_soft),
                _ => row,
            }
        })
        .collect();
    column![
        toolbar(ctx, &visible),
        crate::kit::divider::horizontal(tokens),
        table_with(
            tokens,
            &spec,
            &columns,
            table_rows,
            TableEmpty::Note(none_match)
        ),
    ]
    .width(Length::Fill)
    .boxed()
}

#[cfg(test)]
#[path = "messages_view_tests.rs"]
mod tests;
