// Adapted from tishii24/ogc2026 (MIT). See LICENSE in this directory.
use super::{Block, Boundsf, Orientation, Problem};

use super::collision::CollisionPrecompute;
use geo::{Area, BooleanOps, Coord, LineString, MultiPolygon, Polygon};

#[derive(Clone, Copy, Debug)]
pub(super) struct OrientationNeighbor {
    pub(super) orient_idx: usize,
    pub(super) dy: i64,
}

pub(super) struct Precompute {
    pub(super) collision: CollisionPrecompute,
    pub(super) bay_load_scale: Vec<f64>,
    pub(super) pref_penalty: Vec<Vec<f64>>,
    pub(super) pref_spread: Vec<f64>,
    pub(super) bay_order_by_pref: Vec<Vec<usize>>,
    pub(super) orientation_order_by_bbox: Vec<Vec<usize>>,
    pub(super) orientation_bbox_center: Vec<Vec<(f64, f64)>>,
    pub(super) orientation_bbox_bounds: Vec<Vec<Boundsf>>,
    pub(super) orientation_neighbors: Vec<Vec<Vec<OrientationNeighbor>>>,
    pub(super) max_footprint_area: Vec<f64>,
}

fn build_pref_spread(problem: &Problem) -> Vec<f64> {
    problem
        .blocks
        .iter()
        .map(|b| {
            let hi = b
                .bay_preferences
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
            let lo = b
                .bay_preferences
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min);
            hi - lo
        })
        .collect()
}
pub(super) fn orientation_bounds(orientation: &Orientation) -> Boundsf {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for layer in &orientation.layers {
        for &[x, y] in layer {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }

    Boundsf {
        min_x,
        min_y,
        max_x,
        max_y,
    }
}

fn layer_polygon(layer: &[[f64; 2]]) -> Polygon<f64> {
    let mut coords: Vec<_> = layer.iter().map(|&[x, y]| Coord { x, y }).collect();
    if coords.first() != coords.last() {
        coords.push(coords[0]);
    }
    Polygon::new(LineString::from(coords), vec![])
}

pub(super) fn orientation_union(orientation: &Orientation) -> Option<MultiPolygon<f64>> {
    let mut polygons = orientation.layers.iter().map(|layer| layer_polygon(layer));
    let first = polygons.next()?;
    let mut union = MultiPolygon(vec![first]);
    for polygon in polygons {
        union = union.union(&polygon);
    }
    Some(union)
}

fn max_footprint_area(block: &Block) -> f64 {
    block
        .shape
        .iter()
        .map(|orientation| {
            orientation_union(orientation)
                .map(|union| union.unsigned_area())
                .unwrap_or(0.0)
        })
        .fold(0.0, f64::max)
}

fn bbox_area(bbox: Boundsf) -> f64 {
    ((bbox.max_x - bbox.min_x) * (bbox.max_y - bbox.min_y)).max(0.0)
}

fn bbox_iou(from: Boundsf, to: Boundsf, dx: i64, dy: i64) -> f64 {
    let shifted_min_x = to.min_x + dx as f64;
    let shifted_max_x = to.max_x + dx as f64;
    let shifted_min_y = to.min_y + dy as f64;
    let shifted_max_y = to.max_y + dy as f64;
    let overlap_w = from.max_x.min(shifted_max_x) - from.min_x.max(shifted_min_x);
    let overlap_h = from.max_y.min(shifted_max_y) - from.min_y.max(shifted_min_y);
    if overlap_w <= 0.0 || overlap_h <= 0.0 {
        return 0.0;
    }

    let intersection = overlap_w * overlap_h;
    let union = bbox_area(from) + bbox_area(to) - intersection;
    if union > 0.0 {
        intersection / union
    } else {
        0.0
    }
}

fn orientation_neighbors_for_block(bboxes: &[Boundsf]) -> Vec<Vec<OrientationNeighbor>> {
    let mut result = vec![Vec::new(); bboxes.len()];
    for from_orient in 0..bboxes.len() {
        let from = bboxes[from_orient];
        // One offset per orientation. Visit in the original sort order so the
        // first maximum also has the smallest (dx, dy) on ties.
        for (to_orient, &to) in bboxes.iter().enumerate().rev() {
            if from_orient == to_orient {
                continue;
            }

            let min_dx = (from.min_x - to.max_x).floor() as i64;
            let max_dx = (from.max_x - to.min_x).ceil() as i64;
            let min_dy = (from.min_y - to.max_y).floor() as i64;
            let max_dy = (from.max_y - to.min_y).ceil() as i64;
            let mut best_iou = 0.;
            let mut best_dy = 0;
            for dx in min_dx..=max_dx {
                for dy in min_dy..=max_dy {
                    let iou = bbox_iou(from, to, dx, dy);
                    if iou > best_iou {
                        best_iou = iou;
                        best_dy = dy;
                    }
                }
            }
            if best_iou > 0. {
                result[from_orient].push(OrientationNeighbor {
                    orient_idx: to_orient,
                    dy: best_dy,
                });
            }
        }
    }
    result
}

fn build_orientation_neighbors(
    orientation_bbox_bounds: &[Vec<Boundsf>],
) -> Vec<Vec<Vec<OrientationNeighbor>>> {
    orientation_bbox_bounds
        .iter()
        .map(|bboxes| orientation_neighbors_for_block(bboxes))
        .collect()
}

impl Precompute {
    pub(super) fn build(problem: &Problem, scale: &[f64]) -> Self {
        let collision = CollisionPrecompute::build(problem);
        let bay_load_scale = scale.to_owned();
        let pref_penalty = problem
            .blocks
            .iter()
            .map(|b| (0..problem.bays.len()).map(|i| b.penalty(i)).collect())
            .collect();
        let pref_spread = build_pref_spread(problem);

        let bay_order_by_pref = problem
            .blocks
            .iter()
            .map(|block| {
                let mut order: Vec<usize> = (0..problem.bays.len()).collect();
                order.sort_by(|&i, &j| {
                    block.bay_preferences[j]
                        .total_cmp(&block.bay_preferences[i])
                        .then(i.cmp(&j))
                });
                order
            })
            .collect();

        let orientation_bbox_bounds: Vec<Vec<Boundsf>> = problem
            .blocks
            .iter()
            .map(|block| block.shape.iter().map(orientation_bounds).collect())
            .collect();
        let orientation_order_by_bbox = orientation_bbox_bounds
            .iter()
            .map(|bounds| {
                let mut order: Vec<usize> = (0..bounds.len()).collect();
                order.sort_by(|&a, &b| {
                    bbox_area(bounds[a])
                        .total_cmp(&bbox_area(bounds[b]))
                        .then(a.cmp(&b))
                });
                order
            })
            .collect();
        let orientation_bbox_center = orientation_bbox_bounds
            .iter()
            .map(|bounds| {
                bounds
                    .iter()
                    .map(|bounds| {
                        (
                            (bounds.min_x + bounds.max_x) * 0.5,
                            (bounds.min_y + bounds.max_y) * 0.5,
                        )
                    })
                    .collect()
            })
            .collect();

        let orientation_neighbors = build_orientation_neighbors(&orientation_bbox_bounds);
        let max_footprint_area: Vec<f64> = problem.blocks.iter().map(max_footprint_area).collect();

        Self {
            collision,
            bay_load_scale,
            pref_penalty,
            pref_spread,
            bay_order_by_pref,
            orientation_order_by_bbox,
            orientation_bbox_center,
            orientation_bbox_bounds,
            orientation_neighbors,
            max_footprint_area,
        }
    }
}
