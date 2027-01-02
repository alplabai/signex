use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use anyhow::Result;
use log::{Level, LevelFilter, Log, Metadata, Record, debug, error, info, warn};
use signex_i18n::RenderTranslatable;

mod capture;

pub use capture::Capture;

pub(crate) const MAX_DIAGNOSTIC_ENTRIES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticLevel {
    Error,
    Warning,
    Info,
    Debug,
    Trace,
}

impl DiagnosticLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warning => "WARN",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
            Self::Trace => "TRACE",
        }
    }
}

impl From<Level> for DiagnosticLevel {
    fn from(level: Level) -> Self {
        match level {
            Level::Error => Self::Error,
            Level::Warn => Self::Warning,
            Level::Info => Self::Info,
            Level::Debug => Self::Debug,
            Level::Trace => Self::Trace,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DiagnosticEntry {
    pub id: u64,
    pub level: DiagnosticLevel,
    pub code: String,
    pub message: String,
    /// When the record was logged (a held Info line keeps its own time).
    pub at: chrono::DateTime<chrono::Utc>,
    /// The command the row offers as a link, with what it acts on.
    pub link: Option<MessageLink>,
    /// The schematic sheet the line is about: the Document column and
    /// filter read it, and the row's Show opens it (mockup row 86).
    pub document: Option<std::path::PathBuf>,
    /// The object on `document` the line is about; Show selects it.
    pub object: Option<signex_types::schematic::SelectedItem>,
}

/// What a ring entry points at besides its text.
#[derive(Debug, Clone, Default)]
struct EntryTarget {
    link: Option<MessageLink>,
    document: Option<std::path::PathBuf>,
    object: Option<signex_types::schematic::SelectedItem>,
}

/// A command a Messages row offers as a link, carrying the document it acts
/// on: the row may name a sheet other than the one in view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageLink {
    /// Repair Pin Junctions on the sheet at this path.
    RepairPinJunctions(std::path::PathBuf),
    /// The notice that `family` is missing on the sheet at `document`
    /// (#3401): the row offers Locate font files..., Replace with another
    /// font... and Show texts (`panels::messages_row::row_actions`).
    MissingFont {
        document: std::path::PathBuf,
        family: String,
    },
}

struct SignexLogger {
    level: LevelFilter,
}

pub fn init_logging() -> Result<()> {
    init_logging_as(crate::branding::Branding::default().product_name.as_str())
}

/// [`init_logging`] for a binary launched under the product name
/// `product_name` (#2958): the first line names it.
pub fn init_logging_as(product_name: &str) -> Result<()> {
    let level = configured_level();
    log::set_boxed_logger(Box::new(SignexLogger { level }))
        .map_err(|error| anyhow::anyhow!("initialize application logger: {error}"))?;
    log::set_max_level(level);
    info!("{}", logging_initialized_line(product_name));
    Ok(())
}

/// The first line the log carries.
fn logging_initialized_line(product_name: &str) -> String {
    format!("{product_name} logging initialized")
}

pub fn log_debug(message: impl AsRef<str>) {
    debug!("{}", message.as_ref());
}

pub fn log_info(message: impl AsRef<str>) {
    info!("{}", message.as_ref());
}

/// An Info line for the log alone: technical detail Messages does not show.
pub fn log_outside_messages(message: impl AsRef<str>) {
    print_to_log_alone(Level::Info, message.as_ref());
}

/// [`log_outside_messages`] for a line the log holds only at debug level. A
/// [`log_debug`] line is in Messages too at that level.
pub fn log_debug_outside_messages(message: impl AsRef<str>) {
    print_to_log_alone(Level::Debug, message.as_ref());
}

fn print_to_log_alone(level: Level, message: &str) {
    if configured_level() >= level.to_level_filter() {
        eprintln!("[{level}] {message}");
    }
}

pub fn log_warning(message: impl AsRef<str>) {
    warn!("{}", message.as_ref());
}

/// A warning logged under `target` whose Messages row offers `link`. It is
/// the app's own wording and is kept whole, as [`log_worded_warning`] keeps
/// a line.
pub fn log_warning_with_link(target: &str, message: impl AsRef<str>, link: MessageLink) {
    let row = EntryTarget {
        link: Some(link),
        ..EntryTarget::default()
    };
    push_worded_warning(target, message.as_ref(), row);
}

/// A warning the app worded itself from the catalog. Messages keeps it
/// whole, whitespace folded: a log record is cut at 160 bytes
/// ([`compact_message`]), and a catalog line that names a path or a family
/// can carry its reason or its count past that (#3401). Its code and Source
/// are a plain [`log_warning`] line's.
pub fn log_worded_warning(message: impl AsRef<str>) {
    if configured_level() < LevelFilter::Warn {
        return;
    }
    push_worded_warning(module_path!(), message.as_ref(), EntryTarget::default());
}

/// [`log_worded_warning`] about the person's own work, met while an agent's
/// request runs: Messages holds the line, the reply does not (#3687).
pub(crate) fn log_worded_warning_for_person(message: impl AsRef<str>) {
    capture::outside(|| log_worded_warning(message));
}

/// An Info line the app worded itself from the catalog, kept whole as
/// [`log_worded_warning`] keeps a warning (#3491). Its code, Source and level
/// filter are a plain [`log_info`] line's, and like every Info line it is
/// held while an agent's edit list runs.
pub fn log_worded_info(message: impl AsRef<str>) {
    if configured_level() < LevelFilter::Info {
        return;
    }
    let rendered = message.as_ref();
    #[cfg(test)]
    SAID_ON_THREAD.with(|said| said.set(said.get() + 1));
    let code = diagnostic_code_from_target(module_path!());
    let message = rendered.split_whitespace().collect::<Vec<_>>().join(" ");
    let at = chrono::Utc::now();
    let row = EntryTarget::default();
    if hold_if_held(&code, &message, rendered, at, &row) {
        return;
    }
    push_to_ring(
        entries(),
        &NEXT_ENTRY_ID,
        (DiagnosticLevel::Info, code, message, at),
        row,
    );
    eprintln!("[INFO] {rendered}");
}

fn push_worded_warning(target: &str, rendered: &str, row: EntryTarget) {
    #[cfg(test)]
    SAID_ON_THREAD.with(|said| said.set(said.get() + 1));
    let code = diagnostic_code_from_target(target);
    let message = rendered.split_whitespace().collect::<Vec<_>>().join(" ");
    let entry = (DiagnosticLevel::Warning, code, message, chrono::Utc::now());
    push_to_ring(entries(), &NEXT_ENTRY_ID, entry, row);
    eprintln!("[WARN] {rendered}");
}

/// An Info line logged under `target` about `object` on the sheet
/// `document`: its Messages row names the sheet and offers Show (mockup
/// row 86). It is held while an agent's edit list runs, as every Info line.
pub fn log_info_at(
    target: &str,
    message: impl AsRef<str>,
    document: std::path::PathBuf,
    object: Option<signex_types::schematic::SelectedItem>,
) {
    let rendered = message.as_ref();
    #[cfg(test)]
    SAID_ON_THREAD.with(|said| said.set(said.get() + 1));
    let (code, message) = summarize_record(target, rendered);
    let at = chrono::Utc::now();
    let target = EntryTarget {
        document: Some(document),
        object,
        ..EntryTarget::default()
    };
    if hold_if_held(&code, &message, rendered, at, &target) {
        return;
    }
    push_to_ring(
        entries(),
        &NEXT_ENTRY_ID,
        (DiagnosticLevel::Info, code, message, at),
        target,
    );
    eprintln!("[INFO] {rendered}");
}

/// A warning about `object` on the sheet `document`: its Messages row names
/// the sheet and offers Show (mockup row 86). It keeps the code and Source of
/// a plain [`log_warning`] line and, like every warning, is never held.
pub fn log_warning_at(
    message: impl AsRef<str>,
    document: std::path::PathBuf,
    object: Option<signex_types::schematic::SelectedItem>,
) {
    if configured_level() < LevelFilter::Warn {
        return;
    }
    let rendered = message.as_ref();
    #[cfg(test)]
    SAID_ON_THREAD.with(|said| said.set(said.get() + 1));
    let (code, message) = summarize_record(module_path!(), rendered);
    let entry = (DiagnosticLevel::Warning, code, message, chrono::Utc::now());
    let target = EntryTarget {
        document: Some(document),
        object,
        ..EntryTarget::default()
    };
    push_to_ring(entries(), &NEXT_ENTRY_ID, entry, target);
    eprintln!("[WARN] {rendered}");
}

/// [`log_warning_at`] about a placed part: `symbol` is the unit Show selects.
pub fn log_part_warning(message: impl AsRef<str>, document: &std::path::Path, symbol: uuid::Uuid) {
    use signex_types::schematic::{SelectedItem, SelectedKind};
    let object = SelectedItem::new(symbol, SelectedKind::Symbol);
    log_warning_at(message, document.to_path_buf(), Some(object));
}

/// Tell the user which locked objects an edit passed over.
pub fn log_locked_skips(skipped: &[String]) {
    if let Some(line) = crate::app::core::event::locked_skips(skipped) {
        log_warning(line.render_en_us());
    }
}

/// Tell the user what a drag in flight would leave in place because of a
/// lock, before the drop; `held` carries the reasons `without_locked` names.
pub fn log_locked_holds(held: &[String]) {
    if held.is_empty() {
        return;
    }
    log_warning(format!(
        "Will not move when dropped: {}; unlock the locked object in Properties to move it",
        held.join(", ")
    ));
}

pub fn log_error(context: &str, error: &anyhow::Error) {
    error!("{context}: {error:#}");
}

/// [`log_error`] for a line already worded whole: a catalog message with its
/// reason, or a context and cause chain.
pub fn log_error_line(message: impl AsRef<str>) {
    error!("{}", message.as_ref());
}

/// Point every logged link that acts on the document at `from` to `to`,
/// after a rename or a Save As moved it (#2684), so a Messages row repairs
/// the sheet under its new name.
pub fn rekey_links(from: &std::path::Path, to: &std::path::Path) {
    let mut ring = entries().lock().expect("diagnostics mutex poisoned");
    rekey_entry_links(ring.iter_mut(), from, to);
}

/// [`rekey_links`] over a copy of the ring, such as the Messages panel's.
pub fn rekey_entry_links<'a>(
    entries: impl IntoIterator<Item = &'a mut DiagnosticEntry>,
    from: &std::path::Path,
    to: &std::path::Path,
) {
    for entry in entries {
        let path = match &mut entry.link {
            Some(MessageLink::RepairPinJunctions(path)) => path,
            Some(MessageLink::MissingFont { document, .. }) => document,
            None => continue,
        };
        if path.as_path() == from {
            *path = to.to_path_buf();
        }
    }
}

/// Whether `entry` is a row logged under `target` that offers `link`.
pub fn is_linked_row(entry: &DiagnosticEntry, target: &str, link: &MessageLink) -> bool {
    entry.link.as_ref() == Some(link) && entry.code == diagnostic_code_from_target(target)
}

/// The newest logged row under `target` that offers `link`.
pub fn newest_linked_row(target: &str, link: &MessageLink) -> Option<DiagnosticEntry> {
    let ring = entries().lock().expect("diagnostics mutex poisoned");
    ring.iter()
        .rev()
        .find(|entry| is_linked_row(entry, target, link))
        .cloned()
}

/// Take every logged row under `target` that offers `link` out of the ring,
/// once what it says no longer holds (#4110). The panel's copy is retired
/// by its owner.
pub fn retire_linked_rows(target: &str, link: &MessageLink) {
    let mut ring = entries().lock().expect("diagnostics mutex poisoned");
    ring.retain(|entry| !is_linked_row(entry, target, link));
}

pub fn recent_entries() -> Vec<DiagnosticEntry> {
    entries()
        .lock()
        .expect("diagnostics mutex poisoned")
        .iter()
        .cloned()
        .collect()
}

/// How many logged entries contain `needle`, installing the logger first.
/// Tests share one ring, so they compare counts before and after with a
/// needle unique to the test.
#[cfg(test)]
pub(crate) fn logged_count(needle: &str) -> usize {
    let _ = init_logging();
    recent_entries()
        .iter()
        .filter(|e| e.message.contains(needle))
        .count()
}

/// A folder whose path is over 100 bytes, so a line naming a file in it
/// carries its point past the 160-byte cut of a log record (#3489). It is
/// not created.
#[cfg(test)]
pub(crate) fn long_test_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("a-project-folder-with-a-long-name-3489-".repeat(3))
}

/// Whether a logged line names `path` and still holds `point`, the words
/// after it; Fluent's isolation marks are taken out. Installs the logger.
#[cfg(test)]
pub(crate) fn said_whole(path: &std::path::Path, point: &str) -> bool {
    let _ = init_logging();
    let path = path.display().to_string();
    recent_entries()
        .iter()
        .map(|entry| entry.message.replace(['\u{2068}', '\u{2069}'], ""))
        .any(|text| text.contains(&path) && text.contains(point))
}

#[cfg(test)]
thread_local! {
    static SAID_ON_THREAD: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many lines this thread has logged, installing the logger first. Unlike
/// the shared ring, other tests running at the same time do not move it.
#[cfg(test)]
pub(crate) fn said_on_this_thread() -> u64 {
    let _ = init_logging();
    SAID_ON_THREAD.with(std::cell::Cell::get)
}

/// Id of the most recent entry in the ring, without cloning it.
pub fn newest_entry_id() -> Option<u64> {
    entries()
        .lock()
        .expect("diagnostics mutex poisoned")
        .back()
        .map(|e| e.id)
}

/// What was logged after the entry `after` (`None`: since the start), for a
/// headless run that reports what one command did (#1932). `missed` counts
/// entries the ring already dropped, so a long command's report says it is
/// incomplete instead of silently starting late.
#[derive(Debug, Clone, Default)]
pub struct DiagnosticsDelta {
    pub entries: Vec<DiagnosticEntry>,
    pub missed: u64,
}

pub fn entries_since(after: Option<u64>) -> DiagnosticsDelta {
    delta_in(
        &entries().lock().expect("diagnostics mutex poisoned"),
        after,
    )
}

fn delta_in(ring: &VecDeque<DiagnosticEntry>, after: Option<u64>) -> DiagnosticsDelta {
    let after = after.unwrap_or(0);
    let entries: Vec<DiagnosticEntry> = ring.iter().filter(|e| e.id > after).cloned().collect();
    let missed = entries
        .first()
        .map_or(0, |first| first.id.saturating_sub(after + 1));
    DiagnosticsDelta { entries, missed }
}

pub fn configured_level() -> LevelFilter {
    *CONFIGURED_LEVEL.get_or_init(resolve_configured_level)
}

pub fn configured_level_label() -> &'static str {
    match configured_level() {
        LevelFilter::Off => "off",
        LevelFilter::Error => "error",
        LevelFilter::Warn => "warn",
        LevelFilter::Info => "info",
        LevelFilter::Debug => "debug",
        LevelFilter::Trace => "trace",
    }
}

impl Log for SignexLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        self.level >= metadata.level().to_level_filter()
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }

        #[cfg(test)]
        SAID_ON_THREAD.with(|said| said.set(said.get() + 1));
        let rendered = format!("{}", record.args());
        let (code, message) = summarize_record(record.target(), &rendered);
        let at = chrono::Utc::now();
        if record.level() == Level::Info
            && hold_if_held(&code, &message, &rendered, at, &EntryTarget::default())
        {
            return;
        }
        push_entry(DiagnosticLevel::from(record.level()), code, message, at);

        eprintln!("[{}] {rendered}", record.level());
    }

    fn flush(&self) {}
}

/// Info lines of one thread held back while an agent's edit list runs
/// (#2178): the handlers it calls say what they did, and that is only true if
/// the list lands. Only this thread's Info lines are held; warnings and errors
/// are never.
struct HeldInfo {
    code: String,
    message: String,
    rendered: String,
    at: chrono::DateTime<chrono::Utc>,
    target: EntryTarget,
}

thread_local! {
    static HELD_INFO: std::cell::RefCell<Option<Vec<HeldInfo>>> =
        const { std::cell::RefCell::new(None) };
}

fn hold_if_held(
    code: &str,
    message: &str,
    rendered: &str,
    at: chrono::DateTime<chrono::Utc>,
    target: &EntryTarget,
) -> bool {
    HELD_INFO.with(|held| {
        held.borrow_mut()
            .as_mut()
            .map(|lines| {
                lines.push(HeldInfo {
                    code: code.to_string(),
                    message: message.to_string(),
                    rendered: rendered.to_string(),
                    at,
                    target: target.clone(),
                });
            })
            .is_some()
    })
}

/// Start holding this thread's Info lines.
pub fn hold_info() {
    HELD_INFO.with(|held| *held.borrow_mut() = Some(Vec::new()));
}

/// Stop holding: show the held lines in order (`show`), or drop them.
pub fn release_held_info(show: bool) {
    let lines = HELD_INFO.with(|held| held.borrow_mut().take());
    if !show {
        return;
    }
    for line in lines.unwrap_or_default() {
        let body = (DiagnosticLevel::Info, line.code, line.message, line.at);
        push_to_ring(entries(), &NEXT_ENTRY_ID, body, line.target);
        eprintln!("[INFO] {}", line.rendered);
    }
}

static CONFIGURED_LEVEL: OnceLock<LevelFilter> = OnceLock::new();
static DIAGNOSTIC_ENTRIES: OnceLock<Mutex<VecDeque<DiagnosticEntry>>> = OnceLock::new();
static NEXT_ENTRY_ID: AtomicU64 = AtomicU64::new(1);

fn entries() -> &'static Mutex<VecDeque<DiagnosticEntry>> {
    DIAGNOSTIC_ENTRIES.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_DIAGNOSTIC_ENTRIES)))
}

/// Append an entry to the ring. The id is taken while the ring is locked,
/// so ring order is id order: a reader that remembers the newest id and
/// later keeps entries with a larger one sees exactly the entries logged
/// after that point. Taking the id before the lock let a thread that was
/// preempted in between push an older id after a newer one.
fn push_entry(
    level: DiagnosticLevel,
    code: String,
    message: String,
    at: chrono::DateTime<chrono::Utc>,
) {
    let body = (level, code, message, at);
    push_to_ring(entries(), &NEXT_ENTRY_ID, body, EntryTarget::default());
}

/// What a ring entry holds besides its id and target.
type EntryBody = (
    DiagnosticLevel,
    String,
    String,
    chrono::DateTime<chrono::Utc>,
);

/// [`push_entry`] against a given ring and id counter, so a test can hammer
/// a private ring instead of the one every other test reads.
fn push_to_ring(
    ring: &Mutex<VecDeque<DiagnosticEntry>>,
    next_id: &AtomicU64,
    (level, code, message, at): EntryBody,
    target: EntryTarget,
) {
    let mut entries = ring.lock().expect("diagnostics mutex poisoned");
    if entries.len() == MAX_DIAGNOSTIC_ENTRIES {
        entries.pop_front();
    }
    let entry = DiagnosticEntry {
        id: next_id.fetch_add(1, Ordering::Relaxed),
        level,
        code,
        message,
        at,
        link: target.link,
        document: target.document,
        object: target.object,
    };
    // The lines a request caused (#3687): only this thread's.
    capture::record(&entry);
    entries.push_back(entry);
}

fn resolve_configured_level() -> LevelFilter {
    ["SIGNEX_LOG", "RUST_LOG"]
        .into_iter()
        .find_map(|key| {
            std::env::var(key)
                .ok()
                .and_then(|value| parse_level_filter(&value))
        })
        .unwrap_or(LevelFilter::Info)
}

fn parse_level_filter(value: &str) -> Option<LevelFilter> {
    let mut global_level = None;

    for directive in value
        .split(',')
        .map(str::trim)
        .filter(|directive| !directive.is_empty())
    {
        if let Some((target, level)) = directive.split_once('=') {
            let target = target.trim();
            if matches!(target, "signex" | "signex_app") {
                return parse_level(level.trim());
            }
            continue;
        }

        if global_level.is_none() {
            global_level = parse_level(directive);
        }
    }

    global_level
}

fn parse_level(level: &str) -> Option<LevelFilter> {
    match level.trim().to_ascii_lowercase().as_str() {
        "off" => Some(LevelFilter::Off),
        "error" => Some(LevelFilter::Error),
        "warn" | "warning" => Some(LevelFilter::Warn),
        "info" => Some(LevelFilter::Info),
        "debug" => Some(LevelFilter::Debug),
        "trace" => Some(LevelFilter::Trace),
        _ => None,
    }
}

fn summarize_record(target: &str, rendered: &str) -> (String, String) {
    if let Some(summary) = summarize_graphics_record(rendered) {
        return summary;
    }

    let code = diagnostic_code_from_target(target);
    let message = compact_message(rendered);
    (code, message)
}

fn summarize_graphics_record(rendered: &str) -> Option<(String, String)> {
    if rendered.contains("Selected: AdapterInfo") {
        let adapter =
            extract_named_field(rendered, "name").unwrap_or_else(|| "Unknown adapter".to_string());
        let backend = extract_named_field(rendered, "backend")
            .unwrap_or_else(|| "Unknown backend".to_string());
        return Some((
            "GPU-ADAPTER-SELECTED".to_string(),
            format!("Graphics adapter selected: {adapter} ({backend})"),
        ));
    }

    if rendered.contains("Available formats:") {
        let formats = extract_bracket_items(rendered);
        let preview = join_preview(&formats, 4);
        let suffix = if formats.len() > 4 { "..." } else { "" };
        return Some((
            "GPU-SURFACE-FORMATS".to_string(),
            format!("Surface formats available: {}{}", preview, suffix),
        ));
    }

    if rendered.contains("Available alpha modes:") {
        let modes = extract_bracket_items(rendered);
        let preview = join_preview(&modes, 4);
        return Some((
            "GPU-ALPHA-MODES".to_string(),
            format!("Surface alpha modes available: {preview}"),
        ));
    }

    None
}

pub(crate) fn diagnostic_code_from_target(target: &str) -> String {
    let normalized = target
        .split("::")
        .flat_map(|part| part.split(':'))
        .filter(|part| !part.is_empty())
        .map(|part| part.replace(|ch: char| !ch.is_ascii_alphanumeric(), "_"))
        .map(|part| part.to_ascii_uppercase())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();

    if normalized.is_empty() {
        "APP-EVENT".to_string()
    } else {
        normalized.join("-")
    }
}

pub(crate) fn compact_message(rendered: &str) -> String {
    let compact = rendered.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.len() <= 160 {
        compact
    } else {
        format!(
            "{}...",
            crate::text_trunc::prefix_within_bytes(&compact, 157)
        )
    }
}

fn extract_named_field(rendered: &str, field_name: &str) -> Option<String> {
    let marker = format!("{field_name}: ");
    let start = rendered.find(&marker)? + marker.len();
    let rest = &rendered[start..];
    if let Some(stripped) = rest.strip_prefix('"') {
        let end = stripped.find('"')?;
        return Some(stripped[..end].to_string());
    }
    let end = rest.find([',', '\n', '}']).unwrap_or(rest.len());
    Some(rest[..end].trim().to_string())
}

fn extract_bracket_items(rendered: &str) -> Vec<String> {
    let Some(start) = rendered.find('[') else {
        return Vec::new();
    };
    let Some(end) = rendered.rfind(']').filter(|&end| end > start) else {
        return Vec::new();
    };

    rendered[start + 1..end]
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn join_preview(items: &[String], max_items: usize) -> String {
    items
        .iter()
        .take(max_items)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod compact_message_tests {
    use super::{compact_message, summarize_graphics_record};

    const LIMIT: usize = 160;

    /// A "]" before the first "[" lists nothing instead of panicking in the
    /// logger (#3749).
    #[test]
    fn a_closing_bracket_before_the_opening_one_lists_nothing() {
        let (_, line) = summarize_graphics_record("Available formats: ] then [")
            .expect("a surface formats line");
        assert_eq!(line, "Surface formats available: ");
    }

    #[test]
    fn short_message_is_unchanged() {
        assert_eq!(compact_message("a  b\nc"), "a b c");
    }

    #[test]
    fn multibyte_char_straddling_byte_157_does_not_panic() {
        // 156 ASCII bytes, then 'ç' (2 bytes) at bytes 156..158, so byte 157
        // is inside the character.
        let msg = format!("{}ç{}", "a".repeat(156), "b".repeat(20));
        let out = compact_message(&msg);
        assert!(out.len() <= LIMIT, "len {}", out.len());
        assert!(out.ends_with("..."));
    }

    #[test]
    fn emoji_straddling_the_cut_does_not_panic() {
        // 155 ASCII bytes, then a 4-byte emoji at bytes 155..159.
        let msg = format!("{}😀{}", "a".repeat(155), "b".repeat(20));
        let out = compact_message(&msg);
        assert!(out.len() <= LIMIT, "len {}", out.len());
        assert!(out.ends_with("..."));
    }

    #[test]
    fn ascii_truncation_keeps_the_same_visible_limit() {
        let out = compact_message(&"x".repeat(500));
        assert_eq!(out.len(), LIMIT);
        assert!(out.ends_with("..."));
    }

    #[test]
    fn a_rebound_row_line_keeps_its_outcome_after_compaction() {
        use crate::library::drift::{VERSION_NOT_STAMPED, rebound_row_warning};
        let lib_id = format!("{}:{}", uuid::Uuid::now_v7(), uuid::Uuid::now_v7());
        let line = rebound_row_warning("U100", uuid::Uuid::now_v7(), &lib_id, VERSION_NOT_STAMPED);
        assert!(line.len() > LIMIT, "worst case must need compacting");
        let out = compact_message(&line);
        assert!(out.contains(VERSION_NOT_STAMPED), "{out}");
    }
}

#[cfg(test)]
mod ring_order_tests {
    use super::*;

    /// Tests remember `newest_entry_id()` and then count entries with a
    /// larger id. That only works if the ring is in id order even when many
    /// threads log at once (#1452). Runs on a private ring so it cannot
    /// evict entries other tests are waiting to read.
    #[test]
    fn ring_order_is_id_order_under_concurrent_logging() {
        let ring = Mutex::new(VecDeque::with_capacity(MAX_DIAGNOSTIC_ENTRIES));
        let next_id = AtomicU64::new(1);
        std::thread::scope(|scope| {
            for t in 0..8 {
                let (ring, next_id) = (&ring, &next_id);
                scope.spawn(move || {
                    for i in 0..2_000 {
                        push_to_ring(
                            ring,
                            next_id,
                            (
                                DiagnosticLevel::Warning,
                                "test".to_owned(),
                                format!("ring-order {t}/{i}"),
                                chrono::Utc::now(),
                            ),
                            EntryTarget::default(),
                        );
                    }
                });
            }
        });
        let ring = ring.lock().expect("ring");
        let ids: Vec<u64> = ring.iter().map(|e| e.id).collect();
        // #1932: a delta from an entry the ring dropped says how many it lost.
        let delta = delta_in(&ring, Some(10));
        assert_eq!(delta.entries.len(), MAX_DIAGNOSTIC_ENTRIES);
        assert_eq!(delta.missed, ids[0] - 11);
        let newest = delta_in(&ring, Some(ids[ids.len() - 2]));
        assert_eq!((newest.entries.len(), newest.missed), (1, 0));
        assert_eq!(ids.len(), MAX_DIAGNOSTIC_ENTRIES);
        assert!(
            ids.windows(2).all(|pair| pair[0] < pair[1]),
            "the ring must be in strictly increasing id order"
        );
    }

    /// A test that compares line counts reads its own thread's count, so
    /// tests logging beside it in the same process cannot move it (#2544).
    #[test]
    fn another_threads_lines_leave_this_threads_count_alone() {
        let before = said_on_this_thread();
        if configured_level() < LevelFilter::Warn {
            return;
        }
        std::thread::spawn(|| log_warning("said on another thread (#2544)"))
            .join()
            .expect("logging thread");
        assert_eq!(said_on_this_thread(), before);
        log_warning("said on this thread (#2544)");
        assert_eq!(said_on_this_thread(), before + 1);
    }

    /// #2958: the line `init_logging_as` logs names the launch's product;
    /// the zero-argument form still says Signex.
    #[test]
    fn the_first_log_line_names_the_product() {
        assert_eq!(
            logging_initialized_line("Acme EDA"),
            "Acme EDA logging initialized"
        );
        assert_eq!(
            logging_initialized_line(&crate::branding::Branding::default().product_name),
            "Signex logging initialized"
        );
    }
}

#[cfg(test)]
mod entry_target_tests {
    use super::*;
    use signex_types::schematic::{SelectedItem, SelectedKind};

    fn logged(needle: &str) -> Vec<DiagnosticEntry> {
        let _ = init_logging();
        recent_entries()
            .into_iter()
            .filter(|e| e.message.contains(needle))
            .collect()
    }

    /// Mockup row 86: a line about an object names its sheet and the object,
    /// and an Info line held through an agent's edit list keeps both.
    #[test]
    fn a_line_about_an_object_keeps_its_sheet_and_object() {
        let sheet = std::path::PathBuf::from("/w/p/power.snxsch");
        let item = SelectedItem::new(uuid::Uuid::now_v7(), SelectedKind::Symbol);
        let needle = format!("entry-target {}", item.uuid);
        log_info_at("signex::find_similar", &needle, sheet.clone(), Some(item));
        let found = logged(&needle);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].level, DiagnosticLevel::Info);
        assert_eq!(found[0].document.as_deref(), Some(sheet.as_path()));
        assert_eq!(found[0].object, Some(item));
        assert_eq!(found[0].link, None);

        let held = format!("held {needle}");
        hold_info();
        log_info_at("signex::find_similar", &held, sheet.clone(), Some(item));
        assert!(logged(&held).is_empty(), "held while the list runs");
        release_held_info(true);
        let found = logged(&held);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].document.as_deref(), Some(sheet.as_path()));
        assert_eq!(found[0].object, Some(item));
    }

    /// Mockup row 86: a warning that names a part carries its sheet and the
    /// part, keeps the code a plain warning has, and is not held while an
    /// agent's edit list runs.
    #[test]
    fn a_warning_about_a_part_keeps_its_sheet_and_part() {
        let sheet = std::path::PathBuf::from("/w/p/charger.snxsch");
        let symbol = uuid::Uuid::now_v7();
        let needle = format!("part-warning {symbol}");
        let plain = format!("plain {needle}");
        let _ = init_logging();
        log_warning(&plain);
        hold_info();
        log_part_warning(&needle, &sheet, symbol);
        let found = logged(&needle);
        release_held_info(true);
        let found: Vec<_> = found.into_iter().filter(|e| e.message == needle).collect();
        assert_eq!(found.len(), 1, "a warning is never held");
        assert_eq!(found[0].level, DiagnosticLevel::Warning);
        assert_eq!(found[0].document.as_deref(), Some(sheet.as_path()));
        assert_eq!(
            found[0].object,
            Some(SelectedItem::new(symbol, SelectedKind::Symbol))
        );
        assert_eq!(found[0].code, logged(&plain)[0].code);
    }

    /// A plain log line names no document or object.
    #[test]
    fn a_plain_line_names_no_document() {
        let needle = format!("plain-line {}", uuid::Uuid::now_v7());
        let _ = init_logging();
        log_warning(&needle);
        let found = logged(&needle);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].document.clone(), found[0].object), (None, None));
    }

    /// #3491: a worded Info line is kept whole, whitespace folded, with a
    /// plain Info line's level and code, and is held like one.
    #[test]
    fn a_worded_info_line_is_kept_whole_and_held_like_info() {
        let needle = format!("worded-info {}", uuid::Uuid::now_v7());
        let plain = format!("plain {needle}");
        let long = format!("{needle}  {}\nend of the line", "x".repeat(200));
        let _ = init_logging();
        log_info(&plain);
        hold_info();
        log_worded_info(&long);
        let while_held = logged(&format!("{needle} x"));
        release_held_info(true);
        assert!(while_held.is_empty(), "held while the list runs");
        let found = logged(&format!("{needle} x"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].level, DiagnosticLevel::Info);
        assert!(
            found[0].message.ends_with("x end of the line"),
            "kept whole"
        );
        assert_eq!(found[0].code, logged(&plain)[0].code);
    }
}
