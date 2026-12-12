//! #3806: the Messages line of a settle that ended unsolved is worded from
//! the catalog, so it follows the language it is rendered in and keeps the
//! rule id as it is.

use std::path::Path;

use signex_i18n::{I18n, LanguagePref};

use super::solved::unsolved_line;

#[test]
fn the_unsolved_line_is_worded_from_the_catalog() {
    let path = Path::new("lib/np2-line.snxfpt");
    let en = unsolved_line(&I18n::en_us(), path);
    let xa = unsolved_line(&I18n::new(&LanguagePref::Locale("en-XA".into())), path);

    assert_ne!(en, xa, "the pseudolocale renders its own text");
    for line in [&en, &xa] {
        assert!(line.contains("sketch-unsolved"), "{line}");
        assert!(line.contains("np2-line.snxfpt"), "{line}");
    }
}
