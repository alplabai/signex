//! Review renders of the Via Stack section (#3618): four through vias on
//! a four-layer board, tented, plugged, capped, and sized Top-Middle-Bottom
//! (#3635), drawn headless (the
//! software renderer of `layout_probe`) to
//! `$REVIEW_PNG_OUT/<name>-<tag>.png`, the tag from `$REVIEW_PNG_TAG`
//! (`new` when unset). The file builds on the tree before #3618 too, so the
//! same test renders the old section with `REVIEW_PNG_TAG=old`:
//!
//! ```text
//! REVIEW_PNG_OUT=out cargo test -p signex-app --lib via_render_tests -- --ignored
//! ```

use pcb_geom::ItemRef;
use serde_json::json;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_stack::LayerSizes;
use signex_types::pcb_via_protection::{PlugSide, ViaFill};
use uuid::Uuid;

use super::via_stack;
use crate::app::app_workspace;
use crate::panels::pcb_primitive_properties::PcbPrimitiveFacts;
use crate::panels::pcb_primitive_properties::rows::Look;

const WINDOW: iced::Size = iced::Size::new(320.0, 900.0);

/// Four copper layers and four through vias 0.6 / 0.3: 1 tented on both
/// faces, 2 plugged from the top, 3 resin filled and capped, 4 open and
/// sized Top-Middle-Bottom with a 0.9 Middle.
fn board() -> PcbBoard {
    let layer = |id: u8, name: &str| json!({"id": id, "name": name, "layer_type": "signal"});
    let via = |n: u128, x: f64| {
        json!({"uuid": Uuid::from_u128(n), "position": {"x": x, "y": 0.0},
               "diameter": 0.6, "drill": 0.3, "net": 1,
               "layers": ["TopCopper", "BottomCopper"]})
    };
    let mut board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(100),
        "layers": [
            layer(0, "TopCopper"), layer(1, "Inner1Copper"),
            layer(2, "Inner2Copper"), layer(31, "BottomCopper")
        ],
        "nets": [{"number": 1, "name": "GND"}],
        "vias": [via(1, 0.0), via(2, 5.0), via(3, 10.0), via(4, 15.0)]
    }))
    .expect("the board");
    board.vias[3].layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: 0.6,
        middle: 0.9,
        bottom: 0.6,
    });
    let tented = &mut board.vias[0].attributes;
    tented.top.tented = true;
    tented.bottom.tented = true;
    let plugged = &mut board.vias[1].attributes;
    plugged.fill = ViaFill::Plugged;
    plugged.plug_from = PlugSide::Top;
    let capped = &mut board.vias[2].attributes;
    capped.fill = ViaFill::Resin;
    capped.capped = true;
    board
}

#[test]
#[ignore = "writes review PNGs into $REVIEW_PNG_OUT"]
fn render_the_via_stack_of_a_tented_a_plugged_and_a_capped_via() {
    let Some(out) = std::env::var_os("REVIEW_PNG_OUT") else {
        return;
    };
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).expect("the output directory");
    let tag = std::env::var("REVIEW_PNG_TAG").unwrap_or_else(|_| "new".into());
    let dir = tempfile::tempdir().expect("a temp dir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    let vias = [
        (1, "via-tented"),
        (2, "via-plugged"),
        (3, "via-capped"),
        (4, "via-top-middle-bottom"),
    ];
    for (n, name) in vias {
        app.select_pcb_items(&[ItemRef::Via(Uuid::from_u128(n))]);
        let board = app.document_state.pcb_board(&path).expect("board").clone();
        let Some(PcbPrimitiveFacts::Via(facts)) = app.pcb_primitive_facts(&path, &board) else {
            panic!("the via panel shows");
        };
        let ctx = app.document_view.panel_ctx.clone();
        let section = via_stack(Look::of(&ctx), &facts).expect("the via stack");
        let pixels = crate::layout_probe::draw_pixels(section, WINDOW);
        let image = image::RgbaImage::from_raw(WINDOW.width as u32, WINDOW.height as u32, pixels)
            .expect("RGBA pixels");
        image
            .save(out.join(format!("{name}-{tag}.png")))
            .expect("write the png");
    }
}
