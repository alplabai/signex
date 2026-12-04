//! BOM dialog footer: the Template menu (`template_menu`), the status line
//! (lines shown, parts, prices), then Cancel and the primary button named by
//! the export format.

use super::super::*;
use iced::widget::{Space, container, row};
use iced::{Element, Widget};
use signex_i18n::{I18n, Localized, MessageId, ids, t};
use signex_output::{BomColumn, BomFormat, BomTable};
use signex_widgets::text;

use crate::kit::FooterKind;
use crate::styles::{Spacing, TypeScale};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

impl Signex {
    pub(super) fn bom_footer(&self) -> Element<'_, Message> {
        let Some(ref preview) = self.document_view.bom_preview else {
            return container(Space::new()).boxed();
        };
        let tokens = &self.document_view.panel_ctx.tokens;
        let i18n = self.ui_state.i18n.as_ref();
        let ink3 = crate::styles::tokens::resolve(tokens).ink3;
        let status = status_line(
            i18n,
            &preview.table,
            &preview.options.columns,
            preview.visible_lines.len(),
        );
        // The dialog closes when an export completes, so it never shows a
        // completed one: the dismiss button is always Cancel.
        // The Template menu at the left (mockup row 218, #3164), then the
        // status line.
        let lead = row![
            super::template_menu::template_button(&preview.column_set, i18n, tokens),
            text(status)
                .size(TS.body)
                .color(ink3)
                .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(SP.m)
        .align_y(iced::Alignment::Center)
        .boxed();
        let action = |kind, label: Localized, on_press| crate::kit::FooterAction {
            kind,
            label: label.into(),
            on_press,
            icon: None,
        };
        crate::kit::dialog_footer_with(
            tokens,
            vec![
                action(
                    FooterKind::Cancel,
                    t!(i18n, ids::DIALOG_BUTTON_CANCEL),
                    Some(Message::BomPreview(BomPreviewMsg::Close)),
                ),
                action(
                    FooterKind::Primary,
                    t!(i18n, export_label(preview.options.format)),
                    (!preview.export_pending).then_some(Message::BomPreview(BomPreviewMsg::Export)),
                ),
            ],
            Some(lead),
            None,
        )
    }
}

/// The primary button's words: Export and the format it writes.
fn export_label(format: BomFormat) -> MessageId {
    match format {
        BomFormat::Csv => ids::BOM_EXPORT_CSV,
        BomFormat::Xlsx => ids::BOM_EXPORT_XLSX,
        BomFormat::Html => ids::BOM_EXPORT_HTML,
    }
}

/// The footer status: `visible` of all lines, the parts the BOM lists and,
/// while a price column is shown, the price note ([`price_status`]).
fn status_line(i18n: &I18n, table: &BomTable, columns: &[BomColumn], visible: usize) -> Localized {
    let parts: u64 = table.rows.iter().map(|row| u64::from(row.qty)).sum();
    let counts = [
        ("visible", signex_i18n::Arg::from(visible)),
        ("total", table.rows.len().into()),
        ("parts", parts.into()),
    ];
    match price_status(i18n, table, columns) {
        Some(prices) => {
            let mut args = counts.to_vec();
            args.push(("prices", prices.into()));
            i18n.message(ids::BOM_STATUS_VISIBLE_PRICES, &args)
        }
        None => i18n.message(ids::BOM_STATUS_VISIBLE, &counts),
    }
}

/// The footer's price summary while a price column is shown (#1023): the
/// total per currency, and how many lines have no cached price (no price
/// for their library row or MPN). `None` while no price column is shown.
fn price_status(i18n: &I18n, table: &BomTable, columns: &[BomColumn]) -> Option<String> {
    if !columns
        .iter()
        .any(|column| BomColumn::PRICES.contains(column))
    {
        return None;
    }
    let totals = signex_output::bom::price_totals(table);
    if totals.is_empty() {
        return Some(i18n.message_plain(ids::BOM_PRICE_NONE, &[]));
    }
    let unpriced = unpriced_lines(table);
    // Amounts and currency codes are written the same in every language.
    let sums: Vec<String> = totals
        .iter()
        .map(|(currency, total)| format!("{} {currency}", signex_output::bom::money(*total)))
        .collect();
    let sums = signex_i18n::Arg::from(sums.join(" + "));
    Some(if unpriced > 0 {
        i18n.message_plain(
            ids::BOM_PRICE_TOTAL_UNPRICED,
            &[("sums", sums), ("count", unpriced.into())],
        )
    } else {
        i18n.message_plain(ids::BOM_PRICE_TOTAL, &[("sums", sums)])
    })
}

/// How many lines have no cached price (none for their library row or
/// MPN): the footer's count and the General tab's Prices note (#3463).
pub(super) fn unpriced_lines(table: &BomTable) -> usize {
    table.rows.iter().filter(|row| row.price.is_none()).count()
}

#[cfg(test)]
#[path = "footer_tests.rs"]
mod tests;
