//! Details section of the Components panel: the selected row's header,
//! Symbol and Footprint previews and Parameters table. View-only; the data
//! is read off-thread by [`crate::library::details_read::load_details`] and
//! held in `ComponentsPanelState::details`, keyed by the row it was read for.

mod actions;
pub(crate) mod footprint_canvas;
mod graphite;
pub mod preview_view;
pub(crate) mod symbol_canvas;

#[cfg(test)]
mod heads_tests;
#[cfg(test)]
#[path = "pan_app_tests.rs"]
mod pan_app_tests;

use iced::widget::{Column, Space, column, container, pick_list, row};
use iced::{Background, Border, Color, Element, Length, Theme, Widget};
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::{raw, text};

pub(crate) use crate::library::editor::footprint::canvas::PreviewFootprint;
use signex_library::primitive::PrimitiveRef;
use signex_types::schematic::LibSymbol;
use signex_types::theme::ThemeTokens;
use signex_widgets::theme_ext;

use self::preview_view::PreviewPane;
use super::table::FootprintView;
use super::{HINT_TEXT_SIZE, ROW_TEXT_SIZE, SP};
use crate::library::messages::LibraryMessage;
use crate::library::state::{ComponentsPanelRowKey, ComponentsPanelState};

/// Height of the Symbol and Footprint preview boxes.
pub(crate) const PREVIEW_HEIGHT: f32 = HINT_TEXT_SIZE * 12.0;

/// What the details section shows for one row.
#[derive(Debug, Clone)]
pub struct ComponentDetails {
    pub internal_pn: String,
    pub class: String,
    pub lifecycle: String,
    /// The row's lifecycle state, for the Graphite lifecycle pill.
    pub state: signex_library::LifecycleState,
    pub manufacturer: String,
    pub mpn: String,
    pub description: String,
    /// The row binds a footprint (it may still have failed to read).
    pub has_footprint_ref: bool,
    /// `ComponentRow::is_symbol_unbound` / `is_footprint_unbound` (a nil
    /// reference counts as none), for the shared preview tiles.
    pub symbol_unbound: bool,
    pub footprint_unbound: bool,
    pub symbol: Option<LibSymbol>,
    /// The editor's model of the row's default footprint, built once at load.
    pub footprint: Option<PreviewFootprint>,
    /// The row's default footprint, whether or not it could be read (#1234).
    pub default_footprint: Option<PrimitiveRef>,
    /// The row's alternate footprints, read with the rest (#1234).
    pub alternate_footprints: Vec<FootprintOption>,
    /// `(name, value)` of every row parameter.
    pub parameters: Vec<(String, String)>,
    /// Why the symbol or footprint is missing, one line each.
    pub notes: Vec<String>,
}

/// One alternate footprint of the row, with its preview (`None`: it could
/// not be read; the load's notes say why).
#[derive(Debug, Clone)]
pub struct FootprintOption {
    pub reference: PrimitiveRef,
    pub name: String,
    pub preview: Option<PreviewFootprint>,
}

/// One entry of the Footprint picker: a footprint the row offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FootprintChoice {
    pub reference: PrimitiveRef,
    /// The footprint's name, "(default)" appended for the row's default.
    pub label: String,
}

impl std::fmt::Display for FootprintChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

impl ComponentDetails {
    /// The footprints the row offers, the default first, named in `i18n`'s
    /// language. Fewer than two entries means there is nothing to pick.
    pub fn footprint_choices(&self, i18n: &signex_i18n::I18n) -> Vec<FootprintChoice> {
        use signex_i18n::ids;
        let Some(default) = self.default_footprint else {
            return Vec::new();
        };
        let default_name = self.footprint.as_ref().map_or_else(
            || i18n.message_plain(ids::PANELS_COMPONENTS_DETAILS_FOOTPRINT_UNNAMED, &[]),
            |fp| fp.name.clone(),
        );
        let default = FootprintChoice {
            reference: default,
            label: i18n.message_plain(
                ids::PANELS_COMPONENTS_DETAILS_FOOTPRINT_DEFAULT,
                &[("name", default_name.into())],
            ),
        };
        std::iter::once(default)
            .chain(self.alternate_footprints.iter().map(|a| FootprintChoice {
                reference: a.reference,
                label: a.name.clone(),
            }))
            .collect()
    }

    /// The footprint the picker shows: `pick` when the row offers it, else
    /// the default.
    pub fn shown_footprint(
        &self,
        pick: Option<&PrimitiveRef>,
        i18n: &signex_i18n::I18n,
    ) -> Option<FootprintChoice> {
        let choices = self.footprint_choices(i18n);
        pick.and_then(|p| choices.iter().find(|c| c.reference == *p))
            .or_else(|| choices.first())
            .cloned()
    }

    /// The preview of the footprint `pick` names (the default when `None` or
    /// not offered), and whether that footprint could not be read.
    pub fn footprint_preview(&self, pick: Option<&PrimitiveRef>) -> Option<&PreviewFootprint> {
        let alternate =
            pick.and_then(|p| self.alternate_footprints.iter().find(|a| a.reference == *p));
        match alternate {
            Some(alternate) => alternate.preview.as_ref(),
            None => self.footprint.as_ref(),
        }
    }
}

/// The selected row's details or the read filling them.
#[derive(Debug, Clone, Default)]
pub struct DetailsState {
    /// The row the data below was requested for.
    pub key: Option<ComponentsPanelRowKey>,
    pub loaded: Option<Box<ComponentDetails>>,
    pub error: Option<String>,
    /// The row's `(updated, content hash)` when the read started; a later
    /// difference means the row was saved and the details are stale.
    pub stamp: Option<RowStamp>,
    /// Counts the reads started; a result carrying an older number is
    /// dropped, so a slow read never overwrites a newer one.
    pub generation: u64,
    /// A read is running. `loaded` keeps showing meanwhile.
    pub reloading: bool,
}

/// What identifies one saved state of a row.
pub type RowStamp = (chrono::DateTime<chrono::Utc>, [u8; 32]);

impl DetailsState {
    /// A read for the shown row is still running.
    pub fn in_flight(&self) -> bool {
        self.reloading
    }

    /// The shown data is current for `stamp` and needs no read.
    pub fn is_fresh(&self, key: &ComponentsPanelRowKey, stamp: Option<RowStamp>) -> bool {
        self.key.as_ref() == Some(key)
            && self.loaded.is_some()
            && self.error.is_none()
            && self.stamp == stamp
    }

    /// Start a read of `key` and return its generation. Another row's data
    /// is dropped; the same row's stays shown until the result lands.
    pub fn begin(&mut self, key: ComponentsPanelRowKey, stamp: Option<RowStamp>) -> u64 {
        if self.key.as_ref() != Some(&key) {
            self.loaded = None;
        }
        self.key = Some(key);
        self.error = None;
        self.stamp = stamp;
        self.reloading = true;
        self.generation += 1;
        self.generation
    }

    /// Store a finished read. A result for another row or an older read is
    /// dropped; returns whether it was kept. A failed read keeps the data
    /// already shown and adds the error.
    pub fn finish(
        &mut self,
        key: &ComponentsPanelRowKey,
        generation: u64,
        result: Result<Box<ComponentDetails>, String>,
    ) -> bool {
        if self.key.as_ref() != Some(key) || self.generation != generation {
            return false;
        }
        self.reloading = false;
        match result {
            Ok(details) => self.loaded = Some(details),
            Err(why) => self.error = Some(why),
        }
        true
    }

    /// End the read of `key` with no data and no reader text, for a caller
    /// that keeps its own typed reason. Dropped like [`Self::finish`].
    pub fn end_read(&mut self, key: &ComponentsPanelRowKey, generation: u64) -> bool {
        if self.key.as_ref() != Some(key) || self.generation != generation {
            return false;
        }
        self.reloading = false;
        true
    }
}

/// The details section for the panel's selected row.
pub(crate) fn view<'a>(
    panel: &'a ComponentsPanelState,
    library_name: Option<&'a str>,
    tokens: &'a ThemeTokens,
    canvas_colors: &signex_types::theme::CanvasColors,
    grid: symbol_canvas::SheetGrid,
    device_px_per_logical_px: f32,
    i18n: &signex_i18n::I18n,
) -> Element<'a, LibraryMessage> {
    use signex_i18n::{ids, t};
    let muted = crate::styles::tokens::resolve(tokens).ink4;

    let empty = |message: signex_widgets::Label<'a>, color: Color| -> Element<'a, LibraryMessage> {
        container(text(message).size(HINT_TEXT_SIZE).color(color))
            .padding([SP.s, 10.0])
            .width(Length::Fill)
            .boxed()
    };
    let note = |id| t!(i18n, id).into();
    if panel.selected.is_none() {
        return empty(note(ids::PANELS_COMPONENTS_DETAILS_SELECT), muted);
    }
    let Some(d) = panel.details.loaded.as_deref() else {
        return match &panel.details.error {
            // raw: the load error is worded by the library reader (#2061).
            Some(why) => empty(raw(why.as_str()), theme_ext::error_color(tokens)),
            None => empty(note(ids::PANELS_COMPONENTS_DETAILS_LOADING), muted),
        };
    };

    let mut col: Column<Element<'a, LibraryMessage>> = column![].spacing(SP.s).width(Length::Fill);
    if let Some(why) = &panel.details.error {
        col = col.push(
            // raw: the load error is worded by the library reader (#2061).
            text(raw(why.as_str()))
                .size(ROW_TEXT_SIZE)
                .color(theme_ext::error_color(tokens))
                .boxed(),
        );
    }
    let maker = match (d.manufacturer.trim(), d.mpn.trim()) {
        ("", "") => String::new(),
        (m, "") => m.to_owned(),
        ("", p) => p.to_owned(),
        (m, p) => format!("{m} — {p}"),
    };
    let subtitle: Option<signex_widgets::Label<'a>> =
        match (d.description.trim(), library_name.map(str::trim)) {
            (description, Some(library)) if !description.is_empty() && !library.is_empty() => Some(
                t!(
                    i18n,
                    ids::PANELS_COMPONENTS_DETAILS_SUBTITLE,
                    "description" => description.to_owned(),
                    "library" => library.to_owned()
                )
                .into(),
            ),
            ("", Some(library)) if !library.is_empty() => {
                Some(signex_i18n::UserText::new(library.to_owned()).into())
            }
            _ => None,
        };
    let place = panel.selected.as_ref().map_or_else(
        || Space::new().boxed(),
        |key| place_button(key, tokens, i18n),
    );
    col = col.push(graphite::header_card(d, maker, subtitle, place, tokens));
    col = col.push(actions::buttons(panel, tokens, i18n));
    let title = |label| graphite::section_label(t!(i18n, label), tokens);

    // Symbol and Footprint side by side, each under its label.
    let symbol_preview = match &d.symbol {
        Some(symbol) => preview_box(
            symbol_canvas::viewed_symbol(symbol_canvas::ViewedSymbolSpec {
                lib: symbol.clone(),
                colors: *canvas_colors,
                grid,
                height: PREVIEW_HEIGHT,
                device_px_per_logical_px,
                view: panel.preview_views.of(PreviewPane::Symbol),
                wheel_mode: panel.wheel_mode,
            })
            .map(|gesture| {
                LibraryMessage::ComponentsPanelPreviewMoved(PreviewPane::Symbol, gesture)
            })
            .boxed(),
            tokens,
        ),
        None => empty(note(ids::PANELS_COMPONENTS_DETAILS_NO_SYMBOL), muted),
    };

    // The pick belongs to the selected row only (#1234).
    let pick = panel
        .footprint_pick
        .as_ref()
        .filter(|(key, _)| panel.selected.as_ref() == Some(key))
        .map(|(_, reference)| reference);
    let shown = d.shown_footprint(pick, i18n);
    let choices = d.footprint_choices(i18n);
    let preview = d.footprint_preview(shown.as_ref().map(|c| &c.reference));
    let isometric = panel.table.footprint_view == FootprintView::Isometric;
    let footprint_preview = match preview {
        Some(fp) if isometric => preview_box(
            container(fp.isometric())
                .width(Length::Fill)
                .height(PREVIEW_HEIGHT)
                .boxed(),
            tokens,
        ),
        Some(fp) => preview_box(
            footprint_canvas::viewed_footprint(
                fp,
                tokens,
                panel.preview_views.of(PreviewPane::Footprint),
                panel.wheel_mode,
                PREVIEW_HEIGHT,
            )
            .map(|gesture| {
                LibraryMessage::ComponentsPanelPreviewMoved(PreviewPane::Footprint, gesture)
            })
            .boxed(),
            tokens,
        ),
        None if d.has_footprint_ref => empty(
            note(ids::PANELS_COMPONENTS_DETAILS_FOOTPRINT_UNREADABLE),
            muted,
        ),
        None => empty(note(ids::PANELS_COMPONENTS_DETAILS_NO_FOOTPRINT), muted),
    };
    // Both heads are one height, centred, so SYMBOL and FOOTPRINT share a
    // baseline whether or not the head carries the 2D / 3D switch.
    let half = |head: Element<'a, LibraryMessage>,
                preview: Element<'a, LibraryMessage>|
     -> Element<'a, LibraryMessage> {
        let head = container(head)
            .height(crate::kit::metrics::BUTTON_SMALL_HEIGHT)
            .center_y(crate::kit::metrics::BUTTON_SMALL_HEIGHT);
        column![head, preview]
            .spacing(SP.xs)
            .width(Length::FillPortion(1))
            .boxed()
    };
    // The Footprint label carries the 2D / 3D switch at its right end.
    let footprint_head = row![
        title(ids::PANELS_COMPONENTS_DETAILS_FOOTPRINT),
        actions::footprint_switch(panel.table.footprint_view, tokens, i18n),
    ]
    .align_y(iced::Alignment::Center)
    .boxed();
    col = col.push(
        row![
            half(title(ids::PANELS_COMPONENTS_DETAILS_SYMBOL), symbol_preview),
            half(footprint_head, footprint_preview),
        ]
        .spacing(SP.m)
        .width(Length::Fill)
        .boxed(),
    );

    // The footprint the next placement uses, "(default)" marked.
    if choices.len() >= 2 {
        col = col.push(
            pick_list(shown.clone(), choices, |choice: &FootprintChoice| {
                choice.to_string()
            })
            .graphite()
            .on_select(|choice: FootprintChoice| {
                LibraryMessage::ComponentsPanelFootprintPicked(choice.reference)
            })
            .width(Length::Fill)
            .boxed(),
        );
    } else if let Some(fp) = &d.footprint {
        col = col.push(
            text(signex_i18n::UserText::new(fp.name.as_str()))
                .size(ROW_TEXT_SIZE)
                .color(muted)
                .boxed(),
        );
    }
    for line in &d.notes {
        col = col.push(
            // raw: the notes are worded in English by the details reader (#2061).
            text(raw(line.as_str()))
                .size(HINT_TEXT_SIZE)
                .color(muted)
                .boxed(),
        );
    }

    col = col.push(parameters_section(&panel.table, tokens, i18n));
    col = col.push(Space::new().height(SP.m).boxed());

    // The scroller keeps both side insets and the bar's room: no side pad here.
    let page_pad = iced::Padding {
        top: SP.s,
        bottom: SP.s,
        ..iced::Padding::ZERO
    };
    crate::kit::pane_scroll(
        tokens,
        container(col).padding(page_pad).width(Length::Fill).boxed(),
    )
    .boxed()
}

/// The Parameters section (mockup row 52): its label, the pinned
/// parameters (all of them under Show all), then Show all and the
/// References and Part Choices. When the part has parameters but none is
/// pinned, the table is left out and the Show all line stands alone: "No
/// parameters." is only for a part that has none (#3236).
pub(crate) fn parameters_section<'a>(
    table: &'a crate::panels::components_panel::table::ComponentsTable,
    tokens: &'a ThemeTokens,
    i18n: &signex_i18n::I18n,
) -> Element<'a, LibraryMessage> {
    use signex_i18n::{ids, t};
    let title = |label| graphite::section_label(t!(i18n, label), tokens);
    let (lines, more) = crate::panels::components_panel::table::detail_lines(table, i18n);
    let mut col: Column<Element<'a, LibraryMessage>> =
        column![title(ids::PANELS_COMPONENTS_DETAILS_PARAMETERS)]
            .spacing(SP.s)
            .width(Length::Fill);
    if !lines.is_empty() || more.is_none() {
        col = col.push(graphite::parameter_table(lines, tokens, i18n));
    }
    col.push(crate::panels::components_panel::table::details_extras(
        table, more, title, tokens, i18n,
    ))
    .boxed()
}

/// Border width of the preview box, px.
const PREVIEW_BORDER_WIDTH: f32 = 1.0;

/// A bordered panel-coloured box around a preview.
pub(crate) fn preview_box<'a, M: 'a>(
    inner: Element<'a, M>,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    let bg = crate::styles::ti(tokens.panel_bg);
    let border_c = theme_ext::border_color(tokens);
    let radius = crate::styles::Radii::GRAPHITE.control;
    container(inner)
        .width(Length::Fill)
        // Inset by the border so a preview's own fill leaves the stroke and
        // the rounded corners visible.
        .padding(PREVIEW_BORDER_WIDTH)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                width: PREVIEW_BORDER_WIDTH,
                radius: radius.into(),
                color: border_c,
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// The primary Place of the details title: the row menu's Place for `key`.
fn place_button<'a>(
    key: &ComponentsPanelRowKey,
    tokens: &ThemeTokens,
    i18n: &signex_i18n::I18n,
) -> Element<'a, LibraryMessage> {
    use signex_i18n::{ids, t};
    let ink = crate::styles::tokens::resolve(tokens).primary_ink;
    signex_widgets::button(
        text(t!(i18n, ids::PANELS_COMPONENTS_PLACE))
            .size(HINT_TEXT_SIZE)
            .color(ink),
    )
    .padding([SP.xs, SP.m])
    .on_press(LibraryMessage::ComponentsPanelPlace {
        library_path: key.library_path.clone(),
        table: key.table.clone(),
        row_id: key.row_id,
    })
    .style(crate::styles::primary_button(tokens))
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u128) -> ComponentsPanelRowKey {
        ComponentsPanelRowKey {
            library_path: "lib.snxlib".into(),
            table: "t".into(),
            row_id: signex_library::RowId::from_uuid(uuid::Uuid::from_u128(n)),
        }
    }

    #[test]
    fn a_result_for_a_row_no_longer_awaited_is_dropped() {
        let mut state = DetailsState::default();
        let first = state.begin(key(1), None);
        let second = state.begin(key(2), None);
        assert!(!state.finish(&key(1), first, Err("late".into())));
        assert!(state.error.is_none());
        assert!(state.finish(&key(2), second, Err("now".into())));
        assert_eq!(state.error.as_deref(), Some("now"));
    }

    /// #2059: the row's own footprint reads "{name} (default)", or
    /// "Default (default)" when unread, in en-US, and follows the language.
    #[test]
    fn the_default_footprint_entry_follows_the_language() {
        let reference = PrimitiveRef::new(uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2));
        let details = ComponentDetails {
            internal_pn: String::new(),
            class: String::new(),
            lifecycle: String::new(),
            state: signex_library::LifecycleState::Draft,
            manufacturer: String::new(),
            mpn: String::new(),
            description: String::new(),
            has_footprint_ref: true,
            symbol_unbound: false,
            footprint_unbound: false,
            symbol: None,
            footprint: None,
            default_footprint: Some(reference),
            alternate_footprints: vec![FootprintOption {
                reference: PrimitiveRef::new(uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(3)),
                name: "SOT-23".into(),
                preview: None,
            }],
            parameters: Vec::new(),
            notes: Vec::new(),
        };
        let en = signex_i18n::I18n::en_us();
        let labels: Vec<String> = details
            .footprint_choices(&en)
            .into_iter()
            .map(|c| c.label)
            .collect();
        assert_eq!(labels, ["Default (default)", "SOT-23"]);
        let xa = signex_i18n::I18n::new(&signex_i18n::LanguagePref::Locale("en-XA".into()));
        let shown = details.shown_footprint(None, &xa).expect("the default");
        assert_eq!(shown.reference, reference);
        let unnamed = xa.message_plain(
            signex_i18n::ids::PANELS_COMPONENTS_DETAILS_FOOTPRINT_UNNAMED,
            &[],
        );
        assert_eq!(
            shown.label,
            xa.message_plain(
                signex_i18n::ids::PANELS_COMPONENTS_DETAILS_FOOTPRINT_DEFAULT,
                &[("name", unnamed.into())]
            )
        );
        assert!(!shown.label.ends_with(" (default)"), "{}", shown.label);
    }

    #[test]
    fn an_older_read_of_the_same_row_is_dropped() {
        let mut state = DetailsState::default();
        let a1 = state.begin(key(1), None);
        let _b = state.begin(key(2), None);
        let a2 = state.begin(key(1), None);
        assert!(!state.finish(&key(1), a1, Err("old".into())));
        assert!(state.finish(&key(1), a2, Err("new".into())));
        assert_eq!(state.error.as_deref(), Some("new"));
    }
}
