//! The board's net names by number, looked up once per export rather than
//! by a scan of `board.nets` per item.

use std::collections::HashMap;

use signex_types::pcb::{Pad, PcbBoard};

/// The first non-empty name of every board net but net 0 (no net).
pub(crate) struct NetNames(HashMap<u32, String>);

impl NetNames {
    pub(crate) fn of(board: &PcbBoard) -> Self {
        let mut names = HashMap::new();
        for net in &board.nets {
            if net.number != 0 && !net.name.is_empty() {
                names.entry(net.number).or_insert_with(|| net.name.clone());
            }
        }
        Self(names)
    }

    /// The name of net `number`, `None` for net 0 or an unnamed net.
    pub(crate) fn get(&self, number: u32) -> Option<String> {
        self.0.get(&number).cloned()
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
}
