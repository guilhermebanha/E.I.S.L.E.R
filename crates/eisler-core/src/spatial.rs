//! # R-Tree Spatial Index (`rstar`)
//!
//! Provides `O(log N)` geometric queries over pads, components, and vias:
//! - Interactive mouse hover & click hit-testing (pad-first priority, then via, then component).
//! - Radial proximity lookup (`components_within_radius`) used by `find_nearby_components`
//!   in both the Web UI Inspector and the embedded MCP server.

use rstar::{PointDistance, RTree, RTreeObject, AABB};
use serde::{Deserialize, Serialize};

use crate::model::{BoardModel, BoardSide};

/// R-tree leaf storing a placed pad's bounding box and index into [`BoardModel::pads`].
#[derive(Debug, Clone, Copy)]
struct PadEntry {
    pad_idx: usize,
    side: BoardSide,
    is_through_hole: bool,
    cx: f64,
    cy: f64,
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl RTreeObject for PadEntry {
    type Envelope = AABB<[f64; 2]>;

    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners([self.min_x, self.min_y], [self.max_x, self.max_y])
    }
}

impl PointDistance for PadEntry {
    fn distance_2(&self, point: &[f64; 2]) -> f64 {
        let dx = self.cx - point[0];
        let dy = self.cy - point[1];
        dx * dx + dy * dy
    }
}

/// R-tree leaf storing a placed component's bounding box and index into [`BoardModel::components`].
#[derive(Debug, Clone, Copy)]
struct ComponentEntry {
    comp_idx: usize,
    side: BoardSide,
    cx: f64,
    cy: f64,
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl RTreeObject for ComponentEntry {
    type Envelope = AABB<[f64; 2]>;

    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners([self.min_x, self.min_y], [self.max_x, self.max_y])
    }
}

impl PointDistance for ComponentEntry {
    fn distance_2(&self, point: &[f64; 2]) -> f64 {
        let dx = self.cx - point[0];
        let dy = self.cy - point[1];
        dx * dx + dy * dy
    }
}

/// R-tree leaf storing a via's center & outer radius and index into [`BoardModel::vias`].
#[derive(Debug, Clone, Copy)]
struct ViaEntry {
    via_idx: usize,
    cx: f64,
    cy: f64,
    radius: f64,
}

impl RTreeObject for ViaEntry {
    type Envelope = AABB<[f64; 2]>;

    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners(
            [self.cx - self.radius, self.cy - self.radius],
            [self.cx + self.radius, self.cy + self.radius],
        )
    }
}

impl PointDistance for ViaEntry {
    fn distance_2(&self, point: &[f64; 2]) -> f64 {
        let dx = self.cx - point[0];
        let dy = self.cy - point[1];
        dx * dx + dy * dy
    }
}

/// Result returned by [`SpatialIndex::hit_test`] for cursor clicks and hovers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum HitTarget {
    Pad {
        pad_index: usize,
        component_refdes: String,
        pin_number: String,
        net_name: Option<String>,
        distance_mm: f64,
    },
    Via {
        via_index: usize,
        net_name: Option<String>,
        distance_mm: f64,
    },
    Component {
        component_index: usize,
        refdes: String,
        part_value: String,
        distance_mm: f64,
    },
}

/// Prebuilt R-trees over pads, components, and vias for sub-millisecond spatial lookups.
pub struct SpatialIndex {
    pads: RTree<PadEntry>,
    components: RTree<ComponentEntry>,
    vias: RTree<ViaEntry>,
}

impl SpatialIndex {
    /// Bulk-loads all three R-trees using Sort-Tile-Recursive (STR) packing (`O(N log N)`).
    pub fn build(board: &BoardModel) -> Self {
        let pad_entries: Vec<PadEntry> = board
            .pads
            .iter()
            .enumerate()
            .map(|(pad_idx, p)| PadEntry {
                pad_idx,
                side: p.side,
                is_through_hole: p.is_through_hole,
                cx: p.x,
                cy: p.y,
                min_x: p.x - p.width * 0.5,
                min_y: p.y - p.height * 0.5,
                max_x: p.x + p.width * 0.5,
                max_y: p.y + p.height * 0.5,
            })
            .collect();

        let comp_entries: Vec<ComponentEntry> = board
            .components
            .iter()
            .enumerate()
            .map(|(comp_idx, c)| {
                let center = c.bbox.center();
                ComponentEntry {
                    comp_idx,
                    side: c.side,
                    cx: center.x,
                    cy: center.y,
                    min_x: c.bbox.min_x,
                    min_y: c.bbox.min_y,
                    max_x: c.bbox.max_x,
                    max_y: c.bbox.max_y,
                }
            })
            .collect();

        let via_entries: Vec<ViaEntry> = board
            .vias
            .iter()
            .enumerate()
            .map(|(via_idx, v)| ViaEntry {
                via_idx,
                cx: v.x,
                cy: v.y,
                radius: (v.outer_diameter * 0.5).max(0.15),
            })
            .collect();

        Self {
            pads: RTree::bulk_load(pad_entries),
            components: RTree::bulk_load(comp_entries),
            vias: RTree::bulk_load(via_entries),
        }
    }

    /// Performs precision hit-testing at board coordinates `(x_mm, y_mm)` on an optional `side`.
    ///
    /// Priority order mirrors real bench probing:
    /// 1. Direct pad hit (including through-hole pads visible from both sides).
    /// 2. Direct via hit.
    /// 3. Smallest enclosing component package body.
    pub fn hit_test(
        &self,
        board: &BoardModel,
        x_mm: f64,
        y_mm: f64,
        side_filter: Option<BoardSide>,
        tolerance_mm: f64,
    ) -> Option<HitTarget> {
        let tol = tolerance_mm.max(0.1);
        let query_box = AABB::from_corners([x_mm - tol, y_mm - tol], [x_mm + tol, y_mm + tol]);

        // 1. Check pads first (prefer exact interior hit, then closest center).
        let mut best_pad: Option<(usize, f64)> = None;
        for entry in self.pads.locate_in_envelope_intersecting(&query_box) {
            if let Some(side) = side_filter {
                if !entry.is_through_hole && entry.side != side {
                    continue;
                }
            }
            let dist = ((entry.cx - x_mm).powi(2) + (entry.cy - y_mm).powi(2)).sqrt();
            let inside = x_mm >= entry.min_x - tol * 0.25
                && x_mm <= entry.max_x + tol * 0.25
                && y_mm >= entry.min_y - tol * 0.25
                && y_mm <= entry.max_y + tol * 0.25;
            if inside || dist <= tol {
                if best_pad.map(|(_, d)| dist < d).unwrap_or(true) {
                    best_pad = Some((entry.pad_idx, dist));
                }
            }
        }
        if let Some((pad_index, distance_mm)) = best_pad {
            let p = &board.pads[pad_index];
            return Some(HitTarget::Pad {
                pad_index,
                component_refdes: p.component_refdes.clone(),
                pin_number: p.pin_number.clone(),
                net_name: p.net_name.clone(),
                distance_mm,
            });
        }

        // 2. Check vias.
        let mut best_via: Option<(usize, f64)> = None;
        for entry in self.vias.locate_in_envelope_intersecting(&query_box) {
            let dist = ((entry.cx - x_mm).powi(2) + (entry.cy - y_mm).powi(2)).sqrt();
            if dist <= entry.radius + tol * 0.5 {
                if best_via.map(|(_, d)| dist < d).unwrap_or(true) {
                    best_via = Some((entry.via_idx, dist));
                }
            }
        }
        if let Some((via_index, distance_mm)) = best_via {
            let v = &board.vias[via_index];
            return Some(HitTarget::Via {
                via_index,
                net_name: v.net_name.clone(),
                distance_mm,
            });
        }

        // 3. Check enclosing component bodies — choose smallest-area package so small passives
        //    nested near large connectors remain easily clickable.
        let mut best_comp: Option<(usize, f64, f64)> = None;
        for entry in self.components.locate_in_envelope_intersecting(&query_box) {
            if let Some(side) = side_filter {
                if entry.side != side {
                    continue;
                }
            }
            let area = (entry.max_x - entry.min_x).max(0.1) * (entry.max_y - entry.min_y).max(0.1);
            let dist = ((entry.cx - x_mm).powi(2) + (entry.cy - y_mm).powi(2)).sqrt();
            if best_comp.map(|(_, a, _)| area < a).unwrap_or(true) {
                best_comp = Some((entry.comp_idx, area, dist));
            }
        }
        if let Some((component_index, _, distance_mm)) = best_comp {
            let c = &board.components[component_index];
            return Some(HitTarget::Component {
                component_index,
                refdes: c.refdes.clone(),
                part_value: c.part_value.clone(),
                distance_mm,
            });
        }

        None
    }

    /// Returns `(component_index, distance_mm)` for every component whose center lies within
    /// `radius_mm` of `(x_mm, y_mm)`, sorted nearest-first.
    pub fn components_within_radius(
        &self,
        x_mm: f64,
        y_mm: f64,
        radius_mm: f64,
        side_filter: Option<BoardSide>,
    ) -> Vec<(usize, f64)> {
        let r = radius_mm.max(0.0);
        let r2 = r * r;
        let query_box = AABB::from_corners([x_mm - r, y_mm - r], [x_mm + r, y_mm + r]);

        let mut results: Vec<(usize, f64)> = self
            .components
            .locate_in_envelope_intersecting(&query_box)
            .filter(|e| side_filter.map(|s| e.side == s).unwrap_or(true))
            .filter_map(|e| {
                let d2 = (e.cx - x_mm).powi(2) + (e.cy - y_mm).powi(2);
                if d2 <= r2 {
                    Some((e.comp_idx, d2.sqrt()))
                } else {
                    None
                }
            })
            .collect();

        results.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        results
    }
}
