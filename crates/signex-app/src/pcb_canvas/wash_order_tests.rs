//! A group mark's wash lies under the board content (#4189): every board
//! stack starts with `BoardMarksLayer::under_content`, rendered here on the
//! CPU mount through iced's wgpu renderer (the harness of
//! `canvas::gpu_mount_tests`).

use iced::widget::{canvas, stack};
use iced::{Element, Length, Rectangle, Size, Widget as _};
use signex_renderer::pcb::PcbSnapshot;
use signex_types::pcb::{PadShape, PcbBoard};
use signex_types::theme::{ThemeId, theme_tokens};

use super::edge_parity_tests::mixed_tht_smd;
use super::{BoardContentLayer, BoardMarksLayer, PcbCanvas};
use crate::app::Message;
use crate::canvas::gpu_mount_tests::{Frame, gpu};
use crate::canvas::pan_reuse_pixel_tests::{Mount, render_in};
use crate::canvas_marks::{MarkInk, MarkInput, MarkKind, MarkLayer, ScreenMark};
use crate::extension::points::{MarkAnchor, MarkTone};
use crate::styles::TextScale;

const MOUNT: Mount = Mount {
    window: (970, 540),
    pad: (0.0, 0.0),
    dpi: 1.0,
};

/// The board fitted to the mount's canvas.
fn fitted(board: &PcbBoard) -> PcbCanvas {
    let viewport = Rectangle::with_size(Size::new(970.0, 540.0));
    let mut pcb = PcbCanvas::new();
    pcb.set_renderer_snapshot(Some(PcbSnapshot::from_board(board)));
    pcb.set_viewport(viewport);
    pcb.fit_to_board();
    let target = pcb.pending_fit.take().expect("the board has bounds");
    pcb.camera.borrow_mut().fit_rect(target, viewport);
    pcb
}

/// The largest surface-mount pad: solid copper at its centre, no hole.
fn smd_pad(board: &PcbBoard) -> uuid::Uuid {
    let pads = board.footprints.iter().flat_map(|f| f.pads.iter());
    let smd = pads
        .filter(|p| p.drill.is_none() && matches!(p.shape, PadShape::Rect | PadShape::RoundRect));
    smd.max_by(|a, b| (a.size.x * a.size.y).total_cmp(&(b.size.x * b.size.y)))
        .expect("the corpus board has a surface-mount pad")
        .uuid
}

fn group_on(pad: uuid::Uuid) -> MarkLayer {
    MarkLayer {
        inputs: vec![MarkInput {
            anchor: MarkAnchor::Object(pad),
            kind: MarkKind::Group,
            tone: MarkTone::Info,
        }],
        ink: MarkInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight))
            .at_scale(TextScale::DEFAULT),
        pending: None,
    }
}

fn base(pcb: &PcbCanvas) -> Element<'_, Message> {
    canvas(pcb).width(Length::Fill).height(Length::Fill).boxed()
}

fn content(pcb: &PcbCanvas) -> Element<'_, Message> {
    BoardContentLayer::new(pcb, MOUNT.dpi).into()
}

fn px(frame: &Frame, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * frame.width + x) * 4) as usize;
    [
        frame.data[i],
        frame.data[i + 1],
        frame.data[i + 2],
        frame.data[i + 3],
    ]
}

fn near(a: [u8; 4], b: [u8; 4]) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= 2)
}

/// #4189: a pad under a group mark keeps its own colour on the board stack;
/// the same wash drawn over the content tints it.
#[test]
fn a_board_group_wash_lies_under_the_board_content() {
    let board = mixed_tht_smd();
    let pcb = fitted(&board);
    let pad = smd_pad(&board);
    let marks = group_on(pad);
    let placed = BoardMarksLayer::new(&pcb, Some(&board), Some(marks.clone())).placed();
    let [ScreenMark::Group { rect, .. }] = placed.as_slice() else {
        panic!("the group is placed around the pad: {placed:?}");
    };
    let centre = rect.center();
    let (x, y) = (centre.x as u32, centre.y as u32);

    let mut gpu = gpu();
    let washes = |marks| BoardMarksLayer::washes(&pcb, Some(&board), marks);
    let bare = BoardMarksLayer::under_content(base(&pcb), washes(None), content(&pcb));
    let bare = render_in(&mut gpu, MOUNT, bare);
    let marked =
        BoardMarksLayer::under_content(base(&pcb), washes(Some(marks.clone())), content(&pcb));
    let marked = render_in(&mut gpu, MOUNT, marked);
    assert!(
        near(px(&marked, x, y), px(&bare, x, y)),
        "the pad under the group is {:?}, its own colour is {:?}",
        px(&marked, x, y),
        px(&bare, x, y)
    );

    let over = stack![base(&pcb), content(&pcb), washes(Some(marks))];
    let over = render_in(&mut gpu, MOUNT, over.boxed());
    assert!(
        !near(px(&over, x, y), px(&bare, x, y)),
        "the case: a wash over the content tints the pad"
    );
}
