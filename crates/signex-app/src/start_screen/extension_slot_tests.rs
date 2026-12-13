//! #3890: a Start-screen section that reports itself hidden draws nothing,
//! and the slot at the top of Home draws one row per extension, or nothing.

use iced::{Element, Widget as _};
use signex_i18n::{I18n, ids, t};
use signex_widgets::text;

use super::extension_slot::{home_end, home_top};
use super::tests::{Fixture, MOCK_WINDOW};
use crate::extension::points::StartScreenSlot;
use crate::extension::test_extension::{BODY, LABEL};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, ExtensionView, ViewContext,
};

/// A section that says [`BODY`] and reports itself hidden while `hidden`.
struct Section {
    hidden: bool,
}

impl ExtensionView for Section {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, BODY)).boxed()
    }

    fn is_hidden(&self, _cx: ViewContext<'_>) -> bool {
        self.hidden
    }
}

/// An extension that adds each (key, slot, hidden) as a [`Section`].
struct Adds(Vec<(&'static str, StartScreenSlot, bool)>);

impl Extension for Adds {
    fn name(&self) -> &str {
        "probe"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        for &(key, slot, hidden) in &self.0 {
            points
                .start_screen
                .add(key, LABEL, slot, Section { hidden })
                .expect("the section");
        }
    }
}

fn host(sections: &[(&'static str, StartScreenSlot, bool)]) -> ExtensionHost {
    ExtensionHost::install(vec![Box::new(Adds(sections.to_vec()))]).expect("installs")
}

fn texts(fx: &Fixture) -> Vec<String> {
    fx.texts(MOCK_WINDOW)
        .into_iter()
        .map(|laid_out| laid_out.text)
        .collect()
}

/// How many parts the top slot and the end slot add to Home:
/// `(top, end)`.
fn parts(host: &ExtensionHost) -> (usize, usize) {
    let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteDark);
    let i18n = I18n::en_us();
    (
        home_top(&tokens, &i18n, host).len(),
        home_end(&tokens, &i18n, host).len(),
    )
}

/// A hidden section adds nothing to Home: no heading, no body and no
/// spacing, so the page lays out as it does with no extension.
#[test]
fn a_hidden_section_draws_no_heading_and_no_body() {
    let hidden = host(&[("ext.probe.quiet", StartScreenSlot::HomeEnd, true)]);
    assert_eq!(parts(&hidden), (0, 0));

    let mut fx = Fixture::new(&[]);
    let community = texts(&fx);
    fx.extensions = hidden;
    assert_eq!(texts(&fx), community);
}

/// Next to a hidden section a visible one draws as before: its heading,
/// then its body, after every built-in part of Home.
#[test]
fn a_visible_section_beside_a_hidden_one_draws_as_before() {
    let mut fx = Fixture::new(&[]);
    let community = texts(&fx);
    fx.extensions = host(&[
        ("ext.probe.quiet", StartScreenSlot::HomeEnd, true),
        ("ext.probe.shown", StartScreenSlot::HomeEnd, false),
    ]);
    assert_eq!(parts(&fx.extensions), (0, 2));
    let heading = fx.says(LABEL, &[]);
    let body = fx.says(BODY, &[]);
    let drawn = texts(&fx);
    assert_eq!(drawn[..community.len()], community[..]);
    assert_eq!(drawn[community.len()..], [heading, body]);
}

/// With no row in it, the top slot adds nothing: no extension, an extension
/// with only an end-of-Home section, or one whose top row is hidden.
#[test]
fn the_top_of_home_slot_is_empty_when_no_extension_fills_it() {
    assert_eq!(parts(&ExtensionHost::default()), (0, 0));
    let end_only = host(&[("ext.probe.shown", StartScreenSlot::HomeEnd, false)]);
    assert_eq!(parts(&end_only).0, 0);
    let hidden = host(&[("ext.probe.status", StartScreenSlot::HomeTop, true)]);
    assert_eq!(parts(&hidden), (0, 0));

    let mut fx = Fixture::new(&[]);
    let community = texts(&fx);
    fx.extensions = hidden;
    assert_eq!(texts(&fx), community);
}

/// A filled top slot draws the row, without a heading, right above the
/// hero title; the rest of Home is unchanged.
#[test]
fn a_top_of_home_row_draws_above_the_hero_without_a_heading() {
    let mut fx = Fixture::new(&[]);
    let community = texts(&fx);
    fx.extensions = host(&[("ext.probe.status", StartScreenSlot::HomeTop, false)]);
    assert_eq!(parts(&fx.extensions), (1, 0));

    let body = fx.says(BODY, &[]);
    let hero = fx.says(ids::START_HERO_TITLE, &[]);
    let drawn = texts(&fx);
    let at = drawn
        .iter()
        .position(|said| *said == body)
        .expect("the row");
    assert_eq!(drawn.get(at + 1), Some(&hero));
    let mut without_row = drawn.clone();
    without_row.remove(at);
    assert_eq!(without_row, community);
    assert!(!drawn.contains(&fx.says(LABEL, &[])), "no heading");
}
