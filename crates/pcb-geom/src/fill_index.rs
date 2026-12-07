//! Pour fills as an R-tree of their ring edges (#3616): what the design
//! rule check measures other copper, and other fills, against. Not built
//! yet: every query finds nothing.

use crate::region::Polygon;
use crate::shape::Shape;
use crate::shape_gap::Separation;
use crate::units::PointNm;

/// How near one fill comes to a shape or to another fill.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FillGap {
    /// The fill, by its place in the list the index was built from.
    pub fill: usize,
    /// They share a point: an edge meets the other copper, or one lies
    /// inside the other.
    pub touches: bool,
    /// The gap to the nearest edge within reach; `None` when only lying
    /// inside the fill found it.
    pub separation: Option<Separation>,
    /// Where: for a touch, a point of the fill's edge near it (or the point
    /// found inside the fill); else the middle of the gap.
    pub at: PointNm,
}

/// The edges and pieces of a list of fills, each fill on its layer mask.
pub struct FillIndex;

impl FillIndex {
    /// The index of `fills`: per fill, its copper layers as a
    /// [`crate::layer_bit`] mask and its pieces.
    pub fn new<'a>(_fills: impl IntoIterator<Item = (u32, &'a [Polygon])>) -> Self {
        FillIndex
    }

    /// The fills on `layers` that `want` takes and that come within
    /// `reach` of `shape`, touch it or hold it.
    pub fn near_shape(
        &self,
        _shape: &Shape,
        _layers: u32,
        _reach: i64,
        _want: impl Fn(usize) -> bool,
    ) -> Vec<FillGap> {
        Vec::new()
    }

    /// Every pair of fills on a shared layer that `want` takes and that
    /// come within `reach` of each other or share a point.
    pub fn near_pairs(
        &self,
        _reach: i64,
        _want: impl Fn(usize, usize) -> bool,
    ) -> Vec<(usize, FillGap)> {
        Vec::new()
    }
}

#[cfg(test)]
#[path = "fill_index_tests.rs"]
mod tests;
