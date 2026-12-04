//! Timing templates: ready-made WaveJSON sources for the notebook's Block
//! menu and the sheet's Place menu, one table shared by both (#3522).
//!
//! Each source is a file under `templates/`, in plain JSON syntax. Two of
//! them (handshake, threshold_levels) use this crate's extensions, see
//! docs/WAVEFORMS.md. Inserting a template adds a new diagram holding a
//! copy of `source`; it never edits an existing one.

/// The submenu a template is listed under, in menu order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TemplateGroup {
    Basic,
    BusProtocols,
    Memory,
    DebugAndTest,
    Annotations,
}

/// One timing template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Template {
    /// Stable key (the file stem); the app's catalog may name the menu
    /// entry by it.
    pub id: &'static str,
    pub group: TemplateGroup,
    /// English menu text, naming the protocol or feature shown.
    pub title: &'static str,
    /// The WaveJSON text.
    pub source: &'static str,
}

macro_rules! template {
    ($id:literal, $group:ident, $title:literal) => {
        Template {
            id: $id,
            group: TemplateGroup::$group,
            title: $title,
            source: include_str!(concat!("../templates/", $id, ".json5")),
        }
    };
}

const TEMPLATES: &[Template] = &[
    template!("spi_transaction", Basic, "SPI transaction"),
    template!("i2c_start_stop", Basic, "I2C start/stop"),
    template!("uart_byte", Basic, "UART byte"),
    template!("handshake", Basic, "Handshake"),
    template!("axi4_read", BusProtocols, "AXI4 read"),
    template!("axi4_write", BusProtocols, "AXI4 write"),
    template!("can_frame", BusProtocols, "CAN frame"),
    template!("i2s_audio", BusProtocols, "I2S audio"),
    template!("sdio_cmd", BusProtocols, "SDIO CMD"),
    template!("ddr_read", Memory, "DDR read"),
    template!("ddr4_write", Memory, "DDR4 write"),
    template!("jtag_tap", DebugAndTest, "JTAG TAP"),
    template!("pwm_output", DebugAndTest, "PWM output"),
    template!("arrows", Annotations, "Arrows"),
    template!("sharp_lines", Annotations, "Sharp lines"),
    template!("grouped_signals", Annotations, "Grouped signals"),
    template!("head_foot_ticks", Annotations, "Head/foot ticks"),
    template!("threshold_levels", Annotations, "Threshold levels"),
];

/// Every timing template, grouped and in menu order.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}
