//! What a label, power port, no-connect, junction, No-ERC, text, line or
//! rectangle placement puts on the sheet. A click, a preview and a command
//! from operands build the same object here; each passes its own ids and look.

use std::collections::HashMap;
use std::path::Path;

use signex_engine::Command;
use signex_types::object_id::IdSource;
use signex_types::schematic::{
    FillType, HAlign, Junction, Label, LabelType, NoConnect, NoErcDirective, Point, SchDrawing,
    SchematicDefaults, SchematicSheet, Symbol, TextNote, TextStyle, VAlign, power_port_lib_symbol,
    power_port_value_field_for,
};
use uuid::Uuid;

use crate::app::state::DocumentState;

/// The pin direction a Port (global label) is armed with, and a CLI run uses.
pub(crate) const GLOBAL_PORT_SHAPE: &str = "bidirectional";

/// A label to place: its kind and text, and its look (a click's from the
/// pre-placement form, an operand run's from the project defaults).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LabelSpec {
    pub label_type: LabelType,
    pub shape: String,
    pub text: String,
    pub rotation: f64,
    pub font_size_mm: f64,
    pub justify_h: HAlign,
    pub justify_v: VAlign,
    pub font_family: Option<String>,
    /// Bold and italic (#4394): the copied label's on a Copy Attributes
    /// ghost, else plain.
    pub style: TextStyle,
}

impl DocumentState {
    /// The size in mm and the font the project of `sheet` places text in; the
    /// built-in ones with no sheet.
    fn placed_text_look(&self, sheet: Option<&Path>) -> (f64, Option<String>) {
        let defaults = sheet.map(|sheet| self.schematic_defaults_for(sheet));
        let font = (sheet.and_then(|sheet| self.document_project(sheet)))
            .and_then(|project| project.data.schematic_defaults.placed_font_family());
        (defaults.unwrap_or_default().placed_text_mm(), font)
    }

    /// A label of `label_type`, `shape` and `text` in the look the project
    /// defaults give `sheet`: unrotated, the default text size and font, left
    /// and bottom justified. It never reads the pre-placement form (#2326).
    pub(crate) fn label_spec_from_defaults(
        &self,
        sheet: Option<&Path>,
        label_type: LabelType,
        shape: String,
        text: String,
    ) -> LabelSpec {
        let (font_size_mm, font_family) = self.placed_text_look(sheet);
        LabelSpec {
            label_type,
            shape,
            text,
            rotation: 0.0,
            font_size_mm,
            justify_h: HAlign::Left,
            justify_v: VAlign::Bottom,
            font_family,
            style: TextStyle::default(),
        }
    }

    /// A note reading `text` at `at` in the look the project defaults give
    /// `sheet`: unrotated, the default text size and font (#2026), left
    /// justified. It never reads the pre-placement form (#2326).
    pub(crate) fn text_note_from_defaults(
        &self,
        sheet: Option<&Path>,
        uuid: Uuid,
        at: Point,
        text: String,
    ) -> TextNote {
        let (font_size, font_family) = self.placed_text_look(sheet);
        TextNote {
            uuid,
            text,
            position: at,
            rotation: 0.0,
            font_size,
            justify_h: HAlign::Left,
            justify_v: VAlign::default(),
            font_family,
            style: TextStyle::default(),
            locked: false,
            format: Default::default(),
            rich: Default::default(),
            fill: None,
            border_color: None,
            text_color: None,
            author: None,
        }
    }
}

/// The shape width and fill of the project `defaults`: what a shape placed
/// without the form takes (an agent or CLI run, #2326). An unset width is
/// written as the project's shape default (#2026), so the placed shape shows
/// the width it draws at.
pub(crate) fn default_shape(defaults: &SchematicDefaults) -> (f64, FillType) {
    (defaults.shape_stroke_mm(0.0), defaults.shape_fill)
}

/// The command that places the label `spec` at `at` under the id `uuid`.
pub(crate) fn label_command(uuid: Uuid, at: Point, spec: LabelSpec) -> Command {
    let label = Label {
        rotation: spec.rotation,
        shape: spec.shape,
        font_size: spec.font_size_mm,
        justify: spec.justify_h,
        justify_v: spec.justify_v,
        font_family: spec.font_family,
        style: spec.style,
        ..Label::with_id(uuid, spec.text, at, spec.label_type)
    };
    Command::PlaceLabel { label }
}

/// The commands that place the power port `net_name` drawn as library symbol
/// `lib_id` at `at`, its id from `ids`.
pub(crate) fn power_commands(
    at: Point,
    net_name: &str,
    lib_id: &str,
    ids: &mut dyn IdSource,
) -> Vec<Command> {
    let held_entry = power_port_lib_symbol(lib_id);
    let symbol = Symbol {
        unknown_columns: Default::default(),
        unknown: Default::default(),
        uuid: ids.next_id(),
        lib_id: lib_id.to_string(),
        body_ref: String::new(),
        reference: "#PWR?".to_string(),
        value: net_name.to_string(),
        footprint: String::new(),
        datasheet: String::new(),
        position: at,
        rotation: 0.0,
        mirror_x: false,
        mirror_y: false,
        unit: 1,
        body_style: Default::default(),
        is_power: true,
        ref_text: None,
        val_text: Some(power_port_value_field_for(&held_entry, at)),
        field_texts: Vec::new(),
        fields_autoplaced: true,
        fields_user_placed: false,
        dnp: false,
        in_bom: false,
        on_board: true,
        exclude_from_sim: false,
        locked: false,
        net_tie: false,
        fields: HashMap::new(),
        custom_properties: Vec::new(),
        pin_uuids: HashMap::new(),
        instances: Vec::new(),
        library_id: None,
        row_id: None,
        library_version: String::new(),
        library_stamp: None,
    };
    signex_engine::place_power_port(symbol)
}

/// The no-connect flag with id `uuid` a click at `at` places (a preview
/// passes the nil id).
pub(crate) fn no_connect_at(uuid: Uuid, at: Point) -> NoConnect {
    NoConnect { uuid, position: at }
}

/// The command that places a no-connect flag at `at` under the id `uuid`.
pub(crate) fn no_connect_command(uuid: Uuid, at: Point) -> Command {
    Command::PlaceNoConnect {
        no_connect: no_connect_at(uuid, at),
    }
}

/// The junction dot with id `uuid` a click at `at` places (a preview passes
/// the nil id).
pub(crate) fn junction_at(uuid: Uuid, at: Point) -> Junction {
    Junction {
        uuid,
        position: at,
        diameter: 0.0,
        minted: false,
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

/// The command that places a junction dot at `at` under the id `uuid`.
pub(crate) fn junction_command(uuid: Uuid, at: Point) -> Command {
    Command::PlaceJunction {
        junction: junction_at(uuid, at),
    }
}

/// The junction of `sheet` on `at` (the net builder's 1 um key), if any: a
/// second dot there would join nothing new, so none is placed (#4059).
pub(crate) fn junction_on(sheet: &SchematicSheet, at: Point) -> Option<Uuid> {
    sheet
        .junctions
        .iter()
        .find(|j| signex_net::pt_key(&j.position) == signex_net::pt_key(&at))
        .map(|j| j.uuid)
}

/// The command that places `directive` as it is, its rule list included
/// (#1699).
pub(crate) fn no_erc_command(directive: NoErcDirective) -> Command {
    Command::PlaceNoErcDirective { directive }
}

/// The line the Line tool places from `start` to `end`; the tool's preview
/// draws the same value (#4142). A preview passes the nil id.
pub(crate) fn line_drawing(uuid: Uuid, start: Point, end: Point, width: f64) -> SchDrawing {
    SchDrawing::Line {
        uuid,
        start,
        end,
        width,
        stroke_color: None,
        locked: false,
    }
}

/// The rectangle the Rectangle tool places between two corners.
pub(crate) fn rect_drawing(
    uuid: Uuid,
    start: Point,
    end: Point,
    width: f64,
    fill: FillType,
) -> SchDrawing {
    SchDrawing::Rect {
        uuid,
        start,
        end,
        width,
        fill,
        stroke_color: None,
        locked: false,
    }
}
