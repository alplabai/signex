//! The board's net names by number, looked up once per export rather than
//! by a scan of `board.nets` per item.

use std::collections::HashMap;

use signex_types::pcb::{Pad, PcbBoard};

/// A name of every board net but net 0 (no net); see the constructors for
/// which entry of a repeated number is read.
pub(crate) struct NetNames(HashMap<u32, String>);

impl NetNames {
    /// The first non-empty name of each number (the test netlist).
    pub(crate) fn of(board: &PcbBoard) -> Self {
        let mut names = HashMap::new();
        for net in &board.nets {
            if net.number != 0 && !net.name.is_empty() {
                names.entry(net.number).or_insert_with(|| net.name.clone());
            }
        }
        Self(names)
    }

    /// The first entry of each number, so an unnamed first entry leaves the
    /// number on no named net (the copper images).
    pub(crate) fn first_entry(board: &PcbBoard) -> Self {
        let mut names = HashMap::new();
        for net in board.nets.iter().filter(|net| net.number != 0) {
            names.entry(net.number).or_insert_with(|| net.name.clone());
        }
        Self(names)
    }

    /// The name of net `number`, `None` for net 0 or an unnamed net.
    pub(crate) fn get(&self, number: u32) -> Option<String> {
        self.0.get(&number).filter(|name| !name.is_empty()).cloned()
    }

    /// A pad's net: the name it carries, else the board's name for its
    /// number.
    pub(crate) fn pad_net(&self, pad: &Pad) -> Option<String> {
        let net = pad.net.as_ref()?;
        if net.name.is_empty() {
            self.get(net.number)
        } else {
            Some(net.name.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use signex_types::pcb::{NetDef, PadNet, PadShape, PadType, Point};

    use super::NetNames;
    use crate::fab::tests::fixture::{empty_board, pad};

    fn names() -> NetNames {
        let mut board = empty_board();
        let net = |number, name: &str| NetDef {
            number,
            name: name.into(),
        };
        board.nets = vec![net(0, "ZERO"), net(1, ""), net(1, "GND"), net(2, "VCC")];
        NetNames::of(&board)
    }

    #[test]
    fn a_number_takes_its_first_non_empty_name_and_net_zero_has_none() {
        let names = names();
        assert_eq!(names.get(1).as_deref(), Some("GND"));
        assert_eq!(names.get(2).as_deref(), Some("VCC"));
        assert_eq!(names.get(0), None);
        assert_eq!(names.get(9), None);
    }

    #[test]
    fn a_pad_net_prefers_its_own_name_then_the_board_name() {
        let names = names();
        let size = Point { x: 1.0, y: 1.0 };
        let mut p = pad(
            "1",
            PadType::Smd,
            PadShape::Rect,
            Point { x: 0.0, y: 0.0 },
            size,
            &[],
        );
        assert_eq!(names.pad_net(&p), None);
        p.net = Some(PadNet {
            number: 2,
            name: String::new(),
        });
        assert_eq!(names.pad_net(&p).as_deref(), Some("VCC"));
        p.net = Some(PadNet {
            number: 2,
            name: "OWN".into(),
        });
        assert_eq!(names.pad_net(&p).as_deref(), Some("OWN"));
    }

    /// A board that lists net 2 first with no name, then as VCC.
    fn first_entry_unnamed() -> signex_types::pcb::PcbBoard {
        let mut board = crate::fab::tests::fixture::fixture_board();
        let net = |number, name: &str| NetDef {
            number,
            name: name.into(),
        };
        board.nets = vec![net(1, "GND"), net(2, ""), net(2, "VCC")];
        board
    }

    /// The copper images read a net's first entry: an unnamed first entry
    /// leaves the track and the via on no named net, as before #3758.
    #[test]
    fn copper_images_take_the_first_entry_of_a_net_number() {
        use crate::fab::FabExtras;
        use crate::fab::collect;
        use crate::fab::layers::{CopperStack, FabLayer};
        use crate::fab::marks::{Function, Mark};
        use crate::fab::notes::Tally;
        use signex_types::pcb_layer::CopperLayer;

        let board = first_entry_unnamed();
        let extras = FabExtras::default();
        let stack = CopperStack::of(&board, collect::used_copper(&board, &extras).into_iter());
        let mut tally = Tally::default();
        let images = collect::collect(&board, &extras, &stack, &mut tally);
        let images = &images;
        let marks =
            move |layer: CopperLayer| images.get(&FabLayer::Copper(layer)).into_iter().flatten();
        let tracks: Vec<_> = marks(CopperLayer::Top)
            .filter_map(|mark| match mark {
                Mark::Stroke {
                    function: Function::Conductor,
                    attributes,
                    ..
                } => Some(attributes.net.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(tracks, vec![None]);
        let bottom_flashes: Vec<_> = marks(CopperLayer::Bottom)
            .filter_map(|mark| match mark {
                Mark::Flash { attributes, .. } => Some(attributes.net.clone()),
                _ => None,
            })
            .collect();
        assert!(bottom_flashes.contains(&None), "{bottom_flashes:?}");
        assert!(!bottom_flashes.contains(&Some("VCC".into())));
    }

    /// The test netlist keeps reading a net's first non-empty name.
    #[test]
    fn the_test_netlist_takes_the_first_named_entry_of_a_net_number() {
        use crate::fab::FabExtras;
        use crate::fab::collect;
        use crate::fab::layers::CopperStack;

        let board = first_entry_unnamed();
        let extras = FabExtras::default();
        let stack = CopperStack::of(&board, collect::used_copper(&board, &extras).into_iter());
        let mut skipped = 0;
        let ipc = crate::fab::ipc356::write_ipc356(&board, &stack, "b", None, &mut skipped);
        let via = ipc
            .lines()
            .find(|line| line.starts_with("317") && line.contains("VIA"))
            .unwrap();
        assert!(via.contains("VCC"), "{via}");
    }
}
