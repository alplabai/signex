//! A layer operand read against the board it acts on (#4117, #4120): a
//! name the board does not have is refused with the layers it has, in the
//! board's own order, so a command client can pick one without asking
//! again. The route, via and area commands, `set_active_layer`,
//! `filter_drc_results layer=` and the Rules reads' `layer` share it; the
//! layer refusals are the core's (`state/commands/board_layers.rs`), each
//! one catalog text: every layer here, copper alone for the copper commands.

pub(crate) use crate::app::state::commands::board_layers::{
    board_copper_layer, board_layer_named as board_layer,
};

#[cfg(test)]
mod tests {
    use super::*;
    use signex_i18n::{RenderTranslatable, ids};
    use signex_types::format::parse_pcb_layer;
    use signex_types::pcb::{LayerDef, PcbBoard};
    use signex_types::pcb_layer::CopperLayer;

    fn board(names: &[&str]) -> PcbBoard {
        let mut board = signex_types::project::SetupProfile::Standard
            .pcb(2)
            .new_board();
        board.layers = (names.iter().enumerate())
            .map(|(i, name)| LayerDef {
                id: i as u8,
                name: (*name).to_string(),
                layer_type: "signal".to_string(),
                display_name: String::new(),
            })
            .collect();
        board
    }

    /// #4120: a layer the board lists is taken; a name that is no layer, or
    /// a layer the board does not list, is refused through the catalog
    /// (`pcb-board-layer`), naming the board's layers.
    #[test]
    fn a_layer_the_board_lacks_is_refused_naming_the_boards_layers() {
        let b = board(&["TopCopper", "BottomCopper", "TopSilkscreen"]);
        let silk = parse_pcb_layer("TopSilkscreen").expect("a layer name");
        assert_eq!(board_layer(&b, " TopSilkscreen "), Ok(silk));
        let listed = "its layers are TopCopper, BottomCopper, TopSilkscreen";
        for name in ["Top Layer", "Inner1Copper", "BottomSilkscreen"] {
            let why = board_layer(&b, name).expect_err(name);
            assert_eq!(why.id(), Some(ids::PCB_BOARD_LAYER), "{name}");
            let why = why.render_en_us();
            assert!(why.starts_with(&format!("{name} is not a layer of this board")));
            assert!(why.ends_with(listed), "{why}");
        }
    }

    /// #4117, #4120: a copper name is refused through the route commands'
    /// catalog refusal, with the board's copper layers.
    #[test]
    fn a_copper_layer_the_board_lacks_is_refused_naming_its_copper() {
        let b = board(&["TopCopper", "BottomCopper", "TopSilkscreen"]);
        assert_eq!(
            board_copper_layer(&b, "BottomCopper"),
            Ok(CopperLayer::Bottom)
        );
        for name in ["TopSilkscreen", "Inner2Copper", "nope"] {
            let why = board_copper_layer(&b, name).expect_err(name);
            assert_eq!(why.id(), Some(ids::PCB_ROUTE_ORDER_LAYER), "{name}");
            assert_eq!(
                why.render_en_us(),
                format!(
                    "{name} is not a copper layer of this board; \
                     its copper layers are TopCopper, BottomCopper"
                )
            );
        }
    }
}
