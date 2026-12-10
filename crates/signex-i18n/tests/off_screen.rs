//! The off-screen catalog a launch installs (#3762): en-US text for logs and
//! files names the launch's product and reads its extensions' messages. A
//! test binary of its own, since the catalog is installed once per process.

use signex_i18n::{
    ExtensionMessages, I18n, LanguagePref, MessageId, RenderTranslatable, Translatable, ids,
};

fn en_us() -> I18n {
    I18n::new(&LanguagePref::Locale("en-US".to_owned()))
}

#[test]
fn off_screen_text_names_the_launch_product_and_reads_its_extensions() {
    let detail =
        Translatable::new(ids::NOTICE_LIBRARY_READ_ONLY_DETAIL).arg("library", "Basic Parts");
    let title = Translatable::new(MessageId::extension("ext-sample-title").expect("an id"));
    let files = [ExtensionMessages {
        locale: "en-US",
        source: "ext-sample-title = Notes\n",
    }];
    let launch = en_us()
        .with_extension_messages(&files)
        .with_brand_name("Acme EDA");

    assert!(I18n::install_off_screen(launch));

    assert_eq!(
        detail.render_en_us(),
        "The library \"Basic Parts\" ships with Acme EDA and is not editable."
    );
    assert_eq!(title.render_en_us(), "Notes");
    // Installed once: a later catalog does not replace it.
    assert!(!I18n::install_off_screen(en_us()));
    assert_eq!(title.render_en_us(), "Notes");
}
