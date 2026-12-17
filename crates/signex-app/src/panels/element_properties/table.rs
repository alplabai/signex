//! Properties of a table (#1300): Data source (by source kind), the column
//! checkboxes in two columns, and the Style section every source shows
//! (Text size, Cell padding, Borders, and Header fill behind its enable
//! header). The illustration draws the table's style, not its data.

use iced::widget::{Column, Row, row};
use iced::{Alignment, Element, Length, Point, Rectangle, Size, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_types::schematic::{
    PinSort, SchDrawing, SchTable, TableBorders, TableRefresh, TableSource,
};
use signex_widgets::property_illustration::{
    Anchor, Callout, Illustration, Ink, Paint, Part, Primitive, Style, Tint, Weight,
};

use super::super::{PanelContext, PanelMsg};
use super::annotation::{AnnotationField, AnnotationPanelMsg, Rows, SP, msg};
use crate::app::sch_tables::{AnnotationEdit, TableSourceKind};
use crate::choice::Choice;

const TEXT_SIZE_KEY: &str = "table.text_size";
const PADDING_KEY: &str = "table.cell_padding";
/// Body rows the illustration draws at most.
const SHOWN_ROWS: usize = 4;

pub(super) fn view_table_properties<'a>(
    ctx: &'a PanelContext,
    drawing: &SchDrawing,
    table: &SchTable,
) -> Element<'a, PanelMsg> {
    let rows = Rows::new(ctx, drawing);
    let (row_count, column_count) = table.size();
    let mut col = Column::new().width(Length::Fill);
    col = col.push(rows.header(
        crate::icons::icon_dd_table(ctx.theme_id),
        rows.t(ids::PROPERTIES_TABLE_TITLE),
        t!(ctx.i18n, ids::PROPERTIES_TABLE_CAPTION, "rows" => row_count, "columns" => column_count),
    ));
    col = col.push(rows.illustration(illustration(&rows, table)));
    col = col.push(rows.section(
        "table_source",
        ids::PROPERTIES_TABLE_SECTION_SOURCE,
        source_rows(&rows, table),
    ));
    col = col.push(rows.section(
        "table_columns",
        ids::PROPERTIES_TABLE_SECTION_COLUMNS,
        vec![column_checks(&rows, table)],
    ));
    col = col.push(rows.section(
        "table_style",
        ids::PROPERTIES_TABLE_SECTION_STYLE,
        style_rows(&rows, table),
    ));
    col.boxed()
}

fn source_label(kind: TableSourceKind) -> signex_i18n::MessageId {
    match kind {
        TableSourceKind::ComponentPins => ids::PROPERTIES_TABLE_SOURCE_PINS,
        TableSourceKind::Typed => ids::PROPERTIES_TABLE_SOURCE_TYPED,
        TableSourceKind::ProjectSheets => ids::PROPERTIES_TABLE_SOURCE_SHEETS,
    }
}

fn source_rows<'a>(rows: &Rows<'a>, table: &SchTable) -> Vec<Element<'a, PanelMsg>> {
    let ctx = rows.ctx;
    let first = ctx.annotation.designators.first().cloned();
    let source = rows.dropdown(
        Choice::named(&TableSourceKind::ALL, source_label, &ctx.i18n),
        Some(TableSourceKind::of(&table.source)),
        move |kind| AnnotationEdit::TableSource(kind, first.clone()),
    );
    let mut out = vec![rows.field(rows.t(ids::PROPERTIES_TABLE_SOURCE), source)];
    let refresh = || {
        rows.field(
            rows.t(ids::PROPERTIES_TABLE_REFRESH),
            rows.dropdown(
                Choice::named(
                    &[TableRefresh::OnCompile, TableRefresh::Off],
                    |r| match r {
                        TableRefresh::OnCompile => ids::PROPERTIES_TABLE_REFRESH_ON_COMPILE,
                        TableRefresh::Off => ids::PROPERTIES_TABLE_REFRESH_OFF,
                    },
                    &ctx.i18n,
                ),
                Some(table.refresh),
                AnnotationEdit::TableRefresh,
            ),
        )
    };
    match &table.source {
        TableSource::ComponentPins { designator, sort } => {
            let parts: Vec<Choice<String>> = ctx
                .annotation
                .designators
                .iter()
                .map(|d| Choice {
                    value: d.clone(),
                    label: d.clone(),
                })
                .collect();
            let current = (!designator.is_empty()).then(|| designator.clone());
            out.push(rows.field(
                rows.t(ids::PROPERTIES_TABLE_COMPONENT),
                rows.dropdown(parts, current, AnnotationEdit::TableDesignator),
            ));
            out.push(rows.field(
                rows.t(ids::PROPERTIES_TABLE_SORT),
                rows.dropdown(
                    Choice::named(
                        &[PinSort::Number, PinSort::Name],
                        |s| match s {
                            PinSort::Number => ids::PROPERTIES_TABLE_SORT_NUMBER,
                            PinSort::Name => ids::PROPERTIES_TABLE_SORT_NAME,
                        },
                        &ctx.i18n,
                    ),
                    Some(*sort),
                    AnnotationEdit::TablePinSort,
                ),
            ));
            out.push(refresh());
            if ctx.annotation.source_missing {
                out.push(rows.note(rows.t(ids::PROPERTIES_TABLE_SOURCE_MISSING)));
            }
        }
        TableSource::Typed => {
            let buttons = row![
                rows.action(
                    ids::PROPERTIES_TABLE_CSV_IMPORT,
                    msg(AnnotationPanelMsg::CsvImportRequested)
                ),
                rows.action(
                    ids::PROPERTIES_TABLE_CSV_EXPORT,
                    msg(AnnotationPanelMsg::CsvExportRequested)
                ),
            ]
            .spacing(SP.s)
            .align_y(Alignment::Center);
            out.push(rows.field(rows.t(ids::PROPERTIES_TABLE_CSV), buttons.boxed()));
        }
        TableSource::ProjectSheets { per_channel } => {
            out.push(rows.field(
                rows.t(ids::PROPERTIES_TABLE_CHANNELS),
                rows.dropdown(
                    Choice::named(
                        &[true, false],
                        |on| {
                            if on {
                                ids::PROPERTIES_TABLE_PER_CHANNEL
                            } else {
                                ids::PROPERTIES_TABLE_PER_SHEET
                            }
                        },
                        &ctx.i18n,
                    ),
                    Some(*per_channel),
                    AnnotationEdit::TablePerChannel,
                ),
            ));
            out.push(refresh());
        }
    }
    out
}

/// One checkbox per column, in two columns; unchecking hides it on the
/// sheet, checking shows it again.
fn column_checks<'a>(rows: &Rows<'a>, table: &SchTable) -> Element<'a, PanelMsg> {
    let checks: Vec<Element<'a, PanelMsg>> = table
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let label: signex_widgets::Label<'a> = if c.title.trim().is_empty() {
                t!(rows.ctx.i18n, ids::PROPERTIES_TABLE_UNTITLED_COLUMN, "index" => i + 1).into()
            } else {
                UserText::new(c.title.clone()).into()
            };
            let key = c.key.clone();
            rows.check(label, c.shown, move |on| {
                AnnotationEdit::TableColumnShown(key.clone(), on)
            })
        })
        .collect();
    let mut grid = Column::new().spacing(SP.xs).width(Length::Fill);
    let mut iter = checks.into_iter();
    while let Some(left) = iter.next() {
        let mut line = Row::new().spacing(SP.m).width(Length::Fill);
        line = line.push(iced::widget::container(left).width(Length::FillPortion(1)));
        if let Some(right) = iter.next() {
            line = line.push(iced::widget::container(right).width(Length::FillPortion(1)));
        }
        grid = grid.push(line);
    }
    iced::widget::container(grid)
        .padding([SP.xs, SP.l])
        .width(Length::Fill)
        .boxed()
}

fn style_rows<'a>(rows: &Rows<'a>, table: &SchTable) -> Vec<Element<'a, PanelMsg>> {
    let ctx = rows.ctx;
    let mm = ctx.i18n.message_plain(ids::PROPERTIES_ANNOTATION_MM, &[]);
    let with_unit = |field, value: f64| {
        row![
            rows.input(field, format!("{value:.2}")),
            rows.value(UserText::new(mm.clone())),
        ]
        .spacing(SP.xs)
        .align_y(Alignment::Center)
        .boxed()
    };
    let swatch_note = rows.field(
        rows.t(ids::PROPERTIES_TABLE_HEADER_COLOUR),
        rows.value(rows.t(ids::PROPERTIES_TABLE_HEADER_COLOUR_NOTE)),
    );
    vec![
        rows.field(
            rows.t(ids::PROPERTIES_TABLE_TEXT_SIZE),
            with_unit(AnnotationField::TableTextSize, table.style.text_size),
        ),
        rows.field(
            rows.t(ids::PROPERTIES_TABLE_CELL_PADDING),
            with_unit(AnnotationField::TableCellPadding, table.style.cell_padding),
        ),
        borders_row(rows, table),
        signex_widgets::enable_section::EnableSection::new(
            rows.t(ids::PROPERTIES_TABLE_HEADER_FILL),
            table.style.header_fill,
        )
        .on_toggle(|on| super::annotation::picked(AnnotationEdit::TableHeaderFill(on)))
        .view(
            crate::panels::enable_section::enable_section_style(&ctx.tokens),
            swatch_note,
        ),
    ]
}

/// Borders: All / Outer / None.
fn borders_row<'a>(rows: &Rows<'a>, table: &SchTable) -> Element<'a, PanelMsg> {
    rows.field(
        rows.t(ids::PROPERTIES_TABLE_BORDERS),
        rows.segmented(
            [
                (TableBorders::All, ids::PROPERTIES_TABLE_BORDERS_ALL),
                (TableBorders::Outer, ids::PROPERTIES_TABLE_BORDERS_OUTER),
                (TableBorders::None, ids::PROPERTIES_TABLE_BORDERS_NONE),
            ]
            .into_iter()
            .map(|(b, label)| {
                (
                    label,
                    table.style.borders == b,
                    AnnotationEdit::TableBorders(b),
                )
            })
            .collect(),
        ),
    )
}

/// The table's style as line art: an outline grid of the header and a few
/// rows, cell text as placeholder bars, Text size and Cell padding callouts.
/// The view keeps room left of the grid for the Cell padding label and
/// right of it for the Text size label, at the caption size the canvas draws
/// them in at a 300 px dock (mockup row 156, #3460).
fn illustration(rows: &Rows<'_>, table: &SchTable) -> Illustration {
    const W: f32 = 330.0;
    const H: f32 = 150.0;
    const HEIGHT_EM: f32 = 12.0;
    const X0: f32 = 112.0;
    const RIGHT_ROOM: f32 = 86.0;
    const Y0: f32 = 14.0;
    let shown = table.shown_columns();
    let body = table.rows.len().min(SHOWN_ROWS);
    let text = table.style.text_size.max(0.1) as f32;
    let pad = table.style.cell_padding.max(0.0) as f32;
    let row_h_mm = text + 2.0 * pad;
    let scale = ((H - 2.0 * Y0) / (row_h_mm * (body + 1) as f32)).min(8.0);
    let row_h = row_h_mm * scale;
    let width = W - X0 - RIGHT_ROOM;
    let height = row_h * (body + 1) as f32;
    let mut art = Illustration::new(W, H).height_em(HEIGHT_EM);
    if shown.is_empty() {
        return art;
    }
    let edge = if matches!(table.style.borders, TableBorders::None) {
        Style::dashed()
    } else {
        Style::edge()
    };
    let rect = |x: f32, y: f32, w: f32, h: f32| Rectangle::new(Point::new(x, y), Size::new(w, h));
    if table.style.header_fill {
        art = art.part(Part::new(
            Primitive::Rect {
                rect: rect(X0, Y0, width, row_h),
            },
            Style::filled(Paint::Ink(Ink::Secondary), Tint::Light),
        ));
    }
    art = art.part(Part::new(
        Primitive::Rect {
            rect: rect(X0, Y0, width, height),
        },
        edge,
    ));
    let rule = Style::outline(Ink::Rule, Weight::Hairline);
    if !matches!(table.style.borders, TableBorders::None) {
        art = art.part(Part::new(
            Primitive::Line {
                from: Point::new(X0, Y0 + row_h),
                to: Point::new(X0 + width, Y0 + row_h),
            },
            rule,
        ));
    }
    let col_w = width / shown.len() as f32;
    let all = matches!(table.style.borders, TableBorders::All);
    for j in 0..shown.len() {
        let x = X0 + col_w * j as f32;
        if all && j > 0 {
            art = art.part(Part::new(
                Primitive::Line {
                    from: Point::new(x, Y0),
                    to: Point::new(x, Y0 + height),
                },
                rule,
            ));
        }
        for r in 0..=body {
            let bar_w = (col_w - 2.0 * pad * scale - 4.0).max(4.0) * if r == 0 { 0.7 } else { 0.5 };
            let y = Y0 + row_h * r as f32 + (row_h - text * scale) / 2.0;
            art = art.part(Part::new(
                Primitive::Rect {
                    rect: rect(x + pad * scale + 2.0, y, bar_w, text * scale),
                },
                Style::filled(Paint::Ink(Ink::Tertiary), Tint::Body),
            ));
        }
    }
    if all {
        for r in 2..=body {
            let y = Y0 + row_h * r as f32;
            art = art.part(Part::new(
                Primitive::Line {
                    from: Point::new(X0, y),
                    to: Point::new(X0 + width, y),
                },
                rule,
            ));
        }
    }
    let ty = Y0 + row_h + (row_h - text * scale) / 2.0;
    let xr = X0 + width + 10.0;
    let text_callout = Callout::new(Point::new(xr, ty), Point::new(xr, ty + text * scale))
        .label(rows.t(ids::PROPERTIES_TABLE_TEXT_SIZE))
        .label_at(Point::new(xr + 4.0, ty + text * scale / 2.0), Anchor::Start);
    let pad_top = Y0 + row_h;
    let xl = X0 - 10.0;
    let pad_callout = Callout::new(
        Point::new(xl, pad_top),
        Point::new(xl, pad_top + pad * scale),
    )
    .label(rows.t(ids::PROPERTIES_TABLE_CELL_PADDING))
    .label_at(
        Point::new(xl - 4.0, pad_top + pad * scale / 2.0),
        Anchor::End,
    );
    art.part(Part::callout(text_callout).linked(TEXT_SIZE_KEY))
        .part(Part::callout(pad_callout).linked(PADDING_KEY))
}

#[cfg(test)]
mod illustration_tests {
    use super::*;
    use signex_widgets::property_illustration::{Fit, fitted_label_boxes};

    /// Mockup row 156 (#3460): at a 300 px dock, narrower than the 320 px
    /// default, "Cell padding" and "Text size" sit clear of their callout
    /// lines and of the table outline.
    #[test]
    fn the_callout_labels_clear_their_lines_and_the_table() {
        let (app, _boot) = crate::app::Signex::new();
        let ctx = app.document_view.panel_ctx.clone();
        let at = signex_types::schematic::Point::new(0.0, 0.0);
        let mut table = SchTable::new_typed(uuid::Uuid::from_u128(1), at);
        let caption = crate::styles::TypeScale::DEFAULT.caption;
        let inset = crate::styles::Spacing::DEFAULT.l;
        for borders in [TableBorders::All, TableBorders::None] {
            table.style.borders = borders;
            let rows = Rows::new(&ctx, &SchDrawing::Table(table.clone()));
            let drawing = illustration(&rows, &table);
            let bounds = iced::Size::new(300.0 - 2.0 * inset, drawing.height_in_em() * caption);
            let fit = Fit::new(drawing.view_size(), bounds);
            let boxes = fitted_label_boxes(&drawing, bounds, caption);
            let outline = drawing
                .visible_parts()
                .find_map(|p| match &p.primitive {
                    Primitive::Rect { rect } if p.style.fill.is_none() => Some(fit.rect(*rect)),
                    _ => None,
                })
                .expect("the table outline");
            for key in [TEXT_SIZE_KEY, PADDING_KEY] {
                let part = drawing
                    .visible_parts()
                    .find(|p| p.is_linked_to(&key.into()))
                    .expect("the callout");
                let Primitive::Callout(callout) = &part.primitive else {
                    panic!("{key} is not a callout");
                };
                let label = callout.label.as_ref().expect("a label").as_str().to_owned();
                let (_, rect) = boxes
                    .iter()
                    .find(|(t, _)| *t == label)
                    .unwrap_or_else(|| panic!("{label}: {boxes:?}"));
                assert!(
                    rect.intersection(&outline).is_none(),
                    "{label} {rect:?} runs into the table {outline:?}"
                );
                let (a, b) = (fit.point(callout.from), fit.point(callout.to));
                let line = iced::Rectangle::new(
                    Point::new(a.x.min(b.x) - 1.0, a.y.min(b.y)),
                    Size::new((a.x - b.x).abs() + 2.0, (a.y - b.y).abs().max(1.0)),
                );
                assert!(
                    rect.intersection(&line).is_none(),
                    "{label} {rect:?} crosses its callout {line:?}"
                );
            }
        }
    }
}

#[cfg(test)]
mod segmented_row_tests {
    use super::*;

    /// #3460 review: `Rows::segmented` takes the caption size and narrow
    /// padding for every annotation picker; Borders (All / Outer / None)
    /// stays on one line at a 300 px dock, narrower than the 320 px default.
    #[test]
    fn borders_stay_on_one_line_at_a_300_px_dock() {
        let (app, _boot) = crate::app::Signex::new();
        let ctx = app.document_view.panel_ctx.clone();
        let at = signex_types::schematic::Point::new(0.0, 0.0);
        let table = SchTable::new_typed(uuid::Uuid::from_u128(1), at);
        let rows = Rows::new(&ctx, &SchDrawing::Table(table.clone()));
        let labels: Vec<String> = [
            ids::PROPERTIES_TABLE_BORDERS_ALL,
            ids::PROPERTIES_TABLE_BORDERS_OUTER,
            ids::PROPERTIES_TABLE_BORDERS_NONE,
        ]
        .iter()
        .map(|id| rows.t(*id).into_string())
        .collect();
        let row = borders_row(&rows, &table);
        let shown = crate::layout_probe::lay_out_texts(row, Size::new(300.0, 200.0));
        let ys: Vec<f32> = labels
            .iter()
            .map(|label| {
                shown
                    .iter()
                    .find(|t| &t.text == label)
                    .unwrap_or_else(|| panic!("{label}: {shown:?}"))
                    .bounds
                    .y
            })
            .collect();
        assert!(
            ys.iter().all(|y| (y - ys[0]).abs() < 0.5),
            "{labels:?} fold: {ys:?}"
        );
    }
}
