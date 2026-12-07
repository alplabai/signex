//! The text of the Export PDF Pages box: sheet numbers and ranges such as
//! `1-2, 4` (mockup row 111). The dialog and `signex-batch pdf --pages` read
//! it with this one function.

use std::collections::BTreeSet;

use super::PageRange;

/// The most pages one list can name, so a typed `1-999999999` is refused
/// instead of being expanded on the UI thread.
const MAX_LISTED_PAGES: usize = 10_000;

/// The page numbers `text` names, in the order typed and each once. `None`
/// when any part of it does not read: an empty item, a number below 1, a
/// range that runs backwards or a list over [`MAX_LISTED_PAGES`].
pub fn parse_page_list(text: &str) -> Option<Vec<usize>> {
    let mut pages = Vec::new();
    let mut seen = BTreeSet::new();
    for item in text.split(',') {
        let (first, last) = page_span(item)?;
        if last - first >= MAX_LISTED_PAGES {
            return None;
        }
        for page in first..=last {
            if seen.insert(page) {
                pages.push(page);
            }
        }
        if pages.len() > MAX_LISTED_PAGES {
            return None;
        }
    }
    Some(pages)
}

/// The page range `text` names: `all`, `current`, or a page list as
/// [`parse_page_list`] reads it. `Err` is the trimmed text that did not read.
pub fn parse_page_range(text: &str) -> Result<PageRange, &str> {
    match text.trim() {
        "all" => Ok(PageRange::All),
        "current" => Ok(PageRange::Current),
        list => parse_page_list(list).map(PageRange::Specific).ok_or(list),
    }
}

/// The first and last page of one list item, `4` or `1-2`.
fn page_span(item: &str) -> Option<(usize, usize)> {
    match item.split_once('-') {
        None => {
            let page = page_number(item)?;
            Some((page, page))
        }
        Some((first, last)) => {
            let (first, last) = (page_number(first)?, page_number(last)?);
            (first <= last).then_some((first, last))
        }
    }
}

/// A page number: ASCII digits only (`parse` alone takes `+1`), 1 or more.
fn page_number(text: &str) -> Option<usize> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<usize>().ok().filter(|page| *page > 0)
}

#[cfg(test)]
mod tests {
    use super::{MAX_LISTED_PAGES, PageRange, parse_page_list, parse_page_range};

    #[test]
    fn the_words_all_and_current_and_a_list_name_a_page_range() {
        assert!(matches!(parse_page_range("all"), Ok(PageRange::All)));
        assert!(matches!(
            parse_page_range(" current "),
            Ok(PageRange::Current)
        ));
        match parse_page_range(" 1-2, 4 ") {
            Ok(PageRange::Specific(pages)) => assert_eq!(pages, vec![1, 2, 4]),
            other => panic!("not a specific list: {other:?}"),
        }
    }

    #[test]
    fn text_that_is_no_word_and_no_list_comes_back_trimmed() {
        assert_eq!(parse_page_range(" 3-1 ").err(), Some("3-1"));
        assert_eq!(parse_page_range("ALL").err(), Some("ALL"));
        assert_eq!(parse_page_range("").err(), Some(""));
    }

    #[test]
    fn a_list_takes_numbers_and_ranges_in_the_order_typed() {
        assert_eq!(parse_page_list("2"), Some(vec![2]));
        assert_eq!(parse_page_list("1-2, 4"), Some(vec![1, 2, 4]));
        assert_eq!(parse_page_list(" 4 , 1 - 2 "), Some(vec![4, 1, 2]));
        assert_eq!(parse_page_list("3-3"), Some(vec![3]));
    }

    #[test]
    fn a_page_named_twice_prints_once() {
        assert_eq!(parse_page_list("1-3, 2, 1"), Some(vec![1, 2, 3]));
    }

    #[test]
    fn text_that_does_not_read_is_refused() {
        for bad in [
            "",
            " ",
            "abc",
            "0",
            "-1",
            "1-",
            "-",
            "1,",
            ",1",
            "1,,2",
            "3-1",
            "0-2",
            "1-2-3",
            "+1",
            "1.5",
            "99999999999999999999999",
        ] {
            assert_eq!(parse_page_list(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_list_too_long_to_print_is_refused_without_expanding_it() {
        assert_eq!(parse_page_list("1-999999999"), None);
        let full = format!("1-{MAX_LISTED_PAGES}");
        assert_eq!(
            parse_page_list(&full).map(|pages| pages.len()),
            Some(MAX_LISTED_PAGES)
        );
        assert_eq!(parse_page_list(&format!("{full}, 20000")), None);
    }
}
