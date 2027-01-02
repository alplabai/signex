//! #4355: a keepout zone may say what it keeps out (`keepout_forbids` in
//! its `[[zones]]` table), a board sketch keepout may forbid surface or
//! drilled pads alone, and a placed footprint may own keepouts (a
//! `keepouts` array under `[extras.footprints.<uuid>]`). Each needs
//! the keepout token (`SNXPCB_FORMAT_KEEPOUT_KINDS`), which an older build
//! opens read-only; a board with none keeps its lower token and its bytes.
//! Policy: `docs/FORMAT_VERSIONS.md`.

use uuid::Uuid;

use super::{
    SNXPCB_FORMAT_KEEPOUT_KINDS, SNXPCB_FORMAT_V1, SNXPCB_FORMAT_V1_26, SNXPCB_FORMAT_V1_27,
};
use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{Footprint, PcbBoard, Point, Zone};
use crate::pcb_layer::{CopperLayer, PcbLayer};
use crate::pcb_sketch::PcbKeepout;
use crate::sketch::attr::KeepoutKinds;

fn square() -> Vec<Point> {
    vec![
        Point::new(0.0, 0.0),
        Point::new(2.0, 0.0),
        Point::new(2.0, 2.0),
        Point::new(0.0, 2.0),
    ]
}

fn keepout_zone(forbids: Option<KeepoutKinds>) -> Zone {
    Zone {
        uuid: Uuid::from_u128(0x4355),
        net: 0,
        net_name: String::new(),
        layer: "TopCopper".into(),
        outline: square(),
        holes: Vec::new(),
        priority: 0,
        fill_type: crate::zone_keepout::KEEPOUT_FILL.into(),
        thermal_relief: false,
        thermal_gap: 0.0,
        thermal_width: 0.0,
        clearance: 0.0,
        min_thickness: 0.0,
        min_island_area: 0.0,
        neck_width: 0.0,
        remove_dead_islands: false,
        edge_clearance: None,
        shelved: false,
        unfilled: false,
        corners: Default::default(),
        corner_size: 0.0,
        fill_mode: Default::default(),
        hatch_width: 0.0,
        hatch_gap: 0.0,
        blanket: None,
        keepout_forbids: forbids,
        source_fill: None,
        locked: false,
        unknown: Default::default(),
    }
}

fn vias_only() -> KeepoutKinds {
    KeepoutKinds {
        no_vias: true,
        ..KeepoutKinds::default()
    }
}

fn owned_keepout() -> PcbKeepout {
    PcbKeepout {
        uuid: Uuid::from_u128(0x4356),
        boundary: square(),
        layers: vec![PcbLayer::Copper(CopperLayer::Top)],
        forbids: KeepoutKinds {
            no_smd_pads: true,
            ..KeepoutKinds::default()
        },
    }
}

fn part(keepouts: Vec<PcbKeepout>) -> Footprint {
    Footprint {
        uuid: Uuid::from_u128(0x10),
        reference: "ANT1".into(),
        value: String::new(),
        footprint_id: "ANTENNA".into(),
        position: Point::new(10.0, 5.0),
        rotation: 90.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: Vec::new(),
        graphics: Vec::new(),
        cutouts: Vec::new(),
        keepouts,
        properties: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

fn save(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().expect("write")
}

fn load(text: &str) -> PcbBoard {
    SnxPcb::parse(text).expect("parse").board
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.split('"').nth(1))
        .unwrap_or_default()
}

/// A keepout zone without a set writes no key, keeps its lower token and
/// reads back as all copper; saved again, its bytes are unchanged.
#[test]
fn a_board_without_partial_or_owned_keepouts_keeps_its_token_byte_for_byte() {
    let mut board = empty_board();
    board.zones.push(keepout_zone(None));
    board.footprints.push(part(Vec::new()));
    let text = save(&board);
    assert!(!text.contains("keepout_forbids"), "{text}");
    assert!(!text.contains("keepouts"), "{text}");
    assert_ne!(token_of(&text), SNXPCB_FORMAT_KEEPOUT_KINDS, "{text}");
    let read = load(&text);
    assert_eq!(read.zones[0].keepout_kinds(), KeepoutKinds::ALL_COPPER);
    assert_eq!(save(&read), text);
}

/// A keepout zone with a set of its own writes it, needs the keepout token
/// and reads back the same set.
#[test]
fn a_keepout_zone_with_kinds_round_trips_and_needs_the_keepout_token() {
    let mut board = empty_board();
    board.zones.push(keepout_zone(Some(vias_only())));
    let text = save(&board);
    assert!(text.contains("keepout_forbids"), "{text}");
    assert_eq!(token_of(&text), SNXPCB_FORMAT_KEEPOUT_KINDS, "{text}");
    let read = load(&text);
    assert_eq!(read.zones[0].keepout_forbids, Some(vias_only()));
    assert_eq!(
        read.zones[0].as_keepout().map(|k| k.forbids),
        Some(vias_only())
    );
}

/// A set on a zone that is not a keepout does not need the keepout token.
#[test]
fn a_set_on_a_zone_that_is_not_a_keepout_needs_nothing() {
    let mut zone = keepout_zone(Some(vias_only()));
    zone.fill_type = "solid".into();
    let mut board = empty_board();
    board.zones.push(zone);
    assert_ne!(snxpcb_token(&board), SNXPCB_FORMAT_KEEPOUT_KINDS);
}

/// A footprint's keepouts are written in its extras table, in its frame,
/// need the keepout token and read back as stored; placed, they follow the
/// footprint.
#[test]
fn owned_keepouts_round_trip_under_footprint_extras_and_need_the_keepout_token() {
    let mut board = empty_board();
    board.footprints.push(part(vec![owned_keepout()]));
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_KEEPOUT_KINDS, "{text}");
    assert!(text.contains("no_smd_pads = true"), "{text}");
    let read = load(&text);
    assert_eq!(read.footprints[0].keepouts, vec![owned_keepout()]);
    let placed: Vec<PcbKeepout> = read.footprints[0].placed_keepouts().collect();
    // Turned 90 degrees and moved to (10, 5): local (2, 0) lands at (10, 7).
    assert!((placed[0].boundary[1].x - 10.0).abs() < 1e-9);
    assert!((placed[0].boundary[1].y - 7.0).abs() < 1e-9);
    assert_eq!(
        read.keepout_owner(owned_keepout().uuid).map(|f| f.uuid),
        Some(part(Vec::new()).uuid)
    );
}

/// The two pad kinds are off by default and not written when off; a board
/// sketch keepout that sets one needs the keepout token.
#[test]
fn keepout_kinds_new_bools_default_off_and_round_trip() {
    let all = toml::to_string(&KeepoutKinds::ALL_COPPER).expect("toml");
    assert!(
        !all.contains("no_smd_pads") && !all.contains("no_th_pads"),
        "{all}"
    );
    let back: KeepoutKinds = toml::from_str(&all).expect("read");
    assert_eq!(back, KeepoutKinds::ALL_COPPER);
    let th = KeepoutKinds {
        no_th_pads: true,
        ..KeepoutKinds::default()
    };
    let text = toml::to_string(&th).expect("toml");
    assert_eq!(toml::from_str::<KeepoutKinds>(&text).expect("read"), th);
    assert!(KeepoutKinds::default().is_empty());
    assert!(!th.is_empty());
}

/// A build that knows only 1.27 opens a keepout-token board read-only and
/// refuses its save.
#[test]
fn a_keepout_token_board_opens_read_only_in_a_1_27_reader() {
    let mut board = empty_board();
    board.zones.push(keepout_zone(Some(vias_only())));
    let text = save(&board);
    let older = FormatVersion {
        current: SNXPCB_FORMAT_V1_27,
        // The legend clip (#4426) came after it, so 1.27 is two from the end.
        readable: &SNXPCB_VERSION.readable[..SNXPCB_VERSION.readable.len() - 2],
        ..SNXPCB_VERSION
    };
    let token = token_of(&text);
    assert!(older.read(Some(token)).is_ok());
    assert!(older.is_newer_minor(token));
    assert!(older.refuse_save(SNXPCB_FORMAT_KEEPOUT_KINDS).is_err());
    assert_eq!(
        SNXPCB_VERSION.current,
        super::SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES
    );
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_KEEPOUT_KINDS));
    assert_eq!(token_of(&save(&empty_board())), SNXPCB_FORMAT_V1);
}

/// The keepout token outranks a pour's own edge clearance (1.26): a board
/// with both writes the keepout token, and dropping only the keepout's set
/// gives back 1.26.
#[test]
fn the_keepout_token_outranks_a_pours_edge_clearance() {
    let mut pour = keepout_zone(None);
    pour.uuid = Uuid::from_u128(0x4380);
    pour.fill_type = crate::zone_pour::POUR_FILL.into();
    pour.edge_clearance = Some(1.0);
    let mut board = empty_board();
    board.zones.push(keepout_zone(Some(vias_only())));
    board.zones.push(pour);
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_KEEPOUT_KINDS, "{text}");
    let mut read = load(&text);
    let id = |n: u128| Uuid::from_u128(n);
    let of = |read: &PcbBoard, n| read.zones.iter().position(|z| z.uuid == id(n)).unwrap();
    let (keepout, pour) = (of(&read, 0x4355), of(&read, 0x4380));
    assert_eq!(read.zones[pour].edge_clearance, Some(1.0));
    read.zones[keepout].keepout_forbids = None;
    assert_eq!(token_of(&save(&read)), SNXPCB_FORMAT_V1_26);
}

/// The legend clip (#4426) outranks the keepout token: a board with both
/// writes the legend clip token, and turning only the clip off gives back
/// the keepout token.
#[test]
fn the_legend_clip_outranks_the_keepout_token() {
    let mut board = empty_board();
    board.zones.push(keepout_zone(Some(vias_only())));
    board.options.legend_clip.clip = true;
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_LEGEND_CLIP, "{text}");
    let mut read = load(&text);
    read.options.legend_clip.clip = false;
    assert_eq!(token_of(&save(&read)), SNXPCB_FORMAT_KEEPOUT_KINDS);
}
