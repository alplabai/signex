//! The DXF `$INSUNITS` codes, read the same way by the schematic Import
//! Graphics reader and the board DXF reader (#4024).

/// Millimetres per drawing unit of each `$INSUNITS` code Signex reads.
/// Code 0, units not stated, reads as mm.
pub(crate) const DXF_UNITS_MM: [(i64, f64); 10] = [
    (0, 1.0),
    (1, 25.4),
    (2, 304.8),
    (4, 1.0),
    (5, 10.0),
    (6, 1000.0),
    (8, 25.4e-6),
    (9, 0.0254),
    (13, 1.0e-3),
    (14, 100.0),
];

/// Microinches: the board import reads them and Import Graphics refuses
/// them, a difference left to its own decision (#4001).
pub(crate) const MICROINCH: i64 = 8;

/// Why a stated `$INSUNITS` gives no scale.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum UnitsRefusal {
    /// The value is not a number, or is empty; never read as mm.
    Unreadable(String),
    /// A number that is not in [`DXF_UNITS_MM`].
    Unsupported(i64),
}

/// Millimetres per drawing unit for the `$INSUNITS` value `stated` as
/// written (both readers trim it); `None` (units not stated) reads as mm.
pub(crate) fn mm_per_unit(stated: Option<&str>) -> Result<f64, UnitsRefusal> {
    let Some(value) = stated else {
        return Ok(1.0);
    };
    let code = value
        .parse::<i64>()
        .map_err(|_| UnitsRefusal::Unreadable(value.to_string()))?;
    DXF_UNITS_MM
        .iter()
        .find(|(known, _)| *known == code)
        .map(|(_, mm)| *mm)
        .ok_or(UnitsRefusal::Unsupported(code))
}
