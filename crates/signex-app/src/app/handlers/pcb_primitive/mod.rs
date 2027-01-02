//! The track, via, pad, area and drawing panels' events (#2355, #2393,
//! #2424). A typed field keeps a
//! draft until Enter; Enter, a dropdown pick or a net picked on the board
//! is one board undo step through `execute_board_commands`. The commands
//! come from `signex_engine::pcb::primitive_edit`; a refusal changes
//! nothing and says why in the Messages panel. An edit of the object a
//! placement tool is about to place sets the tool's value instead (#2393,
//! `pcb_tool::form`).

mod dimension_style;
mod facts;
mod frame_text;
mod free;
mod graphic;
mod links;
mod pad_mask;
mod pair;
mod placement;
mod side_view;
mod stack_facts;
mod tune;
mod via_type;
mod zone;

#[cfg(test)]
mod dimension_style_tests;
#[cfg(test)]
mod free_text_panel_tests;
#[cfg(test)]
mod keepout_kinds_tests;
#[cfg(test)]
mod layer_names_tests;
#[cfg(test)]
mod search_tests;
#[cfg(test)]
mod string_mirror_tests;
#[cfg(test)]
mod tune_tests;
#[cfg(test)]
mod via_limit_tests;

pub(crate) use dimension_style::dimension_style_edit;
pub(crate) use free::dimension_edit;
pub(crate) use graphic::graphic_edit;
pub(crate) use pair::selected_tracks_on;
pub(crate) use side_view::stack_section;
pub(crate) use stack_facts::type_choice;
pub(crate) use zone::zone_edit;

use std::collections::BTreeMap;
use std::path::Path;

use pcb_geom::ItemRef;
use signex_engine::pcb::BoardCommand;
use signex_engine::pcb::primitive_edit::{
    DimensionStyleEdit, PadEdit, PrimitiveEditRefusal, TrackEdit, ViaEdit, pad_edit_command,
    track_edit_command, via_edit_command,
};
use signex_i18n::{MessageId, ids, t};
use signex_types::pcb::{MaskExpansion, PadShape, PcbBoard};
use signex_types::pcb_dimension_value::DatumAxis;
use signex_types::pcb_end_cap::EndCap;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_pad_mask::{MaskKind, MaskValue};
use signex_types::pcb_stack::StackMode;
use signex_types::zone_pour_shape::{PourCorners, PourFillMode};
use signex_widgets::property_illustration::IllustrationHover;

use crate::app::Signex;
use crate::app::state::pcb_edit::CheckedStep;
use crate::panels::PcbPrimitiveMsg;
use crate::panels::pcb_primitive_properties::{
    PrimitiveField, PrimitiveFlag, PrimitiveTarget, is_dimension_length, parse_number,
    typed_length_mm,
};

/// The panel's own state: drafts, search, Show More and the net pick.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PcbPrimitivePanel {
    /// The board and items the drafts were typed for.
    pub draft_target: Option<PrimitiveTarget>,
    pub drafts: BTreeMap<PrimitiveField, String>,
    pub show_more: bool,
    pub search: String,
    /// The pick button is waiting for a click on this board for these items.
    pub net_pick: Option<PrimitiveTarget>,
    /// The field or illustration callout under the pointer (#2523).
    pub hover: IllustrationHover,
    /// The "Not stored yet" group is open.
    pub unstored_open: bool,
    /// The copper layer the via illustration's top view shows.
    pub via_view_layer: Option<CopperLayer>,
    /// The pour Copper card's menu of board-wide commands is open (#2523).
    pub pour_menu_open: bool,
    /// The target the panel showed at the last sync: `hover`,
    /// `via_view_layer` and `pour_menu_open` belong to it alone.
    pub shown: Option<PrimitiveTarget>,
}

impl PcbPrimitivePanel {
    /// Forget drafts and a pick that were not made for `shown` on `board`; a
    /// new `shown` also drops the hover, the via view layer and the pour
    /// menu.
    pub(crate) fn keep_only(&mut self, board: &Path, shown: Option<&PrimitiveTarget>) {
        let stale = |t: &PrimitiveTarget| t.board == board && Some(t) != shown;
        if self.draft_target.as_ref().is_some_and(stale) {
            self.draft_target = None;
            self.drafts.clear();
        }
        if self.net_pick.as_ref().is_some_and(stale) {
            self.net_pick = None;
        }
        if self.shown.as_ref() != shown {
            self.shown = shown.cloned();
            self.hover = IllustrationHover::default();
            self.via_view_layer = None;
            self.pour_menu_open = false;
        }
    }

    /// Whether the per-target state (hover, via view layer, pour menu) is
    /// `target`'s: facts built before `keep_only` saw a new target must not
    /// show the old one's.
    pub(crate) fn is_showing(&self, target: &PrimitiveTarget) -> bool {
        self.shown.as_ref() == Some(target)
    }

    /// Forget the drafts typed on `board` (its undo or redo moved them).
    pub(crate) fn drop_drafts_of(&mut self, board: &Path) {
        if self.draft_target.as_ref().is_some_and(|t| t.board == board) {
            self.drop_drafts();
        }
    }

    /// Forget every draft: a length typed in the old Units must not be read
    /// in the new ones (mockup row 101).
    pub(crate) fn drop_drafts(&mut self) {
        self.draft_target = None;
        self.drafts.clear();
    }
}

/// One edit from the panel, before it is matched to the selection's kind.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PrimitiveEdit {
    Number(PrimitiveField, f64),
    Designator(String),
    /// A string's text (#2373), or a text frame's as the board holds it (#2424).
    Text(String),
    Layer(CopperLayer),
    /// An area's layer: copper, or a keep-out layer for a keepout.
    AreaLayer(PcbLayer),
    Net(u32),
    Shape(PadShape),
    /// A via's two end layers (#2407).
    Span(CopperLayer, CopperLayer),
    /// How vias or pads size their copper by layer (#2401).
    Mode(StackMode),
    /// A mask expansion field set to the rule or a manual value (#2378).
    Mask(PrimitiveField, MaskExpansion),
    /// A pad's own mask or paste expansion (#3228); `None` is the rule.
    PadMask(MaskKind, Option<MaskValue>),
    /// A pad's mask or paste Source switched to Manual, at the value the
    /// rule gives it now (#3228).
    PadMaskManual(MaskKind),
    Flag(PrimitiveFlag, bool),
    /// A pour's Remove Dead Copper (#2216).
    DeadIslands(bool),
    /// A pour's Corners (#2578) and Fill Mode (#2579).
    PourCorners(PourCorners),
    PourFill(PourFillMode),
    /// A pour's Thermal Relief switch (#2580).
    ThermalRelief(bool),
    /// A field of a dimension's look (#2868).
    DimensionStyle(DimensionStyleEdit),
    /// A datum dimension's axis (#2906).
    DatumAxis(DatumAxis),
    /// How a track, arc or line ends (#2575).
    EndCap(EndCap),
    /// Whether a drawing is filled (#4324).
    Filled(bool),
    /// One kind a keepout keeps out, by name, on or off (#4355, #4357).
    KeepoutKind(&'static str, bool),
    /// A string's inverted margin, mm (#4383); `None` is the default share
    /// of its height.
    InvertedMargin(Option<f64>),
    /// A string's TrueType family as typed; blank is the stroke font
    /// (#4383).
    FontFamily(String),
    /// A pour's own board-edge clearance in mm (#4380); `None` clears it.
    EdgeClearance(Option<f64>),
    /// A string's own mirror (#4503); `None` follows its layer's side.
    StringMirror(Option<bool>),
}

impl Signex {
    pub(crate) fn handle_pcb_primitive(&mut self, msg: &PcbPrimitiveMsg) {
        handle_pcb_primitive(self, msg)
    }

    /// Enter in `field`: read the typed text and apply it.
    pub(crate) fn submit_primitive_text(
        &mut self,
        target: &PrimitiveTarget,
        field: PrimitiveField,
        text: &str,
    ) {
        submit_primitive_text(self, target, field, text)
    }

    /// A number typed into `field`, in mm or degrees; a dimension's lengths
    /// are typed in the board's Units, as its panel shows them (mockup row
    /// 101).
    fn typed_number(
        &self,
        target: &PrimitiveTarget,
        field: PrimitiveField,
        text: &str,
    ) -> Option<f64> {
        typed_number(self, target, field, text)
    }

    /// Run `edit` on the target's items as one labelled step, or say why not.
    pub(crate) fn apply_primitive_edit(
        &mut self,
        target: &PrimitiveTarget,
        edit: PrimitiveEdit,
        what: MessageId,
    ) {
        apply_primitive_edit(self, target, edit, what)
    }

    /// Run the commands `build` makes from the board at `path` as one undo
    /// step labelled `what`, or say why not: the board is gone (logged), it
    /// is read-only, `build` refuses, or the board moved on meanwhile. No
    /// command is no step.
    pub(crate) fn run_guarded_board_step(
        &mut self,
        path: &Path,
        what: MessageId,
        build: impl FnOnce(&PcbBoard) -> Result<Vec<BoardCommand>, PrimitiveEditRefusal>,
    ) {
        run_guarded_board_step(self, path, what, build)
    }

    pub(crate) fn refuse_primitive_edit(&self, what: MessageId, why: String) {
        refuse_primitive_edit(self, what, why)
    }
}

fn handle_pcb_primitive(app: &mut Signex, msg: &PcbPrimitiveMsg) {
    use PcbPrimitiveMsg as M;
    let panel = &mut app.interaction_state.pcb_primitive;
    match msg {
        M::FieldTyped {
            target,
            field,
            text,
        } => {
            if panel.draft_target.as_ref() != Some(target) {
                panel.draft_target = Some(target.clone());
                panel.drafts.clear();
            }
            panel.drafts.insert(*field, text.clone());
        }
        M::FieldSubmitted { target, field } => {
            let typed = (panel.draft_target.as_ref() == Some(target))
                .then(|| panel.drafts.remove(field))
                .flatten();
            if panel.drafts.is_empty() {
                panel.draft_target = None;
            }
            if let Some(text) = typed {
                app.submit_primitive_text(target, *field, &text);
            }
            // Enter in the paused form goes on placing (#2393).
            if target.is_placement() && app.is_board_tool_paused() {
                app.resume_board_tool();
            }
        }
        M::FrameTextActed { target, action } => {
            app.act_on_frame_text(target, action.clone());
        }
        M::LayerPicked { target, layer } => {
            app.apply_primitive_edit(target, PrimitiveEdit::Layer(*layer), ids::PCB_PRIM_LAYER);
        }
        M::AreaLayerPicked { target, layer } => {
            app.apply_primitive_edit(
                target,
                PrimitiveEdit::AreaLayer(*layer),
                ids::PCB_PRIM_LAYER,
            );
        }
        M::NetPicked { target, net } => {
            app.apply_primitive_edit(target, PrimitiveEdit::Net(*net), ids::PCB_PRIM_NET);
        }
        M::DeadIslandsToggled { target, on } => {
            app.apply_primitive_edit(
                target,
                PrimitiveEdit::DeadIslands(*on),
                ids::PCB_PRIM_REMOVE_DEAD_ISLANDS,
            );
        }
        M::KeepoutKindToggled { target, name, on } => {
            app.apply_primitive_edit(
                target,
                PrimitiveEdit::KeepoutKind(name, *on),
                ids::PCB_PRIM_KEEPOUT_KINDS,
            );
        }
        M::PourCornersPicked { target, corners } => {
            app.apply_primitive_edit(
                target,
                PrimitiveEdit::PourCorners(*corners),
                ids::PCB_PRIM_POUR_CORNERS,
            );
        }
        M::PourFillPicked { target, fill } => app.pick_pour_fill(target, *fill),
        M::EndCapPicked { target, cap } => {
            app.apply_primitive_edit(target, PrimitiveEdit::EndCap(*cap), ids::PCB_PRIM_ENDS);
        }
        M::GraphicFilledToggled { target, on } => {
            app.apply_primitive_edit(
                target,
                PrimitiveEdit::Filled(*on),
                ids::PCB_PRIM_GRAPHIC_FILLED,
            );
        }
        M::ThermalReliefToggled { target, on } => {
            app.apply_primitive_edit(
                target,
                PrimitiveEdit::ThermalRelief(*on),
                ids::PCB_PRIM_POUR_THERMAL,
            );
        }
        M::ShapePicked { target, shape } => {
            app.apply_primitive_edit(target, PrimitiveEdit::Shape(*shape), ids::PCB_PRIM_SHAPE);
        }
        M::MaskModePicked {
            target,
            field,
            manual,
        } => {
            let edit = match pad_mask::mask_kind(*field) {
                Some(kind) if pad_mask::is_pad_target(target) => {
                    if *manual {
                        PrimitiveEdit::PadMaskManual(kind)
                    } else {
                        PrimitiveEdit::PadMask(kind, None)
                    }
                }
                _ if *manual => PrimitiveEdit::Mask(*field, MaskExpansion::Manual { mm: 0.0 }),
                _ => PrimitiveEdit::Mask(*field, MaskExpansion::Rule),
            };
            app.apply_primitive_edit(target, edit, field_name(*field));
        }
        M::FlagToggled { target, flag, on } => {
            app.apply_primitive_edit(target, PrimitiveEdit::Flag(*flag, *on), flag_name(*flag));
        }
        M::NetPickStarted { target } => {
            panel.net_pick = if panel.net_pick.as_ref() == Some(target) {
                None
            } else {
                Some(target.clone())
            };
            // Measure would take the pick's click (#2403).
            if panel.net_pick.is_some() {
                app.interaction_state.pcb_query.measure = None;
            }
        }
        M::NetLinkPressed { board, net } => app.select_pcb_net(board, *net),
        M::ClassLinkPressed { board, class } => app.select_pcb_net_class(board, class),
        M::ShowMoreToggled => panel.show_more = !panel.show_more,
        M::SearchTyped(text) => panel.search = text.clone(),
        M::LockToggled { target, locked } => {
            let items = super::pcb_item_edits::lock_targets(&target.items);
            if let Err(why) = app.set_items_locked(&target.board, &items, *locked) {
                app.refuse_primitive_edit(ids::PCB_PRIM_LOCK, why);
            }
        }
        M::SpanPicked {
            target,
            top,
            bottom,
        } => {
            app.apply_primitive_edit(
                target,
                PrimitiveEdit::Span(*top, *bottom),
                ids::PCB_PRIM_VIA_NAME,
            );
        }
        M::StackModePicked { target, mode } => {
            let what = match target.items.first() {
                Some(ItemRef::Pad { .. }) => ids::PCB_PRIM_PAD_STACK,
                _ => ids::PCB_PRIM_VIA_STACK,
            };
            app.apply_primitive_edit(target, PrimitiveEdit::Mode(*mode), what);
        }
        // Only the hover changes: patch the shown facts instead of
        // rebuilding the board summary on every pointer crossing.
        M::IllustrationHovered(hover) => {
            panel.hover.update(hover.clone());
            let hover = panel.hover.clone();
            let shown = app.document_view.panel_ctx.pcb_board.as_mut();
            if let Some(facts) = shown.and_then(|b| b.primitive.as_mut()) {
                facts.common_mut().hover = hover;
            }
            return;
        }
        M::UnstoredToggled => panel.unstored_open = !panel.unstored_open,
        M::ValuePicked {
            target,
            field,
            value,
        } => {
            app.apply_primitive_edit(
                target,
                PrimitiveEdit::Number(*field, *value),
                field_name(*field),
            );
        }
        M::DimensionStylePicked { target, edit } => {
            app.apply_primitive_edit(
                target,
                PrimitiveEdit::DimensionStyle(edit.clone()),
                dimension_style::edit_name(edit),
            );
        }
        M::DatumAxisPicked { target, axis } => {
            app.apply_primitive_edit(
                target,
                PrimitiveEdit::DatumAxis(*axis),
                ids::PCB_PRIM_DIM_AXIS,
            );
        }
        M::StringMirrorPicked { target, own } => {
            app.apply_primitive_edit(
                target,
                PrimitiveEdit::StringMirror(*own),
                ids::PCB_PRIM_STRING_MIRROR,
            );
        }
        M::ArcModePicked(mode) => app.pick_arc_mode(*mode),
        M::Via(m) => app.handle_via_msg(m),
        M::Pour(m) => app.handle_pour_msg(m),
    }
    app.sync_pcb_board_summary();
}

fn submit_primitive_text(
    app: &mut Signex,
    target: &PrimitiveTarget,
    field: PrimitiveField,
    text: &str,
) {
    let what = field_name(field);
    let edit = if field == PrimitiveField::Text {
        // A text frame reads a typed `\n` as a line break (#2424); a string
        // keeps the text as typed (#2373).
        let frame = match target.items.first() {
            Some(item) => matches!(item, ItemRef::Graphic { .. }),
            None => app
                .interaction_state
                .pcb_tool
                .as_ref()
                .is_some_and(|s| s.tool.graphic_kind().is_some()),
        };
        if frame {
            PrimitiveEdit::Text(signex_types::pcb_graphic::text_from_field(text))
        } else {
            PrimitiveEdit::Text(text.to_string())
        }
    } else if field == PrimitiveField::FontFamily {
        PrimitiveEdit::FontFamily(text.to_string())
    } else if field == PrimitiveField::InvertedMargin && text.trim().is_empty() {
        // An empty margin returns to the default share of the height.
        PrimitiveEdit::InvertedMargin(None)
    } else if let Some(words) = dimension_style::words_edit(field, text) {
        PrimitiveEdit::DimensionStyle(words)
    } else if field.is_text() {
        PrimitiveEdit::Designator(text.to_string())
    } else if field == PrimitiveField::EdgeClearance && text.trim().is_empty() {
        // An empty Edge Clearance clears it: the pour follows the rule (#4380).
        PrimitiveEdit::EdgeClearance(None)
    } else if field == PrimitiveField::EdgeClearance {
        match app.typed_number(target, field, text) {
            Some(value) => PrimitiveEdit::EdgeClearance(Some(value)),
            None => {
                let line = t!(app.ui_state.i18n, ids::PCB_PRIM_NOT_A_NUMBER, "text" => text);
                app.refuse_primitive_edit(what, line.into_string());
                return;
            }
        }
    } else if let Some(kind) =
        pad_mask::mask_kind(field).filter(|_| pad_mask::is_pad_target(target))
    {
        match app.typed_pad_mask(target, kind, text) {
            Some(edit) => edit,
            None => {
                let line = t!(app.ui_state.i18n, ids::PCB_PRIM_NOT_A_NUMBER, "text" => text);
                app.refuse_primitive_edit(what, line.into_string());
                return;
            }
        }
    } else {
        match app.typed_number(target, field, text) {
            Some(value) if field == PrimitiveField::TuneLength => {
                app.tune_track_length(target, value);
                return;
            }
            // #2585: a pair's Width reaches both tracks of the pair.
            Some(value) if field == PrimitiveField::Width => {
                if app.widen_pair_tracks(target, value) {
                    return;
                }
                PrimitiveEdit::Number(field, value)
            }
            Some(value) if field.is_mask() => {
                PrimitiveEdit::Mask(field, MaskExpansion::Manual { mm: value })
            }
            Some(value) if field == PrimitiveField::InvertedMargin => {
                PrimitiveEdit::InvertedMargin(Some(value))
            }
            Some(value) => PrimitiveEdit::Number(field, value),
            None => {
                let line = t!(app.ui_state.i18n, ids::PCB_PRIM_NOT_A_NUMBER, "text" => text);
                app.refuse_primitive_edit(what, line.into_string());
                return;
            }
        }
    };
    app.apply_primitive_edit(target, edit, what);
}

fn typed_number(
    app: &Signex,
    target: &PrimitiveTarget,
    field: PrimitiveField,
    text: &str,
) -> Option<f64> {
    let is_dimension =
        match target.items.first() {
            Some(item) => matches!(item, ItemRef::Dimension(_)),
            None => app.interaction_state.pcb_tool.as_ref().is_some_and(|s| {
                matches!(s.tool, crate::app::pcb_tools::BoardPlaceTool::Dimension(_))
            }),
        };
    if is_dimension && is_dimension_length(field) {
        typed_length_mm(text, app.ui_state.unit)
    } else {
        parse_number(text)
    }
}

fn apply_primitive_edit(
    app: &mut Signex,
    target: &PrimitiveTarget,
    edit: PrimitiveEdit,
    what: MessageId,
) {
    let plating = (app.document_state.pcb_board(&target.board))
        .map(|board| app.board_via_plating(&target.board, board));
    let edit = match plating {
        Some(plating) => drill_of_finished_hole(edit, plating),
        None => edit,
    };
    if target.is_placement() {
        app.edit_board_tool_value(&edit, what);
        return;
    }
    app.run_guarded_board_step(&target.board, what, |board| {
        Ok(primitive_command(board, &target.items, &edit)?
            .into_iter()
            .collect())
    });
}

fn run_guarded_board_step(
    app: &mut Signex,
    path: &Path,
    what: MessageId,
    build: impl FnOnce(&PcbBoard) -> Result<Vec<BoardCommand>, PrimitiveEditRefusal>,
) {
    let Some(engine) = app.document_state.board_engine(path) else {
        let name = t!(app.ui_state.i18n, what).into_string();
        let line = t!(app.ui_state.i18n, ids::PCB_PRIM_BOARD_GONE, "what" => name);
        crate::diagnostics::log_warning(line.into_string());
        return;
    };
    if engine.board().unknown.newer_minor_source.is_some() {
        let why = t!(app.ui_state.i18n, ids::PCB_PRIM_READ_ONLY).into_string();
        app.refuse_primitive_edit(what, why);
        return;
    }
    let revision = engine.revision();
    let commands = match build(engine.board()) {
        Ok(commands) if commands.is_empty() => return,
        Ok(commands) => commands,
        Err(refusal) => {
            app.refuse_primitive_edit(what, refusal.to_string());
            return;
        }
    };
    let label = t!(app.ui_state.i18n, what).into_string();
    let step = CheckedStep {
        label: &label,
        expected_revision: revision,
    };
    app.ui_state.command_replay.mark_board_properties_edit();
    if let Err(error) = app.execute_board_commands(path, commands, Some(step)) {
        app.refuse_primitive_edit(what, error.to_string());
    }
}

fn refuse_primitive_edit(app: &Signex, what: MessageId, why: String) {
    let name = t!(app.ui_state.i18n, what).into_string();
    let line = t!(
        app.ui_state.i18n,
        ids::PCB_PRIM_REFUSED,
        "what" => name,
        "why" => why
    );
    crate::diagnostics::log_warning(line.into_string());
}

/// The catalog name of `field`, for undo labels and notices.
fn field_name(field: PrimitiveField) -> MessageId {
    use PrimitiveField as F;
    match field {
        F::X => ids::PCB_PRIM_X,
        F::Y => ids::PCB_PRIM_Y,
        F::Width => ids::PCB_PRIM_WIDTH,
        F::StartX | F::StartY => ids::PCB_PRIM_START,
        F::EndX | F::EndY => ids::PCB_PRIM_END,
        F::Diameter => ids::PCB_PRIM_DIAMETER,
        F::HoleSize => ids::PCB_PRIM_HOLE_SIZE,
        F::FinishedHole => ids::PCB_PRIM_FINISHED_HOLE,
        F::Designator => ids::PCB_PRIM_DESIGNATOR,
        F::Rotation => ids::PCB_PRIM_ROTATION,
        F::SizeX => ids::PCB_PRIM_X_SIZE,
        F::SizeY => ids::PCB_PRIM_Y_SIZE,
        F::TuneLength => ids::PCB_PRIM_TUNE_LENGTH,
        F::Clearance => ids::PCB_PRIM_CLEARANCE,
        F::EdgeClearance => ids::PCB_PRIM_EDGE_CLEARANCE,
        F::MinThickness => ids::PCB_PRIM_MIN_THICKNESS,
        F::LayerSize(_) | F::LayerSizeY(_) => ids::PCB_PRIM_COPPER,
        F::PasteMask => ids::PCB_PRIM_PASTE_MASK,
        F::SolderMask => ids::PCB_PRIM_SOLDER_MASK,
        F::SolderMaskTop => ids::PCB_PRIM_TOP,
        F::SolderMaskBottom => ids::PCB_PRIM_BOTTOM,
        F::Text => ids::PCB_PRIM_TEXT,
        F::TextHeight => ids::PCB_PRIM_TEXT_HEIGHT,
        F::Radius => ids::PCB_PRIM_RADIUS,
        F::StartAngle => ids::PCB_PRIM_START_ANGLE,
        F::EndAngle => ids::PCB_PRIM_END_ANGLE,
        F::Offset => ids::PCB_PRIM_OFFSET,
        F::LineWidth => ids::PCB_PRIM_LINE_WIDTH,
        F::Precision => ids::PCB_PRIM_PRECISION,
        F::Priority => ids::PCB_PRIM_PRIORITY,
        F::MinIslandArea => ids::PCB_PRIM_MIN_ISLAND_AREA,
        F::NeckWidth => ids::PCB_PRIM_NECK_WIDTH,
        F::CornerSize => ids::PCB_PRIM_POUR_CORNER_SIZE,
        F::HatchWidth => ids::PCB_PRIM_POUR_HATCH_WIDTH,
        F::HatchGap => ids::PCB_PRIM_POUR_HATCH_GAP,
        F::ThermalSpokeWidth | F::ThermalAirGap => ids::PCB_PRIM_POUR_SPOKE_GAP,
        F::CenterX | F::CenterY => ids::PCB_PRIM_GRAPHIC_CENTER,
        F::ArrowLength => ids::PCB_PRIM_DIM_ARROW_LENGTH,
        F::ArrowWidth => ids::PCB_PRIM_DIM_ARROW_WIDTH,
        F::TextWidth => ids::PCB_PRIM_DIM_TEXT_WIDTH,
        F::TextGap => ids::PCB_PRIM_DIM_TEXT_GAP,
        F::TextAlong | F::TextAcross => ids::PCB_PRIM_DIM_TEXT_AT,
        F::ExtensionOffset => ids::PCB_PRIM_DIM_EXT_OFFSET,
        F::ExtensionOvershoot => ids::PCB_PRIM_DIM_EXT_OVERSHOOT,
        F::ExtensionWidth => ids::PCB_PRIM_DIM_EXT_WIDTH,
        F::Prefix => ids::PCB_PRIM_DIM_PREFIX,
        F::Suffix => ids::PCB_PRIM_DIM_SUFFIX,
        F::FontFamily => ids::PCB_PRIM_STRING_FONT,
        F::InvertedMargin => ids::PCB_PRIM_STRING_INVERTED_MARGIN,
    }
}

/// `edit` with a typed X or Y, read from the board origin with Y up, in the
/// model (#2384).
fn in_board(board: &PcbBoard, edit: &PrimitiveEdit) -> PrimitiveEdit {
    use PrimitiveField as F;
    let origin = board.options.origin;
    match *edit {
        PrimitiveEdit::Number(field @ (F::X | F::StartX | F::EndX | F::CenterX), v) => {
            PrimitiveEdit::Number(field, origin.board_x(v))
        }
        PrimitiveEdit::Number(field @ (F::Y | F::StartY | F::EndY | F::CenterY), v) => {
            PrimitiveEdit::Number(field, origin.board_y(v))
        }
        _ => edit.clone(),
    }
}

/// The command for `edit` on `items`, all of one kind. `None` when the
/// edit changes nothing or does not apply to the kind.
fn primitive_command(
    board: &PcbBoard,
    items: &[ItemRef],
    edit: &PrimitiveEdit,
) -> Result<Option<BoardCommand>, PrimitiveEditRefusal> {
    let edit = &in_board(board, edit);
    match items.first() {
        Some(ItemRef::Track(_)) => {
            let ids: Vec<_> = items
                .iter()
                .filter_map(|i| match i {
                    ItemRef::Track(id) => Some(*id),
                    _ => None,
                })
                .collect();
            match track_edit(edit) {
                Some(e) => track_edit_command(board, &ids, e),
                None => Ok(None),
            }
        }
        Some(ItemRef::Via(_)) => {
            let ids: Vec<_> = items
                .iter()
                .filter_map(|i| match i {
                    ItemRef::Via(id) => Some(*id),
                    _ => None,
                })
                .collect();
            match via_edit(edit) {
                Some(e) => via_edit_command(board, &ids, e),
                None => Ok(None),
            }
        }
        Some(ItemRef::Pad { .. }) => {
            let pads: Vec<_> = items
                .iter()
                .filter_map(|i| match i {
                    ItemRef::Pad { footprint, pad } => Some((*footprint, *pad)),
                    _ => None,
                })
                .collect();
            match pad_edit(edit) {
                Some(e) => pad_edit_command(board, &pads, &e),
                None => Ok(None),
            }
        }
        Some(ItemRef::Zone { .. }) => zone::zone_command(board, items, edit),
        Some(
            ItemRef::Arc(_)
            | ItemRef::Text(_)
            | ItemRef::FreeText { .. }
            | ItemRef::FreePad(_)
            | ItemRef::Dimension(_),
        ) => free::free_command(board, items, edit),
        Some(ItemRef::Graphic { .. }) => graphic::graphic_command(board, items, edit),
        // A room edits through Room Properties (#2457); a footprint's copper
        // drawing (#2912) in its footprint.
        Some(
            ItemRef::Footprint(_)
            | ItemRef::FootprintText { .. }
            | ItemRef::FootprintGraphic { .. }
            | ItemRef::Room(_),
        )
        | None => Ok(None),
    }
}

fn track_edit(edit: &PrimitiveEdit) -> Option<TrackEdit> {
    use PrimitiveField as F;
    Some(match *edit {
        PrimitiveEdit::Number(F::X, v) => TrackEdit::LocationX(v),
        PrimitiveEdit::Number(F::Y, v) => TrackEdit::LocationY(v),
        PrimitiveEdit::Number(F::Width, v) => TrackEdit::Width(v),
        PrimitiveEdit::Number(F::StartX, v) => TrackEdit::StartX(v),
        PrimitiveEdit::Number(F::StartY, v) => TrackEdit::StartY(v),
        PrimitiveEdit::Number(F::EndX, v) => TrackEdit::EndX(v),
        PrimitiveEdit::Number(F::EndY, v) => TrackEdit::EndY(v),
        PrimitiveEdit::Layer(layer) => TrackEdit::Layer(layer),
        PrimitiveEdit::Net(net) => TrackEdit::Net(net),
        PrimitiveEdit::Mask(F::PasteMask, m) => TrackEdit::PasteMask(m),
        PrimitiveEdit::Mask(F::SolderMask, m) => TrackEdit::SolderMask(m),
        PrimitiveEdit::Flag(PrimitiveFlag::Locked, on) => TrackEdit::Locked(on),
        PrimitiveEdit::Flag(PrimitiveFlag::TentedTop, on) => TrackEdit::TentedTop(on),
        PrimitiveEdit::Flag(PrimitiveFlag::TentedBottom, on) => TrackEdit::TentedBottom(on),
        PrimitiveEdit::EndCap(cap) => TrackEdit::EndCap(cap),
        _ => return None,
    })
}

/// A Finished Hole typed for vias as the drill that leaves it after
/// `plating` mm, the board's (#2587); any other edit as it is.
fn drill_of_finished_hole(edit: PrimitiveEdit, plating: f64) -> PrimitiveEdit {
    use signex_engine::pcb::via_types::ViaTypeDef;
    match edit {
        PrimitiveEdit::Number(PrimitiveField::FinishedHole, v) => PrimitiveEdit::Number(
            PrimitiveField::HoleSize,
            ViaTypeDef::drill_for_finished(v, plating),
        ),
        other => other,
    }
}

fn via_edit(edit: &PrimitiveEdit) -> Option<ViaEdit> {
    use PrimitiveField as F;
    Some(match *edit {
        PrimitiveEdit::Number(F::X, v) => ViaEdit::X(v),
        PrimitiveEdit::Number(F::Y, v) => ViaEdit::Y(v),
        PrimitiveEdit::Number(F::Diameter, v) => ViaEdit::Diameter(v),
        PrimitiveEdit::Number(F::HoleSize, v) => ViaEdit::HoleSize(v),
        PrimitiveEdit::Number(F::LayerSize(layer), v) => ViaEdit::LayerDiameter(layer, v),
        PrimitiveEdit::Net(net) => ViaEdit::Net(net),
        PrimitiveEdit::Span(top, bottom) => ViaEdit::Span(top, bottom),
        PrimitiveEdit::Mode(mode) => ViaEdit::Mode(mode),
        PrimitiveEdit::Mask(F::SolderMaskTop, m) => ViaEdit::SolderMaskTop(m),
        PrimitiveEdit::Mask(F::SolderMaskBottom, m) => ViaEdit::SolderMaskBottom(m),
        PrimitiveEdit::Flag(PrimitiveFlag::Locked, on) => ViaEdit::Locked(on),
        PrimitiveEdit::Flag(PrimitiveFlag::TentedTop, on) => ViaEdit::TentedTop(on),
        PrimitiveEdit::Flag(PrimitiveFlag::TentedBottom, on) => ViaEdit::TentedBottom(on),
        PrimitiveEdit::Flag(PrimitiveFlag::FromHoleEdge, on) => ViaEdit::FromHoleEdge(on),
        _ => return None,
    })
}

pub(super) fn pad_edit(edit: &PrimitiveEdit) -> Option<PadEdit> {
    use PrimitiveField as F;
    Some(match edit {
        PrimitiveEdit::Number(F::X, v) => PadEdit::X(*v),
        PrimitiveEdit::Number(F::Y, v) => PadEdit::Y(*v),
        PrimitiveEdit::Number(F::Rotation, v) => PadEdit::Rotation(*v),
        PrimitiveEdit::Number(F::SizeX, v) => PadEdit::SizeX(*v),
        PrimitiveEdit::Number(F::SizeY, v) => PadEdit::SizeY(*v),
        PrimitiveEdit::Number(F::HoleSize, v) => PadEdit::HoleSize(*v),
        PrimitiveEdit::Designator(text) => PadEdit::Designator(text.clone()),
        PrimitiveEdit::Shape(shape) => PadEdit::Shape(*shape),
        PrimitiveEdit::Net(net) => PadEdit::Net(*net),
        PrimitiveEdit::Number(F::LayerSize(layer), v) => PadEdit::LayerSizeX(*layer, *v),
        PrimitiveEdit::Number(F::LayerSizeY(layer), v) => PadEdit::LayerSizeY(*layer, *v),
        PrimitiveEdit::Mode(mode) => PadEdit::Mode(*mode),
        PrimitiveEdit::PadMask(kind, value) => PadEdit::Mask(*kind, *value),
        PrimitiveEdit::PadMaskManual(kind) => PadEdit::MaskManual(*kind),
        _ => return None,
    })
}

/// The catalog name of `flag`, for undo labels and notices.
fn flag_name(flag: PrimitiveFlag) -> MessageId {
    match flag {
        PrimitiveFlag::Locked => ids::PCB_PRIM_LOCK,
        PrimitiveFlag::TentedTop | PrimitiveFlag::TentedBottom => ids::PCB_PRIM_TENTED,
        PrimitiveFlag::FromHoleEdge => ids::PCB_PRIM_FROM_HOLE_EDGE,
        PrimitiveFlag::Bold => ids::PCB_PRIM_STRING_BOLD,
        PrimitiveFlag::Italic => ids::PCB_PRIM_STRING_ITALIC,
        PrimitiveFlag::Inverted => ids::PCB_PRIM_STRING_INVERTED,
    }
}
