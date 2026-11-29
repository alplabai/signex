//! Pixel metrics of the Active Bar row.
//!
//! The renderer, the slot-offset maths and the app's hit-test all read the
//! same [`Metrics`], so a drawn button and its hit rect cannot drift apart.
//! Graphite uses 30 px buttons with 3 px padding and a 1 px gap; the app's
//! Active bar size preference draws it [`Metrics::scaled`].

/// Layout numbers of one Active Bar variant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    /// Square button edge.
    pub btn: f32,
    /// Separator width.
    pub sep_w: f32,
    /// Container padding, all four sides.
    pub padding: f32,
    /// Gap between adjacent slots.
    pub spacing: f32,
    /// Icon edge inside a button.
    pub icon: f32,
    /// Dropdown chevron edge.
    pub chevron: f32,
    /// Separator height.
    pub sep_h: f32,
}

impl Metrics {
    /// Graphite: 30 px buttons, 16 px icons, 3 px padding, 1 px gap.
    pub const GRAPHITE: Self = Self {
        btn: 30.0,
        sep_w: 1.0,
        padding: 3.0,
        spacing: 1.0,
        icon: 16.0,
        chevron: 10.0,
        sep_h: 18.0,
    };

    /// Height of the whole bar: one button row plus the padding.
    pub fn bar_height(&self) -> f32 {
        self.btn + 2.0 * self.padding
    }

    /// These metrics with every length times `factor`, rounded to whole
    /// pixels so icons stay sharp. The separator keeps its hairline width.
    /// A factor of 1 returns the metrics unchanged.
    pub fn scaled(self, factor: f32) -> Self {
        let px = |v: f32| (v * factor).round();
        Self {
            btn: px(self.btn),
            sep_w: self.sep_w,
            padding: px(self.padding),
            spacing: px(self.spacing),
            icon: px(self.icon),
            chevron: px(self.chevron),
            sep_h: px(self.sep_h),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Metrics;

    #[test]
    fn a_factor_of_one_keeps_the_graphite_metrics() {
        assert_eq!(Metrics::GRAPHITE.scaled(1.0), Metrics::GRAPHITE);
    }

    #[test]
    fn a_larger_factor_grows_every_length_but_the_separator_width() {
        let (small, large) = (Metrics::GRAPHITE, Metrics::GRAPHITE.scaled(1.5));
        assert_eq!(large.btn, 45.0);
        assert_eq!(large.icon, 24.0);
        assert!(large.padding > small.padding);
        assert!(large.chevron > small.chevron);
        assert!(large.sep_h > small.sep_h);
        assert_eq!(large.sep_w, small.sep_w);
        assert!(large.bar_height() > small.bar_height());
    }
}
