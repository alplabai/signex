//! #4248: the editor bar of a copy of a stock footprint offers Copy Again,
//! as the symbol editor does; a footprint that is no copy has none.

use std::path::PathBuf;

use signex_types::theme::{ThemeId, theme_tokens};

use super::mode_switcher_bar;
use crate::app::FootprintDocument;
use crate::library::messages::LibraryMessage;
use crate::library::stock_copy::StockCopyMsg;
use crate::styles::TextScale;

fn editor(copied_from: Option<uuid::Uuid>) -> FootprintDocument {
    let mut file =
        signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("SOIC-8"));
    file.copied_from = copied_from;
    FootprintDocument::new(PathBuf::from("/lib/footprints/soic.snxfpt"), file)
}

/// What a click on the bar's Copy Again sends.
fn copy_again_click(editor: &FootprintDocument) -> Vec<LibraryMessage> {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let i18n = signex_i18n::I18n::en_us();
    let label = signex_i18n::t!(i18n, signex_i18n::ids::EDITORS_FOOTPRINT_COPY_AGAIN);
    crate::layout_probe::messages_on_click(
        mode_switcher_bar(editor, &tokens, &i18n, None, TextScale::DEFAULT),
        iced::Size::new(1200.0, 200.0),
        &label.into_string(),
    )
}

#[test]
fn a_copy_of_a_stock_footprint_offers_copy_again() {
    let copy = editor(Some(uuid::Uuid::from_u128(0x4248)));
    let sent = copy_again_click(&copy);
    assert!(
        matches!(
            sent.as_slice(),
            [LibraryMessage::StockCopy(StockCopyMsg::CopyAgainRequested(path))]
                if *path == copy.path
        ),
        "{sent:?}"
    );
}

#[test]
fn a_footprint_that_is_no_copy_has_no_copy_again() {
    assert!(copy_again_click(&editor(None)).is_empty());
}
