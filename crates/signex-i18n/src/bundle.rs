//! One Fluent bundle per locale, and rendering a message through it.

use std::borrow::Cow;
use std::fmt;
use std::sync::{Arc, OnceLock};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentError, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

use crate::catalog::{self, EN_US, EN_XA};
use crate::numbers::format_value;
use signex_i18n_ids::ArgValue;

use crate::Arg;

/// Resources are shared, so every bundle of a locale reuses one parse of its
/// embedded catalog.
pub(crate) type Bundle = FluentBundle<Arc<FluentResource>>;

fn pseudolocalize(text: &str) -> Cow<'_, str> {
    fluent_pseudo::transform(text, false, true)
}

/// Whether `bundle` is the pseudolocale's. Its whole rendered message is
/// bracketed, so a string drawn without brackets is not from the catalog
/// (#2064). The transform alone cannot: it sees each text run, not the message.
fn is_pseudo(bundle: &Bundle) -> bool {
    bundle.locales.first().is_some_and(|lang| {
        lang.language.as_str() == "en" && lang.region.as_ref().is_some_and(|r| r.as_str() == "XA")
    })
}

/// The bundle of `tag`, built from its embedded sources. A source that does
/// not parse keeps its good messages and reports the rest.
pub(crate) fn build(tag: &str) -> Bundle {
    let mut bundle = empty(tag);
    for resource in catalog_resources(tag) {
        add_resource(&mut bundle, tag, resource);
    }
    bundle
}

/// [`build`] over explicit sources.
#[cfg(test)]
pub(crate) fn build_from(tag: &str, sources: &[&str]) -> Bundle {
    let mut bundle = empty(tag);
    for source in sources {
        add_source(&mut bundle, tag, source);
    }
    bundle
}

/// A bundle of `tag` with no messages yet: its formatter, and the
/// pseudolocale's transform.
fn empty(tag: &str) -> Bundle {
    let lang: LanguageIdentifier = tag.parse().expect("a catalog tag is a valid BCP 47 tag");
    let mut bundle = FluentBundle::new_concurrent(vec![lang]);
    bundle.set_formatter(Some(format_value));
    if tag == EN_XA {
        bundle.set_transform(Some(pseudolocalize));
    }
    bundle
}

/// The embedded sources of `tag`, parsed. The en-US catalog, which the
/// pseudolocale shares, is parsed once per process: every app built here
/// (each test fixture, each language change) parsed it twice, its locale's
/// copy and the en-US fallback, at about 57 ms a build (#3534). The cache is
/// keyed on the catalog's tag, never on the address of its sources (#3546).
fn catalog_resources(tag: &str) -> Vec<Arc<FluentResource>> {
    static EN_US_PARSED: OnceLock<Vec<Arc<FluentResource>>> = OnceLock::new();
    if catalog::source_catalog(tag) == Some(EN_US) {
        return EN_US_PARSED.get_or_init(|| parse_catalog(EN_US)).clone();
    }
    parse_catalog(tag)
}

/// Every embedded source of `tag`, parsed afresh.
fn parse_catalog(tag: &str) -> Vec<Arc<FluentResource>> {
    catalog::sources(tag)
        .iter()
        .map(|source| parse(tag, source))
        .collect()
}

/// Add one `.ftl` source to `bundle`. A source that does not parse keeps its
/// good messages and reports the rest; an id already in the bundle keeps its
/// first message.
pub(crate) fn add_source(bundle: &mut Bundle, tag: &str, source: &str) {
    add_resource(bundle, tag, parse(tag, source));
}

/// `source` parsed; what does not parse is reported and left out.
fn parse(tag: &str, source: &str) -> Arc<FluentResource> {
    let resource =
        FluentResource::try_new(source.to_owned()).unwrap_or_else(|(partial, errors)| {
            log::error!("A {tag} message file does not parse: {errors:?}");
            partial
        });
    Arc::new(resource)
}

fn add_resource(bundle: &mut Bundle, tag: &str, resource: Arc<FluentResource>) {
    if let Err(errors) = bundle.add_resource(resource) {
        log::error!("A {tag} message file repeats a message id: {errors:?}");
    }
}

/// A rendered message and, when Fluent hit errors on the way, what they were.
pub(crate) struct Rendered {
    pub text: String,
    pub problems: Option<String>,
}

/// `id` rendered in `bundle`, or `None` when the bundle has no such message.
pub(crate) fn render(bundle: &Bundle, id: &str, args: &[(&str, Arg)]) -> Option<Rendered> {
    let pattern = bundle.get_message(id)?.value()?;
    let fluent_args = fluent_args(args);
    let mut errors = Vec::new();
    let text = bundle.format_pattern(pattern, Some(&fluent_args), &mut errors);
    Some(rendered(bundle, text, &errors))
}

/// [`render`] without the bidi isolation marks Fluent puts around each
/// placeable. Marks inside an argument's own text stay (#2863).
pub(crate) fn render_plain(bundle: &Bundle, id: &str, args: &[(&str, Arg)]) -> Option<Rendered> {
    let pattern = bundle.get_message(id)?.value()?;
    let fluent_args = fluent_args(args);
    let mut errors = Vec::new();
    let mut text = WithoutIsolation::default();
    let written = bundle.write_pattern(&mut text, pattern, Some(&fluent_args), &mut errors);
    debug_assert!(written.is_ok(), "writing to a String cannot fail");
    Some(rendered(bundle, Cow::Owned(text.0), &errors))
}

fn rendered(bundle: &Bundle, text: Cow<'_, str>, errors: &[FluentError]) -> Rendered {
    let problems = (!errors.is_empty()).then(|| format!("{errors:?}"));
    let text = if is_pseudo(bundle) {
        format!("[{text}]")
    } else {
        text.into_owned()
    };
    Rendered { text, problems }
}

/// A writer that drops the isolation marks Fluent writes around a
/// placeable. Fluent writes each mark as one `write_char` and an argument's
/// text through `write_str`, so text an argument holds is kept as it is.
#[derive(Default)]
struct WithoutIsolation(String);

impl fmt::Write for WithoutIsolation {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0.push_str(text);
        Ok(())
    }

    fn write_char(&mut self, c: char) -> fmt::Result {
        if !matches!(c, '\u{2068}' | '\u{2069}') {
            self.0.push(c);
        }
        Ok(())
    }
}

/// `args` as Fluent arguments; a text argument is borrowed, not copied.
fn fluent_args<'a>(args: &'a [(&'a str, Arg)]) -> FluentArgs<'a> {
    let mut fluent_args = FluentArgs::with_capacity(args.len());
    for (key, arg) in args {
        let value = match arg.value() {
            ArgValue::Text(text) => FluentValue::from(text),
            ArgValue::Number(number) => FluentValue::from(number),
        };
        fluent_args.set(*key, value);
    }
    fluent_args
}

#[cfg(test)]
mod args_tests {
    use super::*;

    #[test]
    fn a_text_argument_is_borrowed_not_copied() {
        let args = [("name", Arg::from("R1")), ("count", Arg::from(2_u32))];
        let fluent = fluent_args(&args);
        let Some(FluentValue::String(Cow::Borrowed(text))) = fluent.get("name") else {
            panic!("the text argument was copied: {:?}", fluent.get("name"));
        };
        assert_eq!(*text, "R1");
        assert!(matches!(fluent.get("count"), Some(FluentValue::Number(_))));
    }
}

#[cfg(test)]
mod plain_tests {
    use std::fmt::Write as _;

    use super::*;

    /// Text without marks is kept as it is; the marks Fluent places are
    /// dropped and the ones an argument holds kept (#2863).
    #[test]
    fn the_plain_render_drops_only_the_placed_marks() {
        let mut text = WithoutIsolation::default();
        text.write_str("Board Reports").unwrap();
        assert_eq!(text.0, "Board Reports");

        let sources = ["hello = Hello { $name } and { $count }\n"];
        let bundle = build_from(EN_US, &sources);
        let args = [
            ("name", Arg::from("R\u{2068}1\u{2069}")),
            ("count", Arg::from(3_u32)),
        ];
        let isolated = render(&bundle, "hello", &args).unwrap().text;
        assert_eq!(
            isolated,
            "Hello \u{2068}R\u{2068}1\u{2069}\u{2069} and \u{2068}3\u{2069}"
        );
        let plain = render_plain(&bundle, "hello", &args).unwrap().text;
        assert_eq!(plain, "Hello R\u{2068}1\u{2069} and 3");
        assert!(render_plain(&bundle, "absent", &args).is_none());
    }
}

#[cfg(test)]
mod shared_parse_tests {
    use super::*;

    /// The en-US catalog is parsed once: later builds, and the pseudolocale,
    /// reuse the same resources (#3534).
    #[test]
    fn the_en_us_catalog_is_parsed_once_and_shared() {
        let first = catalog_resources(EN_US);
        let again = catalog_resources(EN_US);
        let pseudo = catalog_resources(EN_XA);
        assert!(!first.is_empty());
        assert_eq!(first.len(), again.len());
        assert_eq!(first.len(), pseudo.len());
        for ((a, b), c) in first.iter().zip(&again).zip(&pseudo) {
            assert!(Arc::ptr_eq(a, b), "a second build reuses the parse");
            assert!(Arc::ptr_eq(a, c), "the pseudolocale reuses the en-US parse");
        }
    }

    /// The cache is keyed on the catalog a tag reads, so sharing does not
    /// depend on where the compiler puts the sources (#3546). A tag with no
    /// catalog parses nothing and shares nothing.
    #[test]
    fn the_parse_cache_is_keyed_on_the_catalog_tag() {
        assert_eq!(catalog::source_catalog(EN_US), Some(EN_US));
        assert_eq!(catalog::source_catalog(EN_XA), Some(EN_US));
        assert_eq!(catalog::source_catalog("de-DE"), None);
        assert!(catalog_resources("de-DE").is_empty());
        let cached = catalog_resources(EN_XA);
        let fresh = parse_catalog(EN_US);
        assert_eq!(cached.len(), fresh.len());
        assert_eq!(cached.len(), catalog::EN_US_SOURCES.len());
        for (cached, fresh) in cached.iter().zip(&fresh) {
            assert!(
                !Arc::ptr_eq(cached, fresh),
                "a fresh parse is not the cache"
            );
        }
    }

    /// Bundles built from shared resources render as before, each with its
    /// own locale's transform.
    #[test]
    fn shared_resources_keep_each_bundles_own_rendering() {
        let us = build(EN_US);
        let xa = build(EN_XA);
        let id = "board-reports-title";
        let plain = render(&us, id, &[]).expect("en-US has the message");
        let pseudo = render(&xa, id, &[]).expect("the pseudolocale has the message");
        assert_eq!(plain.text, "Board Reports");
        assert_ne!(plain.text, pseudo.text, "the pseudolocale still transforms");
    }
}
