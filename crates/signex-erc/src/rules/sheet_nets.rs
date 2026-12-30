//! The sheet's merged connectivity, built once per rule run and read by every
//! rule that asks which net a point is on (#3765).

use signex_net::SheetConnectivity;

use crate::context::{ErcContext, label_merged_connectivity, merge_power_ports};

/// The two connectivity layers the net rules read.
///
/// Read roots with `root_of` only: both layers already anchor every label,
/// and an anchoring read of any other point is a union that would change the
/// nets the next rule sees. A rule that anchors takes [`SheetNets::full_copy`].
pub(crate) struct SheetNets {
    labelled: SheetConnectivity,
    full: SheetConnectivity,
}

impl SheetNets {
    pub(crate) fn new(ctx: &ErcContext) -> Self {
        let labelled = label_merged_connectivity(&ctx.wires, &ctx.labels, &ctx.junctions);
        let mut full = labelled.clone();
        merge_power_ports(
            &mut full,
            &ctx.wires,
            &ctx.labels,
            &ctx.junctions,
            &ctx.symbols,
        );
        full.join_harness_entries(&ctx.harness.entry_joins);
        Self { labelled, full }
    }

    /// Wires, junctions and same-name labels.
    pub(crate) fn labelled(&mut self) -> &mut SheetConnectivity {
        &mut self.labelled
    }

    /// [`labelled`](Self::labelled) joined by power-port name and by the
    /// harnesses too: membership
    /// as `build_netlist` derives it ([`crate::context::merged_connectivity`]).
    pub(crate) fn full(&mut self) -> &mut SheetConnectivity {
        &mut self.full
    }

    /// A copy of [`full`](Self::full) for a rule that anchors new points.
    pub(crate) fn full_copy(&self) -> SheetConnectivity {
        self.full.clone()
    }
}
