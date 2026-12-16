//! The screenshot renders (Graphite screens, the user guide), as one test
//! binary (#3969). Both are `#[ignore]`d and run by hand; see each file.

#[path = "regression/settle_support.rs"]
#[allow(dead_code)]
mod settle_support;

mod graphite_screens;
mod guide_screenshots;
