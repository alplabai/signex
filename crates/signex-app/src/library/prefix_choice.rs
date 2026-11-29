//! The SI prefixes a measurement offers, for the Prefix section of the
//! unit menu ([`super::unit_menu`], mockup row 139). Only a `k`, `M` or
//! `u` typed at the end of the number also picks a prefix; otherwise the
//! menu offers the unit's own prefixes ([`SiPrefix::all_for`]) and has no
//! Prefix section for units that take none (`%`, `ppm/C`, `V/us`, `AWG`).

use signex_types::quantity::{SiPrefix, Unit};

/// One prefix entry. Shown with the unit glyph (`kΩ`, `µF`) so the menu
/// also says which unit the number is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PrefixChoice {
    pub prefix: SiPrefix,
    label: String,
}

impl std::fmt::Display for PrefixChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A prefix and unit as one glyph: `kΩ`, `µF`, plain `Ω`.
pub(crate) fn prefixed_glyph(prefix: SiPrefix, unit: &Unit) -> String {
    format!("{}{}", prefix.symbol(), unit.glyph())
}

fn choice(prefix: SiPrefix, unit: &Unit) -> PrefixChoice {
    PrefixChoice {
        prefix,
        label: prefixed_glyph(prefix, unit),
    }
}

/// The prefixes the menu offers for `unit`: empty when it takes none.
pub(crate) fn prefix_choices(unit: &Unit) -> Vec<PrefixChoice> {
    if !unit.takes_prefix() {
        return Vec::new();
    }
    SiPrefix::all_for(unit)
        .iter()
        .map(|p| choice(*p, unit))
        .collect()
}

/// `prefix` if `unit` offers it, else no prefix. Keeps a stale pick from
/// outliving a change of unit.
pub(crate) fn effective_prefix(unit: &Unit, prefix: SiPrefix) -> SiPrefix {
    if unit.allowed_prefixes().contains(&prefix) {
        prefix
    } else {
        SiPrefix::One
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Units that take no prefix offer none; the unit menu then has no
    /// Prefix section (`unit_menu` tests pin the menu itself).
    #[test]
    fn percent_and_ppm_offer_no_prefix() {
        for unit in [Unit::Percent, Unit::PpmPerKelvin, Unit::Awg] {
            assert!(prefix_choices(&unit).is_empty(), "{unit:?}");
        }
    }

    #[test]
    fn ohm_offers_the_ohm_prefixes_with_the_unit() {
        let labels: Vec<String> = prefix_choices(&Unit::Ohm)
            .iter()
            .map(|c| c.to_string())
            .collect();
        assert_eq!(labels, ["mΩ", "Ω", "kΩ", "MΩ", "GΩ"]);
    }

    #[test]
    fn a_prefix_the_unit_lacks_falls_back_to_none() {
        assert_eq!(
            effective_prefix(&Unit::Farad, SiPrefix::Kilo),
            SiPrefix::One
        );
        assert_eq!(effective_prefix(&Unit::Ohm, SiPrefix::Kilo), SiPrefix::Kilo);
    }
}
