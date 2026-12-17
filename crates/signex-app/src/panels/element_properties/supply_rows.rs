//! The lifecycle pill and the stock line of a placed part's library row
//! (#1297; Properties ▸ General). Information only: nothing here warns
//! about the part or blocks it, and nothing is fetched; the cached offer
//! the library already holds is all there is (docs/DECISIONS.md).

use super::super::*;
use crate::library::editor::kit::toned_pill;
use crate::library::placed_part::PartSupply;
use crate::panels::components_panel::lifecycle_words::lifecycle_words;
use crate::styles::{Spacing, TypeScale};
use iced::Widget;
use signex_i18n::{I18n, ids, t};
use signex_widgets::theme_ext;

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// The Lifecycle and Stock rows; nothing without a placed part's supply.
pub(super) fn push_supply_rows<'a>(
    c: Column<Element<'a, PanelMsg>>,
    supply: Option<&PartSupply>,
    label: Color,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Column<Element<'a, PanelMsg>> {
    let Some(supply) = supply else {
        return c;
    };
    let (word, tone) = lifecycle_words(supply.state);
    let pill = toned_pill::<PanelMsg>(t!(i18n, word).into_string(), tone, tokens);
    c.push(value_row(
        t!(i18n, ids::PROPERTIES_PART_SUPPLY_LIFECYCLE),
        pill,
        label,
    ))
    .push(value_row(
        t!(i18n, ids::PROPERTIES_PART_SUPPLY_STOCK),
        stock_line(supply, i18n, tokens),
        label,
    ))
}

/// The ink of an offer's age: the warn tone once the cached price is stale.
fn age_color(stale: bool, tokens: &ThemeTokens) -> Color {
    if stale {
        theme_ext::warning_color(tokens)
    } else {
        crate::styles::tokens::resolve(tokens).ink4
    }
}

/// "41200 · DigiKey" and its age, or "—" while no offer reports a stock.
fn stock_line<'a>(supply: &PartSupply, i18n: &I18n, tokens: &ThemeTokens) -> Element<'a, PanelMsg> {
    let ink = crate::styles::ti(tokens.text);
    let line = iced::widget::Row::<Element<'a, PanelMsg>>::new()
        .spacing(SP.s)
        .align_y(iced::Alignment::Center);
    let line = match &supply.offer {
        Some(offer) => line
            .push(
                signex_widgets::text(t!(
                    i18n,
                    ids::PROPERTIES_PART_SUPPLY_STOCK_LINE,
                    "stock" => offer.stock,
                    "distributor" => offer.distributor.clone()
                ))
                .size(TS.body)
                .color(ink)
                .boxed(),
            )
            .push(
                signex_widgets::text(signex_i18n::UserText::new(offer.age.clone()))
                    .size(TS.caption)
                    .color(age_color(offer.stale, tokens))
                    .boxed(),
            ),
        None => line.push(
            signex_widgets::text(t!(i18n, ids::PROPERTIES_PART_SUPPLY_STOCK_UNKNOWN))
                .size(TS.body)
                .color(age_color(false, tokens))
                .boxed(),
        ),
    };
    line.boxed()
}

/// A read-only row: the label column and a value element.
fn value_row<'a>(
    label_text: signex_i18n::Localized,
    value: Element<'a, PanelMsg>,
    label: Color,
) -> Element<'a, PanelMsg> {
    container(
        iced::widget::row![
            property_label(label_text, label),
            container(value)
                .padding(crate::kit::inset::value_box())
                .clip(true)
                .width(Length::FillPortion(PROPERTY_CONTROL_PORTION)),
        ]
        .spacing(SP.m)
        .align_y(iced::Alignment::Center),
    )
    .padding(crate::kit::inset::vertical(
        crate::kit::metrics::PROPERTY_ROW_PAD_Y,
    ))
    .width(Length::Fill)
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::lay_out_texts;
    use crate::library::placed_part::StockOffer;
    use signex_library::LifecycleState;
    use signex_types::theme::{ThemeId, theme_tokens};

    fn words(supply: Option<PartSupply>, id: ThemeId) -> Vec<String> {
        let tokens = theme_tokens(id);
        let en = I18n::en_us();
        let column = push_supply_rows(Column::new(), supply.as_ref(), Color::BLACK, &en, &tokens);
        lay_out_texts(column.boxed(), iced::Size::new(300.0, 200.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect()
    }

    fn offer(stock: u32, age: &str, stale: bool) -> Option<StockOffer> {
        Some(StockOffer {
            stock,
            distributor: "DigiKey".into(),
            age: age.into(),
            stale,
        })
    }

    /// An Active part with a fresh offer, an NRND part whose price is a
    /// stale 9 days old, and a part the library does not know: Unknown with
    /// a "—" stock, in both Graphite themes.
    #[test]
    fn the_badge_reads_lifecycle_and_best_stock() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let active = PartSupply {
                state: Some(LifecycleState::Released),
                offer: offer(41_200, "2 d ago", false),
            };
            let nrnd = PartSupply {
                state: Some(LifecycleState::Deprecated),
                offer: offer(300, "9 d ago", true),
            };
            let unknown = PartSupply::default();
            let line = |w: &[String]| w[1..].join("");
            let a = words(Some(active), id);
            assert_eq!(a[0..2], ["Lifecycle", "Active"], "{id:?}");
            assert!(a.contains(&"Stock".to_string()), "{id:?}: {a:?}");
            assert!(line(&a).contains("41"), "{id:?}: {a:?}");
            assert!(a.contains(&"2 d ago".to_string()), "{id:?}: {a:?}");
            let n = words(Some(nrnd), id);
            assert_eq!(n[1], "NRND", "{id:?}");
            assert!(n.contains(&"9 d ago".to_string()), "{id:?}: {n:?}");
            let u = words(Some(unknown), id);
            assert_eq!(u[1], "Unknown", "{id:?}");
            assert_eq!(u.last().map(String::as_str), Some("\u{2014}"), "{id:?}");
            assert!(!u.iter().any(|t| t.contains("ago")), "{id:?}: {u:?}");
        }
    }

    #[test]
    fn no_supply_adds_no_rows() {
        assert!(words(None, ThemeId::GraphiteLight).is_empty());
    }

    /// Only a stale age is drawn in the warn tone.
    #[test]
    fn a_stale_age_takes_the_warn_tone() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            assert_eq!(age_color(true, &tokens), theme_ext::warning_color(&tokens));
            assert_ne!(age_color(false, &tokens), theme_ext::warning_color(&tokens));
        }
    }
}
