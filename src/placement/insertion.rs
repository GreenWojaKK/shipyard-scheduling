use super::{candidates::Width, request::PlacementRequest};
use crate::prepare::Prepared;
use crate::{
    geometry::{
        mask::{blit_bits, shifted_overlap},
        CollisionCache, Pose, Shapes,
    },
    model::*,
};
use std::time::Instant;

pub(super) struct Placed {
    pub pose: Pose,
    pub entry: i64,
    pub exit: i64,
    pub bbox: [f64; 4],
    stride: usize,
    mask: Vec<u64>,
    inner: Vec<u64>,
}

impl Placed {
    fn new(p: &Prepared, id: usize, a: Assignment) -> Self {
        let shapes = &p.shapes;
        let pose = Pose::new(shapes.id(id, a.orientation), a.x, a.y);
        let g = &shapes.items[pose.shape];
        let bay = &p.bays[a.bay];
        let copy = |bits: &[u64]| {
            blit_bits(
                bits,
                g.bit_stride,
                g.mh,
                (bay.height * shapes.res) as usize,
                (bay.width * shapes.res) as usize,
                (a.y * shapes.res + g.oy) as usize,
                (a.x * shapes.res + g.ox) as usize,
            )
        };
        let (stride, mask) = copy(&g.mask_bits);
        let (_, inner) = copy(&g.inner_mask_bits);
        Self {
            pose,
            entry: a.entry,
            exit: a.exit,
            bbox: shapes.bounds(pose),
            stride,
            mask,
            inner,
        }
    }

    pub fn overlaps_box(&self, [l, t, r, b]: [f64; 4]) -> bool {
        l < self.bbox[2] && self.bbox[0] < r && t < self.bbox[3] && self.bbox[1] < b
    }

    pub fn intersects(&self, shapes: &Shapes, cache: &mut CollisionCache, pose: Pose) -> bool {
        let g = &shapes.items[pose.shape];
        let row = (pose.y * shapes.res + g.oy) as usize;
        let col = (pose.x * shapes.res + g.ox) as usize;
        let hit = |bits: &[u64], world: &[u64]| {
            shifted_overlap(bits, g.bit_stride, g.mh, row, col, world, self.stride)
        };
        if !hit(&g.mask_bits, &self.mask) {
            return false;
        }
        hit(&g.inner_mask_bits, &self.inner) || cache.intersects(shapes, self.pose, pose)
    }
}

pub(super) struct Insertion<'a> {
    pub problem: &'a Prepared<'a>,
    pub id: usize,
    pub release: i64,
    pub target: Option<i64>,
    pub fixed_bay: Option<usize>,
    pub placed: &'a [Vec<Placed>],
    pub loads: &'a [f64],
}

impl Insertion<'_> {
    fn best(&self, cache: &mut CollisionCache, width: &Width, slide: bool) -> Option<Assignment> {
        use crate::{geometry::Relation, scheduling::earliest_slot};
        let p = self.problem;
        let mut best = None;
        let mut best_score = f64::INFINITY;
        for candidate in self.candidates(cache, width) {
            let bay = candidate.bay;
            let mut pose = candidate.pose;
            let mut conflicts = Vec::new();
            for index in candidate.conflicts {
                let other = &self.placed[bay][index];
                let relation = cache.relation(&p.shapes, other.pose, pose);
                if relation != Relation::Free {
                    conflicts.push((other.entry, other.exit, relation))
                }
            }
            let (entry, exit) =
                earliest_slot(self.release, p.blocks[self.id].processing_time, &conflicts);
            if slide && conflicts.iter().all(|&(_, end, _)| end <= entry) {
                pose = super::compaction::compact(&p.shapes, cache, &self.placed[bay], pose, entry);
            }
            let score = self.exact_score(bay, pose, entry, exit);
            if score < best_score {
                best_score = score;
                best = Some(Assignment {
                    bay,
                    x: pose.x,
                    y: pose.y,
                    orientation: candidate.orientation,
                    entry,
                    exit,
                });
            }
        }
        best
    }
}

pub fn construct(
    p: &Prepared,
    cache: &mut CollisionCache,
    req: PlacementRequest<'_>,
) -> Option<Layout> {
    let start = Instant::now();
    let available = req.deadline.map_or(f64::INFINITY, |d| {
        d.saturating_duration_since(start).as_secs_f64().max(0.001)
    });
    let mut placed: Vec<Vec<Placed>> = (0..p.bays.len()).map(|_| vec![]).collect();
    let mut loads = vec![0.; p.bays.len()];
    let mut layout = req.fixed.map_or_else(
        || vec![Assignment::default(); p.blocks.len()],
        <[Assignment]>::to_vec,
    );
    if req.fixed.is_some() {
        let mut moving = vec![false; p.blocks.len()];
        for &i in req.order {
            moving[i] = true
        }
        for (id, &a) in layout.iter().enumerate() {
            if !moving[id] {
                placed[a.bay].push(Placed::new(p, id, a));
                loads[a.bay] += p.blocks[id].workload;
            }
        }
    }
    let mut width = Width::new(req.fast, req.top_k);
    for (rank, &id) in req.order.iter().enumerate() {
        if req.deadline.is_some_and(|d| Instant::now() >= d) {
            return None;
        }
        width.adjust(
            start.elapsed().as_secs_f64() / available,
            rank as f64 / req.order.len() as f64,
        );
        let (release, target) = req.dates(id, &p.blocks[id]);
        let insertion = Insertion {
            problem: p,
            id,
            release,
            target,
            fixed_bay: req.bays.fixed(id),
            placed: &placed,
            loads: &loads,
        };
        let a = insertion.best(cache, &width, !req.fast)?;
        placed[a.bay].push(Placed::new(p, id, a));
        loads[a.bay] += p.blocks[id].workload;
        layout[id] = a;
    }
    Some(layout)
}
