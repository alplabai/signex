//! What a run says beside its findings (#3675): the notes on its written
//! rules and the items it could not check, as catalog messages whose values
//! (a rule, a class, a net, a value in mm, an error) are arguments. The
//! caller renders them with its own `I18n`: Run DRC's Messages lines,
//! `check_drc`'s warnings and `signex-batch` say the same words. The en-US
//! text is `signex-i18n`'s `locales/en-US/drc_notes.ftl`.

use pcb_geom::DrawnCopperFault;
use signex_i18n_ids::{Translatable, ids};

/// A severity entry no rule has, as `severity <id> = <severity>`.
pub fn unrecognised_entry(entry: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_UNRECOGNISED_ENTRY).arg("entry", entry)
}

/// A rule text with a syntax error: none of its rules applied.
pub fn rule_text_not_applied() -> Translatable {
    Translatable::new(ids::DRC_NOTE_TEXT_NOT_APPLIED)
}

/// Written rules not applied. The count is text, not a locale number, so
/// it reads as the run always wrote it (no digit grouping).
pub fn rules_not_applied(count: usize) -> Translatable {
    Translatable::new(ids::DRC_NOTE_RULES_NOT_APPLIED).arg("count", count.to_string())
}

/// The board sets no clearance, so `value_mm` applied: everywhere, or
/// only where no written rule does when `beside_written`.
pub fn default_clearance(value_mm: f64, beside_written: bool) -> Translatable {
    let id = if beside_written {
        ids::DRC_NOTE_DEFAULT_CLEARANCE_WRITTEN
    } else {
        ids::DRC_NOTE_DEFAULT_CLEARANCE
    };
    Translatable::new(id).arg("value", value_mm.to_string())
}

/// A keepout whose boundary did not convert, and why.
pub fn keepout_not_checked(keepout: &str, error: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_KEEPOUT_NOT_CHECKED)
        .arg("keepout", keepout)
        .arg("error", error)
}

/// A keepout that forbids no kind, as a file can hold it: nothing was
/// checked against it (#4355).
pub fn keepout_keeps_nothing(keepout: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_KEEPOUT_KEEPS_NOTHING).arg("keepout", keepout)
}

/// An item (`track <id>`, `pad <footprint>/<pad>`, ...) that did not
/// convert, and why.
pub fn item_not_checked(item: &str, error: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_ITEM_NOT_CHECKED)
        .arg("item", item)
        .arg("error", error)
}

/// The board-edge clearance check skipped: an outline point did not
/// convert, and why (#3764).
pub fn edge_not_checked(error: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_EDGE_NOT_CHECKED).arg("error", error)
}

/// The same, as the tail of Run DRC's summary line (#3764).
pub fn summary_edge_not_checked() -> Translatable {
    Translatable::new(ids::DRC_NOTE_SUMMARY_EDGE_NOT_CHECKED)
}

/// A pour whose fill could not be computed, so its copper was not checked
/// (#4013); `reason` is [`pcb_geom::Unfilled::as_str`].
pub fn pour_not_filled(pour: &str, reason: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_POUR_NOT_FILLED)
        .arg("pour", pour)
        .arg("reason", reason)
}

/// Member `net` of length group `group` whose via barrels could not be
/// measured (#4381 review): its length was not checked.
pub fn length_not_measured(group: &str, net: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_LENGTH_NOT_MEASURED)
        .arg("group", group)
        .arg("net", net)
}

/// The tail of Run DRC's summary line naming the `count` length-group
/// members whose length was not measured (#4381 review).
pub fn summary_lengths_not_measured(count: usize) -> Translatable {
    Translatable::new(ids::DRC_NOTE_SUMMARY_LENGTHS_NOT_MEASURED).arg("count", count)
}

/// A pad whose shape cannot be built, so its copper was not checked
/// (#4288); `pad` is the pad as `unbuildable_pad_item` names it.
pub fn pad_not_checked(pad: Translatable) -> Translatable {
    Translatable::new(ids::DRC_NOTE_PAD_UNBUILDABLE).arg("pad", pad)
}

/// A mask or paste opening that cannot be built (#4335), which the
/// fabrication outputs refuse; `opening` is the opening as
/// `unbuildable_opening_item` names it.
pub fn opening_not_built(opening: Translatable) -> Translatable {
    Translatable::new(ids::DRC_NOTE_OPENING_UNBUILDABLE).arg("opening", opening)
}

/// `count` TrueType board strings whose glyphs were not worked out
/// (#4383). The count is text, no digit grouping.
pub fn strings_not_checked(count: usize) -> Translatable {
    Translatable::new(ids::DRC_NOTE_STRINGS_NOT_CHECKED).arg("count", count.to_string())
}

/// The board string `id` on the solder mask layer `layer` (#4408): the
/// mask checks do not read strings, so it was not checked.
pub fn mask_string_not_checked(id: &str, layer: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_MASK_STRING_NOT_CHECKED)
        .arg("id", id)
        .arg("layer", layer)
}

/// The footprint `designator` still has the stock land `land` as it was
/// drawn, mirrored, before 0.0.2 (#4244).
pub fn stale_stock_land(designator: &str, land: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_STALE_STOCK_LAND)
        .arg("designator", designator)
        .arg("land", land)
}

/// The pour `pour` still holds the fill its source file stored, not
/// poured here (#4540).
pub fn source_fill(pour: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_SOURCE_FILL).arg("pour", pour)
}

/// A footprint's copper drawing (#2912) left out of the check: its place
/// `index` among the footprint's drawings (text, no digit grouping), the
/// footprint's `designator`, the drawing's `id` and why. A geometry error
/// is its own text, as [`item_not_checked`]'s error is.
pub fn drawing_not_checked(
    index: u32,
    designator: &str,
    id: &str,
    fault: DrawnCopperFault,
) -> Translatable {
    let (fault, why) = match fault {
        DrawnCopperFault::UnknownKind => ("unknown-kind", String::new()),
        DrawnCopperFault::MissingPoints => ("missing-points", String::new()),
        DrawnCopperFault::Geometry(error) => ("other", error.to_string()),
    };
    Translatable::new(ids::DRC_NOTE_DRAWING_NOT_CHECKED)
        .arg("index", index.to_string())
        .arg("designator", designator)
        .arg("id", id)
        .arg("fault", fault)
        .arg("why", why)
}

/// A declared library (by its path) the run does not read the parts' 3D
/// models from, and why.
pub fn library_skipped(library: &str, why: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_LIBRARY_SKIPPED)
        .arg("library", library)
        .arg("why", why)
}

/// A written rule scoped to a net class that does not exist.
pub fn no_class(rule: &str, class: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_NO_CLASS)
        .arg("rule", rule)
        .arg("class", class)
}

/// A written rule scoped to a net class with no net on the board.
pub fn class_without_nets(rule: &str, class: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_CLASS_WITHOUT_NETS)
        .arg("rule", rule)
        .arg("class", class)
}

/// A written rule scoped to a net the board does not have.
pub fn no_such_net(rule: &str, net: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_NO_SUCH_NET)
        .arg("rule", rule)
        .arg("net", net)
}

/// A written rule whose net pattern matches no net of the board.
pub fn no_matching_net(rule: &str, glob: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_NO_MATCHING_NET)
        .arg("rule", rule)
        .arg("glob", glob)
}

/// A class-pair rule whose classes both exist, one without nets here.
pub fn class_pair_without_nets(rule: &str, first: &str, second: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_CLASS_PAIR_WITHOUT_NETS)
        .arg("rule", rule)
        .arg("first", first)
        .arg("second", second)
}

/// A written rule that lowers a net class's clearance from `from` to `to`
/// (mm, as text).
pub fn lowers_class(rule: &str, class: &str, from: &str, to: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_LOWERS_CLASS)
        .arg("rule", rule)
        .arg("class", class)
        .arg("from", from)
        .arg("to", to)
}

/// [`lowers_class`] where the board setup's clearance, larger than the
/// class's, is what is lowered.
pub fn lowers_setup(rule: &str, class: &str, from: &str, to: &str) -> Translatable {
    Translatable::new(ids::DRC_NOTE_LOWERS_SETUP)
        .arg("rule", rule)
        .arg("class", class)
        .arg("from", from)
        .arg("to", to)
}

/// A written rule asking `value_mm` of `limit` (its answer name,
/// `min_clearance`), past the fab floor rule `floor`'s `floor_mm`.
pub fn below_fab_floor(
    rule: &str,
    limit: &str,
    value_mm: f64,
    floor: &str,
    floor_mm: f64,
) -> Translatable {
    Translatable::new(ids::DRC_NOTE_BELOW_FAB_FLOOR)
        .arg("rule", rule)
        .arg("limit", limit)
        .arg("value", value_mm.to_string())
        .arg("floor", floor)
        .arg("floor_value", floor_mm.to_string())
}
