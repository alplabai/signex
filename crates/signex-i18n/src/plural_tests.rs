//! #3185 (mockup rows 171 and 210): the block diagram's and power tree's
//! counts read right for one and for several.

use crate::catalog::EN_US;
use crate::{Arg, I18n, LanguagePref, MessageId, ids};

fn shown(i18n: &I18n, id: MessageId, args: &[(&str, Arg)]) -> String {
    i18n.message_plain(id, args)
}

/// One case: the message, its arguments and the expected text.
type Case<'a> = (MessageId, Vec<(&'a str, Arg)>, &'a str);

#[test]
fn the_block_diagram_counts_take_plural_forms() {
    let i18n = I18n::new(&LanguagePref::Locale(EN_US.into()));
    let path = || ("path", Arg::from("a.snxblk"));
    let file = || ("file", Arg::from("a.snxblk"));
    let cases: Vec<Case> = vec![
        (
            ids::BLOCK_DIAGRAM_POWER_FOOTER,
            vec![("rails", 1_usize.into()), ("converters", 1_usize.into())],
            "1 rail · 1 converter",
        ),
        (
            ids::BLOCK_DIAGRAM_POWER_FOOTER,
            vec![("rails", 2_usize.into()), ("converters", 2_usize.into())],
            "2 rails · 2 converters",
        ),
        (
            ids::BLOCK_DIAGRAM_REVIEW_APPLIED,
            vec![file(), ("blocks", 1_usize.into())],
            "a.snxblk: 1 block unlinked from the sheets, layout kept. Undo with Ctrl+Z.",
        ),
        (
            ids::BLOCK_DIAGRAM_REVIEW_APPLIED,
            vec![file(), ("blocks", 2_usize.into())],
            "a.snxblk: 2 blocks unlinked from the sheets, layout kept. Undo with Ctrl+Z.",
        ),
        (
            ids::BLOCK_DIAGRAM_EXPORT_WRITTEN,
            vec![
                file(),
                ("blocks", 1_usize.into()),
                ("connections", 1_usize.into()),
            ],
            "Wrote a.snxblk: 1 block, 1 connection",
        ),
        (
            ids::BLOCK_DIAGRAM_EXPORT_WRITTEN,
            vec![
                file(),
                ("blocks", 2_usize.into()),
                ("connections", 2_usize.into()),
            ],
            "Wrote a.snxblk: 2 blocks, 2 connections",
        ),
        (
            ids::PROJECT_BLOCK_DIAGRAM_GENERATED,
            vec![
                path(),
                ("blocks", 1_i64.into()),
                ("connections", 1_i64.into()),
            ],
            "Block diagram a.snxblk generated: 1 block, 1 connection.",
        ),
        (
            ids::PROJECT_BLOCK_DIAGRAM_GENERATED,
            vec![
                path(),
                ("blocks", 2_i64.into()),
                ("connections", 2_i64.into()),
            ],
            "Block diagram a.snxblk generated: 2 blocks, 2 connections.",
        ),
        (
            ids::PROJECT_BLOCK_DIAGRAM_CHANGES,
            vec![path(), ("changes", 1_i64.into())],
            "Block diagram a.snxblk: 1 change in the hierarchy, not applied yet.",
        ),
        (
            ids::PROJECT_BLOCK_DIAGRAM_CHANGES,
            vec![path(), ("changes", 2_i64.into())],
            "Block diagram a.snxblk: 2 changes in the hierarchy, not applied yet.",
        ),
        (
            ids::PROJECT_BLOCK_DIAGRAM_APPLIED,
            vec![path(), ("changes", 1_i64.into())],
            "Block diagram a.snxblk: 1 change applied; the layout is kept.",
        ),
        (
            ids::PROJECT_BLOCK_DIAGRAM_APPLIED,
            vec![path(), ("changes", 2_i64.into())],
            "Block diagram a.snxblk: 2 changes applied; the layout is kept.",
        ),
        (
            ids::PROJECT_BLOCK_DIAGRAM_APPLIED_IN_TAB,
            vec![path(), ("changes", 1_i64.into())],
            "Block diagram a.snxblk: 1 change applied to the open diagram; the layout is kept. Save to keep it.",
        ),
        (
            ids::PROJECT_BLOCK_DIAGRAM_APPLIED_IN_TAB,
            vec![path(), ("changes", 2_i64.into())],
            "Block diagram a.snxblk: 2 changes applied to the open diagram; the layout is kept. Save to keep them.",
        ),
        (
            ids::PROJECT_BLOCK_DIAGRAM_SKIPPED,
            vec![path(), ("blocks", 1_i64.into())],
            "Block diagram a.snxblk: 1 block would become unlinked; review it before it changes.",
        ),
        (
            ids::PROJECT_BLOCK_DIAGRAM_SKIPPED,
            vec![path(), ("blocks", 2_i64.into())],
            "Block diagram a.snxblk: 2 blocks would become unlinked; review them before they change.",
        ),
        (
            ids::BLOCK_DIAGRAM_POWER_TOTAL_PARTIAL,
            vec![("amps", "0.21".into()), ("unknown", 1_usize.into())],
            "at least 0.21 A · 1 load not known",
        ),
        (
            ids::BLOCK_DIAGRAM_POWER_TOTAL_PARTIAL,
            vec![("amps", "0.21".into()), ("unknown", 2_usize.into())],
            "at least 0.21 A · 2 loads not known",
        ),
        (
            ids::BLOCK_DIAGRAM_POWER_PASSIVE,
            vec![("count", 1_usize.into())],
            "1 capacitor, not a load",
        ),
        (
            ids::BLOCK_DIAGRAM_POWER_PASSIVE,
            vec![("count", 2_usize.into())],
            "2 capacitors, not loads",
        ),
    ];
    for (id, args, english) in cases {
        assert_eq!(shown(&i18n, id, &args), english, "{id:?}");
    }
}

/// #3146: the harness definition rows and link read right for one and several.
#[test]
fn the_harness_definition_counts_take_plural_forms() {
    let i18n = I18n::new(&LanguagePref::Locale(EN_US.into()));
    let uses = |entries: &'static str, count: usize, uses: usize| {
        vec![
            ("entries", Arg::from(entries)),
            ("count", count.into()),
            ("uses", uses.into()),
        ]
    };
    let cases: Vec<Case> = vec![
        (
            ids::PANELS_HARNESS_DEFS_USES,
            uses("1", 1, 1),
            "1 entry · 1 use",
        ),
        (
            ids::PANELS_HARNESS_DEFS_USES,
            uses("2 + UART", 3, 2),
            "2 + UART entries · 2 uses",
        ),
        (
            ids::PANELS_HARNESS_DEFS_UNDEFINED_USES,
            uses("1", 1, 1),
            "1 entry · 1 use · not defined",
        ),
        (
            ids::PANELS_HARNESS_DEFS_UNDEFINED_USES,
            uses("2", 2, 2),
            "2 entries · 2 uses · not defined",
        ),
        (
            ids::PANELS_HARNESS_DEFINITION_LINK,
            vec![("type", "SPI".into()), ("count", 1_usize.into())],
            "SPI · 1 entry · edit…",
        ),
        (
            ids::PANELS_HARNESS_DEFINITION_LINK,
            vec![("type", "SPI".into()), ("count", 2_usize.into())],
            "SPI · 2 entries · edit…",
        ),
    ];
    for (id, args, english) in cases {
        assert_eq!(shown(&i18n, id, &args), english, "{id:?}");
    }
}
