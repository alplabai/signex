//! The toolbar (mockup row 195): Source | Split | Preview, then Insert
//! reference, Calculation, Measurement, Figure and Block (its dropdown
//! under it: the annotation blocks, Python cell and Timing diagram ▸ with
//! its templates' cascade, #3522), and at the end Annotations (#3386),
//! Export PDF… and Save (Ctrl+S). With no notebook the view switch and
//! Export PDF are greyed.

use iced::widget::{row, svg};
use iced::{Element, Length, Widget as _};
use iced_aw::DropDown;
use iced_aw::drop_down::Alignment as DropAlignment;
use signex_i18n::{MessageId, ids, t};
use signex_notebook::{AnnotationKind, Insertion};
use signex_types::theme::ThemeId;
use signex_widgets::doc_tab_shell::Toolbar;
use signex_widgets::press_outside::PressOutside;
use signex_widgets::segmented::segmented_disabled;
use signex_widgets::{button, segmented, text};

use super::{Look, SP, TS};
use crate::app::Message;
use crate::app::notebook_tab::{Load, NotebookMsg, NotebookTab, ViewMode};
use crate::kit::MenuItem;
use crate::panels::graphite::hint_tooltip;
use crate::styles::ti;
use crate::styles::tokens::resolve;

/// Save's shortcut as the keymap spells it; shown as this OS writes it.
const SAVE_SHORTCUT: &str = "Mod+S";

/// The theme the one-ink registry glyphs are fetched for; the ink tints them.
const GLYPH_THEME: ThemeId = ThemeId::GraphiteDark;
/// The mockup's toolbar glyphs (`i-link`, `i-calc`, `i-meas`, `i-fig`,
/// `i-pdf`), which the icon registry has no line art for.
const LINK_GLYPH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.3" stroke-linecap="round"><path d="M6.5 9.5l3-3M5.2 7.3L4 8.5a2.3 2.3 0 003.3 3.3l1.2-1.2M10.8 8.7L12 7.5a2.3 2.3 0 00-3.3-3.3L7.5 5.4"/></svg>"##;
const CALC_GLYPH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.3" stroke-linecap="round"><rect x="3" y="1.8" width="10" height="12.4" rx="1.5"/><path d="M5.5 4.8h5M5.5 8h1M8 8h1M10.5 8h.1M5.5 10.8h1M8 10.8h1M10.5 10.8h.1"/></svg>"##;
const MEAS_GLYPH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.3" stroke-linecap="round"><path d="M2.5 11.5a5.5 5.5 0 0111 0"/><path d="M8 11.5l2.6-3.6" stroke-width="1.4"/><circle cx="8" cy="11.5" r="1" fill="#000" stroke="none"/></svg>"##;
const FIG_GLYPH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.3"><rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="M2.5 11l3.5-3.5 2.5 2.5 2-2 3 3" stroke-width="1.2" stroke-linejoin="round"/><circle cx="10.5" cy="6" r="1.1" fill="#000" stroke="none"/></svg>"##;
const PDF_GLYPH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-linejoin="round"><path d="M3.5 1.8h6L12.5 5v9.2h-9z" stroke-width="1.3"/><path d="M5.5 10.5h5M8 6.2v4.3M6.3 8.8L8 10.5l1.7-1.7" stroke-width="1.2" stroke-linecap="round"/></svg>"##;

/// The Block dropdown's width, in body-text ems.
const BLOCK_MENU_EMS: f32 = 10.0;

/// The Block dropdown's rows, in order (Q26: the Python cell is written
/// even before a runtime can run it).
pub(super) const BLOCK_ROWS: [(Insertion, MessageId); 7] = [
    (
        Insertion::Block(AnnotationKind::Note),
        ids::NOTEBOOK_TAB_BLOCK_NOTE,
    ),
    (
        Insertion::Block(AnnotationKind::Issue),
        ids::NOTEBOOK_TAB_BLOCK_ISSUE,
    ),
    (
        Insertion::Block(AnnotationKind::Decision),
        ids::NOTEBOOK_TAB_BLOCK_DECISION,
    ),
    (
        Insertion::Block(AnnotationKind::Bug),
        ids::NOTEBOOK_TAB_BLOCK_BUG,
    ),
    (
        Insertion::Block(AnnotationKind::Hazard),
        ids::NOTEBOOK_TAB_BLOCK_HAZARD,
    ),
    (
        Insertion::Block(AnnotationKind::Warning),
        ids::NOTEBOOK_TAB_BLOCK_WARNING,
    ),
    (Insertion::PythonCell, ids::NOTEBOOK_TAB_BLOCK_PYTHON),
];

pub(super) fn view<'a>(look: Look<'a>, tab: &'a NotebookTab) -> Toolbar<'a, Message> {
    let open = look.doc.load == Load::Open;
    let editable = open && !look.doc.is_read_only();
    let id = look.id;
    let lift = |item: Element<'a, NotebookMsg>| item.map(Message::from).boxed();
    let mut bar = Toolbar::new().push(lift(views(look, tab, open)));
    if editable {
        bar = bar
            .separator()
            .push(lift(tool(
                look,
                ids::NOTEBOOK_TAB_INSERT_REFERENCE,
                Some(NotebookMsg::PickerOpened { project_id: id }),
            )))
            .push(lift(insert(
                look,
                ids::NOTEBOOK_TAB_INSERT_CALCULATION,
                Insertion::Block(AnnotationKind::Calculation),
            )))
            .push(lift(insert(
                look,
                ids::NOTEBOOK_TAB_INSERT_MEASUREMENT,
                Insertion::Block(AnnotationKind::Measurement),
            )))
            .push(lift(insert(
                look,
                ids::NOTEBOOK_TAB_INSERT_FIGURE,
                Insertion::Figure,
            )))
            .push(lift(block_dropdown(look, tab)));
    }
    // #2977, Q69: Run cell while the cursor is in a cell, Run all, Stop.
    // Where cells do not run there are no Run buttons, so no separator either.
    if open && look.cells.runs_here() {
        let in_cell = tab.cursor_in_cell(look.doc);
        bar = bar.separator();
        for item in crate::app::notebook_cells::views::toolbar_buttons(
            look.i18n,
            look.tokens,
            id,
            &tab.cells,
            in_cell,
            look.cells.runs_here(),
        ) {
            bar = bar.push(item);
        }
    }
    // #3386: opens the Annotations panel, as View ▸ Panels ▸ Annotations
    // does (Q3); shown on a read-only notebook too, it edits nothing (Q4).
    bar = bar.push_end(annotations_button(look));
    // The export reads the notebook as saved, so it waits for a file.
    let saved = look
        .doc
        .file
        .is_some()
        .then_some(Message::from(NotebookMsg::ExportPdfRequested {
            project: Some(id),
        }));
    // A bordered button with the PDF glyph: Save is the one primary (mockup
    // row 195).
    let export = hint_tooltip(
        crate::kit::glyph_button(
            look.tokens,
            crate::kit::GlyphButtonKind::Small,
            Some(crate::icons::static_glyph(PDF_GLYPH)),
            look.t(ids::NOTEBOOK_TAB_EXPORT_PDF),
            saved,
        ),
        look.t(ids::NOTEBOOK_TAB_EXPORT_PDF_TIP),
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    );
    bar = bar.push_end(export);
    if open {
        bar = bar.push_end(lift(save_button(look, tab)));
    }
    bar
}

/// Annotations: the View menu's Annotations panel row, from the tab.
fn annotations_button<'a>(look: Look<'a>) -> Element<'a, Message> {
    let open = Message::Menu(crate::menu_bar::MenuMessage::OpenAnnotationsPanel);
    hint_tooltip(
        crate::kit::button::small_face(
            look.tokens,
            text(look.t(ids::NOTEBOOK_TAB_ANNOTATIONS))
                .size(TS.dense)
                .boxed(),
            Some(open),
        ),
        look.t(ids::NOTEBOOK_TAB_ANNOTATIONS_TIP),
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    )
}

/// Source | Split | Preview; greyed with no notebook.
fn views<'a>(look: Look<'a>, tab: &NotebookTab, open: bool) -> Element<'a, NotebookMsg> {
    let id = look.id;
    let cells: Vec<(ViewMode, signex_widgets::Label<'a>)> = ViewMode::ALL
        .into_iter()
        .map(|view| (view, look.t(view_label(view)).into()))
        .collect();
    let style = resolve(look.tokens).segmented(TS.dense);
    if open {
        segmented(cells, tab.view, style, move |view| {
            NotebookMsg::ViewPicked {
                project_id: id,
                view,
            }
        })
    } else {
        segmented_disabled(cells, tab.view, style)
    }
}

pub(super) fn view_label(view: ViewMode) -> MessageId {
    match view {
        ViewMode::Source => ids::NOTEBOOK_TAB_VIEW_SOURCE,
        ViewMode::Split => ids::NOTEBOOK_TAB_VIEW_SPLIT,
        ViewMode::Preview => ids::NOTEBOOK_TAB_VIEW_PREVIEW,
    }
}

/// An insert button.
fn insert<'a>(look: Look<'a>, label: MessageId, insertion: Insertion) -> Element<'a, NotebookMsg> {
    let message = NotebookMsg::InsertPressed {
        project_id: look.id,
        insertion,
    };
    tool(look, label, Some(message))
}

/// The leading glyph of a tool (mockup row 195).
fn glyph_of(label: MessageId) -> Option<svg::Handle> {
    let bytes = match label {
        ids::NOTEBOOK_TAB_INSERT_REFERENCE => LINK_GLYPH,
        ids::NOTEBOOK_TAB_INSERT_CALCULATION => CALC_GLYPH,
        ids::NOTEBOOK_TAB_INSERT_MEASUREMENT => MEAS_GLYPH,
        ids::NOTEBOOK_TAB_INSERT_FIGURE => FIG_GLYPH,
        ids::NOTEBOOK_TAB_INSERT_BLOCK => {
            return Some(crate::icons::icon_chrome_more(GLYPH_THEME));
        }
        _ => return None,
    };
    Some(crate::icons::static_glyph(bytes))
}

/// A bordered toolbar button: its glyph, its label, and a chevron on the
/// two that open a picker or a menu (Insert reference, Block).
fn tool<'a>(
    look: Look<'a>,
    label: MessageId,
    on_press: Option<NotebookMsg>,
) -> Element<'a, NotebookMsg> {
    let ink = ti(look.tokens.text);
    let side = crate::kit::metrics::BUTTON_GLYPH;
    let mut face = iced::widget::Row::<Element<'a, NotebookMsg>>::new()
        .spacing(crate::kit::metrics::BUTTON_GAP)
        .align_y(iced::Alignment::Center);
    if let Some(glyph) = glyph_of(label) {
        face = face.push(crate::styles::tinted_glyph(glyph, side, ink));
    }
    face = face.push(text(look.t(label)).size(TS.dense).color(ink).boxed());
    if matches!(
        label,
        ids::NOTEBOOK_TAB_INSERT_REFERENCE | ids::NOTEBOOK_TAB_INSERT_BLOCK
    ) {
        let chevron = crate::icons::icon_chrome_chevron_down(GLYPH_THEME);
        face = face.push(crate::styles::tinted_glyph(chevron, side, ink));
    }
    crate::kit::button::small_face(look.tokens, face.boxed(), on_press)
}

/// Block, with its dropdown under it while `block_menu` is open (#3100,
/// mockup row 195). A press off the open dropdown closes it, the Block
/// button included: the button sends nothing while it is open, so that
/// press cannot open it again on release.
fn block_dropdown<'a>(look: Look<'a>, tab: &NotebookTab) -> Element<'a, NotebookMsg> {
    let toggle = NotebookMsg::BlockMenuToggled {
        project_id: look.id,
    };
    let open = tab.block_menu;
    let face = tool(
        look,
        ids::NOTEBOOK_TAB_INSERT_BLOCK,
        (!open).then_some(toggle.clone()),
    );
    // #3522: Timing diagram ▸ opens the templates' cascade beside the menu.
    let mut menus = row![block_menu(look, tab.timing.cascade)]
        .spacing(crate::kit::metrics::MENU_CASCADE_GAP)
        .align_y(iced::Alignment::Start);
    if tab.timing.cascade {
        menus = menus.push(super::timing::cascade(look));
    }
    let list = PressOutside::new(menus.boxed(), open.then_some(toggle)).boxed();
    DropDown::new(face, list, open)
        .width(Length::Shrink)
        .alignment(DropAlignment::Bottom)
        .offset(SP.xs)
        .boxed()
}

/// The Block dropdown (mockup row 230): the annotation blocks, then the
/// computed ones, Python cell and Timing diagram ▸, on the kit menu.
fn block_menu<'a>(look: Look<'a>, cascade: bool) -> Element<'a, NotebookMsg> {
    let id = look.id;
    let row_of = |(insertion, label): (Insertion, MessageId)| {
        MenuItem::row(
            look.t(label),
            NotebookMsg::InsertPressed {
                project_id: id,
                insertion,
            },
        )
    };
    let (annotations, computed) = BLOCK_ROWS.split_at(BLOCK_ROWS.len() - 1);
    let mut items = vec![MenuItem::head(look.t(ids::NOTEBOOK_TAB_BLOCK_ANNOTATIONS))];
    items.extend(annotations.iter().cloned().map(row_of));
    items.push(MenuItem::head(look.t(ids::NOTEBOOK_TAB_BLOCK_COMPUTED)));
    items.extend(computed.iter().cloned().map(row_of));
    items.push(MenuItem::cascade(
        look.t(ids::NOTEBOOK_TAB_BLOCK_TIMING),
        cascade,
        NotebookMsg::Timing(crate::app::notebook_tab::TimingMsg::CascadeToggled { project_id: id }),
    ));
    crate::kit::menu(look.tokens, items, TS.body * BLOCK_MENU_EMS)
}

/// Save, the primary action, with its shortcut; greyed while the text is
/// saved or the file is read-only.
fn save_button<'a>(look: Look<'a>, _tab: &NotebookTab) -> Element<'a, NotebookMsg> {
    let doc = look.doc;
    let can_save = doc.is_unsaved() && !doc.saving && !doc.is_read_only();
    let chip = crate::kit::key_cap(
        look.tokens,
        signex_i18n::UserText::new(crate::keymap::shown_in(SAVE_SHORTCUT, look.i18n)),
    );
    let label = iced::widget::row![text(look.t(ids::NOTEBOOK_TAB_SAVE)).size(TS.dense), chip]
        .spacing(crate::kit::metrics::BUTTON_GAP)
        .align_y(iced::Alignment::Center);
    let face = button(crate::kit::button::centred(label))
        .padding(crate::kit::button::size(true).padding)
        .height(crate::kit::button::size(true).height)
        .style(crate::styles::primary_button(look.tokens))
        .on_press_maybe(can_save.then_some(NotebookMsg::SavePressed {
            project_id: look.id,
        }));
    hint_tooltip(
        face.boxed(),
        t!(
            look.i18n,
            ids::NOTEBOOK_TAB_SAVE_TIP,
            "key" => crate::keymap::shown_in(SAVE_SHORTCUT, look.i18n)
        ),
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    )
}
