//! The groups the rule editor lists the built-in rules under (#1289): one
//! group per kind of object a rule checks.

use crate::RuleKind;

/// What a rule checks, for grouping the rule list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuleGroup {
    /// Pins and their placement on the connection grid.
    Pins,
    /// Nets: endpoints, names, drivers and power.
    Nets,
    /// Net labels and their anchoring.
    Labels,
    /// Buses, bus entries and bus names.
    Buses,
    /// Sheet symbols, sheet pins, hierarchical ports, and the entries of a
    /// repeated sheet or a harness.
    Hierarchy,
    /// Parts: designators, fields, units and placement on the sheet.
    Parts,
    /// The project's layout rules (#3666): how each net is drawn, and the
    /// spacing and keepouts of each kind of sheet.
    LayoutPolicy,
}

impl RuleGroup {
    /// Every group, in the order the rule editor lists them.
    pub const ALL: [RuleGroup; 7] = [
        RuleGroup::Pins,
        RuleGroup::Nets,
        RuleGroup::Labels,
        RuleGroup::Buses,
        RuleGroup::Hierarchy,
        RuleGroup::Parts,
        RuleGroup::LayoutPolicy,
    ];

    /// The built-in rules of this group, in [`RuleKind::ALL`] order.
    pub fn rules(self) -> impl Iterator<Item = RuleKind> {
        RuleKind::ALL
            .into_iter()
            .filter(move |rule| rule.group() == self)
    }
}

impl RuleKind {
    /// The group the rule editor lists this rule under.
    pub fn group(self) -> RuleGroup {
        match self {
            RuleKind::UnusedPin
            | RuleKind::PinTypeConflict
            | RuleKind::PinsTouchNotConnected
            | RuleKind::OffGrid => RuleGroup::Pins,
            RuleKind::DanglingWire
            | RuleKind::NetMultipleNames
            | RuleKind::SinglePinNet
            | RuleKind::NetWithNoDriver
            | RuleKind::PowerInputNotDriven
            | RuleKind::LabelsOnlyNet
            | RuleKind::MissingPowerFlag
            | RuleKind::PowerPortShort
            | RuleKind::NetClassConflict
            | RuleKind::DiffPairPartnerMissing => RuleGroup::Nets,
            RuleKind::NetLabelConflict
            | RuleKind::OrphanLabel
            | RuleKind::AmbiguousLabelAnchor
            | RuleKind::LocalLabelNameOnOtherSheets
            | RuleKind::LocalLabelMissesGlobalNet
            | RuleKind::UnnamedLabel => RuleGroup::Labels,
            RuleKind::BusBitWidthMismatch
            | RuleKind::BusEntryUnlabeled
            | RuleKind::BusMemberNotInBus
            | RuleKind::BusUnnamed
            | RuleKind::BusNameConflict
            | RuleKind::BusLabelOnWire => RuleGroup::Buses,
            RuleKind::HierPortDisconnected
            | RuleKind::BadHierSheetPin
            | RuleKind::SheetPinUnconnected
            | RuleKind::SheetPinDirectionConflict
            // A repeated sheet's entries (#1279) and harness entries (#1280).
            | RuleKind::RepeatEntryNeedsBus
            | RuleKind::HarnessEntryMismatch
            | RuleKind::HarnessTypeConflict
            | RuleKind::HarnessPortUnjoined
            | RuleKind::HarnessPortJoined => RuleGroup::Hierarchy,
            RuleKind::DuplicateRefDesignator
            | RuleKind::UnannotatedDesignator
            | RuleKind::PartWithoutFootprint
            | RuleKind::PartWithoutValue
            | RuleKind::PartWithoutMpn
            | RuleKind::PartWithoutLibraryBody
            | RuleKind::UnitsNotPlaced
            | RuleKind::SymbolOutsideSheet
            // What else is placed on the sheet: an image (#1116), a timing
            // diagram's lanes (#3522), beside the annotation rules.
            | RuleKind::ImageFileMissing
            | RuleKind::TimingLaneUnmatched
            | RuleKind::TimingLaneBindingStale
            // Where things are drawn on the sheet (#3665), beside
            // `SymbolOutsideSheet`.
            | RuleKind::PartOverlap
            | RuleKind::TextOverlap
            | RuleKind::ObjectOutsideBorder
            | RuleKind::TitleBlockCollision => RuleGroup::Parts,
            RuleKind::NetPolicyDirect
            | RuleKind::NetPolicyLabel
            | RuleKind::NetPolicyPower
            | RuleKind::NetPolicyPort
            | RuleKind::SheetMinSpacing
            | RuleKind::SheetKeepout => RuleGroup::LayoutPolicy,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rule_has_exactly_one_group() {
        let listed: usize = RuleGroup::ALL.iter().map(|g| g.rules().count()).sum();
        assert_eq!(listed, RuleKind::ALL.len());
        for rule in RuleKind::ALL {
            let holding: Vec<RuleGroup> = RuleGroup::ALL
                .into_iter()
                .filter(|g| g.rules().any(|r| r == rule))
                .collect();
            assert_eq!(holding, [rule.group()], "{rule:?}");
        }
    }

    /// #3666: the six layout policy rules, and only they, are listed last
    /// under their own group.
    #[test]
    fn the_layout_policy_group_holds_the_six_policy_rules() {
        assert_eq!(RuleGroup::ALL.last(), Some(&RuleGroup::LayoutPolicy));
        let held: Vec<RuleKind> = RuleGroup::LayoutPolicy.rules().collect();
        assert_eq!(
            held,
            [
                RuleKind::NetPolicyDirect,
                RuleKind::NetPolicyLabel,
                RuleKind::NetPolicyPower,
                RuleKind::NetPolicyPort,
                RuleKind::SheetMinSpacing,
                RuleKind::SheetKeepout,
            ]
        );
        let keys = [
            "net_policy_direct",
            "net_policy_label",
            "net_policy_power",
            "net_policy_port",
            "sheet_min_spacing",
            "sheet_keepout",
        ];
        for (rule, key) in held.into_iter().zip(keys) {
            assert_eq!(
                rule.default_severity(),
                crate::Severity::Warning,
                "{rule:?}"
            );
            assert_eq!(rule.key(), key);
            assert_eq!(
                crate::RuleId::builtin(rule).as_str(),
                format!("builtin::{key}")
            );
        }
    }

    #[test]
    fn every_group_holds_its_rules() {
        let sizes: Vec<usize> = RuleGroup::ALL.iter().map(|g| g.rules().count()).collect();
        assert_eq!(sizes, [4, 10, 6, 6, 9, 15, 6]);
    }

    #[test]
    fn each_rule_sits_in_the_group_of_what_it_checks() {
        use RuleGroup::*;
        let expected = [
            (RuleKind::UnusedPin, Pins),
            (RuleKind::DuplicateRefDesignator, Parts),
            (RuleKind::HierPortDisconnected, Hierarchy),
            (RuleKind::DanglingWire, Nets),
            (RuleKind::NetLabelConflict, Labels),
            (RuleKind::OrphanLabel, Labels),
            (RuleKind::BusBitWidthMismatch, Buses),
            (RuleKind::BadHierSheetPin, Hierarchy),
            (RuleKind::MissingPowerFlag, Nets),
            (RuleKind::PowerPortShort, Nets),
            (RuleKind::SymbolOutsideSheet, Parts),
            (RuleKind::AmbiguousLabelAnchor, Labels),
            (RuleKind::PinTypeConflict, Pins),
            (RuleKind::PinsTouchNotConnected, Pins),
            (RuleKind::BusEntryUnlabeled, Buses),
            (RuleKind::BusMemberNotInBus, Buses),
            (RuleKind::BusUnnamed, Buses),
            (RuleKind::BusNameConflict, Buses),
            (RuleKind::BusLabelOnWire, Buses),
            (RuleKind::NetMultipleNames, Nets),
            (RuleKind::LocalLabelNameOnOtherSheets, Labels),
            (RuleKind::LocalLabelMissesGlobalNet, Labels),
            (RuleKind::PartWithoutFootprint, Parts),
            (RuleKind::PartWithoutValue, Parts),
            (RuleKind::PartWithoutMpn, Parts),
            (RuleKind::PartWithoutLibraryBody, Parts),
            (RuleKind::UnannotatedDesignator, Parts),
            (RuleKind::SinglePinNet, Nets),
            (RuleKind::NetWithNoDriver, Nets),
            (RuleKind::PowerInputNotDriven, Nets),
            (RuleKind::UnitsNotPlaced, Parts),
            (RuleKind::OffGrid, Pins),
            (RuleKind::LabelsOnlyNet, Nets),
            (RuleKind::SheetPinUnconnected, Hierarchy),
            (RuleKind::SheetPinDirectionConflict, Hierarchy),
            (RuleKind::RepeatEntryNeedsBus, Hierarchy),
            (RuleKind::HarnessEntryMismatch, Hierarchy),
            (RuleKind::HarnessTypeConflict, Hierarchy),
            (RuleKind::HarnessPortUnjoined, Hierarchy),
            (RuleKind::HarnessPortJoined, Hierarchy),
            (RuleKind::NetClassConflict, Nets),
            (RuleKind::DiffPairPartnerMissing, Nets),
            (RuleKind::ImageFileMissing, Parts),
            (RuleKind::TimingLaneUnmatched, Parts),
            (RuleKind::TimingLaneBindingStale, Parts),
            (RuleKind::PartOverlap, Parts),
            (RuleKind::TextOverlap, Parts),
            (RuleKind::ObjectOutsideBorder, Parts),
            (RuleKind::TitleBlockCollision, Parts),
            (RuleKind::UnnamedLabel, Labels),
            (RuleKind::NetPolicyDirect, LayoutPolicy),
            (RuleKind::NetPolicyLabel, LayoutPolicy),
            (RuleKind::NetPolicyPower, LayoutPolicy),
            (RuleKind::NetPolicyPort, LayoutPolicy),
            (RuleKind::SheetMinSpacing, LayoutPolicy),
            (RuleKind::SheetKeepout, LayoutPolicy),
        ];
        assert_eq!(expected.len(), RuleKind::ALL.len());
        for (rule, group) in expected {
            assert_eq!(rule.group(), group, "{rule:?}");
        }
    }
}
