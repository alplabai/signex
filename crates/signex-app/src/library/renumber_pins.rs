//! The symbol pin names the Renumber Pads tool shows beside a pad number
//! (#3286). A `.snxfpt` carries no symbol, so they are read, when the tool
//! starts, off library state that is already loaded: the row the footprint
//! editor was opened from, else the one row that binds the footprint, else
//! nothing and a note. A symbol that is not loaded is read off the UI
//! thread by the Component Preview's own resolver ([`SharedResolver`], behind
//! the library's write order); nothing is read from disk in `update`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use signex_library::{BODY_ALTERNATE, ComponentRow, PinPadOverride, PrimitiveRef, RowId, Symbol};
use uuid::Uuid;

use super::access::LibraryAsker;
use super::editor::footprint::{PinNames, PinsNote};
use super::resolve::{ResolvedKind, report_read_failure};
use super::shared_resolver::{OneShotCell, SharedResolver};
use super::state::{EditorAddress, LibraryState};
use crate::app::{FootprintDocument, Message};

/// A library row that binds the footprint, and the pin map of that binding.
struct Binding<'a> {
    address: EditorAddress,
    symbol: Option<PrimitiveRef>,
    overrides: &'a [PinPadOverride],
}

/// What [`resolve`] found: the pins, or a symbol that has to be read first.
pub(crate) enum Resolution {
    Ready(PinNames),
    Read(SymbolRead),
}

/// A symbol to read for the pins of `address`'s binding.
pub(crate) struct SymbolRead {
    address: EditorAddress,
    symbol: PrimitiveRef,
    overrides: Vec<PinPadOverride>,
}

/// Fill the running Renumber Pads session of `editor` with the pin names. A
/// symbol that is not loaded is read by the returned task; the column stays
/// empty until its `RenumberSymbolRead` message lands.
pub(crate) fn fill_session(
    editor: &mut FootprintDocument,
    library: &mut LibraryState,
    asker: &LibraryAsker<'_>,
) -> iced::Task<Message> {
    let resolution = resolve(library, &editor.path, editor.primitive().uuid);
    let Some(session) = editor.gui.state.renumber.as_mut() else {
        return iced::Task::none();
    };
    match resolution {
        Resolution::Ready(pins) => {
            session.set_pin_names(pins);
            iced::Task::none()
        }
        Resolution::Read(read) => {
            session.set_pin_names(PinNames::default());
            session.pins_reading = Some((read.address.clone(), read.symbol));
            read_task(library, asker, editor.path.clone(), read)
        }
    }
}

/// Read the symbol off the UI thread, as a Component Preview tab does.
fn read_task(
    library: &mut LibraryState,
    asker: &LibraryAsker<'_>,
    path: PathBuf,
    read: SymbolRead,
) -> iced::Task<Message> {
    let resolver = library.shared_resolver(asker);
    let turn = library.writes.read_turn(&read.address.library_path);
    let SymbolRead {
        address,
        symbol,
        overrides,
    } = read;
    let asked = address.clone();
    iced::Task::perform(
        async move {
            let pins = crate::io_ports::worker::run_job(move || {
                turn.wait();
                read_pins(&resolver, &symbol, &overrides)
            })
            .await
            .ok();
            OneShotCell::new(pins)
        },
        move |readout| {
            Message::Library(super::LibraryMessage::RenumberSymbolRead {
                path: path.clone(),
                address: asked.clone(),
                symbol,
                readout,
            })
        },
    )
}

/// The pins of a symbol read through `resolver`; safe on any thread.
fn read_pins(
    resolver: &SharedResolver,
    symbol: &PrimitiveRef,
    overrides: &[PinPadOverride],
) -> PinNames {
    let read = report_read_failure(
        resolver.resolve_symbol(symbol),
        ResolvedKind::Symbol,
        symbol,
        "renumber pads pin names",
    );
    match read {
        Some(symbol) => PinNames {
            by_pad: pins_by_pad(&symbol, overrides),
            note: None,
        },
        None => PinNames::failed(),
    }
}

/// The pin of each pad of the footprint `footprint`, opened at `path`, or the
/// symbol read that would give them.
pub(crate) fn resolve(library: &LibraryState, path: &Path, footprint: Uuid) -> Resolution {
    let bindings = bindings_of(library, footprint);
    let from_row = library
        .footprint_origins
        .get(path)
        .and_then(|from| bindings.iter().find(|b| b.address == *from));
    let chosen = from_row.or(match bindings.as_slice() {
        [only] => Some(only),
        _ => None,
    });
    let Some(binding) = chosen else {
        let note = match bindings.len() {
            0 => PinsNote::NoPart,
            n => PinsNote::Ambiguous(n),
        };
        return Resolution::Ready(PinNames {
            by_pad: BTreeMap::new(),
            note: Some(note),
        });
    };
    let loaded = library
        .editors
        .get(&binding.address)
        .and_then(|gui| gui.symbol.as_ref());
    if let Some(symbol) = loaded {
        return Resolution::Ready(PinNames {
            by_pad: pins_by_pad(symbol, binding.overrides),
            note: None,
        });
    }
    match binding.symbol {
        Some(symbol) => Resolution::Read(SymbolRead {
            address: binding.address.clone(),
            symbol,
            overrides: binding.overrides.to_vec(),
        }),
        None => Resolution::Ready(PinNames::failed()),
    }
}

/// Every loaded row that uses the footprint, as its default or an alternate.
fn bindings_of(library: &LibraryState, footprint: Uuid) -> Vec<Binding<'_>> {
    let mut found = Vec::new();
    for lib in &library.open_libraries {
        for (table, rows) in &lib.tables {
            for row in rows {
                if let Some(overrides) = overrides_for(row, footprint) {
                    found.push(Binding {
                        address: EditorAddress::new(
                            lib.root.clone(),
                            table.clone(),
                            RowId::from_uuid(row.row_id),
                        ),
                        symbol: (!row.is_symbol_unbound()).then_some(row.symbol_ref),
                        overrides,
                    });
                }
            }
        }
    }
    found
}

/// The pin map of the row's binding of `footprint`: the row's own map for
/// its default footprint, the binding's map for an alternate.
fn overrides_for(row: &ComponentRow, footprint: Uuid) -> Option<&[PinPadOverride]> {
    if row.footprint_ref.is_some_and(|r| r.uuid == footprint) {
        return Some(&row.pin_map_overrides);
    }
    row.alternate_footprints
        .iter()
        .find(|binding| binding.footprint.uuid == footprint)
        .map(|binding| binding.pin_map_overrides.as_slice())
}

/// Pin name by pad number: a pin lands on its override pad, else on the pad
/// of its own number; a pin listing several pads (`1,10`, #4424) lands on
/// each. Pins sharing a pad are listed together.
fn pins_by_pad(symbol: &Symbol, overrides: &[PinPadOverride]) -> BTreeMap<String, String> {
    let mut by_pad: BTreeMap<String, String> = BTreeMap::new();
    // The alternate body redraws the same pins.
    let pins =
        (symbol.pins.iter()).filter(|p| p.body_style != BODY_ALTERNATE && !p.name.is_empty());
    for (pin, (_, pad, _)) in pins.flat_map(|pin| {
        PinPadOverride::pads_for_pin(overrides, &pin.number).map(move |at| (pin, at))
    }) {
        let names = by_pad.entry(pad.to_string()).or_default();
        if names.is_empty() {
            names.push_str(&pin.name);
        } else if !names.split(", ").any(|n| n == pin.name) {
            names.push_str(", ");
            names.push_str(&pin.name);
        }
    }
    by_pad
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use signex_library::{FootprintBinding, PrimitiveRef, SymbolPin};

    use super::*;
    use crate::library::state::{ComponentPreviewState, OpenLibrary};

    const LIB: Uuid = Uuid::from_u128(0x11);
    const FOOTPRINT: Uuid = Uuid::from_u128(0x77);
    const SYMBOL: Uuid = Uuid::from_u128(0x55);
    const ROW_A: Uuid = Uuid::from_u128(0xa);
    const ROW_B: Uuid = Uuid::from_u128(0xb);

    /// A resolution that needs no read.
    fn pin_names(state: &LibraryState, path: &Path, footprint: Uuid) -> PinNames {
        match resolve(state, path, footprint) {
            Resolution::Ready(pins) => pins,
            Resolution::Read(_) => panic!("a read was asked for"),
        }
    }

    fn row(row_id: Uuid, overrides: Vec<PinPadOverride>) -> ComponentRow {
        let mut row = crate::library::component_preview::test_row();
        row.row_id = row_id;
        row.symbol_ref = PrimitiveRef::new(LIB, SYMBOL);
        row.footprint_ref = Some(PrimitiveRef::new(LIB, FOOTPRINT));
        row.pin_map_overrides = overrides;
        row
    }

    fn library(rows: Vec<ComponentRow>) -> OpenLibrary {
        OpenLibrary {
            root: PathBuf::from("parts.snxlib"),
            display_name: "parts".into(),
            library_id: LIB,
            tables: HashMap::from([("ICs".to_string(), rows)]),
            cached_components: Vec::new(),
            cached_symbols: Vec::new(),
            cached_footprints: Vec::new(),
            cached_sims: Vec::new(),
            cached_classes: Vec::new(),
            observed_stamp: None,
            dangling: Default::default(),
            own_edit_stamp: None,
            display: Default::default(),
            pricing: Default::default(),
            alternate_supply: Default::default(),
            provenance: Default::default(),
        }
    }

    fn address(row_id: Uuid) -> EditorAddress {
        EditorAddress::new(
            PathBuf::from("parts.snxlib"),
            "ICs".into(),
            RowId::from_uuid(row_id),
        )
    }

    /// Row `row_id` with its symbol (pins 1 SDA, 2 SCL, 3 VDD, 4 GND)
    /// loaded in an editor.
    fn load_symbol(state: &mut LibraryState, row_id: Uuid, row: &ComponentRow) {
        let mut editor = ComponentPreviewState::from_row(row.clone());
        let mut symbol = Symbol::empty("U");
        symbol.pins = [("1", "SDA"), ("2", "SCL"), ("3", "VDD"), ("4", "GND")]
            .into_iter()
            .map(|(number, name)| SymbolPin::new(number, name))
            .collect();
        editor.gui.symbol = Some(symbol);
        // The draft goes to a core map this library-only test does not keep;
        // `resolve` reads the loaded symbol from the view.
        crate::library::state::open_row_editor(
            &mut crate::library::state::RowDrafts::new(),
            &mut state.editors,
            address(row_id),
            editor,
        );
    }

    fn state_with(rows: Vec<ComponentRow>) -> LibraryState {
        let mut state = LibraryState::default();
        state.open_libraries.push(library(rows));
        state
    }

    #[test]
    fn the_row_the_editor_was_opened_from_names_the_pins() {
        let a = row(ROW_A, Vec::new());
        let b = row(ROW_B, vec![PinPadOverride::new("1", "5")]);
        let mut state = state_with(vec![a.clone(), b.clone()]);
        load_symbol(&mut state, ROW_A, &a);
        load_symbol(&mut state, ROW_B, &b);
        let path = PathBuf::from("fp.snxfpt");
        state.footprint_origins.insert(path.clone(), address(ROW_B));
        let pins = pin_names(&state, &path, FOOTPRINT);
        assert_eq!(pins.note, None);
        // Row B maps pin 1 to pad 5; pin 2 keeps pad 2.
        assert_eq!(pins.by_pad.get("5").map(String::as_str), Some("SDA"));
        assert_eq!(pins.by_pad.get("2").map(String::as_str), Some("SCL"));
        assert_eq!(pins.by_pad.get("1"), None);
    }

    /// #4424: pin `1,10` names pads 1 and 10, through an override too.
    #[test]
    fn a_pin_listing_several_pads_names_each_pad() {
        let mut symbol = Symbol::empty("U");
        symbol.pins = vec![SymbolPin::new("1,10", "GND"), SymbolPin::new("2", "VIN")];
        let by_pad = pins_by_pad(&symbol, &[PinPadOverride::new("10", "T")]);
        assert_eq!(by_pad.get("1").map(String::as_str), Some("GND"));
        assert_eq!(by_pad.get("T").map(String::as_str), Some("GND"));
        assert_eq!(by_pad.get("1,10"), None);
        assert_eq!(by_pad.get("2").map(String::as_str), Some("VIN"));
    }

    #[test]
    fn a_single_binding_names_the_pins_without_an_origin() {
        let a = row(ROW_A, Vec::new());
        let mut state = state_with(vec![a.clone()]);
        load_symbol(&mut state, ROW_A, &a);
        let pins = pin_names(&state, Path::new("fp.snxfpt"), FOOTPRINT);
        assert_eq!(pins.note, None);
        assert_eq!(pins.by_pad.get("1").map(String::as_str), Some("SDA"));
    }

    #[test]
    fn two_bindings_without_an_origin_name_the_ambiguity() {
        let a = row(ROW_A, Vec::new());
        let b = row(ROW_B, Vec::new());
        let mut state = state_with(vec![a.clone(), b.clone()]);
        load_symbol(&mut state, ROW_A, &a);
        load_symbol(&mut state, ROW_B, &b);
        let pins = pin_names(&state, Path::new("fp.snxfpt"), FOOTPRINT);
        assert!(pins.by_pad.is_empty());
        assert_eq!(pins.note, Some(PinsNote::Ambiguous(2)));
    }

    #[test]
    fn an_origin_that_no_longer_binds_the_footprint_is_ignored() {
        let a = row(ROW_A, Vec::new());
        let mut other = row(ROW_B, Vec::new());
        other.footprint_ref = Some(PrimitiveRef::new(LIB, Uuid::from_u128(0x78)));
        let mut state = state_with(vec![a.clone(), other]);
        load_symbol(&mut state, ROW_A, &a);
        let path = PathBuf::from("fp.snxfpt");
        state.footprint_origins.insert(path.clone(), address(ROW_B));
        let pins = pin_names(&state, &path, FOOTPRINT);
        assert_eq!(pins.by_pad.get("1").map(String::as_str), Some("SDA"));
    }

    #[test]
    fn an_alternate_footprint_uses_its_own_pin_map() {
        let mut a = row(ROW_A, vec![PinPadOverride::new("1", "9")]);
        a.footprint_ref = Some(PrimitiveRef::new(LIB, Uuid::from_u128(0x78)));
        let mut binding = FootprintBinding::new(PrimitiveRef::new(LIB, FOOTPRINT));
        binding.pin_map_overrides = vec![PinPadOverride::new("2", "6")];
        a.alternate_footprints = vec![binding];
        let mut state = state_with(vec![a.clone()]);
        load_symbol(&mut state, ROW_A, &a);
        let pins = pin_names(&state, Path::new("fp.snxfpt"), FOOTPRINT);
        assert_eq!(pins.by_pad.get("6").map(String::as_str), Some("SCL"));
        assert_eq!(pins.by_pad.get("1").map(String::as_str), Some("SDA"));
    }

    #[test]
    fn a_binding_whose_symbol_is_not_loaded_asks_for_a_read() {
        let state = state_with(vec![row(ROW_A, Vec::new())]);
        match resolve(&state, Path::new("fp.snxfpt"), FOOTPRINT) {
            Resolution::Read(read) => {
                assert_eq!(read.address, address(ROW_A));
                assert_eq!(read.symbol, PrimitiveRef::new(LIB, SYMBOL));
            }
            Resolution::Ready(_) => panic!("the symbol is not loaded"),
        }
        let none = pin_names(&state, Path::new("fp.snxfpt"), Uuid::from_u128(0x99));
        assert_eq!(none.note, Some(PinsNote::NoPart));
    }

    #[test]
    fn a_row_without_a_symbol_has_no_pins_to_read() {
        let mut a = row(ROW_A, Vec::new());
        a.symbol_ref = PrimitiveRef::new(Uuid::nil(), Uuid::nil());
        let state = state_with(vec![a]);
        let pins = pin_names(&state, Path::new("fp.snxfpt"), FOOTPRINT);
        assert_eq!(pins.note, Some(PinsNote::ReadFailed));
    }

    /// Start the tool on `path` and keep the read's task.
    fn start_tool(app: &mut crate::app::Signex, path: &Path) -> iced::Task<crate::app::Message> {
        use crate::library::editor::footprint::{RenumberMsg, apply_footprint_primitive_edit};
        use crate::library::messages::FootprintEditorMsg;
        let editor = app.document_state.footprint_editors.get_mut(path).unwrap();
        apply_footprint_primitive_edit(editor, FootprintEditorMsg::Renumber(RenumberMsg::Started));
        crate::test_adapter::library::as_person(|person| {
            fill_session(editor, &mut app.library, person)
        })
    }

    fn session<'a>(
        app: &'a crate::app::Signex,
        path: &Path,
    ) -> &'a crate::library::editor::footprint::RenumberSession {
        app.document_state.footprint_editors[path]
            .gui
            .state
            .renumber
            .as_deref()
            .expect("the tool runs")
    }

    fn land(app: &mut crate::app::Signex, path: &Path, row_id: Uuid, pins: Option<PinNames>) {
        let _ = app.update(crate::app::Message::Library(
            crate::library::messages::LibraryMessage::RenumberSymbolRead {
                path: path.to_path_buf(),
                address: address(row_id),
                symbol: PrimitiveRef::new(LIB, SYMBOL),
                readout: OneShotCell::new(pins),
            },
        ));
    }

    fn vdd_pins() -> PinNames {
        PinNames {
            by_pad: BTreeMap::from([("3".to_string(), "VDD".to_string())]),
            note: None,
        }
    }

    #[test]
    fn starting_with_an_unloaded_symbol_reads_it_and_leaves_the_column_empty() {
        let path = PathBuf::from("fp.snxfpt");
        let mut app = app_with(vec![row(ROW_A, Vec::new())], &[], &path);
        let task = start_tool(&mut app, &path);
        assert!(
            iced_runtime::task::into_stream(task).is_some(),
            "a read is started"
        );
        let session = session(&app, &path);
        assert!(session.pin_names.is_empty());
        assert_eq!(session.pins_note, None);
        assert_eq!(
            session.pins_reading,
            Some((address(ROW_A), PrimitiveRef::new(LIB, SYMBOL)))
        );
    }

    #[test]
    fn the_landing_read_fills_the_column() {
        let path = PathBuf::from("fp.snxfpt");
        let mut app = app_with(vec![row(ROW_A, Vec::new())], &[], &path);
        let _ = start_tool(&mut app, &path);
        land(&mut app, &path, ROW_A, Some(vdd_pins()));
        let session = session(&app, &path);
        assert_eq!(session.pin_names.get("3").map(String::as_str), Some("VDD"));
        assert_eq!(session.pins_reading, None);
    }

    #[test]
    fn a_failed_or_dead_read_shows_the_failure_note() {
        for answer in [Some(PinNames::failed()), None] {
            let path = PathBuf::from("fp.snxfpt");
            let mut app = app_with(vec![row(ROW_A, Vec::new())], &[], &path);
            let _ = start_tool(&mut app, &path);
            land(&mut app, &path, ROW_A, answer);
            let session = session(&app, &path);
            assert!(session.pin_names.is_empty());
            assert_eq!(session.pins_note, Some(PinsNote::ReadFailed));
        }
    }

    #[test]
    fn a_read_for_a_finished_session_or_another_row_is_dropped() {
        use crate::library::editor::footprint::{RenumberMsg, apply_footprint_primitive_edit};
        use crate::library::messages::FootprintEditorMsg;
        let path = PathBuf::from("fp.snxfpt");
        let mut app = app_with(vec![row(ROW_A, Vec::new())], &[], &path);
        let _ = start_tool(&mut app, &path);
        // Another row's answer leaves the read pending.
        land(&mut app, &path, ROW_B, Some(vdd_pins()));
        assert!(session(&app, &path).pin_names.is_empty());
        assert!(session(&app, &path).pins_reading.is_some());
        // A finished tool takes nothing.
        let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
        apply_footprint_primitive_edit(editor, FootprintEditorMsg::Renumber(RenumberMsg::Finished));
        land(&mut app, &path, ROW_A, Some(vdd_pins()));
        assert!(
            app.document_state.footprint_editors[&path]
                .gui
                .state
                .renumber
                .is_none()
        );
    }

    /// A DIP-like footprint of `FOOTPRINT`: pads 1, 2 down the left column,
    /// 3, 4 down the right.
    fn footprint_document(path: &Path) -> FootprintDocument {
        use signex_library::{Footprint, FootprintFile, LayerId, Pad};
        let mut footprint = Footprint::empty("t");
        footprint.uuid = FOOTPRINT;
        let layout = [
            ("1", -2.0, -1.0),
            ("2", -2.0, 1.0),
            ("3", 2.0, -1.0),
            ("4", 2.0, 1.0),
        ];
        for (number, x, y) in layout {
            footprint.pads.push(Pad {
                number: number.into(),
                position: [x, y],
                size: [1.0, 1.0],
                layers: vec![LayerId::new("F.Cu")],
                ..Pad::default()
            });
        }
        FootprintDocument::new(path.to_path_buf(), FootprintFile::from_footprint(footprint))
    }

    /// A Preview row as (before, after, mapped pin).
    type PreviewRow = (String, String, Option<String>);

    /// Start Renumber Pads through the app, select every pad, Re-enumerate
    /// down then up, and read the Preview rows.
    fn started_preview(
        app: &mut crate::app::Signex,
        path: &Path,
    ) -> (Vec<PreviewRow>, Option<PinsNote>) {
        use crate::library::editor::footprint::{EnumerateOrder, RenumberMode, RenumberMsg};
        use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
        let mut send = |msg| {
            let _ = app.update(crate::app::Message::Library(
                LibraryMessage::PrimitiveEditorEvent {
                    path: path.to_path_buf(),
                    msg: PrimitiveEdit::Footprint(FootprintEditorMsg::Renumber(msg)),
                },
            ));
        };
        send(RenumberMsg::Started);
        send(RenumberMsg::ModeChosen(RenumberMode::Reenumerate));
        send(RenumberMsg::OrderPicked(EnumerateOrder::DownThenUp));
        let editor = &app.document_state.footprint_editors[path];
        let session = editor.gui.state.renumber.as_deref().expect("the tool runs");
        let selected: Vec<usize> = (0..editor.draft.content.pads.len()).collect();
        let rows = session
            .preview(&editor.draft.content.pads, &selected)
            .rows
            .into_iter()
            .map(|r| (r.before, r.after, r.mapped_pin))
            .collect();
        (rows, session.pins_note)
    }

    fn app_with(rows: Vec<ComponentRow>, symbols: &[Uuid], path: &Path) -> crate::app::Signex {
        let (mut app, _task) = crate::app::Signex::new();
        for row in &rows {
            if symbols.contains(&row.row_id) {
                load_symbol(&mut app.library, row.row_id, row);
            }
        }
        app.library.open_libraries.push(library(rows));
        app.document_state
            .footprint_editors
            .insert(path.to_path_buf(), footprint_document(path));
        app
    }

    fn pair(before: &str, after: &str, pin: Option<&str>) -> (String, String, Option<String>) {
        (before.into(), after.into(), pin.map(String::from))
    }

    #[test]
    fn the_preview_row_of_a_row_opened_editor_carries_the_pin() {
        let path = PathBuf::from("fp.snxfpt");
        let rows = vec![row(ROW_A, Vec::new()), row(ROW_B, Vec::new())];
        let mut app = app_with(rows, &[ROW_A, ROW_B], &path);
        app.library
            .footprint_origins
            .insert(path.clone(), address(ROW_A));
        let (rows, note) = started_preview(&mut app, &path);
        assert_eq!(note, None);
        assert_eq!(
            rows,
            [pair("3", "4", Some("VDD")), pair("4", "3", Some("GND"))]
        );
    }

    #[test]
    fn a_single_binding_fills_the_preview_pins_through_the_app() {
        let path = PathBuf::from("fp.snxfpt");
        let mut app = app_with(vec![row(ROW_A, Vec::new())], &[ROW_A], &path);
        let (rows, note) = started_preview(&mut app, &path);
        assert_eq!(note, None);
        assert_eq!(rows[0], pair("3", "4", Some("VDD")));
    }

    #[test]
    fn two_bindings_leave_the_pins_empty_and_show_the_note() {
        let path = PathBuf::from("fp.snxfpt");
        let rows = vec![row(ROW_A, Vec::new()), row(ROW_B, Vec::new())];
        let mut app = app_with(rows, &[ROW_A, ROW_B], &path);
        let (rows, note) = started_preview(&mut app, &path);
        assert_eq!(note, Some(PinsNote::Ambiguous(2)));
        assert_eq!(rows, [pair("3", "4", None), pair("4", "3", None)]);
    }

    #[test]
    fn pins_on_one_pad_are_listed_together() {
        let mut symbol = Symbol::empty("U");
        symbol.pins = vec![SymbolPin::new("1", "GND"), SymbolPin::new("2", "VSS")];
        let overrides = [
            PinPadOverride::new("1", "EP"),
            PinPadOverride::new("2", "EP"),
        ];
        let by_pad = pins_by_pad(&symbol, &overrides);
        assert_eq!(by_pad.get("EP").map(String::as_str), Some("GND, VSS"));
    }
}
