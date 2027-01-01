use std::collections::BTreeSet;

use signex_io::{ActorId, OriginClass};

use super::{
    Ceiling, Membership, MembershipError, RuleId, SESSION_WIDE, ServiceCheck, ServiceRow, Subject,
    is_session_wide, unrestricted,
};
use crate::capability::{Capability, capability_of};
use crate::catalog::metadata_for_str;
use crate::permission::AgentPermissionMode;

/// ADR-0008 D13: each session-wide id is a classified catalog command. The
/// session-wide flag is a fact of its own beside the row's capability (D7),
/// so a row pinned as `read` (l.242: one that opens the dialog its writes
/// come from) can still be session-wide.
#[test]
fn every_session_wide_id_is_a_classified_catalog_command() {
    for id in SESSION_WIDE {
        let meta = metadata_for_str(id).unwrap_or_else(|| panic!("`{id}` left the catalog"));
        assert!(capability_of(meta).is_some(), "`{id}` is unclassified");
        assert!(is_session_wide(id));
    }
    assert!(!is_session_wide("rules_list"));
    assert!(!is_session_wide("save_document"));
}

/// ADR-0008 D13 (l.409), read fail-closed (l.3): Save All, every writer of
/// what `project_settings` answers with, and every rule writer. A change to
/// the list is a change of who may run what in a shared session.
#[test]
fn the_session_wide_list_is_pinned() {
    let pinned = BTreeSet::from([
        "save_all",
        "project_move_sheet",
        "new_schematic_sheet",
        "create_sheet_from_sheet_symbol",
        "add_table_of_contents",
        "project_add_variant",
        "project_rename_variant",
        "project_remove_variant",
        "project_set_active_variant",
        "project_set_default_variant",
        "project_set_variant_fit",
        "project_set_variant_alternate",
        "project_set_variant_override",
        "project_duplicate_variant",
        "toggle_part_fit",
        "project_move_library",
        "new_library",
        "import_library",
        "project_set_annotate_undo",
        "project_set_annotate_numbering",
        "project_set_version_control",
        "project_set_board_coordinate_limit",
        "project_add_requirement",
        "project_set_requirement",
        "project_remove_requirement",
        "project_enable_requirement",
        "project_add_font",
        "project_remove_font",
        "project_set_font_license",
        "rules_add",
        "rules_set",
        "rules_remove",
        "rules_enable",
        "rules_matrix_set",
        "rules_set_create",
        "rules_set_edit",
        "rules_set_apply",
        "rules_set_unapply",
        "rules_preset_apply",
        "add_net_class",
        "rename_net_class",
        "delete_net_class",
        "set_net_class_rules",
        "assign_net_class",
        "assign_board_net_class",
        "project_set_rail",
        "set_sheet_rule",
        "add_sheet_keepout",
        "remove_sheet_keepout",
        "resize_sheet_keepout",
        "set_net_drawing_policy",
        "create_module",
        "rename_module",
        "set_module_core",
        "add_module_members",
        "remove_module_members",
        "delete_module",
        "set_teardrop_rule",
        "set_length_group",
        "remove_length_group",
        "waive_drc_violation",
        "unwaive_drc_violation",
        "edit_no_erc_rules",
        "place_no_erc",
        "place_parameter_set",
        "set_net_tie",
        "place_blanket",
        "edit_blanket",
        "place_compile_mask",
        "place_diff_pair",
    ]);
    let listed: BTreeSet<&str> = SESSION_WIDE.iter().copied().collect();
    assert_eq!(listed.len(), SESSION_WIDE.len(), "an id is listed twice");
    assert_eq!(listed, pinned);
}

fn member(name: &str) -> ActorId {
    ActorId::opaque(name).expect("an opaque id")
}

fn reading() -> Ceiling {
    Ceiling {
        project_read: true,
        capabilities: BTreeSet::from([Capability::Read]),
        most_trusting_mode: AgentPermissionMode::Plan,
        session_wide: false,
    }
}

/// ADR-0008 D6: project read, every capability group, `full-auto` as the
/// most trusting mode and the session-wide flag, with the membership
/// `{default id}`.
#[test]
fn unrestricted_is_the_default_id_with_the_full_ceiling() {
    let (membership, person) = unrestricted();
    assert!(person.is_default());
    assert_eq!(membership.members().collect::<Vec<_>>(), [&person]);
    let full = Ceiling {
        project_read: true,
        capabilities: Capability::ALL.into(),
        most_trusting_mode: AgentPermissionMode::FullAuto,
        session_wide: true,
    };
    assert_eq!(membership.ceiling_of(&person), Some(&full));
}

/// ADR-0008 D4: the default id enters only through `unrestricted()`.
#[test]
fn a_membership_refuses_the_default_id() {
    let named = Membership::new([(ActorId::default_local(), reading())]);
    assert_eq!(named, Err(MembershipError::NamesTheDefaultId));
}

/// ADR-0008 D19: more than one member is refused until the gate opens.
#[test]
fn a_membership_of_two_is_refused_until_the_gate_opens() {
    let two = Membership::new([(member("a"), reading()), (member("b"), reading())]);
    assert_eq!(two, Err(MembershipError::MultiMemberNotReady));
    let why = MembershipError::MultiMemberNotReady.to_string();
    assert!(why.contains("multi-member-not-ready"), "{why}");
}

#[test]
fn a_membership_of_none_or_one_opaque_member_is_accepted() {
    let none = Membership::new([]).unwrap();
    assert_eq!(none.ceiling_of(&member("a")), None);
    let one = Membership::new([(member("a"), reading())]).unwrap();
    assert_eq!(one.ceiling_of(&member("a")), Some(&reading()));
    assert_eq!(one.ceiling_of(&member("b")), None);
}

/// ADR-0008 D3: a subject's origin class and acting user.
#[test]
fn a_subject_names_its_origin_class_and_acting_user() {
    let person = Subject::person(member("a"));
    assert_eq!(person.origin(), OriginClass::Person);
    assert_eq!(person.actor(), Some(&member("a")));
    let agent = Subject::agent(member("a"));
    assert_eq!(agent.origin(), OriginClass::Agent);
    assert_eq!(agent.actor(), Some(&member("a")));
    assert_ne!(person, agent);
}

/// ADR-0008 D3: `Service` is bound to the handle the core's own check
/// issued; another check's handle is not this core's service.
#[test]
fn only_the_checks_own_handle_makes_its_service() {
    let check = ServiceCheck::default();
    let service = Subject::service(&check.handle());
    assert_eq!(service.origin(), OriginClass::Service);
    assert_eq!(service.actor(), None);
    assert!(check.accepts(&service));
    assert!(check.accepts(&Subject::service(&check.handle())));
    let other = ServiceCheck::default();
    assert!(!check.accepts(&Subject::service(&other.handle())));
    assert_ne!(service, Subject::service(&other.handle()));
    assert!(!check.accepts(&Subject::person(member("a"))));
    assert!(!check.accepts(&Subject::agent(member("a"))));
}

#[test]
fn every_rule_id_has_its_own_kebab_case_name() {
    let names: Vec<_> = RuleId::ALL.iter().map(|rule| rule.name()).collect();
    assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len());
    for name in &names {
        assert!(
            name.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
            "{name}"
        );
    }
    assert_eq!(RuleId::NoCeiling.to_string(), "no-ceiling");
    assert_eq!(
        RuleId::MultiMemberNotReady.to_string(),
        "multi-member-not-ready"
    );
}

/// D7: the `Service` rows, each named once, in kebab case, and none the
/// name of a catalog command (no catalog command is a `Service` row).
#[test]
fn every_service_row_has_its_own_kebab_case_name_and_no_command_id() {
    let names: Vec<_> = ServiceRow::ALL.iter().map(|row| row.name()).collect();
    assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len());
    for name in &names {
        assert!(
            name.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
            "{name}"
        );
        assert!(metadata_for_str(name).is_none(), "{name} is a command id");
    }
}

/// #3823: `ServiceRow::ALL` is the enum's own list, once each, in
/// declaration order: the discriminant of each row is its index in `ALL`.
/// The count fails on a new row, so its golden-table lines get written.
#[test]
fn service_row_all_lists_each_row_once_in_declaration_order() {
    for (index, row) in ServiceRow::ALL.into_iter().enumerate() {
        assert_eq!(row as usize, index, "{row:?}");
    }
    assert_eq!(ServiceRow::ALL.len(), 9);
}
