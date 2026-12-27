use signex_types::schematic::{SelectedItem, SelectedKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticPatch {
    DocumentReplaced,
    TextUpdated,
    LabelsMutated,
    SymbolFieldsUpdated,
    SelectionDeleted,
    SelectionMoved,
    SelectionRotated,
    SelectionMirrored,
    ObjectPlaced,
    SheetPinsReconciled,
    /// A hierarchical child-sheet reference was re-pointed at a renamed file.
    SheetFileRenamed,
    /// A placed sheet symbol's name and / or file reference was edited.
    ChildSheetIdentityEdited,
    /// A placed sheet symbol's per-placement entries (manual sheet numbers)
    /// were replaced.
    SheetNumbersEdited,
    /// MD-11: a `SchDrawing::*` (line/rect/circle/arc/polyline) was
    /// edited. Distinct from `TextUpdated` so consumers branching on
    /// "did the user change a TextProp" don't take the wrong reflow
    /// path when geometry changed instead.
    DrawingMutated,
    /// MD-11: a child-sheet (or similar container) had a non-text
    /// style property changed (stroke width / colour / fill colour).
    /// Pure visual-attribute change, no geometry / text reflow.
    StyleUpdated,
}

/// What an edit changed in a document. `Default` is [`Self::NONE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DocumentPatch(u32);

impl DocumentPatch {
    pub const NONE: Self = Self(0);
    pub const SYMBOLS: Self = Self(1 << 0);
    pub const WIRES: Self = Self(1 << 1);
    pub const LABELS: Self = Self(1 << 2);
    pub const TEXT_NOTES: Self = Self(1 << 3);
    pub const BUSES: Self = Self(1 << 4);
    pub const BUS_ENTRIES: Self = Self(1 << 5);
    pub const JUNCTIONS: Self = Self(1 << 6);
    pub const NO_CONNECTS: Self = Self(1 << 7);
    pub const CHILD_SHEETS: Self = Self(1 << 8);
    pub const DRAWINGS: Self = Self(1 << 9);
    pub const LIB_SYMBOLS: Self = Self(1 << 10);
    pub const PAPER: Self = Self(1 << 11);
    pub const NO_ERC_DIRECTIVES: Self = Self(1 << 12);
    /// The sheet-wide default font family changed: every text item that
    /// inherits it redraws.
    pub const FONT_FAMILY: Self = Self(1 << 13);
    /// The sheet's net colour overrides changed: wires and junctions repaint.
    pub const NET_COLORS: Self = Self(1 << 14);
    /// Blankets, Compile Masks and Differential Pair directives (#2420). A
    /// Compile Mask takes what it covers out of the netlist, so it is
    /// electrical.
    pub const DIRECTIVES: Self = Self(1 << 15);
    /// Signal harness connectors, entries, wires and harness-typed sheet
    /// entries (#1280). Entries join nets by name, so it is electrical.
    pub const HARNESS: Self = Self(1 << 16);
    /// The sheet's named unions.
    pub const UNIONS: Self = Self(1 << 17);
    /// The name/value parameters of the sheet's nets (#3482). Nothing is
    /// drawn from them and no net depends on them.
    pub const NET_PARAMETERS: Self = Self(1 << 18);
    /// Every named bit and no other, so the OR of all of them is FULL.
    /// NET_PARAMETERS is the top bit; a new bit moves this.
    pub const FULL: Self = Self((Self::NET_PARAMETERS.0 << 1) - 1);
    /// Every collection a net is derived from: pins (symbols and the library
    /// parts they instantiate), wires, labels, junctions, no-connects, buses,
    /// sheet entries and harnesses. An edit outside this set cannot change
    /// connectivity.
    pub const ELECTRICAL: Self = Self(
        Self::SYMBOLS.0
            | Self::WIRES.0
            | Self::LABELS.0
            | Self::BUSES.0
            | Self::BUS_ENTRIES.0
            | Self::JUNCTIONS.0
            | Self::NO_CONNECTS.0
            | Self::CHILD_SHEETS.0
            | Self::LIB_SYMBOLS.0
            | Self::DIRECTIVES.0
            | Self::HARNESS.0,
    );

    /// Each bit's collection by name, in bit order. The names go out on the
    /// agent wire (`docs/AGENT_SOCKET.md`, "Events"): add one, never rename.
    const NAMES: [(Self, &'static str); 19] = [
        (Self::SYMBOLS, "symbols"),
        (Self::WIRES, "wires"),
        (Self::LABELS, "labels"),
        (Self::TEXT_NOTES, "text_notes"),
        (Self::BUSES, "buses"),
        (Self::BUS_ENTRIES, "bus_entries"),
        (Self::JUNCTIONS, "junctions"),
        (Self::NO_CONNECTS, "no_connects"),
        (Self::CHILD_SHEETS, "child_sheets"),
        (Self::DRAWINGS, "drawings"),
        (Self::LIB_SYMBOLS, "lib_symbols"),
        (Self::PAPER, "paper"),
        (Self::NO_ERC_DIRECTIVES, "no_erc_directives"),
        (Self::FONT_FAMILY, "font_family"),
        (Self::NET_COLORS, "net_colors"),
        (Self::DIRECTIVES, "directives"),
        (Self::HARNESS, "harness"),
        (Self::UNIONS, "unions"),
        (Self::NET_PARAMETERS, "net_parameters"),
    ];

    /// The names of the collections the edit changed.
    pub fn collection_names(self) -> impl Iterator<Item = &'static str> {
        Self::NAMES
            .into_iter()
            .filter(move |(bit, _)| self.contains(*bit))
            .map(|(_, name)| name)
    }

    pub fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Whether the edit changed only how the sheet is shown (its net
    /// colours), never what ERC finds: no ERC refresh, no new edit epoch.
    pub fn is_display_only(self) -> bool {
        self == Self::NET_COLORS
    }

    pub fn from_selected_kind(kind: SelectedKind) -> Self {
        match kind {
            SelectedKind::Symbol
            | SelectedKind::SymbolRefField
            | SelectedKind::SymbolValField
            | SelectedKind::SymbolParamField => Self::SYMBOLS,
            SelectedKind::Wire => Self::WIRES,
            SelectedKind::Bus => Self::BUSES,
            SelectedKind::BusEntry => Self::BUS_ENTRIES,
            SelectedKind::Junction => Self::JUNCTIONS,
            SelectedKind::NoConnect => Self::NO_CONNECTS,
            SelectedKind::NoErcDirective => Self::NO_ERC_DIRECTIVES,
            SelectedKind::Label => Self::LABELS,
            SelectedKind::SheetPin => Self::CHILD_SHEETS,
            SelectedKind::TextNote => Self::TEXT_NOTES,
            SelectedKind::ChildSheet => Self::CHILD_SHEETS,
            SelectedKind::Drawing => Self::DRAWINGS,
            SelectedKind::Directive => Self::DIRECTIVES,
            SelectedKind::HarnessConnector
            | SelectedKind::HarnessEntry
            | SelectedKind::HarnessWire => Self::HARNESS,
        }
    }

    pub fn from_selected_items(items: &[SelectedItem]) -> Self {
        let mut patch = Self::NONE;
        for item in items {
            patch |= Self::from_selected_kind(item.kind);
        }

        if patch == Self::NONE {
            Self::FULL
        } else {
            patch
        }
    }
}

impl std::ops::BitOr for DocumentPatch {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for DocumentPatch {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatchPair {
    pub semantic: SemanticPatch,
    pub document: DocumentPatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandResult {
    pub changed: bool,
    pub patch_pair: Option<PatchPair>,
}

impl CommandResult {
    pub fn changed(patch_pair: PatchPair) -> Self {
        Self {
            changed: true,
            patch_pair: Some(patch_pair),
        }
    }

    pub fn unchanged() -> Self {
        Self {
            changed: false,
            patch_pair: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DocumentPatch as P;

    #[test]
    fn only_a_net_colour_change_alone_is_display_only() {
        assert!(P::NET_COLORS.is_display_only());
        for shift in 0..32 {
            let bit = P(1 << shift);
            assert_eq!(bit.is_display_only(), bit == P::NET_COLORS, "{bit:?}");
            if bit != P::NET_COLORS {
                assert!(!(bit | P::NET_COLORS).is_display_only(), "{bit:?}");
            }
        }
        assert!(!P::NONE.is_display_only());
        assert!(!P::FULL.is_display_only());
    }

    #[test]
    fn every_bit_has_a_name_of_its_own() {
        let named = P::NAMES.iter().fold(P::NONE, |all, (bit, _)| all | *bit);
        assert_eq!(named, P::FULL);
        let names: std::collections::BTreeSet<_> = P::FULL.collection_names().collect();
        assert_eq!(names.len(), P::NAMES.len());
        let two: Vec<_> = (P::JUNCTIONS | P::WIRES).collection_names().collect();
        assert_eq!(two, ["wires", "junctions"]);
        assert_eq!(P::NONE.collection_names().count(), 0);
    }

    #[test]
    fn the_default_patch_is_none() {
        assert_eq!(P::default(), P::NONE);
    }

    /// #1280: widening to 32 bits kept every older bit where it was, and a
    /// harness edit is electrical.
    #[test]
    fn harness_bits_follow_the_old_ones_and_harness_is_electrical() {
        assert_eq!(P::DIRECTIVES, P(1 << 15));
        assert_eq!(P::HARNESS, P(1 << 16));
        assert_eq!(P::UNIONS, P(1 << 17));
        assert!(P::ELECTRICAL.contains(P::HARNESS));
        use signex_types::schematic::SelectedKind as K;
        for kind in [K::HarnessConnector, K::HarnessEntry, K::HarnessWire] {
            assert_eq!(P::from_selected_kind(kind), P::HARNESS, "{kind:?}");
        }
    }
}
