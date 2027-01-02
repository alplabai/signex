//! Parsing and checking a command's operands from text (#1934): the
//! `key=value` pairs a CLI or an agent passes, validated against the
//! command's descriptor in the catalog. Pure: nothing here runs a command.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use signex_commands::catalog::MAX_TARGETS;
use signex_i18n::{MessageId, RenderTranslatable, Translatable, ids};
use signex_types::format::mm_as_stored_nm;
use signex_types::typed_point::{PointRefused, is_bracketed_point, split_typed_point};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::core::operand_value::OperandValues;
use crate::app::core::sheet_target::sheet_targets;
use crate::app::document_ids::DocumentTarget;
use crate::command::catalog::{
    InstalledCatalog, Operand, OperandKind, ids_take_designators, ids_take_item_refs,
    ids_take_part_texts, names_its_objects_or_none,
};
use crate::keymap::AppCommandId;

use super::CommandArgs;
use super::args::Operands;

pub use crate::app::core::operand_value::OperandValue;

/// Why operands were refused; every variant names the operand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperandError {
    /// An argument that is not `key=value`.
    Malformed(String),
    /// The command takes no operand of that name.
    Unknown { command: String, operand: String },
    /// A required operand was not given.
    Missing { command: String, operand: String },
    /// The same operand was given twice.
    Duplicate(String),
    /// The value is not of the operand's kind.
    Invalid {
        operand: String,
        expected: ExpectedForm,
        got: String,
    },
    /// A target list longer than [`MAX_TARGETS`].
    TooMany { operand: String, max: usize },
    /// A number typed with a comma (#2182): refused with
    /// [`signex_types::measure::COMMA_DECIMAL_REASON`], never guessed at.
    CommaDecimal { operand: String, got: String },
}

impl OperandError {
    /// The refusal of `got`, typed for number operand `operand`, when it
    /// holds a comma.
    pub(crate) fn comma_decimal(operand: &str, got: &str) -> Option<Self> {
        signex_types::measure::is_comma_decimal(got).then(|| Self::CommaDecimal {
            operand: operand.to_string(),
            got: got.to_string(),
        })
    }
}

/// The form a refused operand value must have: one catalog line each
/// (`command_operands.ftl`), shared by every command whose operand has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpectedForm {
    Point,
    PointOrPinRef,
    PointInRange,
    /// A typed point in none of the accepted forms (#2182): mismatched
    /// brackets, a coordinate missing or extra, or two forms mixed.
    PointForms,
    /// A list of points (`;`) where one point is taken (#2182).
    SinglePoint,
    RightAngle,
    Turn,
    PlainText,
    NonEmptyText,
    PlainPath,
    AbsolutePath,
    Bool,
    Color,
    PlainDocument,
    Document,
    Length,
    Uuids,
}

impl ExpectedForm {
    /// Every form, for the catalog tests.
    #[cfg(test)]
    pub(crate) const ALL: [Self; 17] = [
        Self::Point,
        Self::PointOrPinRef,
        Self::PointInRange,
        Self::PointForms,
        Self::SinglePoint,
        Self::RightAngle,
        Self::Turn,
        Self::PlainText,
        Self::NonEmptyText,
        Self::PlainPath,
        Self::AbsolutePath,
        Self::Bool,
        Self::Color,
        Self::PlainDocument,
        Self::Document,
        Self::Length,
        Self::Uuids,
    ];

    /// The catalog line that says this form.
    pub fn message_id(self) -> MessageId {
        match self {
            Self::Point => ids::COMMAND_OPERAND_FORM_POINT,
            Self::PointOrPinRef => ids::COMMAND_OPERAND_FORM_POINT_OR_PIN_REF,
            Self::PointInRange => ids::COMMAND_OPERAND_FORM_POINT_IN_RANGE,
            Self::PointForms => ids::COMMAND_OPERAND_FORM_POINT_FORMS,
            Self::SinglePoint => ids::COMMAND_OPERAND_FORM_SINGLE_POINT,
            Self::RightAngle => ids::COMMAND_OPERAND_FORM_RIGHT_ANGLE,
            Self::Turn => ids::COMMAND_OPERAND_FORM_TURN,
            Self::PlainText => ids::COMMAND_OPERAND_FORM_PLAIN_TEXT,
            Self::NonEmptyText => ids::COMMAND_OPERAND_FORM_NON_EMPTY_TEXT,
            Self::PlainPath => ids::COMMAND_OPERAND_FORM_PLAIN_PATH,
            Self::AbsolutePath => ids::COMMAND_OPERAND_FORM_ABSOLUTE_PATH,
            Self::Bool => ids::COMMAND_OPERAND_FORM_BOOL,
            Self::Color => ids::COMMAND_OPERAND_FORM_COLOR,
            Self::PlainDocument => ids::COMMAND_OPERAND_FORM_PLAIN_DOCUMENT,
            Self::Document => ids::COMMAND_OPERAND_FORM_DOCUMENT,
            Self::Length => ids::COMMAND_OPERAND_FORM_LENGTH,
            Self::Uuids => ids::COMMAND_OPERAND_FORM_UUIDS,
        }
    }
}

impl OperandError {
    /// The refusal as a catalog line (#3673). Output that leaves the screen
    /// (an agent reply, a headless result, the Command Log) renders it in
    /// en-US.
    pub fn reason(&self) -> Translatable {
        self.reason_with(&mut str::to_owned)
    }

    /// The refusal as en-US text, for output that leaves the screen. It
    /// repeats every value as given (#3692): the plain rendering drops
    /// U+2068/U+2069, so a value holding one goes in as a stand-in and is put
    /// back after.
    pub fn render_en_us(&self) -> String {
        let mut held = Vec::new();
        let reason = self.reason_with(&mut |text| hold(text, &mut held));
        let line = reason.render_en_us();
        if held.is_empty() {
            return line;
        }
        put_back(&line, &held)
    }

    /// [`Self::reason`] with each text argument passed through `text`.
    fn reason_with(&self, text: &mut dyn FnMut(&str) -> String) -> Translatable {
        match self {
            Self::Malformed(argument) => {
                Translatable::new(ids::COMMAND_OPERAND_MALFORMED).arg("argument", text(argument))
            }
            Self::Unknown { command, operand } => Translatable::new(ids::COMMAND_OPERAND_UNKNOWN)
                .arg("command", text(command))
                .arg("operand", text(operand)),
            Self::Missing { command, operand } => Translatable::new(ids::COMMAND_OPERAND_MISSING)
                .arg("command", text(command))
                .arg("operand", text(operand)),
            Self::Duplicate(operand) => {
                Translatable::new(ids::COMMAND_OPERAND_DUPLICATE).arg("operand", text(operand))
            }
            Self::Invalid {
                operand,
                expected,
                got,
            } => Translatable::new(ids::COMMAND_OPERAND_INVALID)
                .arg("operand", text(operand))
                .arg("expected", Translatable::new(expected.message_id()))
                .arg("got", text(got)),
            // As text: a count argument would be grouped (`10,000`).
            Self::TooMany { operand, max } => Translatable::new(ids::COMMAND_OPERAND_TOO_MANY)
                .arg("operand", text(operand))
                .arg("max", max.to_string()),
            Self::CommaDecimal { operand, got } => {
                Translatable::new(ids::COMMAND_OPERAND_COMMA_DECIMAL)
                    .arg("operand", text(operand))
                    .arg("got", text(got))
            }
        }
    }
}

/// Noncharacters that bracket a stand-in's index; the catalog holds neither.
const STAND_IN_OPEN: char = '\u{FDD0}';
const STAND_IN_CLOSE: char = '\u{FDD1}';

/// `text`, or a stand-in for it in `held` when the plain rendering would
/// change it: it holds an isolation mark, or a stand-in bracket.
fn hold(text: &str, held: &mut Vec<String>) -> String {
    if !text.contains(['\u{2068}', '\u{2069}', STAND_IN_OPEN]) {
        return text.to_owned();
    }
    held.push(text.to_owned());
    format!("{STAND_IN_OPEN}{}{STAND_IN_CLOSE}", held.len() - 1)
}

/// `line` with each stand-in replaced by the value it holds.
fn put_back(line: &str, held: &[String]) -> String {
    let mut parts = line.split(STAND_IN_OPEN);
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (index, tail) = part.split_once(STAND_IN_CLOSE).unwrap_or(("", part));
        let value = index.parse::<usize>().ok().and_then(|i| held.get(i));
        out.push_str(value.map_or("", String::as_str));
        out.push_str(tail);
    }
    out
}

/// The en-US catalog line, for a caller that wants the error as text.
impl std::fmt::Display for OperandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.render_en_us())
    }
}

impl std::error::Error for OperandError {}

impl Signex {
    /// The operands of `command` from `key=value` arguments, checked against
    /// the descriptor in its row of the catalog this app was built with.
    ///
    /// # Errors
    ///
    /// The operand that does not fit the command's row, by name.
    pub fn parse_operands(
        &self,
        command: &AppCommandId,
        args: &[&str],
    ) -> Result<CommandArgs, OperandError> {
        parse_operands(self, command, args)
    }
}

fn parse_operands(
    app: &Signex,
    command: &AppCommandId,
    args: &[&str],
) -> Result<CommandArgs, OperandError> {
    CommandArgs::parse_operands_in(app.commands.catalog(), command, args)
}

impl CommandArgs {
    /// [`Signex::parse_operands`] by the built-in rows, for the tests that name
    /// a built-in id.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn parse_operands(command: &AppCommandId, args: &[&str]) -> Result<Self, OperandError> {
        Self::parse_operands_in(crate::command::catalog::built_in_rows(), command, args)
    }

    /// The operands of `command` from `key=value` arguments, checked against
    /// the descriptor in its row of `catalog`: an unknown name, a missing
    /// required one, a repeated one or a value of the wrong form is an error
    /// naming it.
    pub(crate) fn parse_operands_in(
        catalog: &InstalledCatalog,
        command: &AppCommandId,
        args: &[&str],
    ) -> Result<Self, OperandError> {
        let schema = (catalog.row(command.as_str())).map_or(&[][..], |meta| meta.operands);
        let mut values = BTreeMap::new();
        let mut texts = BTreeMap::new();
        for arg in args {
            let (name, text) = arg
                .split_once('=')
                .ok_or_else(|| OperandError::Malformed((*arg).to_string()))?;
            let operand =
                schema
                    .iter()
                    .find(|op| op.name == name)
                    .ok_or_else(|| OperandError::Unknown {
                        command: command.as_str().to_string(),
                        operand: name.to_string(),
                    })?;
            let named =
                ids_take_designators(command.as_str()) || ids_take_item_refs(command.as_str());
            let value = if operand.name == "ids" && named {
                parse_footprint_ids(text)?
            } else if operand.name == "ids" && ids_take_part_texts(command.as_str()) {
                parse_sheet_targets(text)?
            } else {
                parse_value(operand, text)?
            };
            if values.insert(name.to_string(), value).is_some() {
                return Err(OperandError::Duplicate(name.to_string()));
            }
            texts.insert(name.to_string(), kept_text(operand, text));
        }
        let names_objects = !values.is_empty() && names_its_objects_or_none(command.as_str());
        if let Some(op) = schema.iter().find(|op| {
            let needed = op.required || (names_objects && matches!(op.name, "document" | "ids"));
            needed && !values.contains_key(op.name)
        }) {
            return Err(OperandError::Missing {
                command: command.as_str().to_string(),
                operand: op.name.to_string(),
            });
        }
        Ok(Self {
            operands: Operands { values, texts },
            ..Self::none()
        })
    }

    /// These arguments of `command`, which name no document, with the one at
    /// `file` that the command took for itself: for a run that starts again
    /// and must not take another. `None` when the row of `command` in
    /// `catalog` takes none.
    pub(crate) fn with_document(
        &self,
        catalog: &InstalledCatalog,
        command: &AppCommandId,
        file: &Path,
    ) -> Option<Self> {
        let given = self.operand_texts().iter();
        let mut texts: Vec<String> = given.map(|(name, text)| format!("{name}={text}")).collect();
        texts.push(format!("document={}", file.display()));
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        let named = Self::parse_operands_in(catalog, command, &texts).ok()?;
        Some(Self {
            context: self.context.clone(),
            ..named
        })
    }

    /// Each operand as given, a bracketed point as its canonical `x,y`
    /// (#2182), by name.
    pub(crate) fn operand_texts(&self) -> &BTreeMap<String, String> {
        &self.operands.texts
    }

    /// The operands as parsed, for a planning function of the core.
    pub(crate) fn operand_values(&self) -> &OperandValues {
        &self.operands.values
    }

    /// The operand `name` as parsed, `None` when it was not given.
    pub fn operand(&self, name: &str) -> Option<&OperandValue> {
        self.operands.values.get(name)
    }

    /// The uuids the targets operand `name` names, `None` when it was not
    /// given.
    pub(crate) fn targets(&self, name: &str) -> Option<&[Uuid]> {
        match self.operand(name) {
            Some(OperandValue::Targets(ids)) => Some(ids),
            _ => None,
        }
    }

    /// Whether any operand was given.
    pub(crate) fn has_operands(&self) -> bool {
        !self.operands.values.is_empty()
    }
}

/// The text operand `name` as given; `None` when it is left out or not text.
/// The one reader the operand handlers share.
pub(crate) fn operand_str<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// The first required operand of `command` that a headless run with none
/// cannot do without. Without it the no-operand form only arms a tool or opens
/// a picker, and would be reported as run. A `path` is a dialog answer a
/// headless run gives through its answers, so it is not asked for here. A
/// command that fills its operands from the session's selection asks for
/// none (`translator::runs_on_the_session_selection`).
pub(crate) fn missing_headless_operand(
    catalog: &InstalledCatalog,
    command: &AppCommandId,
) -> Option<&'static str> {
    if super::translator::runs_on_the_session_selection(command.as_str()) {
        return None;
    }
    catalog
        .row(command.as_str())?
        .operands
        .iter()
        .find(|op| op.required && op.kind != OperandKind::Path)
        .map(|op| op.name)
}

fn parse_value(operand: &Operand, text: &str) -> Result<OperandValue, OperandError> {
    let invalid = |expected: ExpectedForm| OperandError::Invalid {
        operand: operand.name.to_string(),
        expected,
        got: text.to_string(),
    };
    // `+ 0.0` turns -0 into 0.
    let number = |s: &str| {
        s.trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .map(|n| n + 0.0)
    };
    // One number with a comma (`1,27`, `1,000`) is refused with the reason
    // (#2182); a point splits on its comma first, so `x,y` is not one.
    let is_number = matches!(
        operand.kind,
        OperandKind::Angle | OperandKind::Turn | OperandKind::Length
    );
    if is_number && let Some(refused) = OperandError::comma_decimal(operand.name, text) {
        return Err(refused);
    }
    // `x,y`, `(x,y)`, `[x,y]` or `[x y]` (#2182); anything else is a pin
    // reference.
    let is_coordinate = text.contains(',') || is_bracketed_point(text);
    match operand.kind {
        // A lone number (`1.5`) is a mistyped coordinate, not a pin reference.
        OperandKind::Point if !is_coordinate && is_number_pair(text.trim()) => {
            Err(invalid(ExpectedForm::Point))
        }
        OperandKind::Point if !is_coordinate => {
            pin_ref(text).ok_or_else(|| invalid(ExpectedForm::PointOrPinRef))
        }
        OperandKind::Point => {
            let (x, y) = match split_typed_point(text) {
                Ok(pair) => pair,
                Err(why) => {
                    return bracketed_pin_ref(text)
                        .ok_or_else(|| point_refused(operand.name, text, why));
                }
            };
            // A coordinate the document cannot store as nm would make it unsaveable.
            let storable = |n: Option<f64>| n.filter(|mm| mm_as_stored_nm(*mm).is_some());
            match (storable(number(x)), storable(number(y))) {
                (Some(x), Some(y)) => Ok(OperandValue::Point(x, y)),
                _ => Err(invalid(ExpectedForm::PointInRange)),
            }
        }
        // The pre-placement form offers 0, 90, 180 and 270 only, so a right
        // angle is stored in that form (-90 reads as 270, 360 as 0).
        OperandKind::Angle => number(text)
            .filter(|deg| deg % 90.0 == 0.0 && deg.abs() <= 360.0)
            .map(|deg| OperandValue::Angle(deg.rem_euclid(360.0) + 0.0))
            .ok_or_else(|| invalid(ExpectedForm::RightAngle)),
        // A view turn keeps its sign: -90 is a quarter turn counter-clockwise.
        OperandKind::Turn => number(text)
            .filter(|deg| deg.abs() <= 360.0)
            .map(OperandValue::Angle)
            .ok_or_else(|| invalid(ExpectedForm::Turn)),
        OperandKind::Text if text.chars().any(char::is_control) => {
            Err(invalid(ExpectedForm::PlainText))
        }
        OperandKind::Text if text.trim().is_empty() && operand.required => {
            Err(invalid(ExpectedForm::NonEmptyText))
        }
        OperandKind::Text => Ok(OperandValue::Text(text.to_string())),
        OperandKind::Path if text.chars().any(char::is_control) => {
            Err(invalid(ExpectedForm::PlainPath))
        }
        OperandKind::Path if Path::new(text).is_absolute() => {
            Ok(OperandValue::Path(text.to_string()))
        }
        OperandKind::Path => Err(invalid(ExpectedForm::AbsolutePath)),
        OperandKind::Bool => match text {
            "true" => Ok(OperandValue::Bool(true)),
            "false" => Ok(OperandValue::Bool(false)),
            _ => Err(invalid(ExpectedForm::Bool)),
        },
        OperandKind::Color => parse_color(text).ok_or_else(|| invalid(ExpectedForm::Color)),
        // `DocumentTarget::parse` refuses a control character first, too.
        OperandKind::Document if text.chars().any(char::is_control) => {
            Err(invalid(ExpectedForm::PlainDocument))
        }
        OperandKind::Document => DocumentTarget::parse(text)
            .map(OperandValue::Document)
            .map_err(|_| invalid(ExpectedForm::Document)),
        // A length the document cannot store as nm would be unusable.
        OperandKind::Length => number(text)
            .filter(|mm| *mm > 0.0 && mm_as_stored_nm(*mm).is_some())
            .map(OperandValue::Length)
            .ok_or_else(|| invalid(ExpectedForm::Length)),
        OperandKind::Targets => parse_targets(operand.name, text).map(OperandValue::Targets),
    }
}

/// The one parser of a uuid list (#2326): `uuid,uuid,..`, empty parts
/// skipped, a repeated uuid kept at its first place; refused when empty,
/// longer than [`MAX_TARGETS`] or holding anything but a uuid.
pub(crate) fn parse_targets(operand: &str, text: &str) -> Result<Vec<Uuid>, OperandError> {
    let invalid = |got: &str| OperandError::Invalid {
        operand: operand.to_string(),
        expected: ExpectedForm::Uuids,
        got: got.to_string(),
    };
    let parts: Vec<&str> = text
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        return Err(invalid(text));
    }
    if parts.len() > MAX_TARGETS {
        return Err(OperandError::TooMany {
            operand: operand.to_string(),
            max: MAX_TARGETS,
        });
    }
    let mut seen = HashSet::with_capacity(parts.len());
    let mut ids = Vec::with_capacity(parts.len());
    for part in parts {
        let id = Uuid::parse_str(part).map_err(|_| invalid(part))?;
        if seen.insert(id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// An `ids` list whose entries may also be texts of parts
/// (`IDS_TAKE_PART_TEXTS`, [`sheet_targets`]). Refused as a uuid list is.
fn parse_sheet_targets(text: &str) -> Result<OperandValue, OperandError> {
    let invalid = |got: &str| OperandError::Invalid {
        operand: "ids".to_string(),
        expected: ExpectedForm::Uuids,
        got: got.to_string(),
    };
    let targets = sheet_targets(text).map_err(|entry| invalid(&entry))?;
    if targets.is_empty() {
        return Err(invalid(text));
    }
    if targets.len() > MAX_TARGETS {
        return Err(OperandError::TooMany {
            operand: "ids".to_string(),
            max: MAX_TARGETS,
        });
    }
    Ok(OperandValue::of_sheet_targets(targets))
}

/// A footprint `ids` list, uuids or designators (`IDS_TAKE_DESIGNATORS`),
/// or an item list that also takes pad references (`IDS_TAKE_ITEM_REFS`):
/// all uuids are targets, as [`parse_targets`] reads them; a list with a
/// designator in it stays text, which the handler resolves on its board.
/// Refused as a uuid list is when empty or too long.
fn parse_footprint_ids(text: &str) -> Result<OperandValue, OperandError> {
    match parse_targets("ids", text) {
        Ok(ids) => Ok(OperandValue::Targets(ids)),
        Err(OperandError::Invalid { .. })
            if !text.chars().any(char::is_control)
                && text.split(',').any(|part| !part.trim().is_empty()) =>
        {
            Ok(OperandValue::Text(text.to_string()))
        }
        Err(error) => Err(error),
    }
}

/// Whether both sides of the first `.` are numbers (`1.5`, `10.16`).
fn is_number_pair(text: &str) -> bool {
    text.split_once('.')
        .is_some_and(|(a, b)| a.parse::<f64>().is_ok() && b.parse::<f64>().is_ok())
        || text.parse::<f64>().is_ok()
}

/// The text the Command Log and the journals keep for operand `text`: a
/// point typed in a bracket form as its canonical `x,y` (#2182), anything
/// else as given.
fn kept_text(operand: &Operand, text: &str) -> String {
    match split_typed_point(text) {
        Ok((x, y)) if operand.kind == OperandKind::Point && is_bracketed_point(text) => {
            format!("{x},{y}")
        }
        _ => text.to_string(),
    }
}

/// The refusal of `got`, typed for point operand `operand`: a spaced pair
/// with decimal commas gets the decimal reason, a list of points says one
/// point is taken, any other malformed point names the accepted forms.
fn point_refused(operand: &str, got: &str, why: PointRefused) -> OperandError {
    let expected = match why {
        PointRefused::CommaDecimal => {
            return OperandError::CommaDecimal {
                operand: operand.to_string(),
                got: got.to_string(),
            };
        }
        PointRefused::PointList => ExpectedForm::SinglePoint,
        PointRefused::UnmatchedBrackets
        | PointRefused::MissingCoordinate
        | PointRefused::ExtraCoordinate
        | PointRefused::MixedForm => ExpectedForm::PointForms,
    };
    OperandError::Invalid {
        operand: operand.to_string(),
        expected,
        got: got.to_string(),
    }
}

/// `<designator>.<pin>` or `<sheet name>.<entry name>`, split at the first `.`
/// (an entry or pin name may contain a `.`, a designator or sheet name may
/// not); neither side empty, no control characters. The value is trimmed; a
/// space inside a name (`Power Stage.VIN`) stays.
fn pin_ref(text: &str) -> Option<OperandValue> {
    let (designator, pin) = text.trim().split_once('.')?;
    let clean = |s: &str| !s.is_empty() && !s.chars().any(char::is_control);
    (clean(designator) && clean(pin)).then(|| OperandValue::PinRef {
        designator: designator.to_string(),
        pin: pin.to_string(),
    })
}

/// [`pin_ref`] of a sheet or designator whose name opens with a bracket
/// (`(PSU).VIN`, `[A].SDA`, `(old) PSU.VIN`): the text before the first `.`
/// opens with a bracket that it also closes, round a non-empty name, and
/// holds no other bracket or comma. A malformed point (`[5.08 10.16`,
/// `[1.5]`, `(1.5 2)`) is not one: its bracket closes after the first `.`.
fn bracketed_pin_ref(text: &str) -> Option<OperandValue> {
    let (designator, _) = text.trim().split_once('.')?;
    let close = match designator.chars().next()? {
        '(' => ')',
        '[' => ']',
        _ => return None,
    };
    let (inside, after) = designator[1..].split_once(close)?;
    let plain = |s: &str| !s.contains(['(', ')', '[', ']', ',']);
    (!inside.trim().is_empty() && plain(inside) && plain(after))
        .then(|| pin_ref(text))
        .flatten()
}

/// `#rrggbb` or `rrggbb`: six hex digits, nothing else.
fn parse_color(text: &str) -> Option<OperandValue> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some(OperandValue::Color(channel(0)?, channel(2)?, channel(4)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::catalog::{
        CommandMetadata, OperandKind, all_command_ids, metadata_for_str,
    };

    fn parse(id: &str, args: &[&str]) -> Result<CommandArgs, OperandError> {
        CommandArgs::parse_operands(&AppCommandId::new(id).unwrap(), args)
    }

    #[test]
    fn a_label_parses_its_operands() {
        let args = parse(
            "place_net_label",
            &["at=10.16,5.08", "text=VCC", "rotation=90"],
        )
        .unwrap();
        assert_eq!(args.operand("at"), Some(&OperandValue::Point(10.16, 5.08)));
        assert_eq!(
            args.operand("text"),
            Some(&OperandValue::Text("VCC".into()))
        );
        assert_eq!(args.operand("rotation"), Some(&OperandValue::Angle(90.0)));
    }

    #[test]
    fn a_point_operand_that_is_not_a_coordinate_is_a_pin_reference_split_at_the_first_dot() {
        let pin = |designator: &str, pin: &str| OperandValue::PinRef {
            designator: designator.into(),
            pin: pin.into(),
        };
        for (text, want) in [
            ("R1.2", pin("R1", "2")),
            ("U1.VCC", pin("U1", "VCC")),
            ("U1.A.B", pin("U1", "A.B")),
            // A space inside a sheet name stays; the ends are trimmed.
            ("Power Stage.VIN", pin("Power Stage", "VIN")),
            (" R1.2 ", pin("R1", "2")),
            // A designator with a space: a pin reference, refused later as
            // no such part.
            ("R 1.2", pin("R 1", "2")),
        ] {
            let args = parse("place_junction", &[&format!("at={text}")]).unwrap();
            assert_eq!(args.operand("at"), Some(&want), "{text}");
        }
        // A value with a comma is a coordinate, whatever else it holds.
        assert_eq!(
            parse("place_junction", &["at=1.5,2"])
                .unwrap()
                .operand("at"),
            Some(&OperandValue::Point(1.5, 2.0))
        );
        for bad in [
            "R1", "R1.", ".2", "R1.\t2", "R1.2,", "1,a.b", "1.5", "10.16", "5",
        ] {
            let err = parse("place_junction", &[&format!("at={bad}")]).unwrap_err();
            assert!(matches!(err, OperandError::Invalid { .. }), "{bad}: {err}");
        }
        // A bare JSON number reaches the parser as the same text.
        let text = signex_commands::agent::operand_text("at", &serde_json::json!(1.5)).unwrap();
        let err = parse("place_junction", &[&format!("at={text}")]).unwrap_err();
        assert_eq!(err.to_string(), "operand `at` must be x,y in mm, got `1.5`");
        // Spaces around a lone number do not make it a pin reference.
        let err = parse("place_junction", &["at= 1.5 "]).unwrap_err();
        assert!(
            err.to_string().ends_with("must be x,y in mm, got ` 1.5 `"),
            "{err}"
        );
    }

    #[test]
    fn an_optional_operand_may_be_left_out() {
        let args = parse("place_net_label", &["at=0,0", "text=A"]).unwrap();
        assert_eq!(args.operand("rotation"), None);
    }

    #[test]
    fn an_unknown_operand_is_named() {
        let err = parse("place_junction", &["at=0,0", "colour=red"]).unwrap_err();
        assert_eq!(
            err.to_string(),
            "`place_junction` takes no operand `colour`"
        );
        let err = parse("undo", &["at=0,0"]).unwrap_err();
        assert!(matches!(err, OperandError::Unknown { .. }));
    }

    #[test]
    fn a_missing_required_operand_is_named() {
        let err = parse("place_net_label", &["at=0,0"]).unwrap_err();
        assert_eq!(
            err.to_string(),
            "`place_net_label` needs the operand `text`"
        );
    }

    #[test]
    fn a_repeated_or_malformed_argument_is_refused() {
        assert_eq!(
            parse("place_junction", &["at=0,0", "at=1,1"]).unwrap_err(),
            OperandError::Duplicate("at".into())
        );
        assert!(matches!(
            parse("place_junction", &["at"]).unwrap_err(),
            OperandError::Malformed(_)
        ));
    }

    /// `path=<absolute path in the temp dir>`: absolute on every host.
    fn path_arg(file: &str) -> String {
        format!("path={}", std::env::temp_dir().join(file).display())
    }

    #[test]
    fn a_value_of_the_wrong_form_is_named() {
        let save = path_arg("x.snxsch");
        let nul_path = path_arg("a\0b.snxsch");
        let cases: Vec<(&str, Vec<&str>, &str)> = vec![
            ("place_junction", vec!["at=1"], "at"),
            ("place_junction", vec!["at=a,b"], "at"),
            ("place_junction", vec!["at=1,inf"], "at"),
            ("place_junction", vec!["at=1e300,0"], "at"),
            (
                "place_net_label",
                vec!["at=0,0", "text=A", "rotation=NaN"],
                "rotation",
            ),
            (
                "place_net_label",
                vec!["at=0,0", "text=A", "rotation=45"],
                "rotation",
            ),
            ("place_net_label", vec!["at=0,0", "text="], "text"),
            ("place_net_label", vec!["at=0,0", "text=a\nb"], "text"),
            ("save_document_as", vec!["path=relative/x.snxsch"], "path"),
            ("open_document", vec![&nul_path], "path"),
            (
                "save_document_as",
                vec![&save, "overwrite=yes"],
                "overwrite",
            ),
        ];
        for (id, args, operand) in cases {
            let err = parse(id, &args).unwrap_err();
            assert!(
                matches!(&err, OperandError::Invalid { operand: o, .. } if o == operand),
                "{id} {args:?}: {err}"
            );
        }
    }

    #[test]
    fn a_save_dialog_answer_parses() {
        let save = path_arg("a.snxsch");
        let args = parse(
            "save_document_as",
            &[
                &save,
                "overwrite=true",
                &format!(
                    "document={}",
                    std::env::temp_dir().join("a.snxsch").display()
                ),
            ],
        )
        .unwrap();
        assert_eq!(args.operand("overwrite"), Some(&OperandValue::Bool(true)));
        let open = path_arg("a.snxprj");
        assert_eq!(
            parse("open_document", &[&open])
                .unwrap()
                .operand("overwrite"),
            None
        );
    }

    #[test]
    fn a_value_splits_on_the_first_equals_only() {
        let arg = path_arg("a=b.snxsch");
        let args = parse("open_document", &[&arg]).unwrap();
        let Some(OperandValue::Path(path)) = args.operand("path") else {
            panic!("no path operand");
        };
        assert!(path.ends_with("a=b.snxsch"), "{path}");
    }

    /// #2316: a view turn takes any angle within ±360 and keeps its sign.
    #[test]
    fn a_view_turn_takes_any_angle_and_keeps_its_sign() {
        for (given, stored) in [("37", 37.0), ("-90", -90.0), ("360", 360.0), ("12.5", 12.5)] {
            let args = parse("view_rotate", &[&format!("degrees={given}")]).unwrap();
            assert_eq!(args.operand("degrees"), Some(&OperandValue::Angle(stored)));
        }
        for refused in ["degrees=361", "degrees=NaN", "degrees=x"] {
            assert!(parse("view_rotate", &[refused]).is_err(), "{refused}");
        }
    }

    #[test]
    fn negative_zero_reads_as_zero_and_right_angles_pass() {
        let args = parse("place_net_label", &["at=-0,-0.0", "text=A", "rotation=-0"]).unwrap();
        let Some(OperandValue::Point(x, y)) = args.operand("at") else {
            panic!("no point");
        };
        assert!(x.is_sign_positive() && y.is_sign_positive());
        let Some(OperandValue::Angle(deg)) = args.operand("rotation") else {
            panic!("no angle");
        };
        assert!(deg.is_sign_positive());
        for (given, stored) in [
            ("90", 90.0),
            ("180", 180.0),
            ("270", 270.0),
            ("-90", 270.0),
            ("360", 0.0),
            ("-360", 0.0),
        ] {
            let args = parse(
                "place_net_label",
                &["at=0,0", "text=A", &format!("rotation={given}")],
            )
            .unwrap();
            assert_eq!(
                args.operand("rotation"),
                Some(&OperandValue::Angle(stored)),
                "{given}"
            );
        }
        for refused in [
            ["at=0,0", "text=A", "rotation=1e300"],
            ["at=0,0", "text=A", "rotation=720"],
            ["at=0,0", "text=A\t", "rotation=0"],
            ["at=0,0", "text= ", "rotation=0"],
        ] {
            assert!(parse("place_net_label", &refused).is_err(), "{refused:?}");
        }
    }

    /// #2326: a targets list is uuids, each once in the order first given.
    #[test]
    fn a_targets_list_keeps_each_uuid_once_in_its_first_place() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let doc = format!(
            "document={}",
            std::env::temp_dir().join("b.snxpcb").display()
        );
        let ids = format!("ids={b}, {a},{b},,{a},");
        let args = parse("lock_board_items", &[&doc, &ids]).unwrap();
        assert_eq!(args.targets("ids"), Some(&[b, a][..]));
        assert_eq!(
            args.operand("ids"),
            Some(&OperandValue::Targets(vec![b, a]))
        );
    }

    /// #2326: an empty list, a part that is not a uuid and a list over the
    /// cap are refused by the parser, naming the operand.
    #[test]
    fn a_targets_list_that_is_empty_not_uuids_or_too_long_is_refused() {
        let doc = format!(
            "document={}",
            std::env::temp_dir().join("b.snxpcb").display()
        );
        let id = Uuid::now_v7();
        for bad in ["ids=", "ids= , ,", "ids=U1", &format!("ids={id},R1")] {
            let err = parse("lock_board_items", &[&doc, bad]).unwrap_err();
            assert!(
                matches!(&err, OperandError::Invalid { operand, .. } if operand == "ids"),
                "{bad}: {err}"
            );
        }
        let at_cap = vec![id.to_string(); MAX_TARGETS].join(",");
        let args = parse("lock_board_items", &[&doc, &format!("ids={at_cap}")]).unwrap();
        assert_eq!(args.targets("ids"), Some(&[id][..]));
        let over = format!("ids={at_cap},{id}");
        assert_eq!(
            parse("lock_board_items", &[&doc, &over]).unwrap_err(),
            OperandError::TooMany {
                operand: "ids".into(),
                max: MAX_TARGETS
            }
        );
    }

    /// #2326: every command listed as keeping a text `ids` has one.
    #[test]
    fn the_ids_still_text_list_names_commands_with_a_text_ids() {
        for id in crate::command::catalog::IDS_STILL_TEXT {
            let meta = metadata_for_str(id).unwrap();
            let ids = meta.operands.iter().find(|op| op.name == "ids");
            assert_eq!(ids.map(|op| op.kind), Some(OperandKind::Text), "{id}");
        }
    }

    /// The one convention (#1923): every descriptor names operands from the
    /// shared table with that name's one kind, and a `gui_only` row has none
    /// unless the agent channel runs it in a window (`view_rotate`, #2550).
    #[test]
    fn every_descriptor_follows_the_one_convention() {
        let mut filled = 0;
        for id in all_command_ids() {
            let meta: &CommandMetadata = metadata_for_str(id).unwrap();
            filled += usize::from(!meta.operands.is_empty());
            assert!(
                !(meta.is_gui_only() && !meta.operands.is_empty() && id != "view_rotate"),
                "{id} is gui_only but has an operand form"
            );
            let mut seen = Vec::new();
            for op in meta.operands {
                let still_text =
                    op.name == "ids" && crate::command::catalog::IDS_STILL_TEXT.contains(&id);
                let want = crate::command::catalog::OPERAND_CONVENTION
                    .iter()
                    .find(|(name, _)| *name == op.name)
                    .map(|(_, kind)| if still_text { OperandKind::Text } else { *kind });
                assert_eq!(want, Some(op.kind), "{id}: operand `{}`", op.name);
                assert!(!seen.contains(&op.name), "{id}: `{}` twice", op.name);
                seen.push(op.name);
                assert_eq!(
                    op.kind.unit().is_some(),
                    matches!(
                        op.kind,
                        OperandKind::Point
                            | OperandKind::Angle
                            | OperandKind::Turn
                            | OperandKind::Length
                    )
                );
            }
        }
        assert!(filled > 0);
    }
}
