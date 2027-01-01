//! #4469: a via with no tenting settings is covered on both sides, so an
//! existing filled, plugged or capped via changes IPC-4761 type in the drill
//! file, the drill table, IPC-2581 and ODB++ (the maintainer's decision of
//! 2026-12-31, "Accept all"). A side stored as tented stays tented, so a
//! via tented on one side becomes covered on both. Each transition is
//! pinned here; a via with no settings and no protection writes these
//! files as before, byte for byte.

use signex_types::pcb::{PcbBoard, ViaAttributes};
use signex_types::pcb_via_protection::{Ipc4761, PlugSide, ViaFill, ViaProtection};

use super::fixture::fixture_board;
use super::{FabExtras, file, generated};

/// One via's settings as a board stores them: fill, plug side and the
/// sides stored as tented (`true` cells); the rest stores nothing.
struct Stored {
    fill: ViaFill,
    plug_from: PlugSide,
    tented_top: bool,
}

impl Stored {
    /// What a build before #4469 read: a side with no cell open.
    fn before(&self) -> ViaProtection {
        ViaProtection {
            fill: self.fill,
            plug_from: self.plug_from,
            tented_top: self.tented_top,
            ..ViaProtection::default()
        }
    }

    /// What this build reads: a side with no cell covered.
    fn now(&self) -> ViaAttributes {
        ViaAttributes {
            fill: self.fill,
            plug_from: self.plug_from,
            ..ViaAttributes::default()
        }
    }
}

fn stored(fill: ViaFill, plug_from: PlugSide, tented_top: bool) -> Stored {
    Stored {
        fill,
        plug_from,
        tented_top,
    }
}

/// The fixture board with its one via holding `attributes`.
fn board_with(attributes: ViaAttributes) -> PcbBoard {
    let mut board = fixture_board();
    board.vias[0].attributes = attributes;
    board
}

/// The fab files that name a via's IPC-4761 type, each class written
/// where it is: the drill file's X2 word, the drill table's column, the
/// IPC-2581 set and the ODB++ option index.
fn assert_written_as(board: &PcbBoard, code: &str, x2: &str, odb_index: usize) {
    let set = generated(board);
    let pth = file(&set, "fab-pth.drl").expect("plated through file");
    let word = format!("; #@! TA.AperFunction,ViaDrill,{x2}\nT");
    assert!(pth.contains(&word), "{code}: {pth}");
    let table = file(&set, "fab-drill-table.csv").expect("drill table");
    assert!(table.contains(&format!(",0.300,1,0,{code}\n")), "{table}");
    let xml = file(&set, "fab-ipc2581.xml").expect("the IPC-2581 file");
    let attribute =
        format!(r#"<NonstandardAttribute name="IPC-4761" value="{code}" type="STRING"/>"#);
    assert!(xml.contains(&attribute), "{code}: {xml}");
    let job = super::odb::job(board, &FabExtras::of_board(board), "fab");
    let drill = &job["steps/pcb/layers/drill_pth/features"];
    assert!(
        drill.contains(&format!(";0={odb_index}\n")),
        "{code}: {drill}"
    );
}

/// V becomes VI-b: a filled via with no tenting is covered on both sides.
#[test]
fn a_filled_via_with_no_tenting_is_vi_b() {
    let via = stored(ViaFill::Resin, PlugSide::Top, false);
    assert_eq!(via.before().class(), Ipc4761::V);
    assert_eq!(
        ViaProtection::of_attributes(&via.now()).class(),
        Ipc4761::VIB
    );
    assert_written_as(&board_with(via.now()), "VI-b", "VI", 9);
}

/// VI-a becomes VI-b: the side with no cell is covered too. The X2 word
/// (`VI`) stays; the drill table, IPC-2581 and ODB++ name VI-b.
#[test]
fn a_filled_via_tented_on_top_is_vi_b() {
    let via = stored(ViaFill::Resin, PlugSide::Top, true);
    assert_eq!(via.before().class(), Ipc4761::VIA);
    assert_eq!(
        ViaProtection::of_attributes(&via.now()).class(),
        Ipc4761::VIB
    );
    assert_written_as(&board_with(via.now()), "VI-b", "VI", 9);
}

/// III-a and III-b become IV-b: a plugged via with no tenting is covered
/// on both sides.
#[test]
fn a_plugged_via_with_no_tenting_is_iv_b() {
    for (plug_from, before) in [
        (PlugSide::Top, Ipc4761::IIIA),
        (PlugSide::Both, Ipc4761::IIIB),
    ] {
        let via = stored(ViaFill::Plugged, plug_from, false);
        assert_eq!(via.before().class(), before);
        assert_eq!(
            ViaProtection::of_attributes(&via.now()).class(),
            Ipc4761::IVB
        );
        assert_written_as(&board_with(via.now()), "IV-b", "IVb", 6);
    }
}

/// IV-a becomes IV-b: the drill file's X2 word goes from `IVa` to `IVb`.
#[test]
fn a_plugged_via_tented_on_top_is_iv_b() {
    let via = stored(ViaFill::Plugged, PlugSide::Top, true);
    assert_eq!(via.before().class(), Ipc4761::IVA);
    assert_eq!(
        ViaProtection::of_attributes(&via.now()).class(),
        Ipc4761::IVB
    );
    assert_written_as(&board_with(via.now()), "IV-b", "IVb", 6);
}

/// A plug from the bottom with only the top tented was Custom, which no
/// file names; covered on both sides it is IV-b, and is written so.
#[test]
fn a_bottom_plug_tented_on_top_is_iv_b_and_now_written() {
    let via = stored(ViaFill::Plugged, PlugSide::Bottom, true);
    assert_eq!(via.before().class(), Ipc4761::Custom);
    let before = generated(&board_with(ViaProtection::applied_to(
        &via.before(),
        ViaAttributes::default(),
    )));
    let pth = file(&before, "fab-pth.drl").expect("plated through file");
    assert!(!pth.contains("ViaDrill"), "Custom names no type: {pth}");
    assert_eq!(
        ViaProtection::of_attributes(&via.now()).class(),
        Ipc4761::IVB
    );
    assert_written_as(&board_with(via.now()), "IV-b", "IVb", 6);
}

/// I-a becomes I-b. Tenting alone writes no IPC-4761 type (#2576), so
/// these files do not change.
#[test]
fn a_via_tented_on_top_only_is_i_b_and_writes_no_type() {
    let via = stored(ViaFill::None, PlugSide::Top, true);
    assert_eq!(via.before().class(), Ipc4761::IA);
    assert_eq!(
        ViaProtection::of_attributes(&via.now()).class(),
        Ipc4761::IB
    );
    let set = generated(&board_with(via.now()));
    let pth = file(&set, "fab-pth.drl").expect("plated through file");
    assert!(!pth.contains("ViaDrill"), "{pth}");
}

/// A capped via (VII) is VII whatever its tenting.
#[test]
fn a_capped_via_stays_vii() {
    let mut now = ViaAttributes {
        fill: ViaFill::Conductive,
        capped: true,
        ..ViaAttributes::default()
    };
    assert_eq!(ViaProtection::of_attributes(&now).class(), Ipc4761::VII);
    now.top.tented = false;
    now.bottom.tented = false;
    assert_eq!(ViaProtection::of_attributes(&now).class(), Ipc4761::VII);
}

/// A via with no settings and no protection writes the drill file, the
/// drill table, IPC-2581 and ODB++ byte for byte as every build before
/// #4469 did: no IPC-4761 type and no via mask opening. That output is the
/// one of a via open on both sides whose own expansion shrinks each opening
/// to nothing, which neither file reads beyond its openings. The fixture's
/// golden files pin the copper, mask and drill images the same way.
#[test]
fn a_via_with_no_settings_writes_the_hole_files_as_before() {
    let covered = board_with(ViaAttributes::default());
    let mut no_opening = ViaAttributes::default();
    for side in [&mut no_opening.top, &mut no_opening.bottom] {
        side.tented = false;
        side.expansion = signex_types::pcb::MaskExpansion::Manual { mm: -0.3 };
    }
    let before = board_with(no_opening);
    let (covered_set, before_set) = (generated(&covered), generated(&before));
    for name in ["fab-pth.drl", "fab-drill-table.csv", "fab-ipc2581.xml"] {
        let now = file(&covered_set, name).expect("the covered board's file");
        let then = file(&before_set, name).expect("the board with no opening");
        assert_eq!(now, then, "{name}");
        assert!(
            !now.contains("IPC-4761") && !now.contains("ViaDrill"),
            "{name}"
        );
    }
    let odb = |b: &PcbBoard| super::odb::job(b, &FabExtras::of_board(b), "fab");
    let (now, then) = (odb(&covered), odb(&before));
    assert!(!now.contains_key("misc/userattr"));
    assert_eq!(now, then, "every ODB++ file");
}
