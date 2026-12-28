//! Place ▸ Timing Diagram (#3522 W5, mockup #m231 states Placing and Just
//! placed): the timing skeleton on the cursor, anchored at its top-left
//! corner, placed by one click as one undo step; Esc cancels. Templates
//! come from Properties afterwards (Q-S5). The operand form
//! (`command/timing_operands.rs`) builds the same diagram.

use std::path::{Path, PathBuf};

use signex_engine::PlacementPayload;
use signex_i18n::{MessageId, ids, t};
use signex_types::object_id::IdSource;
use signex_types::schematic::{Point, SchDrawing, SchTimingDiagram, SchematicSheet};
use signex_wavedrom::{Template, TemplateGroup, templates};

use crate::app::Signex;
use crate::app::command::{Planned, RunShown, run_on_target};
use crate::app::engine_ids::app_ids;
use crate::app::state::PlacementKind;

/// What a diagram placed on a sheet starts with: the notebook's skeleton,
/// one lane `clk`, pretty-printed over four lines (Caner, 2026-12-05).
pub const SHEET_TIMING_SKELETON: &str = r#"{ "signal": [
  { "name": "clk",
    "wave": "p......." }
] }"#;

/// The template `id` of `signex_wavedrom::templates()`.
#[must_use]
pub fn template_named(id: &str) -> Option<&'static Template> {
    templates().iter().find(|template| template.id == id)
}

/// The template whose source `source` is, unchanged.
#[must_use]
pub fn template_of(source: &str) -> Option<&'static Template> {
    templates()
        .iter()
        .find(|template| template.source == source)
}

/// The catalog name of a template group, for the notebook's cascade and
/// the sheet's Template list.
#[must_use]
pub fn template_group_label(group: TemplateGroup) -> MessageId {
    match group {
        TemplateGroup::Basic => ids::TIMING_TEMPLATE_GROUP_BASIC,
        TemplateGroup::BusProtocols => ids::TIMING_TEMPLATE_GROUP_BUS_PROTOCOLS,
        TemplateGroup::Memory => ids::TIMING_TEMPLATE_GROUP_MEMORY,
        TemplateGroup::DebugAndTest => ids::TIMING_TEMPLATE_GROUP_DEBUG_AND_TEST,
        TemplateGroup::Annotations => ids::TIMING_TEMPLATE_GROUP_ANNOTATIONS,
    }
}

/// The catalog name of the template `id`; `None` for one the catalog does
/// not know yet, which shows the crate's own title.
#[must_use]
pub fn template_label(id: &str) -> Option<MessageId> {
    Some(match id {
        "spi_transaction" => ids::TIMING_TEMPLATE_SPI_TRANSACTION,
        "i2c_start_stop" => ids::TIMING_TEMPLATE_I2C_START_STOP,
        "uart_byte" => ids::TIMING_TEMPLATE_UART_BYTE,
        "handshake" => ids::TIMING_TEMPLATE_HANDSHAKE,
        "axi4_read" => ids::TIMING_TEMPLATE_AXI4_READ,
        "axi4_write" => ids::TIMING_TEMPLATE_AXI4_WRITE,
        "can_frame" => ids::TIMING_TEMPLATE_CAN_FRAME,
        "i2s_audio" => ids::TIMING_TEMPLATE_I2S_AUDIO,
        "sdio_cmd" => ids::TIMING_TEMPLATE_SDIO_CMD,
        "ddr_read" => ids::TIMING_TEMPLATE_DDR_READ,
        "ddr4_write" => ids::TIMING_TEMPLATE_DDR4_WRITE,
        "jtag_tap" => ids::TIMING_TEMPLATE_JTAG_TAP,
        "pwm_output" => ids::TIMING_TEMPLATE_PWM_OUTPUT,
        "arrows" => ids::TIMING_TEMPLATE_ARROWS,
        "sharp_lines" => ids::TIMING_TEMPLATE_SHARP_LINES,
        "grouped_signals" => ids::TIMING_TEMPLATE_GROUPED_SIGNALS,
        "head_foot_ticks" => ids::TIMING_TEMPLATE_HEAD_FOOT_TICKS,
        "threshold_levels" => ids::TIMING_TEMPLATE_THRESHOLD_LEVELS,
        _ => return None,
    })
}

/// Why `id` names no template, with the ids that do.
#[must_use]
pub fn unknown_template(id: &str) -> String {
    let known: Vec<&str> = templates().iter().map(|template| template.id).collect();
    format!(
        "no timing template `{id}`; the templates are {}",
        known.join(", ")
    )
}

impl Signex {
    /// A new upright diagram at 100 % holding `source`, its top-left corner
    /// at `at`, sized as it draws on the sheet `target`. A source that does
    /// not read has no drawing yet: it takes the skeleton's size, so it has
    /// a box to pick and select.
    pub(crate) fn new_timing_diagram(
        &self,
        target: &Path,
        at: Point,
        source: String,
    ) -> SchTimingDiagram {
        new_timing_diagram(self, target, at, source)
    }

    /// The sheet a new diagram lands on: the active schematic, when it
    /// takes an edit. Says why not in the Messages panel.
    fn timing_target(&mut self) -> Option<PathBuf> {
        timing_target(self)
    }

    /// Place ▸ Timing Diagram: the skeleton on the cursor, its top-left
    /// corner on the pointer. One click places it as one undo step.
    pub(super) fn timing_place_requested(&mut self) {
        timing_place_requested(self)
    }
}

fn new_timing_diagram(app: &Signex, target: &Path, at: Point, source: String) -> SchTimingDiagram {
    let text_mm = app.timing_text_mm(target);
    let size_of = |text: &str| signex_output::timing::timing_size_mm(text, text_mm);
    let size = size_of(&source)
        .or_else(|_| size_of(SHEET_TIMING_SKELETON))
        .unwrap_or([0.0, 0.0]);
    SchTimingDiagram::new(app_ids().next_id(), at, source, size)
}

fn timing_target(app: &mut Signex) -> Option<PathBuf> {
    if !app.has_active_schematic() {
        crate::diagnostics::log_warning(
            t!(app.ui_state.i18n, ids::TIMING_PLACE_NOT_ON_SHEET).into_string(),
        );
        return None;
    }
    // Nothing is edited yet: the run only says whether an edit may start.
    let nothing = Planned {
        commands: Vec::new(),
        kept: (),
        step: None,
    };
    if let Err(reason) = run_on_target(app, RunShown::PLACED_BATCH, |_| Ok(nothing)) {
        crate::diagnostics::log_warning(reason);
        return None;
    }
    app.document_state.active_path.clone()
}

fn timing_place_requested(app: &mut Signex) {
    let Some(target) = app.timing_target() else {
        return;
    };
    let at = Point::new(0.0, 0.0);
    let diagram = app.new_timing_diagram(&target, at, SHEET_TIMING_SKELETON.to_string());
    let fragment = SchematicSheet {
        uuid: app_ids().next_id(),
        drawings: vec![SchDrawing::TimingDiagram(diagram)],
        ..SchematicSheet::default()
    };
    app.interaction_state.placement_epoch += 1;
    app.arm_placement_session(
        PlacementPayload::new(fragment),
        &target,
        PlacementKind::Paste,
    );
    app.refresh_paste_ghost();
}
