//! The small marks the cards draw beside a label, so a kind or a warning is
//! told by shape as well as by colour: `+` added, `~` changed, `−` removed,
//! `!` unverified.

use std::sync::OnceLock;

use iced::widget::svg;
use iced::{Color, Element, Theme, Widget as _};

/// A mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Glyph {
    Plus,
    Tilde,
    Minus,
    Bang,
}

const PLUS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12"><path d="M6 2.5v7M2.5 6h7" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#;
const TILDE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12"><path d="M2.5 7c1-2 2.5-2 3.5-1s2.5 1 3.5-1" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#;
const MINUS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12"><path d="M2.5 6h7" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#;
const BANG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12"><path d="M6 2v5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><circle cx="6" cy="9.5" r="0.9" fill="currentColor"/></svg>"#;

impl Glyph {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Plus => PLUS,
            Self::Tilde => TILDE,
            Self::Minus => MINUS,
            Self::Bang => BANG,
        }
    }

    fn handle(self) -> svg::Handle {
        static HANDLES: OnceLock<[svg::Handle; 4]> = OnceLock::new();
        let handles = HANDLES.get_or_init(|| {
            [Self::Plus, Self::Tilde, Self::Minus, Self::Bang]
                .map(|g| svg::Handle::from_memory(g.bytes()))
        });
        handles[self as usize].clone()
    }
}

/// `glyph` in `ink`, `side` square.
pub(super) fn glyph<'a, M: 'a>(glyph: Glyph, side: f32, ink: Color) -> Element<'a, M> {
    svg(glyph.handle())
        .width(side)
        .height(side)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..svg::Style::default()
        })
        .boxed()
}
