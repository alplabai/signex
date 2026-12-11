//! `.NET` text netlist emitter — a one-way export for downstream
//! PCB tools.
//!
//! The format is plain text. Each component is a `[ ... ]` block and each net
//! is a `( ... )` block, one field per line, CRLF line endings:
//!
//! ```text
//! [
//! R1
//! R_0603
//! 10k
//!
//!
//!
//! ]
//! (
//! GND
//! R1-1
//! U2-3
//! )
//! ```
//!
//! Connectivity is never re-derived here: nets and terminals are read straight
//! off the authoritative [`Netlist`] (ADR-0002 D7), in its stable id/terminal
//! order. Only the designator → footprint/value join walks the sheet symbols,
//! and it walks `ExportContext::netlist_sheets` — every sheet the netlist was
//! derived from, hierarchical children included — not the printed pages, so a
//! terminal in a net block always has its component block.

use std::collections::{BTreeSet, HashMap, HashSet};

use signex_types::net::Netlist;
use signex_types::schematic::{PartKey, Symbol, group_into_parts, normalized_lib_id};

use super::NetlistError;
use crate::ExportContext;

/// Line terminator the format expects.
const EOL: &str = "\r\n";

/// Blank padding lines closing a component block (the format reserves them for
/// per-component fields Signex does not populate).
const COMPONENT_PADDING_LINES: usize = 3;

/// One `[ ... ]` block's payload.
struct Component {
    designator: String,
    footprint: String,
    comment: String,
}

/// Emit the `.NET` text for `netlist`, joining footprint/value from the
/// symbols in `ctx.netlist_sheets`. The output is always a clean, valid `.NET`
/// file: the format has no comment syntax, so an incomplete export is not
/// marked in the file — the caller reports it to the user instead.
pub(super) fn emit(ctx: &ExportContext, netlist: &Netlist) -> Result<Vec<u8>, NetlistError> {
    check_designators(ctx)?;
    let mut out = String::new();
    for component in collect_components(ctx) {
        push_component(&mut out, &component);
    }
    let unplaced = unplaced_references(ctx);
    for net in &netlist.nets {
        push_line(&mut out, "(");
        let name = field(&net.name);
        if name.is_empty() {
            push_line(&mut out, &format!("NET{}", net.id.0));
        } else {
            push_line(&mut out, &name);
        }
        for t in net
            .terminals
            .iter()
            .filter(|t| !is_unplaced(&unplaced, &t.reference))
        {
            push_line(
                &mut out,
                &format!("{}-{}", field(&t.reference), field(&t.pin)),
            );
        }
        push_line(&mut out, ")");
    }
    Ok(out.into_bytes())
}

/// Refuse a project whose designators cannot name one part each. The block
/// structure keys terminals on the designator alone, so an unannotated `R?` or
/// two parts sharing `R1` would silently merge into one component and wire
/// pins of different parts together. These are the conditions the annotate and
/// "Annotate Schematics..." and "Reset Duplicate Schematic Designators..."
/// menu commands act on; a multi-unit part (one designator, distinct units,
/// one library symbol) is not a duplicate. A real part with a blank designator
/// is refused too: it has no name to key its terminals on.
fn check_designators(ctx: &ExportContext) -> Result<(), NetlistError> {
    let mut unannotated = BTreeSet::new();
    let mut blank = 0;
    let mut annotated: Vec<(&Symbol, String)> = Vec::new();
    for (sym, designator) in placed_symbols(ctx) {
        if is_skipped_symbol(sym) {
            continue;
        }
        if designator.is_empty() {
            blank += 1;
        } else if designator.ends_with('?') {
            unannotated.insert(designator);
        } else {
            annotated.push((sym, designator));
        }
    }
    if blank > 0 {
        return Err(NetlistError::BlankDesignators(blank));
    }
    if !unannotated.is_empty() {
        return Err(NetlistError::UnannotatedDesignators(join(&unannotated)));
    }
    // Part membership is the rule annotation, ERC and the BOM share (#824):
    // a designator is a duplicate when it names more than one part. Each
    // placement contributes the designator it resolves to, so two placements
    // of one sheet file only collide when they resolve to the same one.
    let mut parts_per_designator: HashMap<&str, usize> = HashMap::new();
    let keys = annotated.iter().map(|(sym, designator)| PartKey {
        reference: designator.as_str(),
        lib_id: normalized_lib_id(&sym.lib_id),
        unit: sym.unit,
    });
    for part in group_into_parts(keys) {
        *parts_per_designator
            .entry(annotated[part[0]].1.as_str())
            .or_default() += 1;
    }
    let duplicates: BTreeSet<String> = parts_per_designator
        .into_iter()
        .filter(|&(_, parts)| parts > 1)
        .map(|(designator, _)| designator.to_string())
        .collect();
    if !duplicates.is_empty() {
        return Err(NetlistError::DuplicateDesignators(join(&duplicates)));
    }
    Ok(())
}

fn join(set: &BTreeSet<String>) -> String {
    set.iter().cloned().collect::<Vec<_>>().join(", ")
}

/// Every symbol the netlist was derived from, once per placement of its sheet,
/// with the designator it takes there (already cleaned to one line). Placements
/// come from `ctx.netlist_placements`; when the caller supplied none, each of
/// `ctx.netlist_sheets` counts once as a root page.
fn placed_symbols(ctx: &ExportContext) -> Vec<(&Symbol, String)> {
    ctx.sheet_placements()
        .into_iter()
        .flat_map(|(sheet, path)| {
            sheet
                .symbols
                .iter()
                .map(move |sym| (sym, field(sym.designator_in(&path))))
        })
        .collect()
}

/// Components in placement order then symbol order, one per designator (a
/// multi-unit part shares its designator across units), taking footprint and
/// value from the first unit that has them. Power symbols are skipped with the
/// same predicate as the BOM.
fn collect_components(ctx: &ExportContext) -> Vec<Component> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut components: Vec<Component> = Vec::new();
    for (sheet, path) in ctx.sheet_placements() {
        // The comment is the value as shown: an `=` value evaluated (#1986).
        let metadata = ctx.metadata.for_schematic(sheet);
        let special = crate::field_value::sheet_context(&metadata);
        let scope = crate::ValueScope::of_sheet(&sheet.symbols, Some(&special));
        for sym in &sheet.symbols {
            if is_skipped_symbol(sym) {
                continue;
            }
            let designator = field(sym.designator_in(&path));
            let footprint = field(&sym.footprint);
            let comment = field(&crate::shown_value(&scope, sym).text);
            // Another unit of a part already listed: it only fills what the
            // earlier units left empty (first non-empty wins, as in the BOM).
            if let Some(&index) = seen.get(&designator) {
                let component: &mut Component = &mut components[index];
                fill_if_empty(&mut component.footprint, footprint);
                fill_if_empty(&mut component.comment, comment);
                continue;
            }
            seen.insert(designator.clone(), components.len());
            components.push(Component {
                designator,
                footprint,
                comment,
            });
        }
    }
    components
}

fn fill_if_empty(slot: &mut String, candidate: String) {
    if slot.is_empty() {
        *slot = candidate;
    }
}

/// True for a symbol that gets no component block and whose terminals stay
/// out of the nets: a power symbol (same predicate as the BOM) or one that is
/// not on the board. A real part with no designator is not skipped — it is
/// refused by [`check_designators`].
fn is_skipped_symbol(sym: &Symbol) -> bool {
    sym.reference.starts_with("#PWR") || sym.is_power || !sym.on_board
}

/// Designators of the skipped symbols. The netlist still carries their
/// terminals (a GND port is a pin on the GND net), but naming one in a net
/// block would point at a component the file never declares.
fn unplaced_references(ctx: &ExportContext) -> HashSet<String> {
    let symbols = placed_symbols(ctx);
    // A designator that also names a real board part stays in the nets.
    let placed: HashSet<&str> = symbols
        .iter()
        .filter(|(sym, _)| !is_skipped_symbol(sym))
        .map(|(_, designator)| designator.as_str())
        .collect();
    symbols
        .iter()
        .filter(|(sym, _)| is_skipped_symbol(sym))
        .map(|(_, designator)| designator.as_str())
        .filter(|designator| !placed.contains(designator))
        .map(str::to_string)
        .collect()
}

fn is_unplaced(unplaced: &HashSet<String>, reference: &str) -> bool {
    let reference = field(reference);
    reference.is_empty() || reference.starts_with("#PWR") || unplaced.contains(&reference)
}

fn push_component(out: &mut String, c: &Component) {
    push_line(out, "[");
    push_line(out, &c.designator);
    push_line(out, &c.footprint);
    push_line(out, &c.comment);
    for _ in 0..COMPONENT_PADDING_LINES {
        push_line(out, "");
    }
    push_line(out, "]");
}

fn push_line(out: &mut String, line: &str) {
    out.push_str(line);
    out.push_str(EOL);
}

/// A field is one line: line breaks and other control characters would split
/// it and corrupt the block structure, so they become spaces; ends are trimmed.
/// A field that is nothing but a block delimiter (`[`, `]`, `(`, `)`) would
/// open or close a block early, so it gets a `_` prefix.
fn field(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = cleaned.trim();
    if matches!(trimmed, "[" | "]" | "(" | ")") {
        return format!("_{trimmed}");
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Exporter, NetlistExporter, NetlistFormat, NetlistOptions, SheetSnapshot};
    use signex_types::net::{Net, NetId, Terminal};
    use signex_types::schematic::{SchematicSheet, Symbol};
    use uuid::Uuid;

    fn sheet(symbols: Vec<Symbol>) -> SheetSnapshot {
        SheetSnapshot {
            path: "a.snxsch".into(),
            schematic: SchematicSheet {
                symbols,
                ..Default::default()
            },
            sheet_name: "a".into(),
            sheet_number: 1,
            sheet_count: 1,
            placement: Default::default(),
        }
    }

    fn symbol(reference: &str, value: &str, footprint: &str, is_power: bool) -> Symbol {
        Symbol {
            lib_id: "Device:X".to_string(),
            reference: reference.to_string(),
            value: value.to_string(),
            footprint: footprint.to_string(),
            is_power,
            ..Default::default()
        }
    }

    fn net(id: u32, name: &str, terminals: &[(&str, &str)]) -> Net {
        Net {
            id: NetId(id),
            name: name.to_string(),
            class: None,
            wires: Vec::new(),
            junctions: Vec::new(),
            terminals: terminals
                .iter()
                .map(|(r, p)| Terminal {
                    symbol: Uuid::nil(),
                    reference: r.to_string(),
                    pin: p.to_string(),
                    occurrence: Default::default(),
                })
                .collect(),
        }
    }

    fn ctx(symbols: Vec<Symbol>, nets: Vec<Net>) -> ExportContext {
        let snapshot = sheet(symbols);
        ExportContext {
            netlist_sheets: vec![snapshot.schematic.clone()],
            current_sheet: None,
            sheets: vec![snapshot],
            metadata: Default::default(),
            netlist: Some(Netlist { nets }),
            netlist_placements: Vec::new(),
        }
    }

    fn add_sheet(c: &mut ExportContext, symbols: Vec<Symbol>) {
        let snapshot = sheet(symbols);
        c.netlist_sheets.push(snapshot.schematic.clone());
        c.sheets.push(snapshot);
    }

    #[test]
    fn a_child_only_in_netlist_sheets_still_gets_its_component_block() {
        let mut c = ctx(vec![symbol("R1", "10k", "", false)], vec![]);
        c.netlist_sheets
            .push(sheet(vec![symbol("R_CHILD", "1k", "R_0402", false)]).schematic);
        c.netlist = Some(Netlist {
            nets: vec![net(1, "N", &[("R1", "1"), ("R_CHILD", "1")])],
        });
        let text = net_text(&c, None);
        assert!(text.contains("[\r\nR_CHILD\r\nR_0402\r\n1k\r\n"), "{text}");
    }

    #[test]
    fn a_duplicate_inside_a_child_sheet_is_refused() {
        let mut c = ctx(vec![symbol("R1", "10k", "", false)], vec![]);
        c.netlist_sheets
            .push(sheet(vec![symbol("R1", "10k", "", false)]).schematic);
        assert!(matches!(
            export_err(&c),
            NetlistError::DuplicateDesignators(_)
        ));
    }

    #[test]
    fn a_power_symbol_in_a_child_sheet_stays_out_of_net_blocks() {
        let mut c = ctx(vec![symbol("R1", "10k", "", false)], vec![]);
        c.netlist_sheets
            .push(sheet(vec![symbol("GND1", "GND", "", true)]).schematic);
        c.netlist = Some(Netlist {
            nets: vec![net(1, "GND", &[("GND1", "1"), ("R1", "1")])],
        });
        let text = net_text(&c, None);
        assert!(!text.contains("GND1"), "{text}");
    }

    fn net_text(ctx: &ExportContext, note: Option<Vec<String>>) -> String {
        let opts = NetlistOptions {
            format: NetlistFormat::NetText,
            incomplete_note: note,
        };
        let out = NetlistExporter.export(ctx, &opts).expect("netlist present");
        String::from_utf8(out.bytes).unwrap()
    }

    fn fixture() -> ExportContext {
        ctx(
            vec![
                symbol("R1", "10k", "R_0603", false),
                symbol("U2", "MCU", "QFN-32", false),
                symbol("C1", "100n", "C_0402", false),
                symbol("#PWR01", "GND", "", true),
            ],
            vec![
                net(1, "GND", &[("C1", "2"), ("R1", "1"), ("U2", "3")]),
                net(2, "VCC", &[("C1", "1"), ("U2", "1")]),
            ],
        )
    }

    #[test]
    fn two_nets_three_components_match_the_golden_bytes() {
        let expected = [
            "[", "R1", "R_0603", "10k", "", "", "", "]", //
            "[", "U2", "QFN-32", "MCU", "", "", "", "]", //
            "[", "C1", "C_0402", "100n", "", "", "", "]", //
            "(", "GND", "C1-2", "R1-1", "U2-3", ")", //
            "(", "VCC", "C1-1", "U2-1", ")",
        ]
        .iter()
        .map(|l| format!("{l}\r\n"))
        .collect::<String>();
        assert_eq!(net_text(&fixture(), None), expected);
    }

    #[test]
    fn power_port_and_unreferenced_terminals_never_dangle() {
        let c = ctx(
            vec![
                symbol("R1", "10k", "R_0603", false),
                symbol("#PWR01", "GND", "", true),
                symbol("", "GND", "", true),
            ],
            vec![net(1, "GND", &[("#PWR01", "1"), ("R1", "1"), ("", "4")])],
        );
        let text = net_text(&c, None);
        assert!(text.ends_with("(\r\nGND\r\nR1-1\r\n)\r\n"), "{text}");
        assert!(!text.contains("#PWR01") && !text.contains("-4"), "{text}");
    }

    #[test]
    fn a_real_part_with_a_blank_designator_is_refused() {
        let c = ctx(
            vec![
                symbol("R1", "10k", "R_0603", false),
                symbol("", "X", "", false),
                symbol(" ", "Y", "", false),
            ],
            vec![net(1, "N", &[("R1", "1"), ("", "4")])],
        );
        assert!(matches!(export_err(&c), NetlistError::BlankDesignators(2)));
    }

    #[test]
    fn a_part_not_on_the_board_gets_no_block_and_no_terminals() {
        let off_board = Symbol {
            on_board: false,
            ..symbol("TP1", "TP", "", false)
        };
        let c = ctx(
            vec![symbol("R1", "10k", "R_0603", false), off_board],
            vec![net(1, "N", &[("R1", "1"), ("TP1", "1")])],
        );
        let text = net_text(&c, None);
        assert!(!text.contains("TP1"), "{text}");
        assert!(text.ends_with("(\r\nN\r\nR1-1\r\n)\r\n"), "{text}");
        assert_eq!(text.matches("[\r\n").count(), 1, "{text}");
    }

    #[test]
    fn an_off_board_part_sharing_a_designator_does_not_drop_the_real_one() {
        let off_board = Symbol {
            on_board: false,
            ..symbol("R1", "10k", "", false)
        };
        let c = ctx(
            vec![symbol("R1", "10k", "R_0603", false), off_board],
            vec![net(1, "N", &[("R1", "1")])],
        );
        assert!(net_text(&c, None).contains("R1-1"));
    }

    #[test]
    fn a_net_with_no_terminals_is_still_a_block() {
        let c = ctx(vec![], vec![net(7, "FLOATING", &[])]);
        assert_eq!(net_text(&c, None), "(\r\nFLOATING\r\n)\r\n");
    }

    #[test]
    fn an_empty_footprint_leaves_its_line_blank() {
        let c = ctx(vec![symbol("R1", "10k", "", false)], vec![]);
        assert_eq!(
            net_text(&c, None),
            "[\r\nR1\r\n\r\n10k\r\n\r\n\r\n\r\n]\r\n"
        );
    }

    #[test]
    fn line_breaks_in_fields_cannot_split_a_block() {
        let c = ctx(
            vec![symbol("R1", "10k\r\n)", "R\n0603", false)],
            vec![net(1, "A\nB", &[("R1", "1")]), net(2, "", &[("R1", "2")])],
        );
        assert_eq!(
            net_text(&c, None),
            "[\r\nR1\r\nR 0603\r\n10k  )\r\n\r\n\r\n\r\n]\r\n\
             (\r\nA B\r\nR1-1\r\n)\r\n(\r\nNET2\r\nR1-2\r\n)\r\n"
        );
    }

    #[test]
    fn multi_unit_designators_emit_one_component_block() {
        let c = ctx(
            vec![
                symbol("U1", "OPAMP", "SOIC-8", false),
                Symbol {
                    unit: 2,
                    ..symbol("U1", "OPAMP", "SOIC-8", false)
                },
            ],
            vec![],
        );
        assert_eq!(net_text(&c, None).matches("[\r\n").count(), 1);
    }

    /// A footprint or value typed on a later unit only still reaches the
    /// component block: the first non-empty one across units wins, as in the
    /// BOM.
    #[test]
    fn a_footprint_only_on_unit_two_reaches_the_component_block() {
        let c = ctx(
            vec![
                symbol("U1", "", "", false),
                Symbol {
                    unit: 2,
                    ..symbol("U1", "OPAMP", "SOIC-8", false)
                },
                Symbol {
                    unit: 3,
                    ..symbol("U1", "OTHER", "DIP-8", false)
                },
            ],
            vec![],
        );
        assert_eq!(
            net_text(&c, None),
            "[\r\nU1\r\nSOIC-8\r\nOPAMP\r\n\r\n\r\n\r\n]\r\n"
        );
    }

    /// #824: part membership follows the shared rule, so a unit whose library
    /// id differs only by stray whitespace is still a unit of the same part,
    /// and units split across sheets are one component.
    #[test]
    fn units_grouped_by_the_shared_part_rule_emit_one_block() {
        let mut c = ctx(
            vec![
                symbol("U1", "OPAMP", "SOIC-8", false),
                Symbol {
                    unit: 2,
                    lib_id: " Device:X ".to_string(),
                    ..symbol("U1", "OPAMP", "SOIC-8", false)
                },
            ],
            vec![],
        );
        add_sheet(
            &mut c,
            vec![Symbol {
                unit: 3,
                ..symbol("U1", "OPAMP", "SOIC-8", false)
            }],
        );
        assert_eq!(net_text(&c, None).matches("[\r\n").count(), 1);
    }

    /// The same unit placed twice under one designator is a second part,
    /// even alongside other units, and is still refused.
    #[test]
    fn a_repeated_unit_is_a_duplicate_designator() {
        let unit = |n| Symbol {
            unit: n,
            ..symbol("U1", "OPAMP", "SOIC-8", false)
        };
        let c = ctx(vec![unit(1), unit(2), unit(1)], vec![]);
        assert!(matches!(
            export_err(&c),
            NetlistError::DuplicateDesignators(ref d) if d == "U1"
        ));
    }

    fn export_err(c: &ExportContext) -> NetlistError {
        let opts = NetlistOptions {
            format: NetlistFormat::NetText,
            incomplete_note: None,
        };
        NetlistExporter.export(c, &opts).expect_err("must refuse")
    }

    #[test]
    fn two_parts_sharing_a_designator_are_refused() {
        let c = ctx(
            vec![
                symbol("R1", "10k", "R_0603", false),
                symbol("R1", "22k", "R_0603", false),
            ],
            vec![net(1, "A", &[("R1", "1")])],
        );
        assert!(matches!(
            export_err(&c),
            NetlistError::DuplicateDesignators(ref d) if d == "R1"
        ));
    }

    #[test]
    fn a_designator_repeated_across_sheets_is_refused() {
        let mut c = ctx(vec![symbol("R1", "10k", "", false)], vec![]);
        add_sheet(&mut c, vec![symbol("R1", "10k", "", false)]);
        assert!(matches!(
            export_err(&c),
            NetlistError::DuplicateDesignators(_)
        ));
    }

    #[test]
    fn an_unannotated_designator_is_refused() {
        let c = ctx(
            vec![
                symbol("R?", "10k", "", false),
                symbol("R?", "1k", "", false),
            ],
            vec![],
        );
        assert!(matches!(
            export_err(&c),
            NetlistError::UnannotatedDesignators(ref d) if d == "R?"
        ));
    }

    #[test]
    fn a_value_that_is_only_a_delimiter_cannot_close_a_block() {
        let c = ctx(
            vec![symbol("R1", "]", ")", false)],
            vec![net(1, ")", &[("R1", "1")])],
        );
        assert_eq!(
            net_text(&c, None),
            "[\r\nR1\r\n_)\r\n_]\r\n\r\n\r\n\r\n]\r\n(\r\n_)\r\nR1-1\r\n)\r\n"
        );
    }

    #[test]
    fn a_multi_sheet_project_lists_every_net_and_terminal_once() {
        let mut c = ctx(
            vec![
                symbol("R1", "10k", "R_0603", false),
                symbol("#PWR01", "GND", "", true),
            ],
            vec![
                net(
                    1,
                    "GND",
                    &[("#PWR01", "1"), ("R1", "2"), ("C1", "2"), ("U1", "3")],
                ),
                net(2, "SIG", &[("R1", "1"), ("U1", "1")]),
            ],
        );
        add_sheet(
            &mut c,
            vec![
                symbol("C1", "100n", "C_0402", false),
                symbol("U1", "MCU", "QFN-32", false),
                symbol("#PWR02", "GND", "", true),
            ],
        );
        let text = net_text(&c, None);
        let lines: Vec<&str> = text.split("\r\n").collect();
        let count = |l: &str| lines.iter().filter(|x| **x == l).count();
        for name in ["GND", "SIG"] {
            assert_eq!(count(name), 1, "{text}");
        }
        for terminal in ["R1-2", "C1-2", "U1-3", "R1-1", "U1-1"] {
            assert_eq!(count(terminal), 1, "{terminal}\n{text}");
        }
        assert_eq!(text.matches("[\r\n").count(), 3, "{text}");
        assert_eq!(text.matches("(\r\n").count(), 2, "{text}");
        assert!(!text.contains("#PWR"), "{text}");
    }

    #[test]
    fn export_twice_is_byte_identical() {
        let c = fixture();
        assert_eq!(net_text(&c, None), net_text(&c, None));
    }

    #[test]
    fn an_incomplete_note_never_puts_a_comment_in_the_file() {
        let note = Some(vec!["page 'b.snxsch' omitted".to_string()]);
        let text = net_text(&fixture(), note);
        assert_eq!(text, net_text(&fixture(), None), "the file is unchanged");
        assert!(text.starts_with("[\r\n"), "{text}");
        assert!(
            !text.contains("INCOMPLETE") && !text.contains('#'),
            "{text}"
        );
    }
}
