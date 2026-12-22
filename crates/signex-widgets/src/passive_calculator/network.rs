use signex_types::quantity::{Quantity, Unit, ValueStyle, format_quantity_sig};

use super::domain::{ComponentKind, PreferredComponent, SiPrefix, Tolerance};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Connection {
    Series,
    Parallel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BoundaryCondition {
    WireBridge,
    OpenCircuit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Network {
    Boundary {
        condition: BoundaryCondition,
    },
    Component {
        component: PreferredComponent,
        tolerance: Tolerance,
    },
    Connected {
        connection: Connection,
        left: Box<Network>,
        right: Box<Network>,
    },
}

impl Network {
    pub fn boundary(condition: BoundaryCondition) -> Self {
        Self::Boundary { condition }
    }

    pub fn component(component: PreferredComponent, tolerance: Tolerance) -> Self {
        Self::Component {
            component,
            tolerance,
        }
    }

    pub fn connected(connection: Connection, left: Self, right: Self) -> Self {
        Self::Connected {
            connection,
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    pub fn part_count(&self) -> usize {
        match self {
            Self::Boundary { .. } => 0,
            Self::Component { .. } => 1,
            Self::Connected { left, right, .. } => left.part_count() + right.part_count(),
        }
    }

    pub fn nominal(&self, kind: ComponentKind) -> f64 {
        self.evaluate(kind, Bound::Nominal)
    }

    pub fn minimum(&self, kind: ComponentKind) -> f64 {
        self.evaluate(kind, Bound::Minimum)
    }

    pub fn maximum(&self, kind: ComponentKind) -> f64 {
        self.evaluate(kind, Bound::Maximum)
    }

    pub fn tolerance_interval(&self, kind: ComponentKind) -> (f64, f64) {
        (self.minimum(kind), self.maximum(kind))
    }

    pub fn set_tolerance(&mut self, leaf_index: usize, tolerance: Tolerance) -> bool {
        let mut current = 0;
        self.set_tolerance_at(leaf_index, tolerance, &mut current)
    }

    pub fn components(&self) -> Vec<(PreferredComponent, Tolerance)> {
        let mut components = Vec::with_capacity(self.part_count());
        self.collect_components(&mut components);
        components
    }

    pub fn expression(&self, kind: ComponentKind) -> String {
        let mut index = 1;
        self.format_expression(kind.symbol(), &mut index, true)
    }

    pub fn plain_expression(&self, kind: ComponentKind) -> String {
        let mut index = 1;
        self.format_expression(kind.symbol(), &mut index, false)
    }

    fn evaluate(&self, kind: ComponentKind, bound: Bound) -> f64 {
        match self {
            Self::Boundary { condition } => condition.value(kind),
            Self::Component {
                component,
                tolerance,
            } => {
                let nominal = component.value();
                match bound {
                    Bound::Nominal => nominal,
                    Bound::Minimum => nominal * (1.0 - tolerance.fraction()),
                    Bound::Maximum => nominal * (1.0 + tolerance.fraction()),
                }
            }
            Self::Connected {
                connection,
                left,
                right,
            } => {
                let left = left.evaluate(kind, bound);
                let right = right.evaluate(kind, bound);
                if is_additive(kind, *connection) {
                    left + right
                } else {
                    parallel_value(left, right)
                }
            }
        }
    }

    fn set_tolerance_at(
        &mut self,
        target: usize,
        tolerance: Tolerance,
        current: &mut usize,
    ) -> bool {
        match self {
            Self::Boundary { .. } => false,
            Self::Component {
                tolerance: current_tolerance,
                ..
            } => {
                if *current == target {
                    *current_tolerance = tolerance;
                    true
                } else {
                    *current += 1;
                    false
                }
            }
            Self::Connected { left, right, .. } => {
                left.set_tolerance_at(target, tolerance, current)
                    || right.set_tolerance_at(target, tolerance, current)
            }
        }
    }

    fn collect_components(&self, output: &mut Vec<(PreferredComponent, Tolerance)>) {
        match self {
            Self::Boundary { .. } => {}
            Self::Component {
                component,
                tolerance,
            } => output.push((*component, *tolerance)),
            Self::Connected { left, right, .. } => {
                left.collect_components(output);
                right.collect_components(output);
            }
        }
    }

    fn format_expression(&self, symbol: &str, index: &mut usize, subscripts: bool) -> String {
        match self {
            Self::Boundary { condition } => condition.label().to_string(),
            Self::Component { .. } => {
                let result = if subscripts {
                    format!("{symbol}{}", to_subscript(*index))
                } else {
                    format!("{symbol}{index}")
                };
                *index += 1;
                result
            }
            Self::Connected {
                connection,
                left,
                right,
            } => {
                let left = left.format_expression(symbol, index, subscripts);
                let right = right.format_expression(symbol, index, subscripts);
                let operator = match connection {
                    Connection::Series => "+",
                    Connection::Parallel => "∥",
                };
                format!("({left} {operator} {right})")
            }
        }
    }
}

impl BoundaryCondition {
    pub fn exact_for_target(kind: ComponentKind, target: f64) -> Option<Self> {
        match (kind, target) {
            (ComponentKind::Resistor | ComponentKind::Inductor, 0.0)
            | (ComponentKind::Capacitor, f64::INFINITY) => Some(Self::WireBridge),
            (ComponentKind::Resistor | ComponentKind::Inductor, f64::INFINITY)
            | (ComponentKind::Capacitor, 0.0) => Some(Self::OpenCircuit),
            _ => None,
        }
    }

    fn value(self, kind: ComponentKind) -> f64 {
        match (self, kind) {
            (Self::WireBridge, ComponentKind::Resistor | ComponentKind::Inductor)
            | (Self::OpenCircuit, ComponentKind::Capacitor) => 0.0,
            (Self::OpenCircuit, ComponentKind::Resistor | ComponentKind::Inductor)
            | (Self::WireBridge, ComponentKind::Capacitor) => f64::INFINITY,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::WireBridge => "Wire bridge",
            Self::OpenCircuit => "Open circuit",
        }
    }
}

pub fn is_additive(kind: ComponentKind, connection: Connection) -> bool {
    match kind {
        ComponentKind::Resistor | ComponentKind::Inductor => connection == Connection::Series,
        ComponentKind::Capacitor => connection == Connection::Parallel,
    }
}

pub fn parallel_value(left: f64, right: f64) -> f64 {
    let (smaller, larger) = if left <= right {
        (left, right)
    } else {
        (right, left)
    };
    if smaller == 0.0 || larger == f64::INFINITY {
        return smaller;
    }
    smaller / (1.0 + smaller / larger)
}

/// Significant digits a calculator result shows.
const RESULT_SIG_DIGITS: usize = 4;

pub fn format_value(value: f64, kind: ComponentKind) -> String {
    if value == f64::INFINITY {
        return format!("∞ {}", SiPrefix::None.unit(kind));
    }
    let unit = match kind {
        ComponentKind::Resistor => Unit::Ohm,
        ComponentKind::Capacitor => Unit::Farad,
        ComponentKind::Inductor => Unit::Henry,
    };
    match Quantity::new(value, unit) {
        Some(q) => format_quantity_sig(&q, ValueStyle::Engineering, false, RESULT_SIG_DIGITS),
        None => value.to_string(),
    }
}

/// Decimals [`format_number`] keeps: fewer as the magnitude grows.
fn display_decimals(value: f64) -> usize {
    let magnitude = value.abs();
    if magnitude >= 100.0 {
        1
    } else if magnitude >= 10.0 {
        2
    } else {
        3
    }
}

/// `value` rounded to the decimals [`format_number`] shows, for a caller
/// that writes the number itself. An engineering number is always written
/// with `.` as its decimal separator, never the locale's (#2182).
pub fn round_for_display(value: f64) -> f64 {
    let scale = 10_f64.powi(display_decimals(value) as i32);
    let rounded = (value * scale).round() / scale;
    if rounded.is_finite() { rounded } else { value }
}

pub fn format_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    let decimals = display_decimals(value);
    let formatted = format!("{value:.decimals$}");
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

fn to_subscript(value: usize) -> String {
    value
        .to_string()
        .chars()
        .map(|character| match character {
            '0' => '₀',
            '1' => '₁',
            '2' => '₂',
            '3' => '₃',
            '4' => '₄',
            '5' => '₅',
            '6' => '₆',
            '7' => '₇',
            '8' => '₈',
            '9' => '₉',
            _ => character,
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
enum Bound {
    Nominal,
    Minimum,
    Maximum,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A calculator result shows four significant digits, not the 15 the
    /// core would print for 10 k || 4.7 k.
    #[test]
    fn results_keep_four_significant_digits() {
        let parallel = 10_000.0 * 4_700.0 / 14_700.0;
        assert_eq!(format_value(parallel, ComponentKind::Resistor), "3.197 kΩ");
        assert_eq!(format_value(4700.0, ComponentKind::Resistor), "4.7 kΩ");
        assert_eq!(format_value(100e-9, ComponentKind::Capacitor), "100 nF");
        assert_eq!(format_value(10e-6, ComponentKind::Inductor), "10 µH");
        assert_eq!(format_value(f64::INFINITY, ComponentKind::Resistor), "∞ Ω");
    }
}
