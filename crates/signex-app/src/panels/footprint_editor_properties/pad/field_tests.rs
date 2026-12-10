//! The pad form's row labels are the size of the footprint form's (#2262):
//! one Properties dock, one label size.
use iced::widget::Space;
use iced::{Color, Element, Length, Widget as _};
use signex_i18n::UserText;
use signex_widgets::text;

use super::super::super::PanelMsg;
use super::field::labelled_row;
use crate::layout_probe::{load_app_fonts, natural};
use crate::styles::TypeScale;

const LABEL: &str = "Designator";

#[test]
fn a_pad_form_label_is_the_size_of_a_footprint_form_label() {
    load_app_fonts();
    let pad: Element<'_, PanelMsg> = labelled_row(
        UserText::new(LABEL),
        Space::new().boxed(),
        (Length::Shrink, Length::Shrink),
        Color::BLACK,
    );
    // The footprint form's label (`rows.rs`): body text.
    let footprint: Element<'_, PanelMsg> = text(UserText::new(LABEL))
        .size(TypeScale::DEFAULT.body)
        .boxed();
    let (pad, footprint) = (natural(pad, LABEL), natural(footprint, LABEL));
    assert_eq!(
        (pad.width, pad.height),
        (footprint.width, footprint.height),
        "a pad form label lays out like a footprint form label"
    );
}
