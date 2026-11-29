//! What drives a baked pad, in its Properties. A patterned pad shows the
//! "Pad attributes ↔ sketch" section (mockup row 192, item D1): where it comes from in
//! the sketch, then each attribute with the baked pad's value, the sketch's
//! (its source with the instance's override applied; they differ while a
//! bake is owed, Caner 2026-11-28, #3244) and its scope, shared by the
//! pattern's source or overridden on this one instance. A pad no pattern places shows
//! nothing here; its header carries "Edit in Sketch ▸" (mockup row 125).

use iced::widget::{Column, Row, container};
use iced::{Color, Element, Length, Widget as _};
use signex_i18n::{I18n, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, text};

use super::super::super::{FootprintEditorPanelContext, PanelMsg, PanelPalette, form_look};
use super::form::PadEditTarget;
use crate::library::editor::footprint::{
    PadAttribute, PadInstance, PadPatternKind, PadScope, PadSketchSource, ScopeMargin, ScopeNumber,
    ScopeValue, ScopeValues,
};
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// Width shares of the attribute, the two value and the scope columns.
const ATTRIBUTE_PORTION: u16 = 4;
const VALUE_PORTION: u16 = 3;
const SCOPE_PORTION: u16 = 4;

/// The source row's value.
pub(in crate::panels::footprint_editor_properties) fn source_text(
    source: PadSketchSource,
    i18n: &I18n,
) -> String {
    if source.edges == 0 {
        return t!(i18n, ids::EDITORS_FP_PAD_DRIVEN_POINT).into_string();
    }
    t!(i18n, ids::EDITORS_FP_PAD_DRIVEN_PROFILE, "edges" => source.edges).into_string()
}

/// The instance row's value.
pub(in crate::panels::footprint_editor_properties) fn instance_text(
    instance: Option<PadInstance>,
    i18n: &I18n,
) -> String {
    let Some(instance) = instance else {
        return t!(i18n, ids::EDITORS_FP_PAD_DRIVEN_SINGLE).into_string();
    };
    let kind = match instance.kind {
        PadPatternKind::Linear => "linear",
        PadPatternKind::Grid => "grid",
        PadPatternKind::Circular => "circular",
        PadPatternKind::Mirror => "mirror",
    };
    let place = match instance.row {
        Some(row) => format!("{} · {row}", instance.index),
        None => instance.index.to_string(),
    };
    t!(i18n, ids::EDITORS_FP_PAD_DRIVEN_PATTERN, "kind" => kind, "place" => place).into_string()
}

/// The scope of one attribute of a pattern instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::panels::footprint_editor_properties) enum Scope {
    /// Shared by every instance through the pattern's source pad.
    Source,
    /// The designator, which the pattern's numbering gives each instance.
    Numbering,
    /// Overridden on this instance alone.
    ThisPad,
}

/// The table's rows: each attribute and its scope on `instance`.
pub(in crate::panels::footprint_editor_properties) fn scope_rows(
    instance: PadInstance,
) -> Vec<(PadAttribute, Scope)> {
    PadAttribute::ALL
        .into_iter()
        .map(|attr| {
            let scope = if instance.overrides.contains(attr) {
                Scope::ThisPad
            } else if attr == PadAttribute::Designator {
                Scope::Numbering
            } else {
                Scope::Source
            };
            (attr, scope)
        })
        .collect()
}

fn attribute_label(attr: PadAttribute) -> signex_i18n::MessageId {
    match attr {
        PadAttribute::Designator => ids::EDITORS_PAD_DESIGNATOR,
        PadAttribute::Locked => ids::EDITORS_PAD_LOCKED,
        PadAttribute::ElectricalType => ids::EDITORS_PAD_ELECTRICAL_TYPE,
        PadAttribute::Template => ids::EDITORS_PAD_TEMPLATE,
        PadAttribute::Features => ids::EDITORS_FP_PAD_SECTION_FEATURES,
        PadAttribute::Testpoint => ids::EDITORS_PAD_TESTPOINT,
        PadAttribute::Paste => ids::PROPERTIES_FP_PAD_SCOPE_PASTE,
        PadAttribute::SolderMask => ids::EDITORS_FP_PAD_CALLOUT_SOLDER_MASK,
        PadAttribute::Shape => ids::EDITORS_PAD_SHAPE,
        PadAttribute::Hole => ids::EDITORS_PAD_HOLE_DETAILS,
        PadAttribute::CopperOffset => ids::EDITORS_FP_PAD_COPPER_OFFSET,
        PadAttribute::Rotation => ids::EDITORS_PAD_ROTATION,
        PadAttribute::ThermalRelief => ids::EDITORS_PAD_THERMAL_RELIEF,
    }
}

fn scope_label(scope: Scope) -> signex_i18n::MessageId {
    match scope {
        Scope::Source => ids::PROPERTIES_FP_PAD_SCOPE_SOURCE,
        Scope::Numbering => ids::PROPERTIES_FP_PAD_SCOPE_NUMBERING,
        Scope::ThisPad => ids::EDITORS_PAD_SCOPE_THIS_PAD,
    }
}

/// The section of the selected pad; `None` for the next pad, a pad with
/// no sketch geometry behind it, or one no pattern places.
pub(in crate::panels::footprint_editor_properties) fn view_driven_by<'a>(
    fp: &'a FootprintEditorPanelContext,
    target: PadEditTarget,
    palette: PanelPalette,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Option<Element<'a, PanelMsg>> {
    let PadEditTarget::Selected(idx) = target else {
        return None;
    };
    let pad = fp.selected_pad.as_ref().filter(|pad| pad.idx == idx)?;
    let inks = ScopeInks {
        label: palette.muted,
        value: palette.primary,
        // An override stands out in the accent text colour, as the header's
        // Edit in Sketch link does (mockup row 192).
        this_pad: resolve(tokens).accent_text,
    };
    scope_section(
        pad.sketch_source?,
        ScopeTable {
            number: &pad.number,
            values: &pad.scope_values,
            switch: pad.scope_switch,
        },
        inks,
        i18n,
    )
}

/// What the table reads of the selected pad besides its source.
#[derive(Clone, Copy)]
struct ScopeTable<'v> {
    /// The pad's designator, for the "Pad N" column.
    number: &'v str,
    values: &'v [ScopeValues],
    /// The scope switch's remembered answer; `None` asks each time.
    switch: Option<PadScope>,
}

/// One side's value as the table shows it.
fn value_text(value: &ScopeValue, i18n: &I18n) -> String {
    match value {
        ScopeValue::Text(text) if text.is_empty() => {
            t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_UNSET).into_string()
        }
        ScopeValue::Text(text) => text.clone(),
        ScopeValue::Flag(true) => t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_YES).into_string(),
        ScopeValue::Flag(false) => t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_NO).into_string(),
        ScopeValue::Margins([top, bottom]) if top == bottom => margin_text(top, i18n),
        ScopeValue::Margins([top, bottom]) => t!(
            i18n,
            ids::PROPERTIES_FP_PAD_SCOPE_SIDES,
            "top" => margin_text(top, i18n),
            "bottom" => margin_text(bottom, i18n)
        )
        .into_string(),
        ScopeValue::Numbers(numbers) => numbers
            .iter()
            .map(|n| number_text(n, i18n))
            .collect::<Vec<_>>()
            .join(", "),
        ScopeValue::FromSketch => t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_FROM_SKETCH).into_string(),
    }
}

fn margin_text(margin: &ScopeMargin, i18n: &I18n) -> String {
    match margin {
        ScopeMargin::Off => t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_OFF).into_string(),
        ScopeMargin::Rule => t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_RULE).into_string(),
        ScopeMargin::Set(number) => number_text(number, i18n),
    }
}

fn number_text(number: &ScopeNumber, i18n: &I18n) -> String {
    match number {
        ScopeNumber::Unset => t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_UNSET).into_string(),
        ScopeNumber::Mm(mm) => {
            let value = format!("{}", (mm * 1e4).round() / 1e4);
            t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_MM, "value" => value).into_string()
        }
        ScopeNumber::Expr(expr) => expr.clone(),
    }
}

/// The text colours of the scope section.
#[derive(Debug, Clone, Copy)]
struct ScopeInks {
    label: Color,
    value: Color,
    this_pad: Color,
}

/// The "Pad attributes ↔ sketch" section of a pad `source` drives;
/// `None` unless a pattern places it.
fn scope_section<'a>(
    source: PadSketchSource,
    table: ScopeTable<'_>,
    inks: ScopeInks,
    i18n: &I18n,
) -> Option<Element<'a, PanelMsg>> {
    let instance = source.instance?;
    let from = t!(
        i18n,
        ids::PROPERTIES_FP_PAD_SCOPE_FROM,
        "source" => source_text(source, i18n),
        "instance" => instance_text(Some(instance), i18n)
    );
    let title = t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_TITLE);
    let pad_title = t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_PAD, "number" => table.number);
    let mut section: Column<Element<'a, PanelMsg>> = Column::new()
        .width(Length::Fill)
        .push(caption(title.into(), inks.label))
        .push(caption(from.into(), inks.value))
        .push(scope_switch_row(table.switch, i18n));
    let held = scope_rows(instance)
        .into_iter()
        .filter(|(_, scope)| *scope == Scope::ThisPad)
        .count();
    if held > 0 {
        section = section.push(reset_all_row(held, inks, i18n));
    }
    section = section.push(cells(
        [
            t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_ATTRIBUTE).into(),
            pad_title.into(),
            t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_SKETCH).into(),
            t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_SCOPE).into(),
        ],
        [inks.label; 4],
    ));
    for (attr, scope) in scope_rows(instance) {
        let ink = if scope == Scope::ThisPad {
            inks.this_pad
        } else {
            inks.value
        };
        let sides = table.values.iter().find(|v| v.attribute == attr);
        let side = |value: Option<&ScopeValue>| -> Label<'a> {
            let text = value.map_or_else(
                || t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_UNSET).into_string(),
                |value| value_text(value, i18n),
            );
            UserText::new(text).into()
        };
        let table_row = cells(
            [
                t!(i18n, attribute_label(attr)).into(),
                side(sides.map(|v| &v.pad)),
                side(sides.map(|v| &v.sketch)),
                t!(i18n, scope_label(scope)).into(),
            ],
            [inks.label, inks.value, inks.value, ink],
        );
        section = section.push(if scope == Scope::ThisPad {
            // An override is marked and gives itself back with its own ↺.
            Row::<Element<'a, PanelMsg>>::new()
                .align_y(iced::Alignment::Center)
                .push(container(table_row).width(Length::Fill).boxed())
                .push(reset_button(
                    Some(attr),
                    t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_RESET),
                    ink,
                ))
                .boxed()
        } else {
            table_row
        });
    }
    Some(section.boxed())
}

/// The scope switch (mockup row 221): "This pad" and "All pads in pattern".
/// A lit one is remembered and answers each edit of the pad without asking;
/// nothing lit asks each time (decision 9); a click on the lit one unlights
/// it. Editor state only, nothing is stored.
fn scope_switch_row<'a>(switch: Option<PadScope>, i18n: &I18n) -> Element<'a, PanelMsg> {
    let cell = |scope: PadScope, label: signex_i18n::Localized| {
        let is_lit = switch == Some(scope);
        button(text(label).size(TS.caption))
            .padding([SP.xs, SP.s])
            .width(Length::FillPortion(1))
            .on_press(PanelMsg::FpEditorSetPadScopeSwitch(
                (!is_lit).then_some(scope),
            ))
            .style(move |theme: &iced::Theme, status: button::Status| {
                let hovered = matches!(status, button::Status::Hovered);
                form_look::segment_cell(theme, is_lit, hovered && !is_lit)
            })
            .boxed()
    };
    container(
        Row::<Element<'a, PanelMsg>>::new()
            .spacing(SP.xs)
            .push(cell(
                PadScope::ThisPad,
                t!(i18n, ids::EDITORS_PAD_SCOPE_THIS_PAD),
            ))
            .push(cell(
                PadScope::AllPads,
                t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_ALL_PADS),
            )),
    )
    .padding([SP.xs, SP.m])
    .width(Length::Fill)
    .boxed()
}

/// A ↺ button that gives `attr` back to the pattern, or every attribute when
/// `attr` is `None`.
fn reset_button<'a>(
    attr: Option<PadAttribute>,
    label: signex_i18n::Localized,
    ink: Color,
) -> Element<'a, PanelMsg> {
    button(text(label).size(TS.caption).color(ink))
        .padding([SP.xs / 2.0, SP.s])
        .on_press(PanelMsg::FpEditorResetPadOverride(attr))
        .style(form_look::ghost_button)
        .boxed()
}

/// "N fields differ from the pattern" with Reset all (mockup row 221).
fn reset_all_row<'a>(held: usize, inks: ScopeInks, i18n: &I18n) -> Element<'a, PanelMsg> {
    let differ = t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_DIFFER, "count" => held);
    container(
        Row::<Element<'a, PanelMsg>>::new()
            .align_y(iced::Alignment::Center)
            .push(
                text(differ)
                    .size(TS.caption)
                    .color(inks.label)
                    .width(Length::Fill)
                    .boxed(),
            )
            .push(reset_button(
                None,
                t!(i18n, ids::PROPERTIES_FP_PAD_SCOPE_RESET_ALL),
                inks.this_pad,
            )),
    )
    .padding([SP.xs, SP.m])
    .width(Length::Fill)
    .boxed()
}

/// One caption line of the section.
fn caption<'a>(content: Label<'a>, ink: Color) -> Element<'a, PanelMsg> {
    container(text(content).size(TS.caption).color(ink))
        .padding([SP.xs, SP.m])
        .width(Length::Fill)
        .boxed()
}

/// One table row: the attribute, the pad's value, the sketch's value and
/// the scope, each in its ink.
fn cells<'a>(content: [Label<'a>; 4], inks: [Color; 4]) -> Element<'a, PanelMsg> {
    const PORTIONS: [u16; 4] = [
        ATTRIBUTE_PORTION,
        VALUE_PORTION,
        VALUE_PORTION,
        SCOPE_PORTION,
    ];
    let mut row: Row<Element<'a, PanelMsg>> = Row::new().spacing(SP.s);
    for ((content, ink), portion) in content.into_iter().zip(inks).zip(PORTIONS) {
        row = row.push(
            text(content)
                .size(TS.caption)
                .color(ink)
                .width(Length::FillPortion(portion))
                .boxed(),
        );
    }
    container(row)
        .padding([SP.xs / 2.0, SP.m])
        .width(Length::Fill)
        .boxed()
}

#[cfg(test)]
mod tests {
    use signex_types::theme::{ThemeId, theme_tokens};

    use super::*;
    use crate::library::editor::footprint::InstanceOverrides;

    fn plain(s: String) -> String {
        s.replace(['\u{2068}', '\u{2069}'], "")
    }

    fn linear(index: u32, overrides: InstanceOverrides) -> PadInstance {
        PadInstance {
            kind: PadPatternKind::Linear,
            index,
            row: None,
            overrides,
        }
    }

    #[test]
    fn the_source_names_a_point_or_a_profile() {
        let i18n = I18n::en_us();
        let of = |edges| {
            plain(source_text(
                PadSketchSource {
                    edges,
                    instance: None,
                },
                &i18n,
            ))
        };
        assert_eq!(of(0), "Pad point");
        assert_eq!(of(4), "Profile of 4 edges");
    }

    #[test]
    fn the_instance_names_the_pattern_and_the_place() {
        let i18n = I18n::en_us();
        assert_eq!(plain(instance_text(None, &i18n)), "Single pad");
        let linear = PadInstance {
            kind: PadPatternKind::Linear,
            index: 3,
            row: None,
            overrides: InstanceOverrides::default(),
        };
        assert_eq!(
            plain(instance_text(Some(linear), &i18n)),
            "Linear pattern, instance 3"
        );
        let grid = PadInstance {
            kind: PadPatternKind::Grid,
            index: 2,
            row: Some(4),
            overrides: InstanceOverrides::default(),
        };
        assert_eq!(
            plain(instance_text(Some(grid), &i18n)),
            "Grid pattern, instance 2 · 4"
        );
    }

    /// Mockup row 192, item D1: the designator follows the numbering, every
    /// other attribute the pattern's source, until this pad overrides it.
    #[test]
    fn each_attribute_reads_its_scope() {
        let shared = scope_rows(linear(2, InstanceOverrides::default()));
        assert_eq!(shared.len(), PadAttribute::ALL.len());
        assert_eq!(shared[0], (PadAttribute::Designator, Scope::Numbering));
        assert!(shared[1..].iter().all(|(_, scope)| *scope == Scope::Source));

        let overrides = InstanceOverrides::default()
            .with(PadAttribute::Paste, true)
            .with(PadAttribute::Designator, true);
        let held: Vec<PadAttribute> = scope_rows(linear(2, overrides))
            .into_iter()
            .filter(|(_, scope)| *scope == Scope::ThisPad)
            .map(|(attr, _)| attr)
            .collect();
        assert_eq!(held, [PadAttribute::Designator, PadAttribute::Paste]);
    }

    /// Mockup row 192, item D1: the table opens with the mockup's eight
    /// rows in its order.
    #[test]
    fn the_table_opens_with_the_mockup_rows_in_order() {
        let i18n = I18n::en_us();
        let labels: Vec<String> = PadAttribute::ALL[..8]
            .iter()
            .map(|attr| plain(t!(i18n, attribute_label(*attr)).into_string()))
            .collect();
        assert_eq!(
            labels,
            [
                "Designator",
                "Paste",
                "Locked",
                "Electrical Type",
                "Template",
                "Pad Features",
                "Testpoint",
                "Solder mask",
            ]
        );
    }

    fn laid_out(source: PadSketchSource) -> Vec<String> {
        laid_out_with(source, &[], ThemeId::GraphiteDark)
    }

    fn laid_out_with(
        source: PadSketchSource,
        values: &[ScopeValues],
        theme: ThemeId,
    ) -> Vec<String> {
        let tokens = theme_tokens(theme);
        let palette = PanelPalette::from_tokens(&tokens);
        let inks = ScopeInks {
            label: palette.muted,
            value: palette.primary,
            this_pad: resolve(&tokens).accent_text,
        };
        let i18n = I18n::en_us();
        let table = ScopeTable {
            number: "3",
            values,
            switch: None,
        };
        let Some(section) = scope_section(source, table, inks, &i18n) else {
            return Vec::new();
        };
        crate::layout_probe::lay_out_texts(section, iced::Size::new(260.0, 600.0))
            .into_iter()
            .map(|t| plain(t.text))
            .collect()
    }

    /// Mockup row 125: a pad no pattern places has no extra block under its
    /// header (the Source / Instance / Size rows are gone).
    #[test]
    fn a_single_pad_shows_no_driven_by_block() {
        let texts = laid_out(PadSketchSource {
            edges: 0,
            instance: None,
        });
        assert!(texts.is_empty(), "{texts:?}");
    }

    /// Mockup row 192, item D1: a patterned pad lists where it comes from
    /// and each attribute with its scope; an override reads "This pad".
    #[test]
    fn a_patterned_pad_shows_the_attribute_scope_table() {
        let overrides = InstanceOverrides::default().with(PadAttribute::Paste, true);
        let texts = laid_out(PadSketchSource {
            edges: 4,
            instance: Some(linear(3, overrides)),
        });
        for shown in [
            "Pad attributes ↔ sketch",
            "From sketch: Profile of 4 edges · Linear pattern, instance 3",
            "Attribute",
            "Scope",
            "Designator",
            "Numbering",
            "Electrical Type",
            "Pattern source",
            "Paste",
            "This pad",
            "Solder mask",
            "Shape",
            "Thermal relief",
        ] {
            assert!(texts.iter().any(|t| t == shown), "{shown:?}: {texts:?}");
        }
        assert!(!texts.iter().any(|t| t == "Size"), "{texts:?}");
    }

    /// Caner 2026-11-28, #3244: the table reads Attribute, Pad N, Sketch and
    /// Scope, and a row whose sides differ (a bake is owed) shows both
    /// values, in both Graphite themes.
    #[test]
    fn the_table_shows_the_pad_and_the_sketch_value_of_each_attribute() {
        let values: Vec<ScopeValues> = PadAttribute::ALL
            .into_iter()
            .map(|attribute| {
                let (pad, sketch) = if attribute == PadAttribute::Locked {
                    (ScopeValue::Flag(false), ScopeValue::Flag(true))
                } else {
                    (ScopeValue::FromSketch, ScopeValue::FromSketch)
                };
                ScopeValues {
                    attribute,
                    pad,
                    sketch,
                }
            })
            .collect();
        let source = PadSketchSource {
            edges: 4,
            instance: Some(linear(3, InstanceOverrides::default())),
        };
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let texts = laid_out_with(source, &values, theme);
            for shown in [
                "Attribute",
                "Pad 3",
                "Sketch",
                "Scope",
                "Locked",
                "no",
                "yes",
            ] {
                assert!(
                    texts.iter().any(|t| t == shown),
                    "{theme:?}: {shown:?}: {texts:?}"
                );
            }
            assert!(texts.iter().any(|t| t == "from sketch"), "{texts:?}");
        }
    }
}
