//! Ids of `locales/en-US/timing.ftl`: the timing diagram templates and
//! their groups (#3522), by `signex_wavedrom::templates()`'s ids, the
//! caption under a diagram on a sheet, the export's broken-diagram line,
//! and placing a diagram and its Properties on a sheet.

define_ids! {
    TIMING;
    TIMING_TEMPLATE_GROUP_BASIC = "timing-template-group-basic";
    TIMING_TEMPLATE_GROUP_BUS_PROTOCOLS = "timing-template-group-bus-protocols";
    TIMING_TEMPLATE_GROUP_MEMORY = "timing-template-group-memory";
    TIMING_TEMPLATE_GROUP_DEBUG_AND_TEST = "timing-template-group-debug-and-test";
    TIMING_TEMPLATE_GROUP_ANNOTATIONS = "timing-template-group-annotations";
    TIMING_TEMPLATE_SPI_TRANSACTION = "timing-template-spi-transaction";
    TIMING_TEMPLATE_I2C_START_STOP = "timing-template-i2c-start-stop";
    TIMING_TEMPLATE_UART_BYTE = "timing-template-uart-byte";
    TIMING_TEMPLATE_HANDSHAKE = "timing-template-handshake";
    TIMING_TEMPLATE_AXI4_READ = "timing-template-axi4-read";
    TIMING_TEMPLATE_AXI4_WRITE = "timing-template-axi4-write";
    TIMING_TEMPLATE_CAN_FRAME = "timing-template-can-frame";
    TIMING_TEMPLATE_I2S_AUDIO = "timing-template-i2s-audio";
    TIMING_TEMPLATE_SDIO_CMD = "timing-template-sdio-cmd";
    TIMING_TEMPLATE_DDR_READ = "timing-template-ddr-read";
    TIMING_TEMPLATE_DDR4_WRITE = "timing-template-ddr4-write";
    TIMING_TEMPLATE_JTAG_TAP = "timing-template-jtag-tap";
    TIMING_TEMPLATE_PWM_OUTPUT = "timing-template-pwm-output";
    TIMING_TEMPLATE_ARROWS = "timing-template-arrows";
    TIMING_TEMPLATE_SHARP_LINES = "timing-template-sharp-lines";
    TIMING_TEMPLATE_GROUPED_SIGNALS = "timing-template-grouped-signals";
    TIMING_TEMPLATE_HEAD_FOOT_TICKS = "timing-template-head-foot-ticks";
    TIMING_TEMPLATE_THRESHOLD_LEVELS = "timing-template-threshold-levels";
    TIMING_CAPTION = "timing-caption";
    TIMING_EXPORT_BROKEN = "timing-export-broken";
    TIMING_PLACE_NOT_ON_SHEET = "timing-place-not-on-sheet";
    PROPERTIES_TIMING_TITLE = "properties-timing-title";
    PROPERTIES_TIMING_HEADER = "properties-timing-header";
    PROPERTIES_TIMING_HEADER_ERROR = "properties-timing-header-error";
    PROPERTIES_TIMING_NAME = "properties-timing-name";
    PROPERTIES_TIMING_NAME_HINT = "properties-timing-name-hint";
    PROPERTIES_TIMING_LOCATION = "properties-timing-location";
    PROPERTIES_TIMING_POSITION = "properties-timing-position";
    PROPERTIES_TIMING_ROTATION = "properties-timing-rotation";
    PROPERTIES_TIMING_SCALE = "properties-timing-scale";
    PROPERTIES_TIMING_PERCENT = "properties-timing-percent";
    PROPERTIES_TIMING_MM = "properties-timing-mm";
    PROPERTIES_TIMING_X = "properties-timing-x";
    PROPERTIES_TIMING_Y = "properties-timing-y";
    PROPERTIES_TIMING_ROTATION_0 = "properties-timing-rotation-0";
    PROPERTIES_TIMING_ROTATION_90 = "properties-timing-rotation-90";
    PROPERTIES_TIMING_ROTATION_180 = "properties-timing-rotation-180";
    PROPERTIES_TIMING_ROTATION_270 = "properties-timing-rotation-270";
    PROPERTIES_TIMING_DIAGRAM = "properties-timing-diagram";
    PROPERTIES_TIMING_TEMPLATE = "properties-timing-template";
    PROPERTIES_TIMING_TEMPLATE_NONE = "properties-timing-template-none";
    PROPERTIES_TIMING_START = "properties-timing-start";
    PROPERTIES_TIMING_SOURCE = "properties-timing-source";
    PROPERTIES_TIMING_SOURCE_LIVE = "properties-timing-source-live";
    PROPERTIES_TIMING_SOURCE_SKELETON = "properties-timing-source-skeleton";
    PROPERTIES_TIMING_SOURCE_DRAFT = "properties-timing-source-draft";
    PROPERTIES_TIMING_SOURCE_COMMIT = "properties-timing-source-commit";
    PROPERTIES_TIMING_SOURCE_GREYED = "properties-timing-source-greyed";
    PROPERTIES_TIMING_ERROR_TITLE = "properties-timing-error-title";
    PROPERTIES_TIMING_ERROR_NOTE = "properties-timing-error-note";
    PROPERTIES_TIMING_STATE = "properties-timing-state";
    PROPERTIES_TIMING_LOCKED = "properties-timing-locked";
    PROPERTIES_TIMING_READ_ONLY_LOCKED = "properties-timing-read-only-locked";
    PROPERTIES_TIMING_READ_ONLY_SHEET = "properties-timing-read-only-sheet";
    TIMING_DRAFT_REFUSED = "timing-draft-refused";
    TIMING_DRAFT_DROPPED = "timing-draft-dropped";
    TIMING_DRAFT_DISCARDED = "timing-draft-discarded";
    TIMING_DRAFT_UNWRITTEN_AT_END = "timing-draft-unwritten-at-end";
    TIMING_DRAFT_HELD_TITLE = "timing-draft-held-title";
    TIMING_DRAFT_HELD_DETAIL = "timing-draft-held-detail";
    TIMING_DRAFT_HELD_LINE = "timing-draft-held-line";
    TIMING_DRAFT_HELD_CLOSE_NOTE = "timing-draft-held-close-note";
    TIMING_DRAFT_HELD_PROJECT_NOTE = "timing-draft-held-project-note";
    TIMING_DRAFT_HELD_QUIT_NOTE = "timing-draft-held-quit-note";
    TIMING_DRAFT_KEEP_OPEN = "timing-draft-keep-open";
    TIMING_DRAFT_DISCARD = "timing-draft-discard";
}
