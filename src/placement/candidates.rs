use super::{insertion::Insertion, ranking};
use crate::geometry::{CollisionCache, Pose};
use std::collections::BTreeSet;

pub(super) struct Width {
    xs: usize,
    ys: usize,
    top_k: usize,
    nesting_top_k: usize,
    orientations: usize,
}

impl Width {
    pub fn new(fast: bool, top_k: usize) -> Self {
        if fast {
            Self {
                xs: 4,
                ys: 3,
                top_k: 1,
                nesting_top_k: 0,
                orientations: 99,
            }
        } else {
            Self {
                xs: 24,
                ys: 16,
                top_k,
                nesting_top_k: 4,
                orientations: 99,
            }
        }
    }

    pub fn adjust(&mut self, used: f64, done: f64) {
        if used > 0.85 {
            self.xs = 4;
            self.ys = 3;
            self.top_k = 2;
            self.orientations = 2;
            self.nesting_top_k = 0;
        } else if used > done + 0.12 {
            self.xs = (self.xs * 2 / 3).max(8);
            self.ys = (self.ys * 2 / 3).max(6);
            self.orientations = 4;
        }
    }
}

pub(super) struct Position {
    pub bay: usize,
    pub orientation: usize,
    pub pose: Pose,
    pub conflicts: Vec<usize>,
}

fn linspace_round_dedup(len: usize, num: usize) -> Vec<usize> {
    // num evenly spaced indices over [0, len-1], rounded half to even;
    // duplicates are dropped in order.
    let start = 0.0f64;
    let stop = (len - 1) as f64;
    let div = (num - 1) as f64;
    let step = (stop - start) / div;
    let mut out = Vec::with_capacity(num);
    let mut seen = vec![false; len];
    for i in 0..num {
        let v = if i == num - 1 {
            stop
        } else {
            start + i as f64 * step
        };
        let r = v.round_ties_even() as usize;
        if !seen[r] {
            seen[r] = true;
            out.push(r);
        }
    }
    out
}

fn axis(lo: i64, hi: i64, edges: impl Iterator<Item = i64>, limit: usize) -> Vec<i64> {
    let values: Vec<_> = edges
        .chain([lo, hi])
        .filter(|x| (lo..=hi).contains(x))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if values.len() <= limit {
        return values;
    }
    linspace_round_dedup(values.len(), limit)
        .into_iter()
        .map(|i| values[i])
        .collect()
}

impl Insertion<'_> {
    pub(super) fn candidates(&self, cache: &mut CollisionCache, width: &Width) -> Vec<Position> {
        let p = self.problem;
        let shapes = &p.shapes;
        let block = &p.blocks[self.id];
        let mut bays = if let Some(j) = self.fixed_bay {
            vec![j]
        } else {
            (0..p.bays.len()).collect()
        };
        bays.sort_by(|&a, &b| {
            block.bay_preferences[b]
                .partial_cmp(&block.bay_preferences[a])
                .unwrap()
        });
        let mut orientations = p.orientations[self.id].clone();
        if orientations.len() > width.orientations {
            let step = orientations.len() as f64 / width.orientations as f64;
            orientations = (0..width.orientations)
                .map(|i| orientations[(i as f64 * step) as usize])
                .collect();
        }

        let mut best = f64::INFINITY;
        let mut scores = vec![];
        let mut optimistic = vec![];
        let mut positions = vec![];
        let mut conflicts = vec![];
        let mut intervals = vec![];
        for &bay in &bays {
            if p.weights.w3 * block.penalty(bay) > best {
                continue;
            }
            let active: Vec<_> = self.placed[bay]
                .iter()
                .enumerate()
                .filter(|(_, e)| e.exit > self.release)
                .collect();
            let base = self.base_score(bay);
            for &orientation in &orientations {
                let shape = shapes.id(self.id, orientation);
                let Some([x0, y0, x1, y1]) = shapes.limits(shape, &p.bays[bay]) else {
                    continue;
                };
                let [left, top, right, bottom] = shapes.items[shape].bbox;
                let xs = axis(
                    x0,
                    x1,
                    active.iter().flat_map(|(_, e)| {
                        [
                            (e.bbox[2] - left).ceil() as i64,
                            (e.bbox[0] - right).floor() as i64,
                            (e.bbox[0] - left).ceil() as i64,
                        ]
                    }),
                    width.xs,
                );
                let ys = axis(
                    y0,
                    y1,
                    active.iter().flat_map(|(_, e)| {
                        [
                            (e.bbox[3] - top).ceil() as i64,
                            (e.bbox[1] - bottom).floor() as i64,
                            (e.bbox[1] - top).ceil() as i64,
                        ]
                    }),
                    width.ys,
                );
                for y in ys {
                    for &x in &xs {
                        let pose = Pose::new(shape, x, y);
                        let bbox = shapes.bounds(pose);
                        let start = conflicts.len();
                        intervals.clear();
                        for &(i, e) in &active {
                            if e.overlaps_box(bbox) && e.intersects(shapes, cache, pose) {
                                conflicts.push(i);
                                intervals.push((e.entry, e.exit));
                            }
                        }
                        let (score, nested) =
                            self.estimates(base, bbox[3], &mut intervals, width.nesting_top_k > 0);
                        best = best.min(score);
                        scores.push(score);
                        optimistic.push(nested);
                        positions.push((bay, orientation, pose, start..conflicts.len()));
                    }
                }
            }
        }
        if positions.is_empty() {
            return self.wall_positions(&bays, width.top_k);
        }
        ranking::select(&scores, &optimistic, width.top_k, width.nesting_top_k)
            .into_iter()
            .map(|i| {
                let (bay, orientation, pose, range) = &positions[i];
                Position {
                    bay: *bay,
                    orientation: *orientation,
                    pose: *pose,
                    conflicts: conflicts[range.clone()].to_vec(),
                }
            })
            .collect()
    }

    // The reduced orientation set can miss every feasible position.
    fn wall_positions(&self, bays: &[usize], limit: usize) -> Vec<Position> {
        let p = self.problem;
        let mut found = vec![];
        for &bay in bays {
            for orientation in 0..p.blocks[self.id].shape.len() {
                let shape = p.shapes.id(self.id, orientation);
                let Some([x, y, _, _]) = p.shapes.limits(shape, &p.bays[bay]) else {
                    continue;
                };
                let pose = Pose::new(shape, x, y);
                let bbox = p.shapes.bounds(pose);
                let conflicts = self.placed[bay]
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.exit > self.release && e.overlaps_box(bbox))
                    .map(|(i, _)| i)
                    .collect();
                found.push(Position {
                    bay,
                    orientation,
                    pose,
                    conflicts,
                });
                if found.len() == limit {
                    return found;
                }
            }
        }
        found
    }
}
