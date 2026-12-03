//! The Bug, Hazard and Warning kinds (#3398, mockup rows 165 and 198):
//! their tokens, ids and statuses, both block forms, their review records,
//! a file holding them saved back byte for byte, their print, and the
//! badge they give a part.

use crate::{
    AnnotationKind, BadgeTarget, BadgeTone, BlockId, CompileOptions, NotebookFile, NotebookSources,
    PACKAGE_IMPORT, Record, Status, badge_of, badges, compile, scan,
};

const NEW_KINDS: [AnnotationKind; 3] = [
    AnnotationKind::Bug,
    AnnotationKind::Hazard,
    AnnotationKind::Warning,
];

/// Page 10 of mockup row 198, as drawn.
const PAGE_10: &str = r#"#hazard(
  id: "HAZ-001", title: [L1 surface reaches 95 °C at 3 A],
  status: "open", owner: "j.berg", date: "2026-11-25",
  risk: [burn], mitigation: [silkscreen mark],
  target: component("L1"),
)[Hot surface: keep fingers off #component("L1"); add a hot-surface mark before rev C.]

#bug(id: "BUG-003", title: [U3 footprint pin 1 mirrored], status: "fixed")[
  #net("VIN") landed on pad 3 of #component("U3"); library footprint fixed from rev B.
]

#warning(
  id: "WARN-002", title: [C15 at 83 % of its voltage rating],
  status: "open", rule: [capacitor derating 80 %],
)[#net("+3V3") on a 4 V part.]
"#;

#[test]
fn the_new_kinds_have_their_tokens_ids_and_statuses() {
    let tokens: Vec<&str> = NEW_KINDS.iter().map(|k| k.token()).collect();
    assert_eq!(tokens, ["bug", "hazard", "warning"]);
    let prefixes: Vec<&str> = NEW_KINDS.iter().map(|k| k.id_prefix()).collect();
    assert_eq!(prefixes, ["BUG", "HAZ", "WARN"]);
    assert_eq!(
        AnnotationKind::Bug.statuses(),
        [Status::Open, Status::Fixed]
    );
    assert_eq!(
        AnnotationKind::Hazard.statuses(),
        [Status::Open, Status::Mitigated]
    );
    assert_eq!(
        AnnotationKind::Warning.statuses(),
        [Status::Open, Status::Accepted]
    );
    for kind in NEW_KINDS {
        assert_eq!(AnnotationKind::parse(kind.token()), Some(kind));
        assert!(AnnotationKind::ALL.contains(&kind));
    }
    assert_eq!(
        Status::parse(AnnotationKind::Bug, "fixed"),
        Some(Status::Fixed)
    );
    assert_eq!(Status::parse(AnnotationKind::Issue, "fixed"), None);
    assert_eq!(
        Status::parse(AnnotationKind::Hazard, "mitigated"),
        Some(Status::Mitigated)
    );
    assert_eq!(Status::parse(AnnotationKind::Warning, "resolved"), None);
    assert_eq!(
        BlockId::parse("WARN-002").map(|id| id.kind()),
        Some(AnnotationKind::Warning)
    );
    assert_eq!(
        BlockId::parse("HAZ-001").map(|id| id.kind()),
        Some(AnnotationKind::Hazard)
    );
}

#[test]
fn each_new_kind_is_read_in_both_forms() {
    let (found, problems) = scan(PAGE_10);
    assert!(problems.is_empty(), "{problems:?}");
    let read: Vec<(AnnotationKind, String, Option<Status>)> = found
        .iter()
        .map(|a| {
            (
                a.kind,
                a.id.as_ref().map(BlockId::to_string).unwrap_or_default(),
                a.status,
            )
        })
        .collect();
    assert_eq!(
        read,
        [
            (AnnotationKind::Hazard, "HAZ-001".into(), Some(Status::Open)),
            (AnnotationKind::Bug, "BUG-003".into(), Some(Status::Fixed)),
            (
                AnnotationKind::Warning,
                "WARN-002".into(),
                Some(Status::Open)
            ),
        ]
    );
    for kind in NEW_KINDS {
        let source = format!(
            "#annotation(kind: \"{}\", status: \"open\", title: \"T\")[On #component(\"U3\").]\n",
            kind.token()
        );
        let (found, problems) = scan(&source);
        assert!(problems.is_empty(), "{kind:?}: {problems:?}");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, kind);
        assert_eq!(found[0].status, Some(Status::Open));
        assert_eq!(found[0].record, Record::empty(kind));
    }
}

#[test]
fn the_new_kinds_read_their_review_records() {
    let (found, _) = scan(PAGE_10);
    let Record::Hazard(hazard) = &found[0].record else {
        panic!("a hazard record: {:?}", found[0].record);
    };
    assert_eq!(hazard.owner.as_deref(), Some("j.berg"));
    assert_eq!(hazard.risk.as_deref(), Some("burn"));
    assert_eq!(hazard.mitigation.as_deref(), Some("silkscreen mark"));
    assert!(matches!(found[1].record, Record::Bug(_)));
    let Record::Warning(warning) = &found[2].record else {
        panic!("a warning record: {:?}", found[2].record);
    };
    assert_eq!(warning.rule.as_deref(), Some("capacitor derating 80 %"));
}

#[test]
fn a_notebook_with_the_new_kinds_saves_back_byte_for_byte_and_reads_the_same() {
    let text = format!("+++\nformat = \"snxnbk/1\"\n+++\n{PACKAGE_IMPORT}\n{PAGE_10}");
    let file = NotebookFile::parse(&text).expect("the file reads");
    assert_eq!(file.token(), "snxnbk/1", "no new format token");
    assert!(!file.is_read_only());
    let written = file.write().expect("the file writes");
    assert_eq!(written, text);
    let again = NotebookFile::parse(&written).expect("the written file reads");
    assert_eq!(scan(&again.body).0, scan(&file.body).0);
}

#[test]
fn the_new_kinds_print_with_no_problem() {
    let source = format!(
        "{PACKAGE_IMPORT}\n{PAGE_10}\n\
         #annotation(kind: \"hazard\", status: \"mitigated\")[Old form.]\n"
    );
    let compilation = compile(
        &NotebookSources::new("design.snxnbk", source),
        &CompileOptions::default(),
    );
    assert!(
        compilation.diagnostics.is_empty(),
        "{:?}",
        compilation.diagnostics
    );
    assert!(compilation.notebook.expect("pages").page_count() >= 1);
}

/// Caner (2026-12-02): one flag per kind on a part, each with its kind's
/// count and the worst status of that kind's blocks.
#[test]
fn a_part_gets_one_flag_per_kind_with_that_kinds_count_and_status() {
    let u3 = |text: &str| {
        let (found, problems) = scan(text);
        assert!(problems.is_empty(), "{problems:?}");
        let all = badges([("design.snxnbk", found.as_slice())]);
        let badge = badge_of(&all, &BadgeTarget::Part("U3".into())).expect("U3's blocks");
        let flags: Vec<(AnnotationKind, BadgeTone, usize)> = (badge.flags().iter())
            .map(|flag| (flag.kind, flag.tone, flag.count))
            .collect();
        let counted: usize = flags.iter().map(|flag| flag.2).sum();
        assert_eq!(counted, badge.count(), "every block is on one flag");
        (badge.tone, flags)
    };
    let failing = "#measurement(target: component(\"U3\"), value: 9, limit: (max: 5))\n";
    let open_hazard = "#hazard(status: \"open\")[#component(\"U3\") runs hot.]\n";
    assert_eq!(
        u3(&format!("{open_hazard}{failing}")),
        (
            BadgeTone::Hazard,
            vec![
                (AnnotationKind::Measurement, BadgeTone::Failing, 1),
                (AnnotationKind::Hazard, BadgeTone::Hazard, 1),
            ]
        ),
        "a flag each, in kind order; the card's status line is the hazard"
    );
    assert_eq!(
        u3("#hazard(status: \"mitigated\")[#component(\"U3\")]\n"),
        (
            BadgeTone::Notes,
            vec![(AnnotationKind::Hazard, BadgeTone::Notes, 1)]
        )
    );
    for (kind, token) in [
        (AnnotationKind::Bug, "bug"),
        (AnnotationKind::Warning, "warning"),
    ] {
        let text = format!(
            "#note(title: [N])[#component(\"U3\")]\n#{token}(status: \"open\")[#component(\"U3\")]\n"
        );
        assert_eq!(
            u3(&text).1,
            [
                (AnnotationKind::Note, BadgeTone::Notes, 1),
                (kind, BadgeTone::OpenIssue, 1),
            ],
            "{token}"
        );
    }
    let two_issues_one_bug = "#issue(status: \"open\")[#component(\"U3\") A]\n\
         #bug(status: \"fixed\")[#component(\"U3\") B]\n\
         #issue(status: \"resolved\")[#component(\"U3\") C]\n";
    assert_eq!(
        u3(two_issues_one_bug).1,
        [
            (AnnotationKind::Issue, BadgeTone::OpenIssue, 2),
            (AnnotationKind::Bug, BadgeTone::Notes, 1),
        ],
        "a count of two on the Issue flag, its worst status open"
    );
    assert!(BadgeTone::Failing < BadgeTone::Hazard, "the card's ranking");
}

/// A click on a kind's flag opens the first block of that kind.
#[test]
fn a_kinds_flag_opens_the_first_block_of_that_kind() {
    let (found, _) = scan(
        "#note(title: [N])[#component(\"U3\")]\n\
         #bug(status: \"open\")[#component(\"U3\") B1]\n\
         #note(title: [M])[#component(\"U3\")]\n\
         #bug(status: \"open\")[#component(\"U3\") B2]\n",
    );
    let all = badges([("design.snxnbk", found.as_slice())]);
    let u3 = badge_of(&all, &BadgeTarget::Part("U3".into())).expect("U3's blocks");
    assert_eq!(u3.first_block_of(AnnotationKind::Note), Some(0));
    assert_eq!(u3.first_block_of(AnnotationKind::Bug), Some(1));
    assert_eq!(u3.first_block_of(AnnotationKind::Hazard), None);
}
