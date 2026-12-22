//! A layer operand read against the board it acts on (#4117, #4120): a
//! name the board does not have is refused with the layers it has, in the
//! board's own order, so a command client can pick one without asking
//! again. The route, via and area commands, `set_active_layer`,
//! `filter_drc_results layer=`, `restore_pad_shapes layers=` and the Rules
//! reads' `layer` share it.

use signex_i18n::{Translatable, ids};
use signex_renderer::pcb::{board_copper_layers, board_layers};
use signex_types::format::{parse_pcb_layer, pcb_layer_token};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};

/// The layers of `board` as a command names them, in its own order (the
/// layer tabs'), comma separated: `TopCopper, BottomCopper, TopSilkscreen`.
pub(crate) fn board_layer_names(board: &PcbBoard) -> String {
    (board_layers(&board.layers).into_iter())
        .map(pcb_layer_token)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The board's copper layer names as a command takes them, in stack order,
/// comma separated: `TopCopper, BottomCopper`.
pub(crate) fn board_copper_names(board: &PcbBoard) -> String {
    (board_copper_layers(&board.layers).into_iter())
        .map(|layer| pcb_layer_token(PcbLayer::Copper(layer)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The layer of `board` that `token` names; refused, naming the board's
/// layers, when the name is no layer or one the board does not have.
pub(crate) fn board_layer(board: &PcbBoard, token: &str) -> Result<PcbLayer, String> {
    parse_pcb_layer(token.trim())
        .filter(|layer| board_layers(&board.layers).contains(layer))
        .ok_or_else(|| {
            format!(
                "{} is not a layer of this board; its layers are {}",
                token.trim(),
                board_layer_names(board)
            )
        })
}

/// The copper layer of `board` that `token` names; refused through the
/// catalog (`pcb-route-order-layer`), naming the board's copper layers.
pub(crate) fn board_copper_layer(
    board: &PcbBoard,
    token: &str,
) -> Result<CopperLayer, Translatable> {
    parse_pcb_layer(token.trim())
        .and_then(PcbLayer::copper)
        .filter(|layer| board_copper_layers(&board.layers).contains(layer))
        .ok_or_else(|| {
            Translatable::new(ids::PCB_ROUTE_ORDER_LAYER)
                .arg("layer", token.trim().to_string())
                .arg("layers", board_copper_names(board))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_i18n::RenderTranslatable;
    use signex_types::pcb::LayerDef;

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
    /// a layer the board does not list, is refused naming the board's.
    #[test]
    fn a_layer_the_board_lacks_is_refused_naming_the_boards_layers() {
        let b = board(&["TopCopper", "BottomCopper", "TopSilkscreen"]);
        let silk = parse_pcb_layer("TopSilkscreen").expect("a layer name");
        assert_eq!(board_layer(&b, " TopSilkscreen "), Ok(silk));
        let listed = "its layers are TopCopper, BottomCopper, TopSilkscreen";
        for name in ["Top Layer", "Inner1Copper", "BottomSilkscreen"] {
            let why = board_layer(&b, name).expect_err(name);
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
