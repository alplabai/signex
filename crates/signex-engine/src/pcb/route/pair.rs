//! Differential pairs (#2389): which net routes with which, the coupled
//! width and gap they keep, and matching their lengths. A pair is found by
//! name (`USB_P` / `USB_N`, `CLK+` / `CLK-`), else by a net class with a
//! differential-pair gap that holds exactly two of the board's nets. The
//! pair is routed as a two-member bus (`super::bus`).

use std::cell::{Cell, OnceCell};
use std::collections::HashMap;

use pcb_geom::net_routed_length_mm;
use signex_types::net_class::{NetClass, first_matching_class};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::super::command::BoardCommand;
use super::tune::{Meander, TuneRefusal, tune_nets};

/// The name endings that mark the two nets of a pair: positive, negative.
const SUFFIXES: [(&str, &str); 3] = [("_P", "_N"), ("_p", "_n"), ("+", "-")];

/// The two nets of a differential pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairNets {
    pub positive: u32,
    pub negative: u32,
}

impl PairNets {
    pub fn nets(self) -> [u32; 2] {
        [self.positive, self.negative]
    }
}

/// The pair `net` belongs to on `board`: by its name's ending first, else
/// by its net class, when that class sets a differential-pair gap and
/// holds exactly two of the board's nets (the one first by name is the
/// positive). `None` for a net in no pair.
pub fn diff_pair_of(board: &PcbBoard, classes: &[NetClass], net: u32) -> Option<PairNets> {
    let name = &board
        .nets
        .iter()
        .find(|n| n.number == net && net != 0)?
        .name;
    let number_of = |wanted: &str| {
        board
            .nets
            .iter()
            .find(|n| n.name == wanted && n.number != 0 && n.number != net)
            .map(|n| n.number)
    };
    pair_by_name(name, net, number_of).or_else(|| {
        let class = pair_class(classes, name)?;
        let mut members: Vec<(&str, u32)> = board
            .nets
            .iter()
            .filter(|n| n.number != 0)
            .filter(|n| {
                first_matching_class(classes, &n.name).is_some_and(|c| c.name == class.name)
            })
            .map(|n| (n.name.as_str(), n.number))
            .collect();
        members.sort_unstable();
        pair_of_members(&members)
    })
}

/// The board's nets indexed once, so asking the pair of every net is
/// linear in the nets; [`PairIndex::pair_of`] answers as [`diff_pair_of`].
pub struct PairIndex<'b> {
    board: &'b PcbBoard,
    classes: &'b [NetClass],
    /// Each net's name: the first the board lists for its number.
    names: HashMap<u32, &'b str>,
    /// The nets of each name, in board order.
    numbers: HashMap<&'b str, Vec<u32>>,
    /// The nets of each class by name, sorted; built on the first class
    /// lookup, so a board paired by name alone never classifies its nets.
    members: OnceCell<HashMap<&'b str, Vec<(&'b str, u32)>>>,
    /// The passes made over the board's nets, see [`Self::board_scans`].
    scans: Cell<usize>,
}

impl<'b> PairIndex<'b> {
    pub fn new(board: &'b PcbBoard, classes: &'b [NetClass]) -> Self {
        let mut names = HashMap::new();
        let mut numbers: HashMap<&str, Vec<u32>> = HashMap::new();
        for n in board.nets.iter().filter(|n| n.number != 0) {
            names.entry(n.number).or_insert(n.name.as_str());
            numbers.entry(n.name.as_str()).or_default().push(n.number);
        }
        Self {
            board,
            classes,
            names,
            numbers,
            members: OnceCell::new(),
            scans: Cell::new(1),
        }
    }

    /// How many passes over the board's nets the index has made: one to
    /// build, one more on the first class lookup, none per net asked.
    pub fn board_scans(&self) -> usize {
        self.scans.get()
    }

    /// The pair `net` belongs to, as [`diff_pair_of`] finds it.
    pub fn pair_of(&self, net: u32) -> Option<PairNets> {
        let name = *self.names.get(&net)?;
        let number_of = |wanted: &str| {
            self.numbers
                .get(wanted)?
                .iter()
                .copied()
                .find(|&n| n != net)
        };
        pair_by_name(name, net, number_of).or_else(|| {
            let class = pair_class(self.classes, name)?;
            pair_of_members(self.members().get(class.name.as_str())?)
        })
    }

    fn members(&self) -> &HashMap<&'b str, Vec<(&'b str, u32)>> {
        self.members.get_or_init(|| {
            self.scans.set(self.scans.get() + 1);
            let mut by_class: HashMap<&str, Vec<(&str, u32)>> = HashMap::new();
            for n in self.board.nets.iter().filter(|n| n.number != 0) {
                if let Some(class) = first_matching_class(self.classes, &n.name) {
                    by_class
                        .entry(class.name.as_str())
                        .or_default()
                        .push((n.name.as_str(), n.number));
                }
            }
            for members in by_class.values_mut() {
                members.sort_unstable();
            }
            by_class
        })
    }
}

/// The pair `net` (called `name`) makes by its name's ending, with the
/// other net `number_of` finds by name.
fn pair_by_name(name: &str, net: u32, number_of: impl Fn(&str) -> Option<u32>) -> Option<PairNets> {
    for (positive, negative) in SUFFIXES {
        if let Some(stem) = name.strip_suffix(positive)
            && let Some(other) = number_of(&format!("{stem}{negative}"))
        {
            return Some(PairNets {
                positive: net,
                negative: other,
            });
        }
        if let Some(stem) = name.strip_suffix(negative)
            && let Some(other) = number_of(&format!("{stem}{positive}"))
        {
            return Some(PairNets {
                positive: other,
                negative: net,
            });
        }
    }
    None
}

/// The class of `name` when it sets a differential-pair gap.
fn pair_class<'c>(classes: &'c [NetClass], name: &str) -> Option<&'c NetClass> {
    first_matching_class(classes, name).filter(|c| c.diff_pair_gap > 0.0)
}

/// A pair when a class holds exactly two nets, sorted by name.
fn pair_of_members(members: &[(&str, u32)]) -> Option<PairNets> {
    match members {
        [(_, positive), (_, negative)] => Some(PairNets {
            positive: *positive,
            negative: *negative,
        }),
        _ => None,
    }
}

/// What two pair nets share, without a trailing `_`: `USB_D` for `USB_DP`
/// and `USB_DM`; both names when they share nothing. The one name the PCB
/// panel, the Track panel and the length report give a pair.
pub fn pair_name(positive: &str, negative: &str) -> String {
    let shared: String = positive
        .chars()
        .zip(negative.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a)
        .collect();
    let stem = shared.trim_end_matches(['_', '-', '+', '.']);
    if stem.is_empty() {
        format!("{positive} / {negative}")
    } else {
        stem.to_owned()
    }
}

/// The width and gap a pair keeps: its class's differential-pair values
/// where set (above zero), else `width_mm` and `gap_mm`; never a gap below
/// `min_gap_mm`, the clearance the rules ask between the two nets.
pub fn pair_width_gap(
    class: Option<&NetClass>,
    width_mm: f64,
    gap_mm: f64,
    min_gap_mm: f64,
) -> (f64, f64) {
    let set = |value: f64| (value.is_finite() && value > 0.0).then_some(value);
    let width = class
        .and_then(|c| set(c.diff_pair_width))
        .unwrap_or(width_mm);
    let gap = class.and_then(|c| set(c.diff_pair_gap)).unwrap_or(gap_mm);
    (width, gap.max(min_gap_mm))
}

/// What matching a pair's lengths did: the net that was lengthened and the
/// length it now has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PairTuned {
    pub net: u32,
    pub length_mm: f64,
}

/// Lengthen the shorter net of `pair` to the longer one's routed length
/// with accordions (`super::tune_nets`), as one set of commands.
pub fn tune_pair(
    board: &PcbBoard,
    pair: PairNets,
    meander: &Meander,
    ids: impl FnMut() -> Uuid,
) -> Result<(Vec<BoardCommand>, PairTuned), TuneRefusal> {
    let length = |net| net_routed_length_mm(board, net).ok_or(TuneRefusal::Unrepresentable);
    let (positive, negative) = (length(pair.positive)?, length(pair.negative)?);
    let (short, target) = if positive < negative {
        (pair.positive, negative)
    } else {
        (pair.negative, positive)
    };
    let commands = tune_nets(board, &[short], target, meander, ids)?.commands;
    Ok((
        commands,
        PairTuned {
            net: short,
            length_mm: target,
        },
    ))
}
