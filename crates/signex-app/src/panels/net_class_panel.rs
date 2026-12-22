//! Properties panel — the project's net-class table (#1042).
//!
//! Pure view plus the message and state types it needs. Every edit is a
//! [`NetClassMsg`] that the dock handler turns into a
//! `signex_engine::NetClassCommand`; nothing here mutates the table.

use super::*;
use crate::choice::{Choice, chosen};
use crate::icons;
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, ti};
use signex_i18n::{I18n, Localized, MessageId, ids, t};
use signex_types::net_class::{NetClass, NetLineStyle, format_hex_color};
use signex_types::theme::ThemeId;

/// Default type / spacing scales; equal to the old literals at the default size.
const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// A text field of the selected class. Edited as a draft and committed on
/// Enter, so one edit is one undo step rather than one per keystroke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetClassField {
    Name,
    Color,
    Width,
    Nets,
    Patterns,
}

#[derive(Debug, Clone)]
pub enum NetClassMsg {
    Add,
    RemoveSelected,
    Select(usize),
    Draft(NetClassField, String),
    Commit(NetClassField),
    /// The class's line style; `None` is Default (inherit the project's).
    SetLine(Option<NetLineStyle>),
    /// Put `net` in `class` (and out of every other class's exact list), or
    /// in no class for `None`, in `project`'s table. Sent from a selected net
    /// label's Properties; `project` is the one that label's sheet belongs
    /// to, which is not necessarily the active project.
    AssignNet {
        project: crate::app::ProjectId,
        net: String,
        class: Option<String>,
    },
    MoveUp,
    MoveDown,
    Undo,
    Redo,
}

/// Text buffers for the selected class's fields.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetClassDraft {
    pub name: String,
    pub color: String,
    pub width: String,
    pub nets: String,
    pub patterns: String,
}

impl NetClassDraft {
    pub fn from_class(class: &NetClass) -> Self {
        Self {
            name: class.name.clone(),
            color: class.style.color.map(format_hex_color).unwrap_or_default(),
            width: class
                .style
                .wire_width_mm
                .map(|w| w.to_string())
                .unwrap_or_default(),
            nets: class.nets.join(", "),
            patterns: class.patterns.join(", "),
        }
    }

    pub fn field_mut(&mut self, field: NetClassField) -> &mut String {
        match field {
            NetClassField::Name => &mut self.name,
            NetClassField::Color => &mut self.color,
            NetClassField::Width => &mut self.width,
            NetClassField::Nets => &mut self.nets,
            NetClassField::Patterns => &mut self.patterns,
        }
    }
}

/// What the Net Classes section shows. `classes`, `can_undo` and `can_redo`
/// are copied from the active project on every panel refresh; `selected`,
/// `draft` and `notice` are the panel's own state and survive a refresh.
#[derive(Debug, Clone, Default)]
pub struct NetClassPanel {
    /// A project is active, so there is a table to edit.
    pub available: bool,
    /// The project `selected` and `draft` belong to. When the active project
    /// differs, both are reset so one project's edits never land on another.
    pub project: Option<crate::app::ProjectId>,
    pub classes: Vec<NetClass>,
    pub selected: usize,
    pub draft: NetClassDraft,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Why the last edit was refused.
    pub notice: Option<String>,
    /// The net class picker of the selected net label, when its net is known.
    pub label: Option<LabelClassPick>,
    /// The board Net Classes panel (#2400): the table of the board in view's
    /// project; `None` with no board in view.
    pub board: Option<super::BoardNetClassView>,
}

/// What a selected net label's Net Class picker needs: the project its sheet
/// belongs to, the net the project netlist puts the label on, and that
/// project's class table.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelClassPick {
    pub project: crate::app::ProjectId,
    /// The netlist's name for the label's net, which is what a class stores.
    pub net: String,
    pub classes: Vec<NetClass>,
}

/// One entry of a net label's Net Class picker. "No class" is its own variant,
/// not a reserved string, so a class a loaded `.snxprj` happens to name
/// `(none)` is still a class when picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetClassChoice {
    NoClass,
    Class(String),
}

impl NetClassChoice {
    /// The class to assign, or `None` to clear the assignment.
    #[must_use]
    pub fn into_class(self) -> Option<String> {
        match self {
            Self::NoClass => None,
            Self::Class(name) => Some(name),
        }
    }

    /// The entry as the picker shows it in `i18n`'s language: the no-class
    /// entry from the catalog, a class by its name, quoted when it reads
    /// like the no-class entry.
    pub fn label(&self, i18n: &I18n) -> String {
        let none = i18n.message_plain(ids::PANELS_NET_CLASSES_NO_CLASS, &[]);
        match self {
            Self::NoClass => none,
            Self::Class(name) if *name == none => format!("\"{name}\""),
            Self::Class(name) => name.clone(),
        }
    }
}

impl std::fmt::Display for NetClassChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoClass => f.write_str(signex_types::net_class::NO_CLASS_ENTRY),
            // A class literally named like the clear entry is quoted, so the
            // picker never shows two identical rows.
            Self::Class(name) if name == signex_types::net_class::NO_CLASS_ENTRY => {
                write!(f, "\"{name}\"")
            }
            Self::Class(name) => f.write_str(name),
        }
    }
}

/// The class `net` belongs to under the table's first-match rule, as the
/// entry to show selected in a net label's Net Class picker.
pub fn net_class_choice(classes: &[NetClass], net: &str) -> NetClassChoice {
    signex_types::net_class::first_matching_class(classes, net)
        .map_or(NetClassChoice::NoClass, |c| {
            NetClassChoice::Class(c.name.clone())
        })
}

/// Entries for a net label's Net Class picker: none, then every class.
pub fn net_class_choices(classes: &[NetClass]) -> Vec<NetClassChoice> {
    std::iter::once(NetClassChoice::NoClass)
        .chain(
            classes
                .iter()
                .map(|c| NetClassChoice::Class(c.name.clone())),
        )
        .collect()
}

pub fn view_net_classes_section<'a>(ctx: &'a PanelContext) -> Column<Element<'a, PanelMsg>> {
    ctx.collapsible(
        "prop_net_classes",
        ids::PANELS_NET_CLASSES_SECTION,
        &ctx.collapsed_sections,
        move || editor(ctx),
    )
}

/// The Net Classes dock panel (#2417): the Properties section's editor,
/// without the section frame, so both edit one table the same way.
pub(super) fn view_panel<'a>(ctx: &'a PanelContext) -> Element<'a, PanelMsg> {
    editor(ctx).boxed()
}

/// The net-class editor: Add / Undo / Redo, the class table, the order
/// actions and the selected class's fields.
fn editor<'a>(ctx: &'a PanelContext) -> Column<Element<'a, PanelMsg>> {
    let panel = &ctx.net_classes;
    let tokens = &ctx.tokens;
    let theme_id = ctx.theme_id;
    let i18n: &'a I18n = &ctx.i18n;
    let muted = resolve(tokens).ink3;
    let mut c = Column::new().spacing(SP.s).width(Length::Fill);
    if !panel.available {
        return c.push(
            container(
                text(t!(i18n, ids::PANELS_NET_CLASSES_NO_PROJECT))
                    .size(TS.body)
                    .color(muted),
            )
            .padding([SP.s, SP.m])
            .boxed(),
        );
    }
    let wrap = |m: NetClassMsg| PanelMsg::NetClass(m);

    c = c.push(
        container(
            row![
                add_class_button(theme_id, tokens, i18n),
                Space::new().width(Length::Fill),
                history_button(
                    icons::icon_undo(theme_id),
                    t!(i18n, ids::PANELS_NET_CLASSES_UNDO),
                    panel.can_undo.then(|| wrap(NetClassMsg::Undo)),
                    tokens,
                ),
                history_button(
                    icons::icon_redo(theme_id),
                    t!(i18n, ids::PANELS_NET_CLASSES_REDO),
                    panel.can_redo.then(|| wrap(NetClassMsg::Redo)),
                    tokens,
                ),
            ]
            .spacing(SP.s)
            .align_y(iced::Alignment::Center),
        )
        .padding([SP.s, SP.m])
        .boxed(),
    );
    if panel.classes.is_empty() {
        return c.push(
            container(
                text(t!(i18n, ids::PANELS_NET_CLASSES_EMPTY))
                    .size(TS.body)
                    .color(muted),
            )
            .padding([SP.s, SP.m])
            .boxed(),
        );
    }

    let selected = panel.selected.min(panel.classes.len() - 1);
    let table = super::net_class_table::view(&panel.classes, selected, muted, i18n);
    c = c.push(container(table).padding([SP.xs, SP.m]).boxed());
    c = c.push(
        container(
            text(t!(i18n, ids::PANELS_NET_CLASSES_ORDER_HINT))
                .size(TS.caption)
                .color(muted),
        )
        .padding(crate::kit::inset::panel_sides())
        .boxed(),
    );
    c = c.push(
        container(
            row![
                action_button(
                    t!(i18n, ids::PANELS_NET_CLASSES_MOVE_UP),
                    (selected > 0).then(|| wrap(NetClassMsg::MoveUp))
                ),
                action_button(
                    t!(i18n, ids::PANELS_NET_CLASSES_MOVE_DOWN),
                    (selected + 1 < panel.classes.len()).then(|| wrap(NetClassMsg::MoveDown))
                ),
                action_button(
                    t!(i18n, ids::PANELS_NET_CLASSES_DELETE),
                    Some(wrap(NetClassMsg::RemoveSelected))
                ),
            ]
            .spacing(SP.s),
        )
        .padding([SP.s, SP.m])
        .boxed(),
    );

    let field = |label: MessageId, hint: MessageId, f: NetClassField, value: &str| {
        commit_row(t!(i18n, label), t!(i18n, hint), value, muted, f)
    };
    c = c.push(field(
        ids::PANELS_NET_CLASSES_NAME,
        ids::PANELS_NET_CLASSES_NAME_HINT,
        NetClassField::Name,
        &panel.draft.name,
    ));
    c = c.push(field(
        ids::PANELS_NET_CLASSES_COLOR,
        ids::PANELS_NET_CLASSES_COLOR_HINT,
        NetClassField::Color,
        &panel.draft.color,
    ));
    // Width is a length: the keypad's decimal key types `.` on a comma
    // layout too (#2182). Nets and Patterns are comma lists.
    c = c.push(signex_widgets::numpad_point::numpad_point(field(
        ids::PANELS_NET_CLASSES_WIDTH,
        ids::PANELS_NET_CLASSES_WIDTH_HINT,
        NetClassField::Width,
        &panel.draft.width,
    )));
    let lines = Choice::named(&ClassLine::options(), ClassLine::label, i18n);
    let current = ClassLine(panel.classes[selected].style.line);
    let current = chosen(&lines, &current).unwrap_or_else(|| lines[0].clone());
    c = c.push(form_choice_row(
        t!(i18n, ids::PANELS_NET_CLASSES_LINE),
        lines,
        current,
        |l: ClassLine| PanelMsg::NetClass(NetClassMsg::SetLine(l.0)),
        muted,
    ));
    c = c.push(field(
        ids::PANELS_NET_CLASSES_NETS,
        ids::PANELS_NET_CLASSES_NETS_HINT,
        NetClassField::Nets,
        &panel.draft.nets,
    ));
    c = c.push(field(
        ids::PANELS_NET_CLASSES_PATTERNS,
        ids::PANELS_NET_CLASSES_PATTERNS_HINT,
        NetClassField::Patterns,
        &panel.draft.patterns,
    ));
    if let Some(notice) = &panel.notice {
        c = c.push(
            container(
                // raw: (#2061: handler-worded state text)
                text(raw(notice.clone()))
                    .size(TS.caption)
                    .color(theme_ext::warning_color(&ctx.tokens)),
            )
            .padding([SP.xs, SP.m])
            .boxed(),
        );
    }
    c
}

/// Text ghost button; disabled without a message.
fn action_button<'a>(label: Localized, on_press: Option<PanelMsg>) -> Element<'a, PanelMsg> {
    let face =
        crate::kit::form::greyable_button(on_press.is_some(), crate::kit::form_face::ghost_face);
    button(text(label).size(TS.caption))
        .padding(crate::kit::inset::pad_row())
        .on_press_maybe(on_press)
        .style(face)
        .boxed()
}

/// "+ Add Class": the small primary button (mockup `btn sm primary`, 22 px)
/// with the plus icon.
fn add_class_button<'a>(
    theme_id: ThemeId,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, PanelMsg> {
    let ink = resolve(tokens).primary_ink;
    let glyph = crate::kit::svg_glyph::svg_ink(
        icons::icon_plus(theme_id),
        crate::kit::metrics::ICON_BUTTON_GLYPH,
        ink,
    );
    let size = crate::kit::button::size(true);
    button(crate::kit::button::centred(
        row![
            glyph,
            text(t!(i18n, ids::PANELS_NET_CLASSES_ADD)).size(TS.caption)
        ]
        .spacing(crate::kit::metrics::BUTTON_GAP)
        .align_y(iced::Alignment::Center),
    ))
    .height(size.height)
    .padding(size.padding)
    .on_press(PanelMsg::NetClass(NetClassMsg::Add))
    .style(crate::kit::primary(tokens))
    .boxed()
}

/// Undo / Redo: a ghost icon button with a tooltip; muted and inert when
/// `on_press` is `None`.
fn history_button<'a>(
    handle: svg::Handle,
    label: Localized,
    on_press: Option<PanelMsg>,
    tokens: &ThemeTokens,
) -> Element<'a, PanelMsg> {
    let r = resolve(tokens);
    let ink = if on_press.is_some() {
        ti(tokens.text)
    } else {
        r.ink4
    };
    let glyph = crate::kit::svg_glyph::svg_ink(handle, crate::kit::metrics::ICON_BUTTON_GLYPH, ink);
    let face =
        crate::kit::form::greyable_button(on_press.is_some(), crate::kit::form_face::ghost_face);
    let btn = button(glyph)
        .padding(crate::kit::small_panel::icon_ghost_pad())
        .on_press_maybe(on_press)
        .style(face);
    crate::kit::tooltip::tooltip(
        btn.boxed(),
        label,
        tokens,
        iced::widget::tooltip::Position::Bottom,
    )
}

/// Label | text input that edits a draft and commits on Enter.
fn commit_row<'a>(
    label: Localized,
    hint: Localized,
    value: &str,
    label_c: Color,
    field: NetClassField,
) -> Element<'a, PanelMsg> {
    container(
        row![
            widgets::property_label(label, label_c),
            signex_widgets::text_input(hint, value.to_string())
                .on_input(move |s| PanelMsg::NetClass(NetClassMsg::Draft(field, s)))
                .on_submit(PanelMsg::NetClass(NetClassMsg::Commit(field)))
                .size(TS.body)
                .padding(SP.s)
                .width(Length::FillPortion(PROPERTY_CONTROL_PORTION)),
        ]
        .spacing(SP.m)
        .align_y(iced::Alignment::Center),
    )
    .padding(crate::kit::inset::xy(
        f32::from(PROPERTY_ROW_PAD_X),
        crate::kit::metrics::PROPERTY_ROW_PAD_Y,
    ))
    .width(Length::Fill)
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::NetClassChoice;

    /// #2059: the picker names each entry as `Display` did in en-US; the
    /// no-class entry comes from the catalog and follows the language.
    #[test]
    fn each_net_class_entry_keeps_its_english_name() {
        use super::I18n;
        let en = I18n::en_us();
        for choice in [
            NetClassChoice::NoClass,
            NetClassChoice::Class(signex_types::net_class::NO_CLASS_ENTRY.into()),
            NetClassChoice::Class("Power".into()),
        ] {
            assert_eq!(choice.label(&en), choice.to_string(), "{choice:?}");
        }
        let xa = I18n::new(&signex_i18n::LanguagePref::Locale("en-XA".into()));
        assert_ne!(
            NetClassChoice::NoClass.label(&xa),
            signex_types::net_class::NO_CLASS_ENTRY
        );
    }

    /// #2059: each Line entry reads as the `Display` text it had, and a
    /// choice is found by its value.
    #[test]
    fn each_line_style_keeps_its_english_name() {
        use super::{Choice, ClassLine, I18n, chosen};
        let en = I18n::en_us();
        let options = ClassLine::options();
        let choices = Choice::named(&options, ClassLine::label, &en);
        assert_eq!(options.len(), 4);
        for line in options {
            assert_eq!(
                chosen(&choices, &line).map(|c| c.label),
                Some(line.to_string()),
                "{line:?}"
            );
        }
    }

    #[test]
    fn a_class_named_like_the_clear_entry_is_shown_distinctly() {
        let clear = NetClassChoice::NoClass.to_string();
        let lookalike = NetClassChoice::Class(clear.clone()).to_string();

        assert_ne!(clear, lookalike);
        assert_eq!(NetClassChoice::Class("Power".into()).to_string(), "Power");
    }

    /// #2182: on a comma layout the keypad's decimal key types `.` in the
    /// selected class's Width.
    #[test]
    fn the_keypad_decimal_key_types_a_point_in_the_width() {
        use super::{NetClassDraft, NetClassField, NetClassMsg, NetClassPanel, view_panel};
        use crate::keypad_probe::{keypad_decimal_in, last_typed};
        use crate::panels::PanelMsg;
        use signex_types::net_class::NetClass;
        let (app, _boot) = crate::app::Signex::new();
        let mut ctx = app.document_view.panel_ctx.clone();
        ctx.net_classes = NetClassPanel {
            available: true,
            classes: vec![NetClass {
                name: "Power".into(),
                ..NetClass::default()
            }],
            draft: NetClassDraft {
                name: "Power".into(),
                width: "77".into(),
                ..NetClassDraft::default()
            },
            ..NetClassPanel::default()
        };
        let window = iced::Size::new(480.0, 1200.0);
        let messages = keypad_decimal_in(|| view_panel(&ctx), window, "77");
        let typed = last_typed(messages, |m| match m {
            PanelMsg::NetClass(NetClassMsg::Draft(NetClassField::Width, text)) => Some(text),
            _ => None,
        });
        assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
    }
}

/// A class line style choice: `None` is Default, the project's line style
/// (#2026); Solid, Dashed and Dotted are explicit and override it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ClassLine(Option<NetLineStyle>);

impl ClassLine {
    fn options() -> Vec<Self> {
        std::iter::once(Self(None))
            .chain(NetLineStyle::ALL.iter().map(|line| Self(Some(*line))))
            .collect()
    }

    /// The choice's name in the Line pick list.
    fn label(self) -> MessageId {
        match self.0 {
            None => ids::PANELS_NET_CLASSES_LINE_DEFAULT,
            Some(NetLineStyle::Solid) => ids::PANELS_NET_CLASSES_LINE_SOLID,
            Some(NetLineStyle::Dashed) => ids::PANELS_NET_CLASSES_LINE_DASHED,
            Some(NetLineStyle::Dotted) => ids::PANELS_NET_CLASSES_LINE_DOTTED,
        }
    }
}

impl std::fmt::Display for ClassLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.map_or("Default", NetLineStyle::label))
    }
}
