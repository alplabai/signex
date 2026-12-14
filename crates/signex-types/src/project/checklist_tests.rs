//! `design_checklist` in the `.snxprj` (#1291, mockup row 206): absent by
//! default and never written then, kept byte for byte while untouched, keys
//! a newer build wrote kept through every edit, an unreadable value kept and
//! never edited over, and the edits' refusals.

use serde_json::{Value, json};

use super::*;
use crate::check::{CheckReport, Finding, RequirementNote, RequirementReads, Severity};

/// An edit that names neither a day nor an editor.
const NO_STAMP: EditStamp = EditStamp {
    day: None,
    by: None,
};

fn project_file(json: &str) -> (std::path::PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("P.snxprj");
    std::fs::write(&path, json).unwrap();
    (path, dir)
}

fn file_with(checklist: Value) -> String {
    json!({
        "name": "P", "dir": "", "schematic_root": null, "pcb_file": null,
        "design_checklist": checklist,
    })
    .to_string()
}

fn empty_project() -> ProjectData {
    let (path, _dir) =
        project_file(r#"{"name":"P","dir":"","schematic_root":null,"pcb_file":null}"#);
    parse_project(&path).unwrap()
}

fn saved_value(data: &ProjectData) -> Value {
    serde_json::from_slice(&encode_project(data).unwrap()).unwrap()
}

#[test]
fn a_project_without_a_checklist_saves_no_key() {
    let data = empty_project();
    assert_eq!(data.design_checklist(), Ok(None));
    assert!(!data.has_unreadable_checklist());
    let saved = String::from_utf8(encode_project(&data).unwrap()).unwrap();
    assert!(!saved.contains(CHECKLIST_KEY), "{saved}");
    assert!(
        saved.contains("\"snxprj/1\""),
        "no new format token: {saved}"
    );
}

#[test]
fn an_untouched_checklist_is_written_back_as_it_was_read() {
    let stored = json!({
        "template": "release_review",
        "items": [{"id": "1", "stage": "schematic", "title": "ERC clean", "state": "open",
                   "link": {"kind": "erc"}}],
    });
    let (path, _dir) = project_file(&file_with(stored.clone()));
    let data = parse_project(&path).unwrap();
    assert_eq!(saved_value(&data)[CHECKLIST_KEY], stored);
    let checklist = data.design_checklist().unwrap().expect("a checklist");
    assert_eq!(checklist.items[0].link, Some(ChecklistLink::Erc));
}

#[test]
fn keys_a_newer_build_wrote_survive_an_edit() {
    let (path, _dir) = project_file(&file_with(json!({
        "items": [{"id": "1", "stage": "layout", "title": "DRC", "signed_by": "jb"}],
        "review_round": 3,
    })));
    let mut data = parse_project(&path).unwrap();
    data.set_checklist_state("1", ItemState::Done, None, &EditStamp::on("2026-11-26"))
        .unwrap();
    let saved = saved_value(&data);
    assert_eq!(saved[CHECKLIST_KEY]["review_round"], json!(3));
    let item = &saved[CHECKLIST_KEY]["items"][0];
    assert_eq!(item["signed_by"], json!("jb"));
    assert_eq!(item["state"], json!("done"));
    assert_eq!(item["updated"], json!("2026-11-26"));
}

/// #3250: keys a newer build wrote inside an item's link survive an edit
/// that leaves the link as it is; a changed link drops them.
#[test]
fn keys_inside_a_link_survive_an_edit_that_keeps_the_link() {
    let (path, _dir) = project_file(&file_with(json!({
        "items": [
            {"id": "1", "stage": "layout", "title": "DRC",
             "link": {"kind": "drc", "profile": "fab_a"}},
            {"id": "2", "stage": "layout", "title": "Req",
             "link": {"kind": "requirement", "id": "R1", "since": 4}},
        ],
    })));
    let mut data = parse_project(&path).unwrap();
    let stamp = EditStamp::on("2026-11-28");
    data.set_checklist_state("1", ItemState::Done, None, &stamp)
        .unwrap();
    data.set_checklist_field("2", ChecklistField::Notes, "seen", &stamp)
        .unwrap();
    data.add_checklist_item("schematic", "New", &stamp).unwrap();
    let saved = saved_value(&data);
    let items = &saved[CHECKLIST_KEY]["items"];
    assert_eq!(items[0]["link"], json!({"kind": "drc", "profile": "fab_a"}));
    assert_eq!(
        items[1]["link"],
        json!({"kind": "requirement", "id": "R1", "since": 4})
    );

    data.set_checklist_field("2", ChecklistField::Link, "requirement:R2", &stamp)
        .unwrap();
    let saved = saved_value(&data);
    assert_eq!(
        saved[CHECKLIST_KEY]["items"][1]["link"],
        json!({"kind": "requirement", "id": "R2"})
    );
}

#[test]
fn an_unreadable_checklist_is_kept_and_never_edited_over() {
    let stored = json!({"items": [{"id": "1", "stage": "schematic", "title": "T",
                                   "state": "blocked"}]});
    let (path, _dir) = project_file(&file_with(stored.clone()));
    let mut data = parse_project(&path).expect("the project still opens");
    assert!(data.has_unreadable_checklist());
    assert_eq!(
        data.add_checklist_item("schematic", "More", &NO_STAMP),
        Err(ChecklistProblem::Unreadable)
    );
    assert_eq!(
        data.start_design_checklist(Some("blank"), Vec::new(), &NO_STAMP),
        Err(ChecklistProblem::Unreadable)
    );
    assert_eq!(saved_value(&data)[CHECKLIST_KEY], stored);
}

#[test]
fn a_start_numbers_the_items_and_a_second_start_is_refused() {
    let mut data = empty_project();
    let items = ChecklistTemplate::PrototypeBuild
        .items()
        .iter()
        .map(|item| NewChecklistItem {
            stage: item.stage,
            title: item.key.to_string(),
            link: item.link.map(TemplateLink::to_link),
        })
        .collect();
    data.start_design_checklist(Some("prototype_build"), items, &NO_STAMP)
        .unwrap();
    let checklist = data.design_checklist().unwrap().unwrap();
    let ids: Vec<&str> = checklist.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["1", "2", "3", "4", "5", "6"]);
    assert_eq!(checklist.template.as_deref(), Some("prototype_build"));
    assert_eq!(checklist.counts(None).open, 6);
    assert_eq!(
        data.start_design_checklist(Some("blank"), Vec::new(), &NO_STAMP),
        Err(ChecklistProblem::AlreadyStarted)
    );
}

#[test]
fn an_added_item_takes_the_next_number_and_needs_a_title() {
    let mut data = empty_project();
    assert_eq!(
        data.add_checklist_item("layout", "  Check vias ", &NO_STAMP),
        Ok("1".into())
    );
    assert_eq!(
        data.add_checklist_item("layout", "Panel", &NO_STAMP),
        Ok("2".into())
    );
    data.remove_checklist_item("1").unwrap();
    assert_eq!(
        data.add_checklist_item("fabrication", "BOM", &NO_STAMP),
        Ok("3".into())
    );
    assert_eq!(
        data.add_checklist_item("layout", "  ", &NO_STAMP),
        Err(ChecklistProblem::EmptyTitle)
    );
    assert_eq!(
        data.add_checklist_item("review", "X", &NO_STAMP),
        Err(ChecklistProblem::UnknownStage("review".into()))
    );
    let checklist = data.design_checklist().unwrap().unwrap();
    assert_eq!(checklist.item("2").unwrap().title, "Panel");
    assert!(checklist.item("1").is_none());
}

#[test]
fn waived_needs_a_reason_and_done_drops_it() {
    let mut data = empty_project();
    data.add_checklist_item("schematic", "Decoupling", &NO_STAMP)
        .unwrap();
    assert_eq!(
        data.set_checklist_state("1", ItemState::Waived, Some(" "), &NO_STAMP),
        Err(ChecklistProblem::NeedsReason)
    );
    data.set_checklist_state("1", ItemState::Waived, Some("Not fitted"), &NO_STAMP)
        .unwrap();
    let item = data.design_checklist().unwrap().unwrap().items[0].clone();
    assert_eq!(item.state, ItemState::Waived);
    assert_eq!(item.reason.as_deref(), Some("Not fitted"));
    data.set_checklist_state("1", ItemState::Done, Some("ignored"), &NO_STAMP)
        .unwrap();
    let item = data.design_checklist().unwrap().unwrap().items[0].clone();
    assert_eq!(item.reason, None);
    assert_eq!(
        data.set_checklist_state("9", ItemState::Done, None, &NO_STAMP),
        Err(ChecklistProblem::UnknownItem("9".into()))
    );
}

#[test]
fn the_day_is_stamped_only_when_the_item_changed() {
    let mut data = empty_project();
    data.add_checklist_item("schematic", "T", &EditStamp::on("2026-11-20"))
        .unwrap();
    data.set_checklist_field(
        "1",
        ChecklistField::Title,
        "T",
        &EditStamp::on("2026-11-26"),
    )
    .unwrap();
    let item = data.design_checklist().unwrap().unwrap().items[0].clone();
    assert_eq!(item.updated.as_deref(), Some("2026-11-20"));
    data.set_checklist_field(
        "1",
        ChecklistField::Owner,
        "jb",
        &EditStamp::on("2026-11-26"),
    )
    .unwrap();
    let item = data.design_checklist().unwrap().unwrap().items[0].clone();
    assert_eq!(item.updated.as_deref(), Some("2026-11-26"));
    assert_eq!(item.owner.as_deref(), Some("jb"));
}

#[test]
fn a_link_reads_back_from_its_text_and_a_bad_one_is_refused() {
    for text in [
        "erc",
        "drc",
        "title_block",
        "requirement:REQ-002",
        "object:U3 pin 2",
    ] {
        let link = ChecklistLink::parse(text).unwrap().unwrap();
        assert_eq!(link.to_text(), text);
    }
    assert_eq!(ChecklistLink::parse(" "), Ok(None));
    assert!(ChecklistLink::parse("requirement:").is_err());
    let mut data = empty_project();
    data.add_checklist_item("schematic", "T", &NO_STAMP)
        .unwrap();
    assert_eq!(
        data.set_checklist_field("1", ChecklistField::Link, "bom", &NO_STAMP),
        Err(ChecklistProblem::UnknownLink("bom".into()))
    );
}

fn finding(rule: &str) -> Finding {
    Finding {
        rule: rule.into(),
        severity: Severity::Error,
        message: String::new(),
        evidence: json!({}),
        items: Vec::new(),
        sheet: String::new(),
        key: rule.into(),
    }
}

#[test]
fn a_link_result_follows_the_run_and_the_title_block() {
    let mut data = empty_project();
    let title = ChecklistLink::TitleBlock;
    assert_eq!(title.result(&data, None), LinkResult::Fails(4));
    for key in TITLE_BLOCK_REQUIRED {
        data.parameters.insert(key.into(), "x".into());
    }
    assert_eq!(title.result(&data, None), LinkResult::Passes);

    let erc = ChecklistLink::Erc;
    let req = ChecklistLink::Requirement { id: "REQ-1".into() };
    assert_eq!(erc.result(&data, None), LinkResult::NotRun);
    let report = CheckReport::new(
        "requirements",
        vec![finding("req::checklist::erc")],
        Vec::new(),
        Vec::new(),
        Vec::new(),
    )
    .with_passed(vec!["req::REQ-1".into()]);
    assert_eq!(erc.result(&data, Some(&report)), LinkResult::Fails(1));
    assert_eq!(req.result(&data, Some(&report)), LinkResult::Passes);
    let other = ChecklistLink::Requirement { id: "REQ-2".into() };
    assert_eq!(other.result(&data, Some(&report)), LinkResult::NotRun);
    let object = ChecklistLink::Object {
        target: "U3".into(),
    };
    assert_eq!(object.result(&data, Some(&report)), LinkResult::NoCheck);
}

/// A requirement report whose run passed the ERC, DRC and REQ-1 links, with
/// `findings`, and `warnings` of which `cautions` are cautions.
fn gap_report(findings: Vec<Finding>, warnings: &[&str], cautions: &[&str]) -> CheckReport {
    let own = |list: &[&str]| -> Vec<String> { list.iter().map(|text| text.to_string()).collect() };
    let passed: &[&str] = &["req::checklist::erc", "req::checklist::drc", "req::REQ-1"];
    CheckReport::new(
        "requirements",
        findings,
        Vec::new(),
        Vec::new(),
        own(warnings),
    )
    .with_cautions(own(cautions))
    .with_passed(own(passed))
}

const ERC_GAP: &str = "ERC: sheet b.snxsch could not be read";
const DRC_GAP: &str = "DRC: rule 'hv' was not applied";

/// #3937: a finding fails a link, then a gap leaves it incomplete, then it
/// passes; the gap is the first skipped-part warning, as written.
#[test]
fn a_finding_fails_a_link_before_a_gap_leaves_it_incomplete() {
    let data = empty_project();
    let erc = ChecklistLink::Erc;
    let failed = gap_report(vec![finding("req::checklist::erc")], &[ERC_GAP], &[]);
    assert_eq!(erc.result(&data, Some(&failed)), LinkResult::Fails(1));
    let gap = gap_report(Vec::new(), &[ERC_GAP, "ERC: a second gap"], &[]);
    assert_eq!(erc.result(&data, Some(&gap)), LinkResult::Incomplete);
    assert_eq!(erc.gap(&gap), Some(ERC_GAP));
    assert_eq!(LinkResult::Incomplete.key(), "incomplete");
    let clean = gap_report(Vec::new(), &[], &[]);
    assert_eq!(erc.result(&data, Some(&clean)), LinkResult::Passes);
    assert_eq!(erc.gap(&clean), None);
    // A link the run did not check stays not run, gap or not.
    let other = ChecklistLink::Requirement { id: "REQ-2".into() };
    assert_eq!(other.result(&data, Some(&gap)), LinkResult::NotRun);
}

/// #3937 (A1): a warning naming ERC or DRC is that run's link's and every
/// requirement's, not the other run's.
#[test]
fn a_run_named_gap_is_its_own_links_and_every_requirements() {
    let data = empty_project();
    let (erc, drc) = (ChecklistLink::Erc, ChecklistLink::Drc);
    let req = ChecklistLink::Requirement { id: "REQ-1".into() };
    let report = gap_report(Vec::new(), &[DRC_GAP], &[]);
    assert_eq!(drc.result(&data, Some(&report)), LinkResult::Incomplete);
    assert_eq!(erc.result(&data, Some(&report)), LinkResult::Passes);
    assert_eq!(req.result(&data, Some(&report)), LinkResult::Incomplete);
    assert_eq!(req.gap(&report), Some(DRC_GAP));
    let report = gap_report(Vec::new(), &[ERC_GAP], &[]);
    assert_eq!(erc.result(&data, Some(&report)), LinkResult::Incomplete);
    assert_eq!(drc.result(&data, Some(&report)), LinkResult::Passes);
}

/// #3937 (A1): a skipped-part warning naming no run counts for every link
/// that runs a check, ERC and DRC included.
#[test]
fn a_gap_naming_no_run_leaves_every_run_link_incomplete() {
    let mut data = empty_project();
    for key in TITLE_BLOCK_REQUIRED {
        data.parameters.insert(key.into(), "x".into());
    }
    let unknown = "Sheet c.snxsch could not be read";
    let report = gap_report(Vec::new(), &[unknown], &[]);
    for link in [
        ChecklistLink::Erc,
        ChecklistLink::Drc,
        ChecklistLink::Requirement { id: "REQ-1".into() },
    ] {
        assert_eq!(link.result(&data, Some(&report)), LinkResult::Incomplete);
        assert_eq!(link.gap(&report), Some(unknown), "{link:?}");
    }
    let title = ChecklistLink::TitleBlock;
    assert_eq!(title.result(&data, Some(&report)), LinkResult::Passes);
    assert_eq!(title.gap(&report), None);
}

/// #3937: cautions alone leave a link passing, counted for their own run's
/// link and for every requirement link.
#[test]
fn cautions_alone_pass_and_are_counted_for_their_own_run() {
    let data = empty_project();
    let lowered = "DRC: rule 'tight' lowers net class 'Hv' clearance";
    let report = gap_report(Vec::new(), &[lowered, lowered], &[lowered, lowered]);
    let drc = ChecklistLink::Drc;
    assert_eq!(drc.result(&data, Some(&report)), LinkResult::Passes);
    assert_eq!(drc.caution_count(&report), 2);
    assert_eq!(ChecklistLink::Erc.caution_count(&report), 0);
    let req = ChecklistLink::Requirement { id: "REQ-1".into() };
    assert_eq!(req.result(&data, Some(&report)), LinkResult::Passes);
    assert_eq!(req.caution_count(&report), 2);
}

/// #3937 (C, round 4): a requirement with cautions only still passes and
/// counts the cautions of the runs it uses and those of no run; one the
/// report says nothing of counts every one.
#[test]
fn a_requirement_counts_the_cautions_of_the_runs_it_uses() {
    let data = empty_project();
    let all = [
        "ERC: an ERC caution",
        "DRC: a DRC caution",
        "A caution of no run",
    ];
    let report =
        gap_report(Vec::new(), &all, &all).with_requirement_reads(vec![RequirementReads {
            id: "REQ-1".into(),
            runs: vec!["ERC".into()],
        }]);
    let req = ChecklistLink::Requirement { id: "REQ-1".into() };
    assert_eq!(req.result(&data, Some(&report)), LinkResult::Passes);
    assert_eq!(req.caution_count(&report), 2, "ERC's and no run's");
    let unknown = ChecklistLink::Requirement { id: "REQ-9".into() };
    assert_eq!(unknown.caution_count(&report), 3, "said nothing of");
    assert_eq!(
        ChecklistLink::Erc.caution_count(&report),
        2,
        "ERC's and no run's"
    );
}

/// #3937 (B): the requirements' own notes (a waiver that waives nothing, a
/// BOM that could not be prepared) leave the ERC and DRC links passing and a
/// requirement link incomplete, and the report stays incomplete.
#[test]
fn the_requirements_own_notes_are_only_the_requirements_gaps() {
    let data = empty_project();
    let waiver = "Requirement REQ-1's waiver gives no reason, so it waives nothing";
    let unpriced = "The BOM of variant Lite could not be priced";
    for (note, marked) in [
        (waiver, RequirementNote::own(waiver, Some("REQ-1"))),
        (unpriced, RequirementNote::bom(unpriced)),
    ] {
        let report = gap_report(Vec::new(), &[note], &[]).with_requirement_notes(vec![marked]);
        assert!(report.incomplete, "{report:?}");
        for link in [ChecklistLink::Erc, ChecklistLink::Drc] {
            assert_eq!(
                link.result(&data, Some(&report)),
                LinkResult::Passes,
                "{note}"
            );
            assert_eq!(link.gap(&report), None);
        }
        let req = ChecklistLink::Requirement { id: "REQ-1".into() };
        assert_eq!(req.result(&data, Some(&report)), LinkResult::Incomplete);
        assert_eq!(req.gap(&report), Some(note));
    }
}

/// #3937: the checklist counts a link's warnings only when it passes or is
/// incomplete, never when it fails, has not run or runs nothing.
#[test]
fn warnings_are_counted_only_for_a_passing_or_incomplete_link() {
    let caution = "DRC: rule 'tight' lowers net class 'Hv' clearance";
    let data = empty_project();
    let passing = gap_report(Vec::new(), &[caution], &[caution]);
    let failing = gap_report(vec![finding("req::checklist::drc")], &[caution], &[caution]);
    let drc = ChecklistLink::Drc;
    let count = |link: &ChecklistLink, report: &CheckReport| {
        link.warning_count(link.result(&data, Some(report)), report)
    };
    assert_eq!(count(&drc, &passing), 1);
    assert_eq!(drc.result(&data, Some(&failing)), LinkResult::Fails(1));
    assert_eq!(count(&drc, &failing), 0, "a failing link");
    let not_run = ChecklistLink::Requirement { id: "REQ-2".into() };
    assert_eq!(not_run.result(&data, Some(&passing)), LinkResult::NotRun);
    assert_eq!(not_run.caution_count(&passing), 1, "it would count it");
    assert_eq!(count(&not_run, &passing), 0, "a link that did not run");
    let object = ChecklistLink::Object {
        target: "U3".into(),
    };
    assert_eq!(count(&object, &passing), 0);
}

/// #3937: a note about one requirement (turned off, a waiver with no
/// reason) is only that requirement's; a note about no one requirement is
/// every requirement's.
#[test]
fn a_note_about_one_requirement_holds_up_only_its_link() {
    let data = empty_project();
    let off = "Requirement REQ-1 is turned off, so it was not checked";
    let report = CheckReport::new(
        "requirements",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![off.into()],
    )
    .with_requirement_notes(vec![RequirementNote::own(off, Some("REQ-1"))])
    .with_passed(vec!["req::REQ-7".into()]);
    assert!(report.incomplete, "the report stays incomplete");
    let (req1, req7) = (
        ChecklistLink::Requirement { id: "REQ-1".into() },
        ChecklistLink::Requirement { id: "REQ-7".into() },
    );
    assert_eq!(req7.result(&data, Some(&report)), LinkResult::Passes);
    assert_eq!(req1.result(&data, Some(&report)), LinkResult::NotRun);
    assert_eq!(req1.gaps(&report), [off]);

    let none = "The project lists no requirements";
    let report = report.with_requirement_notes(vec![RequirementNote::own(none, None)]);
    let report = CheckReport {
        warnings: vec![none.into()],
        ..report
    }
    .with_cautions(Vec::new());
    assert_eq!(req7.result(&data, Some(&report)), LinkResult::Incomplete);
}

/// #3937: a requirement reads the warnings of the runs it uses and the
/// BOM's only when it reads the BOM; one the report says nothing of reads
/// them all.
#[test]
fn a_requirement_reads_the_warnings_of_what_it_uses() {
    let data = empty_project();
    let (sheet, unpriced) = (
        "ERC: sheet b.snxsch could not be read",
        "The BOM could not be priced",
    );
    let reads = |id: &str, runs: &[&str]| RequirementReads {
        id: id.into(),
        runs: runs.iter().map(|run| run.to_string()).collect(),
    };
    let report = CheckReport::new(
        "requirements",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![sheet.into(), unpriced.into()],
    )
    .with_requirement_notes(vec![RequirementNote::bom(unpriced)])
    .with_requirement_reads(vec![
        reads("ERC-ONLY", &["ERC"]),
        reads("SIZE", &[]),
        reads("COST", &["BOM"]),
    ])
    .with_passed(
        ["req::ERC-ONLY", "req::SIZE", "req::COST", "req::ANY"]
            .map(String::from)
            .to_vec(),
    );
    let link = |id: &str| ChecklistLink::Requirement { id: id.into() };
    assert_eq!(link("ERC-ONLY").gaps(&report), [sheet]);
    assert_eq!(
        link("SIZE").result(&data, Some(&report)),
        LinkResult::Passes
    );
    assert_eq!(link("COST").gaps(&report), [unpriced]);
    assert_eq!(
        link("ANY").gaps(&report),
        [sheet, unpriced],
        "said nothing of"
    );
}

#[test]
fn every_template_names_unique_keys() {
    for template in CHECKLIST_TEMPLATES {
        let mut keys: Vec<&str> = template.items().iter().map(|i| i.key).collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count, "{}", template.key());
        assert_eq!(ChecklistTemplate::parse(template.key()), Some(template));
    }
    assert_eq!(ChecklistTemplate::Blank.items().len(), 0);
}
