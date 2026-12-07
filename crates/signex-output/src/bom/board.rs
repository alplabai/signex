//! What the board leaves out of the BOM.

use signex_types::pcb::{PcbBoard, SymbolLink};

/// The parts whose footprint on `board` is of a type the BOM leaves out
/// (#2365): a mechanical part, a logo, a net tie, a part marked not for the
/// BOM. A footprint with no link to a schematic part names none.
pub fn board_left_out(board: &PcbBoard) -> Vec<SymbolLink> {
    board
        .footprints
        .iter()
        .filter(|fp| !fp.component.component_type.in_bom())
        .filter_map(|fp| fp.schematic_link.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use signex_types::pcb::SymbolLink;
    use signex_types::pcb_component::ComponentType;
    use signex_types::schematic::InstancePath;
    use uuid::Uuid;

    use super::board_left_out;
    use crate::fab::tests::fixture::{empty_board, fixture_board};

    fn link(unit: u128) -> SymbolLink {
        SymbolLink::new(InstancePath::root(), [Uuid::from_u128(unit)])
    }

    #[test]
    fn only_the_footprints_of_a_type_left_out_are_listed() {
        let mut board = fixture_board();
        board.footprints[0].schematic_link = Some(link(1));
        board.footprints[0].component.component_type = ComponentType::Mechanical;
        board.footprints[1].schematic_link = Some(link(2));
        assert_eq!(board_left_out(&board), [link(1)]);
    }

    #[test]
    fn a_left_out_footprint_with_no_link_names_nothing() {
        let mut board = fixture_board();
        board.footprints[0].component.component_type = ComponentType::NetTie;
        assert!(board_left_out(&board).is_empty());
        assert!(board_left_out(&empty_board()).is_empty());
    }

    #[test]
    fn a_net_tie_in_the_bom_stays_in() {
        let mut board = fixture_board();
        board.footprints[0].schematic_link = Some(link(3));
        board.footprints[0].component.component_type = ComponentType::NetTieInBom;
        assert!(board_left_out(&board).is_empty());
    }
}
