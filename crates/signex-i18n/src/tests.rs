use unic_langid::LanguageIdentifier;

use crate::bundle::{build_from, render};
use crate::catalog::{EN_US, EN_XA};
use crate::locale::negotiate;
use crate::{Arg, I18n, LanguagePref, LocalNumber, MessageId, UserText, ids};

const FSI: char = '\u{2068}';
const PDI: char = '\u{2069}';

fn langs(tags: &[&str]) -> Vec<LanguageIdentifier> {
    tags.iter().map(|t| t.parse().unwrap()).collect()
}

fn i18n(tag: &str) -> I18n {
    I18n::new(&LanguagePref::Locale(tag.to_owned()))
}

#[test]
fn negotiation_falls_back_to_en_us() {
    assert_eq!(negotiate(&langs(&["tr-TR"])), EN_US);
    assert_eq!(negotiate(&langs(&["tr-TR", "fr"])), EN_US);
    assert_eq!(negotiate(&langs(&[])), EN_US);
}

#[test]
fn negotiation_prefers_an_exact_match_then_the_language() {
    assert_eq!(negotiate(&langs(&["en-XA"])), EN_XA);
    assert_eq!(negotiate(&langs(&["tr-TR", "en-XA"])), EN_XA);
    assert_eq!(negotiate(&langs(&["en"])), EN_US);
}

#[test]
fn an_unknown_saved_locale_keeps_its_pref_and_renders_in_en_us() {
    let lost = i18n("tr-TR");
    assert_eq!(lost.dropped_locale(), Some("tr-TR"));
    assert_eq!(lost.pref(), &LanguagePref::Locale("tr-TR".into()));
    assert_eq!(lost.locale(), EN_US);
    assert_eq!(t!(lost, ids::MENU_FILE).to_string(), "File");
    assert_eq!(i18n("en-US").dropped_locale(), None);
}

#[test]
fn a_case_or_script_variant_of_an_available_language_is_not_dropped() {
    for tag in ["en-xa", "EN-xa", "en-Latn-XA"] {
        let variant = i18n(tag);
        assert_eq!(variant.dropped_locale(), None, "{tag}");
        assert_eq!(variant.locale(), EN_XA, "{tag}");
        assert_eq!(variant.pref(), &LanguagePref::Locale(tag.into()));
    }
}

#[test]
fn another_english_renders_en_us_and_is_not_reported_as_lost() {
    let british = i18n("en-GB");
    assert_eq!(british.locale(), EN_US);
    assert_eq!(british.dropped_locale(), None);
}

#[test]
fn an_unparseable_saved_tag_is_dropped() {
    assert_eq!(i18n("not a tag").dropped_locale(), Some("not a tag"));
}

#[test]
fn the_picker_shows_a_saved_tag_the_list_does_not_have() {
    let lost = i18n("tr-TR");
    let row = lost.option_for(&lost.pref().clone());
    assert_eq!(row.pref, LanguagePref::Locale("tr-TR".into()));
    assert_eq!(row.label, "tr-TR");
    let system = lost.option_for(&LanguagePref::System);
    assert_eq!(system.label, "System default");
}

#[test]
fn a_problem_is_logged_once_however_often_the_message_is_rendered() {
    let en = i18n("en-US");
    let missing = MessageId::unlisted_for_test("no-such-message");
    for _ in 0..3 {
        let _ = t!(en, missing);
    }
    assert_eq!(en.emitted_for_test(), 1);
    let xa = i18n("en-XA");
    for _ in 0..3 {
        let _ = t!(xa, missing);
    }
    // One fall-back line and one missing line, not six.
    assert_eq!(xa.emitted_for_test(), 2);
}

#[test]
fn a_message_missing_everywhere_shows_its_id() {
    let en = i18n("en-US");
    assert_eq!(
        t!(en, MessageId::unlisted_for_test("no-such-message")).to_string(),
        "no-such-message"
    );
}

#[test]
fn the_pseudolocale_transforms_text_and_en_us_is_untouched() {
    let xa = t!(i18n("en-XA"), ids::MENU_FILE).to_string();
    assert_ne!(xa, "File");
    assert!(xa.contains('Ƒ'), "accented capital F in {xa}");
    assert_eq!(t!(i18n("en-US"), ids::MENU_FILE).to_string(), "File");
}

/// Mockup row 144a (#2064): the pseudolocale brackets each whole message once,
/// arguments inside, so text without brackets is not from the catalog.
#[test]
fn the_pseudolocale_brackets_the_whole_message() {
    let xa = t!(i18n("en-XA"), ids::MENU_FILE).to_string();
    assert!(xa.starts_with('[') && xa.ends_with(']'), "{xa}");
    let sources = ["hello = Hello { $name }, again\n"];
    let args = [("name", Arg::from("R1"))];
    let pseudo = render(&build_from(EN_XA, &sources), "hello", &args)
        .unwrap()
        .text;
    assert!(
        pseudo.starts_with("[Ħ") && pseudo.ends_with(']'),
        "{pseudo}"
    );
    assert_eq!(pseudo.matches('[').count(), 1, "{pseudo}");
    assert!(pseudo.contains(&format!("{FSI}R1{PDI}")), "{pseudo}");
    let plain = render(&build_from(EN_US, &sources), "hello", &args)
        .unwrap()
        .text;
    assert_eq!(plain, format!("Hello {FSI}R1{PDI}, again"));
}

#[test]
fn numbers_follow_the_locale_through_icu() {
    let source = "count = { $n } items\n";
    let arg = [("n", Arg::from(LocalNumber(1_234_567.5)))];
    let us = render(&build_from("en-US", &[source]), "count", &arg)
        .unwrap()
        .text;
    let de = render(&build_from("de", &[source]), "count", &arg)
        .unwrap()
        .text;
    assert!(us.contains("1,234,567.5"), "{us}");
    assert!(de.contains("1.234.567,5"), "{de}");
}

#[test]
fn isolation_marks_wrap_only_placeables() {
    let sources = ["plain = Plain text\nhello = Hello { $name }\n"];
    let bundle = build_from("en-US", &sources);
    let plain = render(&bundle, "plain", &[]).unwrap().text;
    let hello = render(&bundle, "hello", &[("name", Arg::from("R1"))])
        .unwrap()
        .text;
    assert!(!plain.contains(FSI) && !plain.contains(PDI), "{plain:?}");
    assert_eq!(hello, format!("Hello {FSI}R1{PDI}"));
}

/// A message splits around an argument's value where the argument is, not
/// where the same word occurs in the sentence, and the isolation marks are
/// dropped with the split (the reset confirm's key cap, mockup row 76). A value the
/// message does not hold, or an empty one, does not split it.
#[test]
fn a_message_splits_around_an_argument_value() {
    let en = i18n("en-US");
    let undo = en.message(
        ids::DIALOG_ANNOTATE_RESET_ONE_STEP,
        &[("undo", Arg::from("Ctrl+Z"))],
    );
    let (before, value, after) = undo
        .split_around("Ctrl+Z")
        .expect("the shortcut is in the sentence");
    assert_eq!(before.into_string(), "One undo step: ");
    assert_eq!(value.into_string(), "Ctrl+Z");
    assert_eq!(after.into_string(), " restores every sheet until you save.");

    let word = en.message(
        ids::DIALOG_ANNOTATE_RESET_ONE_STEP,
        &[("undo", Arg::from("step"))],
    );
    let (before, _, after) = word.split_around("step").expect("the argument");
    assert_eq!(before.into_string(), "One undo step: ");
    assert_eq!(after.into_string(), " restores every sheet until you save.");

    assert!(undo.split_around("Ctrl+Y").is_none());
    assert!(undo.split_around("").is_none());
}

#[test]
fn the_catalog_title_has_no_isolation_marks() {
    let title = t!(i18n("en-US"), ids::MENU_FILE).to_string();
    assert!(!title.contains(FSI) && !title.contains(PDI));
}

#[test]
fn the_language_list_starts_with_system_and_is_ordered_by_code() {
    let en = i18n("en-US");
    let options = en.language_options();
    assert_eq!(options[0].pref, LanguagePref::System);
    assert_eq!(options[0].label, "System default");
    let tags: Vec<_> = options[1..]
        .iter()
        .map(|o| o.pref.saved_tag().unwrap())
        .collect();
    let mut sorted = tags.clone();
    sorted.sort_unstable();
    assert_eq!(tags, sorted);
    assert_eq!(options[1].label, "English (United States)");
    assert_eq!(
        en.option_for(&LanguagePref::Locale(EN_US.into())),
        options[1].clone()
    );
}

#[test]
fn the_pseudolocale_is_listed_only_in_debug_builds() {
    let listed = i18n("en-US")
        .language_options()
        .iter()
        .any(|o| o.pref == LanguagePref::Locale(EN_XA.into()));
    assert_eq!(listed, cfg!(debug_assertions));
}

#[test]
fn an_absent_saved_language_reads_as_system() {
    assert_eq!(LanguagePref::from_saved(None), LanguagePref::System);
    assert_eq!(LanguagePref::System.saved_tag(), None);
    let xa = LanguagePref::from_saved(Some("en-XA"));
    assert_eq!(LanguagePref::from_saved(xa.saved_tag()), xa);
}

#[test]
fn user_text_is_kept_verbatim() {
    assert_eq!(UserText::new("NET_1").as_str(), "NET_1");
}

#[test]
fn message_plain_leaves_no_isolation_marks() {
    let en = i18n("en-US");
    let args: &[(&str, Arg)] = &[("title", "a.snxsch".into())];
    assert_eq!(
        en.message_plain(crate::menu_ids::CTX_TAB_CLOSE, args),
        "Close a.snxsch"
    );
    // The bundle still isolates; only the plain form is stripped.
    let isolated = en.message(crate::menu_ids::CTX_TAB_CLOSE, args).to_string();
    assert!(
        isolated.contains(FSI) && isolated.contains(PDI),
        "{isolated:?}"
    );
}

/// #2863: the plain form drops only the marks Fluent puts around an
/// argument; marks inside the argument's own text (a file name, a
/// designator) stay.
#[test]
fn message_plain_keeps_isolation_marks_inside_an_argument() {
    let en = i18n("en-US");
    let title = format!("a{FSI}b{PDI}.snxsch");
    let args: &[(&str, Arg)] = &[("title", title.as_str().into())];
    assert_eq!(
        en.message_plain(crate::menu_ids::CTX_TAB_CLOSE, args),
        format!("Close {title}")
    );
    let lone = FSI.to_string();
    let args: &[(&str, Arg)] = &[("title", lone.as_str().into())];
    assert_eq!(
        en.message_plain(crate::menu_ids::CTX_TAB_CLOSE, args),
        format!("Close {FSI}")
    );
}

/// #2569: a name such as a copper layer's `L2` stays one plain name.
#[test]
fn name_plain_is_the_plain_text_as_a_localized_name() {
    let en = i18n("en-US");
    let args: &[(&str, Arg)] = &[("title", "a.snxsch".into())];
    assert_eq!(
        en.name_plain(crate::menu_ids::CTX_TAB_CLOSE, args)
            .into_string(),
        en.message_plain(crate::menu_ids::CTX_TAB_CLOSE, args)
    );
}

/// #2958: the launch's product name replaces `-brand-name`, so the window
/// title, the app menu and the quit dialog name it, in the active locale and
/// in the fallback.
#[test]
fn the_product_name_overrides_the_brand_term_everywhere_it_is_named() {
    let args: &[(&str, Arg)] = &[("version", "1.0".into()), ("count", 0_usize.into())];
    let plain = i18n("en-US");
    assert_eq!(
        plain.message_plain(ids::CHROME_WINDOW_TITLE, args),
        "Signex 1.0"
    );

    let acme = i18n("en-US").with_brand_name("Acme EDA");
    assert_eq!(
        acme.message_plain(ids::CHROME_WINDOW_TITLE, args),
        "Acme EDA 1.0"
    );
    assert_eq!(
        acme.message_plain(crate::menu_ids::MENU_APP_TITLE, &[]),
        "Acme EDA"
    );
    assert_eq!(
        acme.message_plain(ids::DIALOG_TITLE_QUIT, &[]),
        "Quit Acme EDA"
    );

    // The pseudolocale renders the same term through its own bundle.
    let xa = i18n("en-XA").with_brand_name("Acme EDA");
    let shown = xa.message_plain(ids::DIALOG_TITLE_QUIT, &[]);
    assert!(
        shown.starts_with('[') && !shown.contains("Signex"),
        "{shown}"
    );

    // A name with Fluent syntax in it is text, not syntax.
    let odd = i18n("en-US").with_brand_name("{ $x } \"q\"");
    assert_eq!(
        odd.message_plain(ids::DIALOG_TITLE_QUIT, &[]),
        "Quit { $x } \"q\""
    );
}
